//! The window's side of the engine, now that the engine is its own process ([`crate::engine`] runs in `rundr automation serve`): a read-only copy of what the store says, and the one way to ask for a
//! change.
//!
//! * **Reading.** The store is the truth. A [`Client`] holds an [`Engine`] in reader mode (nothing it does writes a file, and nothing it answers reads one: the files are read into it) and a [`Look`]
//!   reads them again when something moved: the definitions file, the file the engine writes for the windows ([`crate::engine::live`]), the lease, the histories. A look is made on a worker thread
//!   ([`Client::look_if_due`], [`Look::run`]) and its result adopted on the window's thread ([`Client::adopt`]): the window never stats or reads a file to draw. `Deref` gives the lists their `Engine`
//!   methods (`list`, `history`, `held`, `definitions`, ...) unchanged.
//! * **Asking.** Every change is a [`Command`]. A running engine takes it on its socket ([`crate::ipc`]) and answers at once; with none running the same command is done over the store by a writer
//!   engine opened for the purpose, under the lease's lock ([`crate::edit`]: an engine that starts later loads the result). A command that needs a run in flight (run now, send a held message) is
//!   refused while no engine runs, with the words the page puts next to "Start the engine". The window asks through a [`Call`] on a worker thread ([`Client::call`]), which waits at most
//!   [`ASK_WITHIN`] for the engine; [`Client::run`] and the commands below it are the same call made where the caller is (tests, the command line, scenes: **not for the window's thread**).
//! * **News.** What the engine did while this window was open (a message held, sent, an automation paused) is read off the history as it grows ([`Client::take_news`]); the desktop notification is the
//!   engine's, the toast is the window's.
//!
//! * **In process** (a scene, a test): [`Client::attach_local`] puts an engine of its own in the client. Commands are done by it at once and what it asks is kept ([`Client::take_pending`]) for the
//!   caller to carry out and answer ([`Client::local_engine`]); the client says an engine runs. Nothing reads or writes the lease, the socket or `live.json`.
//!
//! No UI and no clock of its own: `now` comes in.

use std::collections::BTreeMap;
use std::ops::Deref;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use crate::engine::live::{self, EngineState};
use crate::engine::{By, Command, Created, Engine, HeldAction, Input, Live, Output, Reply};
use crate::lease::{self, Version};
use crate::model::{Definition, Event, Ms, Override, Request, Run, Settings, Source};
use crate::store::Store;
use crate::workspace::Workspace;

/// How long the engine has to answer a command: the socket's read and write timeout.
pub const ASK_WITHIN: Duration = Duration::from_secs(2);

/// How often the window looks at the files for what the engine wrote (ms).
pub const LOOK_EVERY: Ms = 1_000;

type Signature = Option<(SystemTime, u64)>;

/// What the files looked like at a look: the definitions file, `live.json`, the lease, and each workspace's history.
#[derive(Clone, Debug, Default, PartialEq)]
struct Sigs {
    definitions: Signature,
    live: Signature,
    lease: Signature,
    histories: Vec<Signature>,
}

/// What the looks remember of the one before: the signatures, the engine's state, what it wrote for the windows. Shared by the looks of one client, which run one at a time.
struct Seen {
    sigs: Sigs,
    state: EngineState,
    state_at: Ms,
    /// What the running engine found of the requests ([`crate::requests`]); none while no engine runs or the file is another engine's.
    facts: Option<crate::requests::Facts>,
    facts_sig: Signature,
    facts_for: Option<(u32, Ms)>,
    /// The request ids the engine has done ([`crate::once`]), and the signature of the file they were read from.
    once_sig: Signature,
    once: crate::once::Table,
    /// The board's two files as last looked at, and what was read of them ([`crate::boardfiles`]).
    board_sigs: crate::boardfiles::Sigs,
    board: Arc<crate::boardfiles::BoardFiles>,
    /// What every terminal shows in the Agent panel as last read ([`crate::showfile`]), the signature of the file it came from, and the engine it was read for.
    show: Arc<rundr_show::Snapshot>,
    show_sig: Signature,
    show_for: Option<(u32, Ms)>,
}

