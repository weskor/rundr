//! The window's side of the engine, now that the engine is its own process ([`crate::engine`] runs in `rundr automation serve`): a read-only copy of what the store says, and the one way to ask for a
//! change.
//!
//! * **Reading.** The store is the truth. A [`Client`] holds an [`Engine`] in reader mode (nothing it does writes a file) and reloads it when something moved: the definitions file, the file the
//!   engine writes for the windows ([`crate::engine::live`]), the lease. `Deref` gives the lists their `Engine` methods (`list`, `history`, `held`, `definitions`, ...) unchanged.
//! * **Asking.** Every change is a [`Command`]. A running engine takes it on its socket ([`crate::ipc`]) and answers at once; with none running the same command is done over the store by a writer
//!   engine opened for the purpose, under the lease's own lock discipline (an engine that starts later loads the result). A command that needs a run in flight (run now, send a held message) is refused
//!   while no engine runs, with the words the page puts next to "Start the engine".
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
use std::time::SystemTime;

use crate::engine::live::{self, EngineState, NotRunning};
use crate::engine::{By, Command, Created, Engine, HeldAction, Input, Live, Output, Reply};
use crate::lease::{self, Version};
use crate::model::{Definition, Event, Ms, Override, Request, Run, Settings, Source};
use crate::store::Store;
use crate::workspace::Workspace;

type Signature = Option<(SystemTime, u64)>;