fn signature(path: &std::path::Path) -> Signature {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Tells the engine that runs at `store_root` which workspaces a window shows ([`crate::ipc::Ask::Watch`]), and with `refresh` to read every request again now. False when no engine took it. A call to a socket:
/// not for the UI thread.
pub fn say_watch(store_root: &std::path::Path, keys: Vec<String>, refresh: bool, now: Ms) -> bool {
    #[cfg(unix)]
    if let Ok((mut client, _)) = crate::ipc::Client::to_running(store_root, now, ASK_WITHIN) {
        return client.watch(keys, refresh).is_ok();
    }
    let _ = (store_root, keys, refresh, now);
    false
}

/// What the engine did that a window shows: one new row of a workspace's history.
#[derive(Clone, Debug, PartialEq)]
pub struct News {
    pub workspace: String,
    pub workspace_name: String,
    pub run: Run,
}

/// The words the page and the dialogs use when a command needs an engine and none runs.
pub const NOT_RUNNING: &str = "The automation engine is not running: start it, then try again";

/// The source of [`Client::revision`]: one counter for every client of the process, so two clients never share a number.
static REVISIONS: AtomicU64 = AtomicU64::new(1);

pub struct Client {
    /// What the engine's data and state were last changed to ([`Client::revision`]).
    revision: u64,
    replica: Engine,
    /// The workspaces the replica was built for: another list than `list` is a look owed.
    built_for: Vec<Workspace>,
    local: Option<Local>,
    store: Store,
    tz: Option<String>,
    mine: Version,
    list: Vec<Workspace>,
    state: EngineState,
    live: Live,
    /// What the looks remember ([`Look::run`]).
    memory: Arc<Mutex<Seen>>,
    /// The look that is out, and whether it ended; when the last one was made.
    looking: Option<Arc<AtomicBool>>,
    looked_at: Ms,
    /// Something this window did may have changed the files ([`Client::stale`]): `stale` counts those, `fresh` is the count the last look adopted had been made after.
    stale: u64,
    fresh: u64,
    /// The newest history row seen of each workspace, so only later ones are news.
    news_from: BTreeMap<String, Ms>,
    news: Vec<News>,
    /// This window's session with the running engine ([`crate::ipc::Ask::Session`]).
    token: Option<String>,
    /// What the running engine found of the requests ([`crate::requests`]); none while no engine runs or the file is another engine's.
    facts: Option<crate::requests::Facts>,
    /// The request ids the engine has done and what each answered, as the last look read them ([`Client::request_done`]).
    once: crate::once::Table,
    /// The board's snapshot and places as the last look read them (the board's page shows them): the one the looks hold, not a copy.
    board: Arc<crate::boardfiles::BoardFiles>,
    /// What the board was last changed to: its own number, so that a board write rebuilds nothing of what [`Client::revision`] keys.
    board_revision: u64,
    /// What every terminal shows in the Agent panel, as last read (docs/agent-panel.md): the specs as they were sent, which the panel checks again before it draws.
    show: Arc<rundr_show::Snapshot>,
    show_revision: u64,
}

/// An engine that lives in this process, and what it has asked that nobody carried out yet.
struct Local {
    engine: Engine,
    pending: Vec<Output>,
}

impl Deref for Client {
    type Target = Engine;
    fn deref(&self) -> &Engine {
        match &self.local {
            Some(l) => &l.engine,
            None => &self.replica,
        }
    }
}

fn signatures(store: &Store, dir: &std::path::Path, list: &[Workspace]) -> Sigs {
    Sigs { definitions: store.signature(), live: live::signature(dir), lease: signature(&dir.join("lease.json")), histories: list.iter().map(|w| signature(&store.history_path(&w.key))).collect() }
}

/// What one look at the files found, to be adopted on the window's thread ([`Client::adopt`]).
pub struct Looked {
    state: EngineState,
    live: Option<Live>,
    facts: Option<Option<crate::requests::Facts>>,
    once: Option<crate::once::Table>,
    replica: Option<Engine>,
    built_for: Vec<Workspace>,
    stale: u64,
    board: Option<Arc<crate::boardfiles::BoardFiles>>,
    show: Option<Arc<rundr_show::Snapshot>>,
    changed: bool,
}

impl Looked {
    /// Whether anything the window shows changed: the engine's state, what it wrote for the windows, the store.
    pub fn changed(&self) -> bool {
        self.changed
    }
}

/// One look at the files, made where it is run ([`Look::run`]: a worker thread; the window's thread never stats or reads them) from what [`Client::look_if_due`] gave it.
pub struct Look {
    store: Store,
    tz: Option<String>,
    mine: Version,
    list: Vec<Workspace>,
    built_for: Vec<Workspace>,
    memory: Arc<Mutex<Seen>>,
    stale: u64,
    done: Arc<AtomicBool>,
}

/// Tells the client its look ended, however it ended.
struct Ended(Arc<AtomicBool>);

impl Drop for Ended {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl Look {
    /// Stats the files (the definitions, `live.json`, the lease, each workspace's history), asks whether the engine is alive, reads `live.json` and `requests.json` when they moved, and builds a new
    /// read-only copy of the store when what the lists show moved or the workspaces did.
    pub fn run(self, now: Ms) -> Looked {
        let _ended = Ended(self.done.clone());
        let dir = lease::dir_of(self.store.root());
        let sigs = signatures(&self.store, &dir, &self.list);
        let mut seen = self.memory.lock().unwrap_or_else(|e| e.into_inner());
        let mut changed = false;
        let facts = {
            let sig = crate::requests::signature(&dir);
            let engine = match &seen.state {
                EngineState::Running { pid, since, .. } => Some((*pid, *since)),
                _ => None,
            };
            if (sig, engine) == (seen.facts_sig, seen.facts_for) {
                None
            } else {
                (seen.facts_sig, seen.facts_for) = (sig, engine);
                let read = engine.and_then(|e| crate::requests::read(&dir).filter(|f| (f.pid, f.started) == e));
                (read != seen.facts).then(|| {
                    seen.facts = read.clone();
                    read
                })
            }
        };
        changed |= facts.is_some();
        // The request ids the engine has done: read when their file moved. A command whose answer did not come can be found done here ([`Client::request_done`]).
        let once = {
            let sig = signature(&dir.join(crate::once::FILE));
            (sig != seen.once_sig).then(|| {
                seen.once_sig = sig;
                seen.once = crate::once::Table::read(&dir);
                seen.once.clone()
            })
        };
        changed |= once.is_some();
        // A crashed engine leaves its lease as it was: whether its process is still there is asked now and then, not only when a file moves.
        if sigs != seen.sigs || now - seen.state_at >= 2_000 {
            seen.state_at = now;
            let state = live::state_of(self.store.root(), now, &self.mine, &lease::pid_alive);
            if state != seen.state {
                seen.state = state;
                changed = true;
            }
        }
        let moved = sigs.definitions != seen.sigs.definitions || sigs.live != seen.sigs.live || sigs.histories != seen.sigs.histories || self.list != self.built_for;
        let (mut live_now, mut replica) = (None, None);
        if moved {
            let live = if seen.state.is_running() { live::read(&dir).map(|s| s.live).unwrap_or_default() } else { Live::default() };
            replica = Some(Engine::open_replica(self.store.clone(), now, self.tz.clone(), self.list.clone(), &live));
            live_now = Some(live);
            changed = true;
        }
        seen.sigs = sigs;
        // The board's files: only the one whose signature moved is read.
        let board_sigs = crate::boardfiles::sigs(&dir);
        let board = (board_sigs != seen.board_sigs).then(|| {
            let moved = crate::boardfiles::moved(&seen.board_sigs, &board_sigs);
            seen.board_sigs = board_sigs;
            seen.board = Arc::new(crate::boardfiles::read(&dir, &seen.board, moved));
            seen.board.clone()
        });
        changed |= board.is_some();
        // What the terminals show in the Agent panel: read when the file moved or the engine did, and only that engine's file counts. A file over its limit reads as nothing.
        let show = {
            let sig = crate::showfile::signature(&dir);
            let engine = match &seen.state {
                EngineState::Running { pid, since, .. } => Some((*pid, *since)),
                _ => None,
            };
            if (sig, engine) == (seen.show_sig, seen.show_for) {
                None
            } else {
                (seen.show_sig, seen.show_for) = (sig, engine);
                let read = crate::showfile::shown(&dir, engine);
                (read != *seen.show).then(|| {
                    seen.show = Arc::new(read);
                    seen.show.clone()
                })
            }
        };
        changed |= show.is_some();
        Looked { state: seen.state.clone(), live: live_now, facts, once, replica, board, show, built_for: self.list, stale: self.stale, changed }
    }
}

/// What a command needs to be asked of the engine somewhere other than the window's thread: the store, the workspaces, the window's session ([`Client::call`]).
pub struct Call {
    store: Store,
    tz: Option<String>,
    list: Vec<Workspace>,
    token: Option<String>,
}

/// What a [`Call`] came to: the engine's answer, and the session the call ended with ([`Client::answered`]).
pub struct Done {
    pub result: Result<Reply, String>,
    token: Option<String>,
}

impl Call {
    /// Does `command` as the window's page: through the running engine (waiting at most [`ASK_WITHIN`] for it), else over the store under the lease's lock ([`crate::edit`]). Blocks: **not for the
    /// window's thread**.
    pub fn run(mut self, command: Command, request: Option<String>, now: Ms) -> Done {
        let result = self.ask(command, request.as_deref(), now);
        Done { result, token: self.token }
    }

    /// The shipped automations (paused, once): where no engine runs to do it at its start, this window's first launch does, under the lease's lock. A running engine has done it. Blocks: **not for the window's
    /// thread**.
    pub fn seed_defaults(self, now: Ms) -> Result<(), String> {
        if lease::look(&lease::dir_of(self.store.root()), now, &lease::pid_alive).running().is_some() {
            return Ok(());
        }
        crate::edit::edit_store(&self.store, now, self.tz.clone(), Vec::new(), |writer| writer.seed_defaults(now).map(|_| ()))
    }

    fn ask(&mut self, command: Command, request: Option<&str>, now: Ms) -> Result<Reply, String> {
        #[cfg(unix)]
        match crate::ipc::Client::to_running(self.store.root(), now, ASK_WITHIN) {
            Ok((mut client, _)) => {
                // What only the page may give carries the window's session: asked for once per engine, and again when the engine says it does not know it (it restarted).
                let needs = command.needs_token();
                if needs {
                    client = client.with_token(self.token.clone());
                    if client.token().is_none() {
                        client.open_session().map_err(|e| e.to_string())?;
                    }
                }
                let mut reply = client.command_once(By::Window, command.clone(), request);
                if needs && matches!(&reply, Err(crate::ipc::Error::Refused(why)) if why == crate::ipc::SESSION_STALE) {
                    client.open_session().map_err(|e| e.to_string())?;
                    reply = client.command_once(By::Window, command, request);
                }
                self.token = client.token().map(str::to_owned);
                return reply.map_err(|e| e.to_string());
            }
            Err(crate::ipc::Error::NotRunning) => {}
            Err(e) => return Err(e.to_string()),
        }
        if command.needs_engine() {
            return if matches!(command, Command::Present { .. }) { Ok(Reply::Done) } else { Err(NOT_RUNNING.to_owned()) };
        }
        // No engine: the store is the truth. A writer engine over it does the change under the lease's lock (`crate::edit`), with the workspaces this window has so that a per-workspace one finds its
        // state; what it would set going is for the engine that starts later (it loads the store).
        crate::edit::edit_store(&self.store, now, self.tz.clone(), self.list.clone(), |writer| writer.command_once(By::Window, command, request, now).map(|(reply, _outputs)| reply))
    }
}

impl Client {
    /// Opens the store for reading (once, when the window starts). `mine`: the build of this window: an engine that is an older build is `older` in [`Client::engine`].
    pub fn open(store: Store, now: Ms, tz: Option<String>, mine: Version) -> Client {
        let replica = Engine::open_reader(store.clone(), now, tz.clone());
        let dir = lease::dir_of(store.root());
        let state = live::state_of(store.root(), now, &mine, &lease::pid_alive);
        // The board's files are part of this first read, so the page never says "No board yet" of a board that is there.
        let board_sigs = crate::boardfiles::sigs(&dir);
        let board = Arc::new(crate::boardfiles::read(&dir, &Default::default(), [true, true]));
        let seen = Seen { sigs: signatures(&store, &dir, &[]), state: state.clone(), state_at: now, facts: None, facts_sig: None, facts_for: None, once_sig: None, once: Default::default(), board_sigs, board: board.clone(), show: Arc::default(), show_sig: None, show_for: None };
        Client { revision: REVISIONS.fetch_add(1, Ordering::Relaxed), replica, built_for: Vec::new(), local: None, store, tz, mine, list: Vec::new(), state, live: Live::default(), memory: Arc::new(Mutex::new(seen)), looking: None, looked_at: now, stale: 0, fresh: 0, news_from: BTreeMap::new(), news: Vec::new(), token: None, facts: None, once: Default::default(), board, board_revision: REVISIONS.fetch_add(1, Ordering::Relaxed), show: Arc::default(), show_revision: REVISIONS.fetch_add(1, Ordering::Relaxed) }
    }

    fn engine_dir(&self) -> PathBuf {
        lease::dir_of(self.store.root())
    }

    /// A number that is another one whenever what the lists show (the engine's data, its state, the workspaces, what the engine said of a terminal) may have changed, and unique among the clients of the process: what a view keeps
    /// of what it made from them is good while it is the same ([`Client::touch`] is where it moves).
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn touch(&mut self) {
        self.revision = REVISIONS.fetch_add(1, Ordering::Relaxed);
    }

    /// Whether this client reads a store a running engine owns, or none does: the first fact the page says.
    pub fn engine(&self) -> &EngineState {
        &self.state
    }

    /// Why the merge request of `workspace` is not being polled, as the running engine said it ([`crate::engine::live::LiveWorkspace::trouble`]).
    pub fn trouble(&self, workspace: &str) -> Option<&str> {
        self.live.workspaces.get(workspace).and_then(|w| w.trouble.as_deref())
    }

    /// Puts an engine of this process in the client, and says `state` of it (what a scene shows: running, not running, older): see the module's words.
    pub fn attach_local(&mut self, engine: Engine, state: EngineState) {
        self.local = Some(Local { engine, pending: Vec::new() });
        self.state = state;
        self.touch();
    }

    /// The board's files as last read: what the board's page shows. Never read here: the looks do it, on a worker.
    pub fn board(&self) -> &crate::boardfiles::BoardFiles {
        &self.board
    }

    /// A number that is another one whenever the board's files were read again, unique among the clients of the process: what a page keeps of what it made from the board is good while it is the same.
    pub fn board_revision(&self) -> u64 {
        self.board_revision
    }

    /// What a scene says the board's files hold (a scene has no engine writing them).
    pub fn pretend_board(&mut self, board: crate::boardfiles::BoardFiles) {
        self.board = Arc::new(board);
        self.board_revision = REVISIONS.fetch_add(1, Ordering::Relaxed);
    }

    /// What every terminal shows in the Agent panel, as last read. Never read here: the looks do it, on a worker.
    pub fn show(&self) -> &rundr_show::Snapshot {
        &self.show
    }

    /// A number that is another one whenever what the terminals show was read again: what the panel keeps of what it made from [`Client::show`] is good while it is the same.
    pub fn show_revision(&self) -> u64 {
        self.show_revision
    }

    /// What a scene says the terminals show, with no engine behind it: a press in the panel is refused ("nothing is shown").
    pub fn pretend_show(&mut self, show: rundr_show::Snapshot) {
        self.show = Arc::new(show);
        self.show_revision = REVISIONS.fetch_add(1, Ordering::Relaxed);
    }

    /// The agent in `terminal` shows `spec` to the engine of this process (what `rundr show` does to the running one, minus the terminal check the service's host makes), and the window reads what the
    /// engine now holds. The number of the showing. A scene whose content is real, and a test of the whole loop, use it; a command done here ([`Client::run_once`]) reads the engine's table again.
    pub fn show_in_process(&mut self, terminal: &str, spec: &str, now: Ms) -> Result<u64, String> {
        let local = self.local.as_mut().ok_or("the engine is not in this process")?;
        let seq = local.engine.show(terminal, spec, None, now)?.seq;
        let shown = local.engine.show_snapshot();
        self.adopt_show(shown);
        Ok(seq)
    }

    /// What the in-process engine's table says now, as the window's: the revision moves only when it differs.
    fn adopt_show(&mut self, shown: rundr_show::Snapshot) {
        if *self.show != shown {
            self.show = Arc::new(shown);
            self.show_revision = REVISIONS.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// What a scene says the engine is (running, not running, an older build): the in-process engine does the work whichever it says.
    pub fn pretend(&mut self, state: EngineState) {
        self.state = state;
        self.touch();
    }

    /// Whether the engine is the one of this process ([`Client::attach_local`]).
    pub fn is_local(&self) -> bool {
        self.local.is_some()
    }

    /// What the in-process engine asked since the last call: to be carried out by the caller.
    pub fn take_pending(&mut self) -> Vec<Output> {
        self.local.as_mut().map(|l| std::mem::take(&mut l.pending)).unwrap_or_default()
    }

    /// The in-process engine, for the caller that carries out what it asks.
    pub fn local_engine(&mut self) -> Option<&mut Engine> {
        self.touch();
        self.local.as_mut().map(|l| &mut l.engine)
    }

    /// Where the lease and the engine's other files are.
    pub fn engine_dir_path(&self) -> PathBuf {
        self.engine_dir()
    }

    /// The workspaces this window has (its spaces): what a per-workspace pause or a held message finds, and what the lists group by. A real engine's copy is built for them at the next look
    /// ([`Client::look_if_due`] gives one at once when the list changed); the in-process engine of a scene has them now.
    pub fn set_workspaces(&mut self, now: Ms, list: Vec<Workspace>) {
        if self.list == list {
            return;
        }
        self.list = list.clone();
        self.touch();
        if let Some(l) = self.local.as_mut() {
            let outs = l.engine.handle(Input::Workspaces { now, list });
            l.pending.extend(outs);
            self.remember_history();
        }
    }

    /// The newest row of each workspace's history is where "news" starts from.
    fn remember_history(&mut self) {
        for w in self.workspaces() {
            let newest = self.history(&w.key).last().map_or(0, |r| r.at);
            self.news_from.entry(w.key).or_insert(newest);
        }
    }

    /// A look at the files, when one is due: none is out, and either a second has passed since the last, or the workspaces changed, or this window did something that may have changed the files
    /// ([`Client::stale`]). The caller runs it where it may block ([`Look::run`]) and hands what it found to [`Client::adopt`]. None for an engine of this process.
    pub fn look_if_due(&mut self, now: Ms) -> Option<Look> {
        if self.local.is_some() {
            return None;
        }
        if let Some(done) = &self.looking {
            if !done.load(Ordering::SeqCst) {
                return None;
            }
            self.looking = None;
        }
        let owed = self.built_for != self.list || self.stale > self.fresh;
        if !owed && now.saturating_sub(self.looked_at) < LOOK_EVERY {
            return None;
        }
        self.looked_at = now;
        Some(self.look())
    }

    fn look(&mut self) -> Look {
        let done = Arc::new(AtomicBool::new(false));
        self.looking = Some(done.clone());
        Look { store: self.store.clone(), tz: self.tz.clone(), mine: self.mine.clone(), list: self.list.clone(), built_for: self.built_for.clone(), memory: self.memory.clone(), stale: self.stale, done }
    }

    /// Takes in what a look found. True when something the lists show changed.
    pub fn adopt(&mut self, looked: Looked) -> bool {
        if self.state != looked.state || looked.live.is_some() || looked.replica.is_some() {
            self.touch();
        }
        self.state = looked.state;
        let mut changed = looked.changed;
        if let Some(live) = looked.live {
            self.live = live;
        }
        if let Some(facts) = looked.facts {
            self.facts = facts;
        }
        if let Some(once) = looked.once {
            self.once = once;
        }
        if let Some(board) = looked.board {
            self.board = board;
            self.board_revision = REVISIONS.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(show) = looked.show {
            self.show = show;
            self.show_revision = REVISIONS.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(replica) = looked.replica {
            self.replica = replica;
            self.fresh = self.fresh.max(looked.stale);
            self.built_for = looked.built_for;
            self.remember_history();
            self.collect_news();
            changed = true;
        }
        changed
    }

    /// This window did something that may have changed what the engine wrote (an answer came back): the next look is due at once, and the one that is out does not count.
    pub fn stale(&mut self) {
        self.stale += 1;
    }

    /// Looks at what moved since the last look and takes it in, **here** (the command line's, a test's, a scene's: not for the window's thread, which gets [`Client::look_if_due`]). True when something
    /// the lists show changed. `now` is the time.
    pub fn poll(&mut self, now: Ms) -> bool {
        if self.local.is_some() {
            // The engine is in this process: the caller carries out what it asks. What it did is news.
            let before = self.news.len();
            self.collect_news();
            return self.news.len() != before;
        }
        let look = self.look();
        let looked = look.run(now);
        self.adopt(looked)
    }

    /// What the running engine found of the requests, when an engine runs and has written it: the window's request watcher reads this and does not poll while it is `Some`.
    pub fn request_facts(&self) -> Option<&crate::requests::Facts> {
        self.facts.as_ref()
    }

    /// Whether an engine runs (that polls merge requests for this window): the one poller.
    pub fn polls_requests(&self) -> bool {
        matches!(&self.state, EngineState::Running { older: false, .. }) && !self.is_local()
    }

    /// Tells the running engine which workspaces this window shows ([`crate::ipc::Ask::Watch`]) and, with `refresh`, to read every request again now. False when no engine took it. A call to a socket
    /// (the window does it on a worker: [`say_watch`]).
    pub fn watch(&mut self, keys: Vec<String>, refresh: bool, now: Ms) -> bool {
        say_watch(self.store.root(), keys, refresh, now)
    }

    /// Reads the store again at once, here (after a change this client made itself: not for the window's thread).
    pub fn reload(&mut self, now: Ms) {
        if self.local.is_some() {
            return;
        }
        self.memory.lock().unwrap_or_else(|e| e.into_inner()).sigs = Sigs::default();
        self.poll(now);
    }

    fn collect_news(&mut self) {
        for w in self.workspaces() {
            let rows = self.history(&w.key);
            let from = self.news_from.get(&w.key).copied();
            let newest = rows.last().map_or(0, |r| r.at);
            if let Some(from) = from {
                for run in rows.into_iter().filter(|r| r.at > from) {
                    self.news.push(News { workspace: w.key.clone(), workspace_name: w.name.clone(), run });
                }
            }
            self.news_from.insert(w.key.clone(), newest.max(from.unwrap_or(0)));
        }
    }

    /// What the engine did since the last call, oldest first.
    pub fn take_news(&mut self) -> Vec<News> {
        std::mem::take(&mut self.news)
    }

    // ---- asking -----------------------------------------------------------------------------------------------------------------------------

    /// What the engine answered to the command of request id `id`, when the store says it did it (the engine's file of done request ids, as the last look read it). A window that did not hear the answer finds
    /// the command done here: it is not asked again.
    pub fn request_done(&self, id: &str) -> Option<&Reply> {
        self.once.done(id)
    }

    /// What a command needs to be asked somewhere other than here ([`Call::run`], on a worker thread). Not for the engine of this process, which answers where it is ([`Client::run`]).
    pub fn call(&self) -> Call {
        Call { store: self.store.clone(), tz: self.tz.clone(), list: self.list.clone(), token: self.token.clone() }
    }

    /// A command was answered by a [`Call`] that ran elsewhere: the session it ended with is kept, and what the engine wrote is looked at again at the next look. The answer.
    pub fn answered(&mut self, done: Done) -> Result<Reply, String> {
        self.token = done.token.or_else(|| self.token.take());
        self.stale();
        done.result
    }

    /// Does `command` as the window's page, **here**: through the running engine, else over the store, and reads the files again. The answer at once. Not for the window's thread (it waits for the
    /// engine and the disk): the window sends a [`Call`] from a worker.
    pub fn run(&mut self, command: Command, now: Ms) -> Result<Reply, String> {
        self.run_once(command, None, now)
    }

    /// [`Client::run`] for the request id `request` ([`crate::once`]).
    pub fn run_once(&mut self, command: Command, request: Option<String>, now: Ms) -> Result<Reply, String> {
        if self.local.is_some() {
            self.touch();
        }
        if let Some(l) = self.local.as_mut() {
            let (reply, outs) = l.engine.command_once(By::Window, command, request.as_deref(), now)?;
            l.pending.extend(outs);
            let shown = l.engine.show_snapshot();
            self.adopt_show(shown);
            return Ok(reply);
        }
        let done = self.call().run(command, request, now);
        let reply = self.answered(done);
        self.reload(now);
        reply
    }

    fn done(&mut self, command: Command, now: Ms) -> Result<(), String> {
        self.run(command, now).map(|_| ())
    }

    fn created(&mut self, command: Command, now: Ms) -> Result<Created, String> {
        match self.run(command, now)? {
            Reply::Created { definition } => Ok(Created { definition: *definition, outputs: Vec::new() }),
            Reply::Done | Reply::Board { .. } | Reply::Shown { .. } | Reply::Waiting { .. } => Err("the engine did not say what it made".to_owned()),
        }
    }

    pub fn create(&mut self, request: Request, source: Source, directory: Option<&str>, workspace_name: &str, paused: bool, now: Ms) -> Result<Created, String> {
        self.created(Command::Create { request, source, directory: directory.map(str::to_owned), workspace_name: workspace_name.to_owned(), paused }, now)
    }

    pub fn update(&mut self, id: &str, request: Request, source: Source, workspace_name: &str, now: Ms) -> Result<Created, String> {
        self.created(Command::Update { id: id.to_owned(), request, source, workspace_name: workspace_name.to_owned() }, now)
    }

    pub fn duplicate(&mut self, id: &str, now: Ms) -> Result<Created, String> {
        self.created(Command::Duplicate { id: id.to_owned() }, now)
    }

    pub fn delete(&mut self, id: &str, now: Ms) -> Result<(), String> {
        self.done(Command::Delete { id: id.to_owned() }, now)
    }

    pub fn pause(&mut self, id: &str, workspace: Option<&str>, now: Ms) -> Result<(), String> {
        self.done(Command::Pause { id: id.to_owned(), workspace: workspace.map(str::to_owned) }, now)
    }

    pub fn resume(&mut self, id: &str, workspace: Option<&str>, now: Ms) -> Result<(), String> {
        self.done(Command::Resume { id: id.to_owned(), workspace: workspace.map(str::to_owned) }, now)
    }

    /// Approves a shell action's exact command: only the page's own editor ever asks this.
    pub fn approve_shell(&mut self, id: &str, now: Ms) -> Result<(), String> {
        self.done(Command::ApproveShell { id: id.to_owned() }, now)
    }

    pub fn set_override(&mut self, ov: Override, now: Ms) -> Result<(), String> {
        self.done(Command::SetOverride { ov }, now)
    }

    pub fn apply_settings(&mut self, settings: Settings, now: Ms) -> Result<(), String> {
        self.done(Command::ApplySettings { settings }, now)
    }

    pub fn restore_defaults(&mut self, now: Ms) -> Result<(), String> {
        self.done(Command::RestoreDefaults, now)
    }

    pub fn run_now(&mut self, id: &str, workspace: &str, event: Option<Event>, now: Ms) -> Result<(), String> {
        self.done(Command::RunNow { id: id.to_owned(), workspace: workspace.to_owned(), event }, now)
    }

    pub fn deliver_now(&mut self, workspace: &str, now: Ms) -> Result<(), String> {
        self.done(Command::DeliverNow { workspace: workspace.to_owned() }, now)
    }

    pub fn skip_waiting(&mut self, id: &str, workspace: &str, now: Ms) -> Result<(), String> {
        self.done(Command::SkipWaiting { id: id.to_owned(), workspace: workspace.to_owned() }, now)
    }

    pub fn forget_workspace(&mut self, workspace: &str, now: Ms) -> Result<(), String> {
        self.done(Command::ForgetWorkspace { workspace: workspace.to_owned() }, now)
    }

    /// What the person did with a message held for a terminal.
    pub fn held_action(&mut self, workspace: &str, terminal: &str, action: HeldAction, now: Ms) -> Result<(), String> {
        self.done(Command::Held { workspace: workspace.to_owned(), terminal: terminal.to_owned(), action }, now)
    }

    /// Whether the engine that delivers a queue runs (one of this build, not handing over): "Send when it's idle" is only offered then.
    pub fn queues(&self) -> bool {
        matches!(&self.state, EngineState::Running { older: false, draining: false, .. })
    }

    /// The person queues a message for a terminal: it goes by itself, in order, when the agent is idle. `record` is the id of its send record (state `queued`).
    pub fn queue(&mut self, workspace: &str, terminal: &str, text: &str, origin: crate::held::Origin, record: Option<String>, now: Ms) -> Result<(), String> {
        self.done(Command::Queue { workspace: workspace.to_owned(), terminal: terminal.to_owned(), text: text.to_owned(), origin, record }, now)
    }

    /// The person is at the keyboard in a workspace (fire and forget: nothing waits for it).
    pub fn present(&mut self, workspace: &str, now: Ms) {
        let _ = self.run(Command::Present { workspace: workspace.to_owned() }, now);
    }

    pub fn migrate_tell(&mut self, tells: Vec<crate::engine::Tell>, now: Ms) -> Result<(), String> {
        self.done(Command::MigrateTell { tells }, now)
    }

    /// The shipped automations (paused, once): where no engine runs to do it at its start, this window's first launch does. A running engine has done it.
    pub fn seed_defaults(&mut self, now: Ms) -> Result<(), String> {
        if self.local.is_some() {
            self.touch();
        }
        if let Some(l) = self.local.as_mut() {
            let outs = l.engine.seed_defaults(now)?;
            l.pending.extend(outs);
            return Ok(());
        }
        if self.state.is_running() {
            return Ok(());
        }
        crate::edit::edit_store(&self.store, now, self.tz.clone(), Vec::new(), |writer| writer.seed_defaults(now).map(|_| ()))?;
        self.reload(now);
        Ok(())
    }

    /// A definition by id, for what the page needs after a command made it.
    pub fn definition_of(&self, id: &str) -> Option<&Definition> {
        self.definitions().iter().find(|d| d.id == id)
    }
}