fn signature(path: &std::path::Path) -> Signature {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Tells the engine that runs at `store_root` which workspaces a window shows ([`crate::ipc::Ask::Watch`]), and with `refresh` to read every request again now. False when no engine took it. A call to a socket:
/// not for the UI thread.
pub fn say_watch(store_root: &std::path::Path, keys: Vec<String>, refresh: bool, now: Ms) -> bool {
    #[cfg(unix)]
    if let Ok((mut client, _)) = crate::ipc::Client::to_running(store_root, now, std::time::Duration::from_secs(5)) {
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

pub struct Client {
    replica: Engine,
    local: Option<Local>,
    store: Store,
    tz: Option<String>,
    mine: Version,
    list: Vec<Workspace>,
    state: EngineState,
    state_at: Ms,
    live: Live,
    sigs: (Signature, Signature, Signature),
    /// The newest history row seen of each workspace, so only later ones are news.
    seen: BTreeMap<String, Ms>,
    news: Vec<News>,
    /// This window's session with the running engine ([`crate::ipc::Ask::Session`]).
    token: Option<String>,
    /// What the running engine found of the requests ([`crate::requests`]), read when its file moved; none while no engine runs or the file is another engine's.
    facts: Option<crate::requests::Facts>,
    facts_sig: Signature,
    facts_for: Option<(u32, Ms)>,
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

impl Client {
    /// Opens the store for reading. `mine`: the build of this window: an engine that is an older build is `older` in [`Client::engine`].
    pub fn open(store: Store, now: Ms, tz: Option<String>, mine: Version) -> Client {
        let replica = Engine::open_reader(store.clone(), now, tz.clone());
        let mut client = Client { replica, local: None, store, tz, mine, list: Vec::new(), state: EngineState::NotRunning(NotRunning::Never), state_at: 0, live: Live::default(), sigs: (None, None, None), seen: BTreeMap::new(), news: Vec::new(), token: None, facts: None, facts_sig: None, facts_for: None };
        client.state = live::state_of(client.store.root(), now, &client.mine, &lease::pid_alive);
        client.sigs = client.signatures();
        client
    }

    fn engine_dir(&self) -> PathBuf {
        lease::dir_of(self.store.root())
    }

    fn signatures(&self) -> (Signature, Signature, Signature) {
        let dir = self.engine_dir();
        (self.store.signature(), live::signature(&dir), signature(&dir.join("lease.json")))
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
    }

    /// What a scene says the engine is (running, not running, an older build): the in-process engine does the work whichever it says.
    pub fn pretend(&mut self, state: EngineState) {
        self.state = state;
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
        self.local.as_mut().map(|l| &mut l.engine)
    }

    /// Where the lease and the engine's other files are.
    pub fn engine_dir_path(&self) -> PathBuf {
        self.engine_dir()
    }

    /// The workspaces this window has (its spaces): what a per-workspace pause or a held message finds, and what the lists group by. Applied to the copy now.
    pub fn set_workspaces(&mut self, now: Ms, list: Vec<Workspace>) {
        if self.list == list {
            return;
        }
        self.list = list.clone();
        if let Some(l) = self.local.as_mut() {
            let outs = l.engine.handle(Input::Workspaces { now, list });
            l.pending.extend(outs);
        } else {
            let _ = self.replica.handle(Input::Workspaces { now, list });
            self.replica.apply_live(&self.live);
        }
        self.remember_history();
    }

    /// The newest row of each workspace's history is where "news" starts from.
    fn remember_history(&mut self) {
        for w in self.workspaces() {
            let newest = self.history(&w.key).last().map_or(0, |r| r.at);
            self.seen.entry(w.key).or_insert(newest);
        }
    }

    /// Looks at what moved since the last look (two files and the lease: a `stat` each) and takes it in. True when something the lists show changed. The window calls this on its own turn; `now` is the time.
    pub fn poll(&mut self, now: Ms) -> bool {
        if self.local.is_some() {
            // The engine is in this process: the caller carries out what it asks. What it did is news.
            let before = self.news.len();
            self.collect_news();
            return self.news.len() != before;
        }
        let sigs = self.signatures();
        let mut changed = self.read_facts();
        // A crashed engine leaves its lease as it was: whether its process is still there is asked now and then, not only when a file moves.
        if sigs != self.sigs || now - self.state_at >= 2_000 {
            self.state_at = now;
            let state = live::state_of(self.store.root(), now, &self.mine, &lease::pid_alive);
            if state != self.state {
                self.state = state;
                changed = true;
            }
        }
        if sigs.0 != self.sigs.0 || sigs.1 != self.sigs.1 {
            self.sigs = sigs;
            self.live = if self.state.is_running() { live::read(&self.engine_dir()).map(|s| s.live).unwrap_or_default() } else { Live::default() };
            self.replica.reload(now, &self.live);
            self.collect_news();
            changed = true;
        } else {
            self.sigs = sigs;
        }
        changed
    }

    /// Reads `requests.json` when its signature moved (or the engine changed): kept only while an engine runs and the file is the one it wrote. True when what the window would show changed.
    fn read_facts(&mut self) -> bool {
        let dir = self.engine_dir();
        let sig = crate::requests::signature(&dir);
        let engine = match &self.state {
            EngineState::Running { pid, since, .. } => Some((*pid, *since)),
            _ => None,
        };
        if (sig, engine) == (self.facts_sig, self.facts_for) {
            return false;
        }
        (self.facts_sig, self.facts_for) = (sig, engine);
        let read = engine.and_then(|e| crate::requests::read(&dir).filter(|f| (f.pid, f.started) == e));
        let changed = read != self.facts;
        self.facts = read;
        changed
    }

    /// What the running engine found of the workspaces' merge requests, when an engine runs and has written it: the window's request watcher reads this and does not poll while it is `Some`.
    pub fn request_facts(&self) -> Option<&crate::requests::Facts> {
        self.facts.as_ref()
    }

    /// Whether an engine runs (that polls merge requests for this window): the one poller.
    pub fn polls_requests(&self) -> bool {
        matches!(&self.state, EngineState::Running { older: false, .. }) && !self.is_local()
    }

    /// Tells the running engine which workspaces this window shows ([`crate::ipc::Ask::Watch`]) and, with `refresh`, to read every request again now. False when no engine took it.
    pub fn watch(&mut self, keys: Vec<String>, refresh: bool, now: Ms) -> bool {
        say_watch(self.store.root(), keys, refresh, now)
    }

    /// Reads the store again at once (after a change this client made itself).
    pub fn reload(&mut self, now: Ms) {
        if self.local.is_some() {
            return;
        }
        self.sigs = self.signatures();
        self.live = if self.state.is_running() { live::read(&self.engine_dir()).map(|s| s.live).unwrap_or_default() } else { Live::default() };
        self.replica.reload(now, &self.live);
        self.collect_news();
    }

    fn collect_news(&mut self) {
        for w in self.workspaces() {
            let rows = self.history(&w.key);
            let from = self.seen.get(&w.key).copied();
            let newest = rows.last().map_or(0, |r| r.at);
            if let Some(from) = from {
                for run in rows.into_iter().filter(|r| r.at > from) {
                    self.news.push(News { workspace: w.key.clone(), workspace_name: w.name.clone(), run });
                }
            }
            self.seen.insert(w.key.clone(), newest.max(from.unwrap_or(0)));
        }
    }

    /// What the engine did since the last call, oldest first.
    pub fn take_news(&mut self) -> Vec<News> {
        std::mem::take(&mut self.news)
    }

    // ---- asking -----------------------------------------------------------------------------------------------------------------------------

    /// Does `command` as the window's page: through the running engine, else over the store. The answer at once.
    pub fn run(&mut self, command: Command, now: Ms) -> Result<Reply, String> {
        if let Some(l) = self.local.as_mut() {
            let (reply, outs) = l.engine.command(By::Window, command, now)?;
            l.pending.extend(outs);
            return Ok(reply);
        }
        #[cfg(unix)]
        match crate::ipc::Client::to_running(self.store.root(), now, std::time::Duration::from_secs(10)) {
            Ok((mut client, _)) => {
                // What only the page may give carries the window's session: asked for once per engine, and again when the engine says it does not know it (it restarted).
                let needs = command.needs_token();
                if needs {
                    client = client.with_token(self.token.clone());
                    if client.token().is_none() {
                        client.open_session().map_err(|e| e.to_string())?;
                    }
                }
                let mut reply = client.command(By::Window, command.clone());
                if needs && matches!(&reply, Err(crate::ipc::Error::Refused(why)) if why == crate::ipc::SESSION_STALE) {
                    client.open_session().map_err(|e| e.to_string())?;
                    reply = client.command(By::Window, command);
                }
                self.token = client.token().map(str::to_owned);
                let reply = reply.map_err(|e| e.to_string());
                // Whatever the engine wrote, the lists show now rather than at the next look.
                self.reload(now);
                return reply;
            }
            Err(crate::ipc::Error::NotRunning) => {}
            Err(e) => return Err(e.to_string()),
        }
        if command.needs_engine() {
            return if matches!(command, Command::Present { .. }) { Ok(Reply::Done) } else { Err(NOT_RUNNING.to_owned()) };
        }
        // No engine: the store is the truth. A writer engine over it does the change, with the workspaces this window has so that a per-workspace one finds its state; what it would set going is
        // for the engine that starts later (it loads the store).
        let mut writer = Engine::open(self.store.clone(), now, self.tz.clone());
        writer.with_workspaces(self.list.clone(), now);
        let (reply, _outputs) = writer.command(By::Window, command, now)?;
        self.reload(now);
        Ok(reply)
    }

    fn done(&mut self, command: Command, now: Ms) -> Result<(), String> {
        self.run(command, now).map(|_| ())
    }

    fn created(&mut self, command: Command, now: Ms) -> Result<Created, String> {
        match self.run(command, now)? {
            Reply::Created { definition } => Ok(Created { definition: *definition, outputs: Vec::new() }),
            Reply::Done => Err("the engine did not say what it made".to_owned()),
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
        if let Some(l) = self.local.as_mut() {
            let outs = l.engine.seed_defaults(now)?;
            l.pending.extend(outs);
            return Ok(());
        }
        if self.state.is_running() {
            return Ok(());
        }
        let mut writer = Engine::open(self.store.clone(), now, self.tz.clone());
        writer.seed_defaults(now)?;
        self.reload(now);
        Ok(())
    }

    /// A definition by id, for what the page needs after a command made it.
    pub fn definition_of(&self, id: &str) -> Option<&Definition> {
        self.definitions().iter().find(|d| d.id == id)
    }
}
