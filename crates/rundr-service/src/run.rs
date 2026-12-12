//! The host loop. One thread owns the engine, the lease, the picture of the core and the polls; everything that waits (a call to the core, a forge read, git, a script, a shell command) runs on a worker
//! that answers with a [`Msg`]. The loop sleeps until the earliest of: the engine's wake, the link's, a poll's, the lease's renewal, the store's re-read (at most [`crate::Timing::reread`]), the
//! `live.json` write that is owed, the drain's end; or until a message comes. Nothing polls faster than something is due, so an idle engine wakes a few times a minute.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use rundr_automations::engine::{Act, By, CoreFact, Engine, Input, Live, Output, live};
use rundr_automations::ipc::{self, Answer, Ask, Status};
use rundr_automations::lease::{self, Lease, Record, Refused};
use rundr_automations::model::Ms;
use rundr_automations::sources::{agent, forge as forge_events, git};
use rundr_automations::requests;
use rundr_automations::store::Store;
use rundr_automations::workspace::Workspace;
use rundr_core::calls::Template;
use rundr_core::hc::{Core, EventLines, Stream};
use rundr_explain::forge::{ForgeError, RequestInfo};
use serde_json::Value;

use crate::forge::{self, Look, Said};
use crate::layout::{self, Found};
use crate::life::{self, Exit};
use crate::link;
use crate::notify::Kind;
use crate::pool::{self, Pool};
use crate::reach::{self, Records};
use crate::{Config, Programs};

/// What reaches the loop.
pub(crate) enum Msg {
    /// A connection to the core is made (or not), with its event stream's snapshot.
    Connected(Result<(Arc<Core>, Value), String>),
    /// Bytes of the core's event stream.
    Core(Vec<u8>),
    /// The core's event stream ended: the connection is gone.
    Down(String),
    /// The workspaces, as the layout and git say them.
    Layout(Result<Vec<Found>, String>),
    /// The core's templates (`templates.list`).
    Templates(Vec<Template>),
    /// A worker finished: its answer, made into an input of the engine with the time then. `counted`: the call was one a drain waits for (a send, a start, a run's preparation, a shell command).
    Done { counted: bool, work: Box<dyn FnOnce(Ms) -> Input + Send> },
    /// A forge poll ended.
    Forge { workspace: String, look: Look, result: Result<forge::Reply, ForgeError> },
    /// Git's facts for a workspace (none: git could not say).
    Git { workspace: String, facts: Option<git::Facts> },
    /// Someone on the socket asks.
    Request { ask: Ask, reply: Sender<Answer> },
    /// Look again now (a stop was asked, a signal came).
    Nudge,
    /// What the tasks' folders hold came back from its worker ([`crate::places`]).
    Places(crate::places::Landed),
    /// The machine woke from sleep. The loop's waits run on a clock that stops while it sleeps, so what was due (the lease's renewal above all) is done now, not when the wait runs out.
    Woke,
}

/// How a `run` ended.
#[derive(Debug)]
pub enum Outcome {
    /// It ran and ended this way.
    Ran(Exit),
    /// Another engine holds the lease: its record.
    Taken(Record),
    /// It could not start.
    Failed(String),
}

/// The process exit code of a `serve` that found another engine running.
const TAKEN: i32 = 3;

impl Outcome {
    /// What `rundr automation serve` says on stderr, and its exit code: 0 it ran, 3 another engine holds the lease, 1 it could not start.
    pub fn report_and_exit_code(self) -> i32 {
        match self {
            Outcome::Ran(_) => 0,
            Outcome::Taken(record) => {
                eprintln!("another automation engine runs: pid {} ({}), since {}", record.pid, record.version.words(), rundr_automations::model::iso(record.started));
                TAKEN
            }
            Outcome::Failed(why) => {
                eprintln!("the automation engine could not start: {why}");
                1
            }
        }
    }
}

pub(crate) struct Host {
    pub(crate) cfg: Config,
    pub(crate) tx: Sender<Msg>,
    pub(crate) engine: Engine,
    pub(crate) lease: Lease,
    pub(crate) dir: std::path::PathBuf,
    pub(crate) store: Store,
    pub(crate) link: link::State,
    pub(crate) phase: life::Phase,
    pub(crate) core: Option<Arc<Core>>,
    lines: EventLines,
    pub(crate) records: Records,
    pub(crate) found: Vec<Found>,
    layout_busy: bool,
    layout_due: Ms,
    pub(crate) forge: forge::Poller,
    /// The request each workspace has, as the last read said (what a script's `tools.forge.request` answers).
    pub(crate) requests: BTreeMap<String, RequestInfo>,
    /// The tokens of the windows' sessions ([`ipc::Ask::Session`]): what a command only the page may give must carry. Never written anywhere but the file the window reads once.
    sessions: Vec<String>,
    /// The workspaces a window said it shows, and when it said so ([`ipc::Ask::Watch`]): the engine polls their requests while it is recent.
    watched: (Ms, BTreeSet<String>),
    /// What the engine found of every request it polls: `requests.json`, which the window reads in place of polling.
    facts: requests::Facts,
    git_asked: BTreeMap<String, Ms>,
    git_running: BTreeSet<String>,
    pub(crate) pool: Pool,
    /// The board the engine keeps ([`crate::board`]), or why it cannot.
    pub(crate) board: Result<crate::board::Keeper, String>,
    /// When the engine tries to open the board's log again, while another process holds it.
    pub(crate) board_retry: Ms,
    /// What each claimed task changed in its folder ([`crate::places`]): `places.json`, beside the snapshot.
    pub(crate) places: crate::places::Tracker,
    /// The board's snapshot moved since the places were looked at: the set of claimed tasks may have changed.
    pub(crate) places_stale: bool,
    /// The workers whose scripts wait for a person's answer, by question id ([`crate::exec`]).
    pub(crate) replies: crate::exec::Replies,
    /// Calls begun and not answered that a drain waits for.
    pub(crate) calls: usize,
    pub(crate) templates: Vec<Template>,
    wake: Option<Ms>,
    last_renew: Ms,
    next_reread: Ms,
    dirty: bool,
    rev: u64,
    /// When `live.json` was last written, on the machine's own clock (a debounce is a matter of real time, not of the engine's clock).
    last_live: std::time::Instant,
    last_live_text: String,
    agent_wake: Option<Ms>,
    said_status: BTreeMap<String, String>,
    said_waiting: BTreeMap<(String, String), String>,
    pub(crate) closing: Arc<AtomicBool>,
    /// The clock of the last turn that ended with no poll of a forge in flight ([`Handle::settled`]).
    settled: Arc<AtomicI64>,
}

/// A running engine in a thread of this process: what a test and the headless command hold.
pub struct Handle {
    tx: Sender<Msg>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Outcome>>,
    settled: Arc<AtomicI64>,
}

impl Handle {
    /// Asks it to stop, as a signal does.
    /// Looks at the clock and what is due now (a test that pinned its clock moves it and calls this).
    pub fn nudge(&self) {
        let _ = self.tx.send(Msg::Nudge);
    }

    /// Says the link to herdr-core ended, as its event stream does when the core goes away.
    pub fn core_lost(&self) {
        let _ = self.tx.send(Msg::Down("the connection to herdr-core ended".to_owned()));
    }

    /// Says the machine woke from sleep, as the system's power notification does ([`rundr_power`]).
    pub fn woke(&self) {
        let _ = self.tx.send(Msg::Woke);
    }

    /// The clock of the last turn the engine finished with no poll of a forge in flight: a test that moves a pinned clock waits for this to reach it before it moves the clock again, so a slow machine
    /// does not make the engine miss a step.
    pub fn settled(&self) -> Ms {
        self.settled.load(Ordering::SeqCst)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.tx.send(Msg::Nudge);
    }

    /// Waits for it to end.
    pub fn join(mut self) -> Outcome {
        self.thread.take().map_or(Outcome::Failed("already joined".to_owned()), |t| t.join().unwrap_or_else(|_| Outcome::Failed("the engine's thread panicked".to_owned())))
    }
}

/// Starts the engine on a thread of its own.
pub fn start(config: Config) -> Handle {
    let (tx, rx) = mpsc::channel();
    let stop = config.stop.clone();
    let own = tx.clone();
    let settled = Arc::new(AtomicI64::new(Ms::MIN));
    let seen = settled.clone();
    let thread = std::thread::Builder::new().name("rundr-engine".into()).spawn(move || run_with(config, tx, rx, seen)).ok();
    Handle { tx: own, stop, thread, settled }
}

/// Runs the engine on this thread until it ends.
pub fn run(config: Config) -> Outcome {
    let (tx, rx) = mpsc::channel();
    let woke = tx.clone();
    match rundr_power::on_wake(move || drop(woke.send(Msg::Woke))) {
        Ok(()) => config.log.line("engine", "watching the machine's sleep and wake"),
        Err(why) => config.log.line("error", &format!("the machine's wake cannot be watched, so the lease is renewed late after a sleep: {why}")),
    }
    run_with(config, tx, rx, Arc::new(AtomicI64::new(Ms::MIN)))
}

fn run_with(cfg: Config, tx: Sender<Msg>, rx: Receiver<Msg>, settled: Arc<AtomicI64>) -> Outcome {
    let now = (*cfg.now)();
    let store = Store::at_home(&cfg.home);
    let dir = lease::dir_of(store.root());
    let socket = ipc::socket_path(store.root());
    // Unique among engines even in one process and at one instant (a pinned clock): the owner is what the lease tells one from another.
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    let me = Record { owner: format!("{}-{nanos:09}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::SeqCst)), pid: std::process::id(), started: now, heartbeat: now, version: cfg.version.clone(), core: None, socket: Some(socket.to_string_lossy().into_owned()), draining: false, rules: rundr_board::RULES };
    let lease = match Lease::claim(&dir, me, now, &lease::pid_alive) {
        Ok(l) => l,
        Err(Refused::Taken(other)) => return Outcome::Taken(*other),
        Err(Refused::Io(why)) => return Outcome::Failed(why),
    };
    let mut engine = Engine::open(store.clone(), now, Some(cfg.zone.clone()));
    if let Err(why) = engine.seed_defaults(now) {
        cfg.log.line("error", &format!("the shipped automations could not be saved: {why}"));
    }
    if let Some(error) = engine.error() {
        cfg.log.line("error", error);
    }
    let closing = Arc::new(AtomicBool::new(false));
    // What a dead engine's windows left: their sessions are not this engine's.
    ipc::sweep_sessions(&ipc::session_dir(store.root()));
    // The table of what the terminals show is not kept across a restart: the file of the engine before and the request ids of its shows go.
    rundr_automations::showfile::remove(&dir);
    engine.forget_shows(now);
    #[cfg(unix)]
    match ipc::listen(&socket) {
        Ok(listener) => crate::socket::serve(listener, tx.clone(), closing.clone()),
        Err(e) => {
            lease.release();
            return Outcome::Failed(format!("cannot listen on {}: {e}", socket.display()));
        }
    }
    let pool = Pool::new(pool::WIDTH);
    let mut host = Host {
        tx: tx.clone(),
        engine,
        lease,
        dir: dir.clone(),
        store,
        link: link::State::start(now),
        phase: life::Phase::Running,
        core: None,
        lines: EventLines::default(),
        records: Records::default(),
        found: Vec::new(),
        layout_busy: false,
        layout_due: now,
        forge: forge::Poller::default(),
        requests: BTreeMap::new(),
        sessions: Vec::new(),
        watched: (0, BTreeSet::new()),
        facts: requests::Facts::default(),
        git_asked: BTreeMap::new(),
        git_running: BTreeSet::new(),
        places: crate::places::Tracker::new(dir.join(crate::board::FOLDER), pool.clone()),
        places_stale: true,
        pool,
        board: crate::board::Keeper::open(&dir, now, cfg.timing.board_silence),
        board_retry: now + crate::board::REOPEN_EVERY,
        replies: Default::default(),
        calls: 0,
        templates: Vec::new(),
        wake: None,
        last_renew: now,
        next_reread: now + cfg.timing.reread,
        dirty: true,
        rev: 0,
        last_live: std::time::Instant::now() - Duration::from_secs(60),
        last_live_text: String::new(),
        agent_wake: None,
        said_status: BTreeMap::new(),
        said_waiting: BTreeMap::new(),
        closing,
        settled,
        cfg,
    };
    host.said("engine", &format!("started: pid {}, version {}, store {}", std::process::id(), host.cfg.version.words(), host.store.root().display()));
    host.board_started();
    host.load_workspaces(now);
    let exit = host.main(rx);
    host.finish(exit)
}

impl Host {
    pub(crate) fn said(&self, kind: &str, text: &str) {
        self.cfg.log.line(kind, text);
    }

    pub(crate) fn now(&self) -> Ms {
        (*self.cfg.now)()
    }

    fn main(&mut self, rx: Receiver<Msg>) -> Exit {
        loop {
            let now = self.now();
            if self.cfg.stop.swap(false, Ordering::SeqCst) {
                let effects = life::step(&mut self.phase, life::Event::StopAsked { now, handover: false });
                self.phase_effects(effects, now);
            }
            self.turn(now);
            if self.forge.running() == 0 {
                self.settled.store(now, Ordering::SeqCst);
            }
            if let Some(exit) = self.phase.exit() {
                return exit;
            }
            let mut wait = Duration::from_millis(self.deadline(now).saturating_sub(now).clamp(1, self.cfg.timing.reread) as u64);
            if self.dirty {
                wait = wait.min(Duration::from_millis(self.cfg.timing.live_debounce as u64).saturating_sub(self.last_live.elapsed()).max(Duration::from_millis(1)));
            }
            match rx.recv_timeout(wait) {
                Ok(msg) => {
                    self.on(msg);
                    while let Ok(more) = rx.try_recv() {
                        self.on(more);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Exit::Stopped,
            }
        }
    }

    /// What is due at `now`, in order: the lease, the link, the engine's wake, the store's re-read, the polls, the end of a drain, the file the windows read.
    fn turn(&mut self, now: Ms) {
        if now - self.last_renew >= self.cfg.timing.renew {
            self.last_renew = now;
            if !self.lease.renew(now) {
                let effects = life::step(&mut self.phase, life::Event::LeaseLost);
                self.phase_effects(effects, now);
                return;
            }
        }
        if self.link.wants_probe(now) {
            let listening = self.cfg.connect.listening();
            let effects = link::step(&mut self.link, link::Event::Tick { now, listening });
            self.link_effects(effects, now);
            self.mark_dirty();
        }
        if self.phase.takes_runs() {
            let mut inputs = Vec::new();
            if self.wake.is_some_and(|w| w <= now) || self.engine.delivering() {
                self.wake = None;
                inputs.push(Input::Tick { now });
            }
            if self.agent_wake.is_some_and(|w| w <= now) {
                self.agent_wake = None;
                inputs.extend(self.agent_looks(now));
            }
            if now >= self.next_reread {
                self.next_reread = now + self.cfg.timing.reread;
                let outs = self.engine.refresh(now);
                self.run_outputs(outs);
            }
            if now >= self.layout_due && self.core.is_some() {
                self.ask_layout(now);
            }
            self.start_polls(now);
            self.run_inputs(inputs);
            if self.board_due(now) {
                self.board_follow(now);
            }
            self.places_turn(now);
        } else if self.phase.exit().is_none() {
            // A run that waits for a person's answer is not one the drain waits for: the question fails ("the engine restarted"), the script ends with it, and the run is settled before the engine goes.
            if let life::Phase::Draining { handover, .. } = self.phase {
                let outs = self.engine.end_asks(if handover { "the engine restarted before the question was answered" } else { "the engine stopped before the question was answered" }, now);
                if !outs.is_empty() {
                    self.run_outputs(outs);
                }
            }
            let effects = life::step(&mut self.phase, life::Event::Tick { now, in_flight: self.calls });
            self.phase_effects(effects, now);
        }
        self.write_live(now);
    }

    fn deadline(&self, now: Ms) -> Ms {
        let mut at = now + self.cfg.timing.reread;
        let mut take = |t: Option<Ms>| {
            if let Some(t) = t {
                at = at.min(t);
            }
        };
        take(Some(self.last_renew + self.cfg.timing.renew));
        take(self.link.wake());
        take(Some(self.next_reread));
        take(self.wake);
        take(self.agent_wake);
        take(self.board_wake());
        take(self.places_wake());
        take(self.forge.wake());
        if self.core.is_some() {
            take(Some(self.layout_due));
        }
        if let life::Phase::Draining { since, handover } = self.phase {
            take(Some(since + if handover { life::HANDOVER_GRACE } else { life::STOP_GRACE }));
            take(Some(now + 200));
        }
        // A delivery waiting for its moment is looked at every few seconds (the engine says so in `delivering`).
        if self.engine.delivering() {
            take(Some(now + 2_000));
        }
        at
    }

    fn on(&mut self, msg: Msg) {
        let now = self.now();
        match msg {
            Msg::Nudge => {}
            Msg::Woke => {
                self.said("engine", "the machine woke: renewing the lease now");
                self.last_renew = now.saturating_sub(self.cfg.timing.renew);
                self.next_reread = now;
                self.wake = Some(now);
                self.board_resumed(now);
            }
            Msg::Connected(result) => self.connected(result, now),
            Msg::Core(bytes) => {
                let pushed = self.lines.push_at(&bytes, now.max(0) as u64);
                if pushed.terminals {
                    self.reshape();
                    let inputs = self.agent_looks(now);
                    self.run_inputs(inputs);
                    self.mark_dirty();
                }
                if pushed.docs {
                    self.layout_due = now;
                }
            }
            Msg::Down(why) => {
                if self.core.take().is_some() {
                    let effects = link::step(&mut self.link, link::Event::Lost { now, why });
                    self.link_effects(effects, now);
                    self.mark_dirty();
                }
            }
            Msg::Layout(result) => self.layout(result, now),
            Msg::Templates(list) => self.templates = list,
            Msg::Done { counted, work } => {
                if counted {
                    self.calls = self.calls.saturating_sub(1);
                }
                let input = work(now);
                self.run_inputs(vec![input]);
            }
            Msg::Forge { workspace, look, result } => self.forge_landed(workspace, look, result, now),
            Msg::Places(landed) => {
                self.places.landed(now, landed, &*self.cfg.log);
                // The read is over: the turn's look says when the next one is due (while one runs, the tracker's wake is only its give-up time).
                self.places_stale = true;
            }
            Msg::Git { workspace, facts } => {
                self.git_running.remove(&workspace);
                self.run_inputs(vec![Input::Git { workspace, now, facts }]);
            }
            Msg::Request { ask, reply } => {
                let answer = self.answer(ask, now);
                let _ = reply.send(answer);
            }
        }
    }

    // ---- the core ---------------------------------------------------------------------------------------------------------------------------

    fn link_effects(&mut self, effects: Vec<link::Effect>, now: Ms) {
        for effect in effects {
            match effect {
                link::Effect::Connect => {
                    let (connect, tx) = (self.cfg.connect.clone(), self.tx.clone());
                    let _ = std::thread::Builder::new().name("rundr-connect".into()).spawn(move || {
                        let result = connect.connect().and_then(|core| {
                            let (_channel, stream, snapshot) = core.subscribe().map_err(|e| format!("{e:#}"))?;
                            let down = tx.clone();
                            let _ = std::thread::Builder::new().name("rundr-events".into()).spawn(move || {
                                while let Ok(item) = stream.recv_blocking() {
                                    match item {
                                        Stream::Data(bytes) => {
                                            if down.send(Msg::Core(bytes)).is_err() {
                                                return;
                                            }
                                        }
                                        Stream::Closed(_) | Stream::Lost => {
                                            let _ = down.send(Msg::Down("the connection to herdr-core ended".to_owned()));
                                            return;
                                        }
                                    }
                                }
                                let _ = down.send(Msg::Down("the connection to herdr-core ended".to_owned()));
                            });
                            Ok((core, snapshot))
                        });
                        let _ = tx.send(Msg::Connected(result));
                    });
                }
                link::Effect::Wake(_) => {}
                link::Effect::Said(text) => self.said("core", &text),
            }
        }
        let _ = now;
    }

    fn connected(&mut self, result: Result<(Arc<Core>, Value), String>, now: Ms) {
        let outcome = match &result {
            Ok((core, _)) => Ok((core.hello["core"]["id"].as_str().unwrap_or("unknown").to_owned(), core.version())),
            Err(why) => Err(why.clone()),
        };
        let effects = link::step(&mut self.link, link::Event::Connected { now, core: outcome });
        self.link_effects(effects, now);
        self.mark_dirty();
        let Ok((core, snapshot)) = result else { return };
        self.lines = EventLines::new(&snapshot);
        self.core = Some(core.clone());
        self.reshape();
        self.board_resumed(now);
        let id = core.hello["core"]["id"].as_str().map(str::to_owned);
        self.lease.update(now, |r| r.core = id);
        self.layout_due = now;
        let tx = self.tx.clone();
        let _ = std::thread::Builder::new().name("rundr-templates".into()).spawn(move || {
            if let Ok(list) = core.templates() {
                let _ = tx.send(Msg::Templates(list));
            }
        });
    }

    /// The core's terminals, shaped the way the window shapes them.
    fn reshape(&mut self) {
        let live = self.lines.live();
        let mut records = Records::default();
        for t in live["terminals"].as_array().into_iter().flatten() {
            let Some(mut obj) = t.as_object().cloned() else { continue };
            (self.cfg.programs.shape)(&mut obj);
            if let Some(address) = obj.get("address").and_then(Value::as_str) {
                records.live.insert(address.to_owned(), Value::Object(obj));
            }
        }
        // What the agents say of themselves goes in the log when the word changes.
        for (address, record) in &records.live {
            if record["program"]["agent"] != true {
                continue;
            }
            let word = record["status"].as_str().unwrap_or("no status").to_owned();
            if self.said_status.get(address) != Some(&word) && self.said_status.insert(address.clone(), word.clone()).is_some() {
                let name = record["program"]["name"].as_str().unwrap_or("agent");
                self.said("agent", &format!("{address} ({name}) is {word}"));
            }
        }
        self.said_status.retain(|a, _| records.live.contains_key(a));
        self.records = records;
        self.board_changed();
        self.show_follow();
    }

    // ---- workspaces -------------------------------------------------------------------------------------------------------------------------

    /// The workspaces the previous engine knew, so that timers and polls run before the core is there: only the list, as `workspaces.json` kept it.
    fn load_workspaces(&mut self, now: Ms) {
        let path = self.dir.join("workspaces.json");
        let Some(list) = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Vec<Workspace>>(&t).ok()) else { return };
        self.found = list.iter().map(|ws| Found { space: reach::Space { id: String::new(), terminals: Vec::new() }, ws: ws.clone() }).collect();
        self.run_inputs(vec![Input::Workspaces { now, list }]);
    }

    fn ask_layout(&mut self, now: Ms) {
        if self.layout_busy {
            return;
        }
        let Some(core) = self.core.clone() else { return };
        self.layout_busy = true;
        self.layout_due = now + self.cfg.timing.layout_every;
        let (tx, records, probes, home) = (self.tx.clone(), self.records.clone(), self.cfg.probes.clone(), rundr_core::core_bin::home().to_string_lossy().into_owned());
        let _ = std::thread::Builder::new().name("rundr-layout".into()).spawn(move || {
            let result = layout::read(&core).map(|document| layout::found(&document, &records, &probes, &home));
            let _ = tx.send(Msg::Layout(result));
        });
    }

    fn layout(&mut self, result: Result<Vec<Found>, String>, now: Ms) {
        self.layout_busy = false;
        let found = match result {
            Ok(f) => f,
            Err(why) => {
                self.said("error", &format!("the layout could not be read: {why}"));
                return;
            }
        };
        let list: Vec<Workspace> = found.iter().map(|f| f.ws.clone()).collect();
        let changed = list != self.found.iter().map(|f| f.ws.clone()).collect::<Vec<_>>();
        self.found = found;
        if changed {
            if let Ok(text) = serde_json::to_string(&list) {
                let _ = rundr_automations::store::write_atomic(&self.dir.join("workspaces.json"), &text);
            }
            self.run_inputs(vec![Input::Workspaces { now, list }]);
            self.said("layout", &format!("{} workspace(s): {}", self.found.len(), self.found.iter().map(|f| f.ws.name.as_str()).collect::<Vec<_>>().join(", ")));
        }
        let inputs = self.agent_looks(now);
        self.run_inputs(inputs);
    }

    pub(crate) fn space_of(&self, workspace: &str) -> Option<reach::Space> {
        self.found.iter().find(|f| f.ws.key == workspace).map(|f| f.space.clone())
    }

    // ---- sources ----------------------------------------------------------------------------------------------------------------------------

    /// A look at the agents of every workspace, for the engine's agent machines. When an agent waits and an automation listens to how long, the engine is looked at again in 30 s: nothing
    /// else says that time has passed.
    fn agent_looks(&mut self, now: Ms) -> Vec<Input> {
        let mut looks = Vec::new();
        let mut waiting = false;
        for f in &self.found {
            for address in reach::terminals_of(&f.space, &self.records) {
                let Some(record) = self.records.live.get(&address) else { continue };
                if record["program"]["agent"] != true {
                    continue;
                }
                let Some(status) = record["status"].as_str() else { continue };
                waiting |= matches!(status, "idle" | "done");
                let name = record["program"]["name"].as_str().unwrap_or("agent").to_owned();
                let since = record["status_ms"].as_i64().unwrap_or(0);
                looks.push((f.ws.key.clone(), agent::Seen { address, name, status: status.to_owned(), since }));
            }
        }
        if waiting && !self.engine.listening("agent").is_empty() {
            self.agent_wake = Some(now + 30_000);
        }
        if looks.is_empty() { Vec::new() } else { vec![Input::Agents { now, looks }] }
    }

    fn start_polls(&mut self, now: Ms) {
        if self.cfg.stop.load(Ordering::SeqCst) {
            return;
        }
        // The merge request of each workspace where an active forge automation listens, and of each a window said it shows a moment ago: one poller for both.
        let shown: Vec<String> = if now - self.watched.0 < requests::WANTED_FOR { self.watched.1.iter().cloned().collect() } else { Vec::new() };
        let mut keys = self.engine.listening("forge");
        for k in shown {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
        let wants: Vec<(String, Look)> = keys
            .into_iter()
            .filter_map(|key| {
                let ws = &self.found.iter().find(|f| f.ws.key == key)?.ws;
                (!ws.branch.is_empty() && !ws.repo.is_empty()).then(|| (key, Look { top: ws.directory.clone(), branch: ws.branch.clone() }))
            })
            .collect();
        for (workspace, look, ask) in self.forge.plan(&wants, now) {
            let (tx, probe) = (self.tx.clone(), self.cfg.probes.forge.clone());
            let _ = std::thread::Builder::new().name("rundr-forge".into()).spawn(move || {
                let result = probe(std::path::Path::new(&look.top), &ask);
                let _ = tx.send(Msg::Forge { workspace, look, result });
            });
        }
        // Git, where a `git` automation listens.
        let every = self.cfg.timing.git_every;
        for key in self.engine.listening("git") {
            let Some(f) = self.found.iter().find(|f| f.ws.key == key) else { continue };
            if self.git_running.contains(&key) || self.git_asked.get(&key).is_some_and(|t| now - t < every) {
                continue;
            }
            self.git_asked.insert(key.clone(), now);
            self.git_running.insert(key.clone());
            let (tx, probe, dir) = (self.tx.clone(), self.cfg.probes.git.clone(), f.ws.directory.clone());
            let _ = std::thread::Builder::new().name("rundr-git".into()).spawn(move || {
                let facts = probe(std::path::Path::new(&dir));
                let _ = tx.send(Msg::Git { workspace: key, facts });
            });
        }
    }

    fn forge_landed(&mut self, workspace: String, look: Look, result: Result<forge::Reply, ForgeError>, now: Ms) {
        let answered = result.is_ok();
        let (landed, said) = self.forge.finish(&workspace, &look, result, now);
        self.note_request(&workspace, &look.branch, answered, landed.as_ref(), now);
        for s in said {
            match s {
                Said::Cli { forge, host, missing } => self.said("forge", &forge::cli_words(forge, host.as_deref(), missing)),
                Said::GivenUp { workspace } => self.said("forge", &format!("giving up on the request of {workspace} after repeated failures; a refresh asks again")),
            }
        }
        let Some(landed) = landed else { return };
        let name = self.found.iter().find(|f| f.ws.key == workspace).map_or(workspace.clone(), |f| f.ws.name.clone());
        let mut inputs = Vec::new();
        if let Some(read) = landed.read {
            if !landed.events.is_empty() {
                let events = forge_events::translate(&read, &landed.events, now);
                for e in &landed.events {
                    self.said("forge", &format!("{name}: {} {}", landed.info.as_ref().map(rundr_explain::forge::reference).unwrap_or_default(), e.words()));
                }
                inputs.push(Input::Forge { workspace: workspace.clone(), now, events });
            }
            if let Some(info) = landed.info {
                self.requests.insert(workspace.clone(), info);
            }
            inputs.push(Input::Read { workspace, now, read, viewer: landed.viewer });
        }
        self.run_inputs(inputs);
    }

    /// What a poll of `workspace` found goes into `requests.json`, which the windows read in place of polling.
    fn note_request(&mut self, workspace: &str, branch: &str, answered: bool, landed: Option<&forge::Landed>, now: Ms) {
        let fact = self.facts.workspaces.entry(workspace.to_owned()).or_default();
        if fact.branch != branch {
            *fact = requests::Fact { branch: branch.to_owned(), ..requests::Fact::default() };
        }
        if answered {
            fact.polled_at = Some(now);
        }
        fact.given_up = self.forge.is_given_up(workspace);
        fact.trouble = self.forge.trouble_of(workspace);
        fact.known = self.forge.known_of(workspace);
        fact.viewer = self.forge.viewer_of(workspace);
        match landed {
            Some(l) => {
                if let Some(info) = &l.info {
                    fact.info = Some(info.clone());
                }
                for event in &l.events {
                    self.facts.told(workspace, event.clone(), now);
                }
            }
            // An answer that found no request (or one that ended and was told): there is none to show.
            None if answered && !self.forge.is_open(workspace) => fact.info = None,
            None => {}
        }
        self.write_requests(now);
    }

    fn write_requests(&mut self, now: Ms) {
        let wanted: BTreeSet<String> = self.watched.1.iter().cloned().chain(self.engine.listening("forge")).collect();
        self.facts.workspaces.retain(|k, _| wanted.contains(k));
        let r = self.lease.record();
        self.facts.pid = r.pid;
        self.facts.started = r.started;
        self.facts.at = now;
        if let Err(e) = requests::write(&self.dir, &self.facts) {
            self.said("error", &format!("cannot write requests.json: {e}"));
        }
    }

    // ---- the lease and the file the windows read --------------------------------------------------------------------------------------------

    /// The lease claimed again before a run: "the lease may have passed to another process since the tick began". False: this engine is no longer the leader, and stands down.
    pub(crate) fn confirm(&mut self) -> bool {
        let now = self.now();
        if self.lease.confirm(now) {
            self.last_renew = now;
            return true;
        }
        let effects = life::step(&mut self.phase, life::Event::LeaseLost);
        self.phase_effects(effects, now);
        false
    }

    fn phase_effects(&mut self, effects: Vec<life::Effect>, now: Ms) {
        for effect in effects {
            match effect {
                life::Effect::Said(text) => self.said("engine", &text),
                life::Effect::Release | life::Effect::Wake(_) => {}
            }
        }
        if matches!(self.phase, life::Phase::Draining { .. }) {
            self.lease.update(now, |r| r.draining = true);
        }
        self.mark_dirty();
    }

    fn fact(&self) -> live::Fact {
        let core = match &self.link {
            link::State::Up { id, version, .. } => CoreFact::Connected { id: id.clone(), version: version.clone() },
            link::State::Away { why, since, .. } => CoreFact::Waiting { why: why.clone(), since: *since },
            link::State::Connecting { since, .. } => CoreFact::Waiting { why: "connecting".to_owned(), since: *since },
        };
        let r = self.lease.record();
        live::Fact { owner: r.owner.clone(), pid: r.pid, started: r.started, version: r.version.clone(), core }
    }

    /// Writes what the windows read (`live.json`) when it changed, at most every [`crate::Timing::live_debounce`].
    fn write_live(&mut self, now: Ms) {
        if !self.dirty || self.last_live.elapsed() < Duration::from_millis(self.cfg.timing.live_debounce as u64) {
            return;
        }
        self.dirty = false;
        self.last_live = std::time::Instant::now();
        let mut live: Live = self.engine.live();
        for found in &self.found {
            if let Some(why) = self.forge.trouble_of(&found.ws.key) {
                live.workspaces.entry(found.ws.key.clone()).or_default().trouble = Some(why);
            }
        }
        self.log_waiting(&live);
        let snapshot = live::Snapshot { engine: self.fact(), live, at: now, rev: self.rev };
        // What is written is compared without its time: a file that says the same is not written again (a window watches its signature).
        let text = serde_json::to_string(&live::Snapshot { at: 0, ..snapshot.clone() }).unwrap_or_default();
        if text != self.last_live_text {
            self.last_live_text = text;
            if let Err(e) = live::write(&self.dir, &snapshot) {
                self.said("error", &format!("cannot write live.json: {e}"));
            }
        }
    }

    /// Why a message waits is the refusal a person reads in the log: once when it starts to wait, and again when the reason changes.
    fn log_waiting(&mut self, live: &Live) {
        let mut now_waiting: BTreeMap<(String, String), String> = BTreeMap::new();
        for (ws, w) in &live.workspaces {
            for (id, why) in &w.waiting {
                now_waiting.insert((ws.clone(), id.clone()), why.words.clone());
            }
        }
        for (key, words) in &now_waiting {
            if self.said_waiting.get(key) != Some(words) {
                let name = self.engine.definitions().iter().find(|d| d.id == key.1).map_or(key.1.clone(), |d| d.name.clone());
                let wname = self.found.iter().find(|f| f.ws.key == key.0).map_or(key.0.clone(), |f| f.ws.name.clone());
                self.said("waiting", &format!("\"{name}\" in {wname}: {words}"));
            }
        }
        self.said_waiting = now_waiting;
    }

    fn finish(mut self, exit: Exit) -> Outcome {
        let now = self.now();
        // The board's log is closed (its lock with it) before the lease is let go: the engine that takes over opens it at once.
        self.board = Err("the engine has ended".to_owned());
        self.closing.store(true, Ordering::SeqCst);
        #[cfg(unix)]
        {
            // Unblocks the accept loop so its thread ends, then takes the socket file away.
            let path = self.lease.record().socket.clone();
            if let Some(path) = path {
                let _ = std::os::unix::net::UnixStream::connect(&path);
                let _ = std::fs::remove_file(&path);
            }
        }
        // One last file for the windows: nothing runs now.
        self.said("engine", &format!("ended ({})", match exit { Exit::Stopped => "stopped", Exit::Handover => "handed over", Exit::LeaseLost => "lease lost" }));
        let _ = now;
        if exit == Exit::LeaseLost {
            return Outcome::Ran(exit);
        }
        self.lease.release();
        Outcome::Ran(exit)
    }

    // ---- the socket -------------------------------------------------------------------------------------------------------------------------

    fn answer(&mut self, ask: Ask, now: Ms) -> Answer {
        match ask {
            Ask::Ping => Answer::done(0),
            Ask::Status => {
                let mut a = Answer::done(0);
                a.status = Some(Status { record: self.lease.record().clone(), core: self.fact().core, in_flight: self.calls });
                a
            }
            Ask::Board { command, login, profile, terminal, request } => self.board_ask(*command, &login, profile.as_deref(), terminal.as_deref(), request.as_deref(), now),
            Ask::BoardRead { task } => self.board_read(&task),
            Ask::BoardWho { login, profile, terminal } => self.board_who(&login, profile.as_deref(), terminal.as_deref()),
            Ask::Show { terminal, spec, request } => self.show_ask(terminal.as_deref(), &spec, request.as_deref(), now),
            Ask::ShowWait { terminal } => self.show_wait(terminal.as_deref()),
            Ask::Stop { handover } => {
                let effects = life::step(&mut self.phase, life::Event::StopAsked { now, handover });
                self.phase_effects(effects, now);
                Answer::done(0)
            }
            Ask::Watch { keys, refresh } => {
                self.watched = (now, keys.into_iter().collect());
                if refresh {
                    self.forge.refresh();
                }
                self.wake_at(now);
                Answer::done(0)
            }
            Ask::Session => {
                let made = ipc::new_token().and_then(|token| ipc::write_session(&ipc::session_dir(self.store.root()), &token).map(|path| (token, path)));
                match made {
                    Ok((token, path)) => {
                        self.sessions.push(token);
                        if self.sessions.len() > ipc::SESSIONS_MAX {
                            self.sessions.remove(0);
                        }
                        let mut a = Answer::done(0);
                        a.session = Some(path.to_string_lossy().into_owned());
                        a
                    }
                    Err(e) => Answer::failed(0, format!("cannot make a session: {e}")),
                }
            }
            Ask::Command { command, by, token, confirmed, request } => {
                // What an agent may not do at all is said first: its own automation waits for the person, whatever it confirms.
                if by == By::Cli && let rundr_automations::engine::Command::Resume { id, .. } = &*command {
                    self.engine.refresh_definitions();
                    if let Some(why) = self.engine.resume_refusal_for_cli(id) {
                        return Answer::failed(0, why);
                    }
                }
                let sessions = &self.sessions;
                if let Err(why) = ipc::authorise(by, &command, token.as_deref(), &|t| sessions.iter().any(|s| s == t), confirmed) {
                    return Answer::failed(0, why);
                }
                if !self.phase.takes_runs() && command.needs_engine() {
                    return Answer::failed(0, "the automation engine is stopping");
                }
                if by == By::Cli && !self.phase.takes_runs() {
                    return Answer::failed(0, "the automation engine is stopping");
                }
                let present = matches!(*command, rundr_automations::engine::Command::Present { .. });
                let note = self.show_note(&command);
                match self.engine.command_once(by, *command, request.as_deref(), now) {
                    Ok((reply, outs)) => {
                        self.run_outputs(outs);
                        self.show_noted(note);
                        if !present {
                            self.mark_dirty();
                        }
                        let mut a = Answer::done(0);
                        a.reply = Some(reply);
                        a
                    }
                    Err(why) => Answer::failed(0, why),
                }
            }
        }
    }

    // ---- feeding the engine -----------------------------------------------------------------------------------------------------------------

    /// Gives the engine `inputs` and carries out what it asks, and what the answers to that ask in turn.
    pub(crate) fn run_inputs(&mut self, inputs: Vec<Input>) {
        let mut queue: VecDeque<Input> = inputs.into();
        while let Some(input) = queue.pop_front() {
            let outs = self.engine.handle(input);
            for out in outs {
                self.exec(out, &mut queue);
            }
        }
    }

    pub(crate) fn run_outputs(&mut self, outs: Vec<Output>) {
        let mut queue: VecDeque<Input> = VecDeque::new();
        for out in outs {
            self.exec(out, &mut queue);
        }
        self.run_inputs(queue.into());
    }

    pub(crate) fn workspace_name(&self, key: &str) -> String {
        self.engine.workspaces().into_iter().find(|w| w.key == key).map_or_else(|| key.to_owned(), |w| w.name)
    }

    pub(crate) fn wake_at(&mut self, at: Ms) {
        self.wake = Some(self.wake.map_or(at, |w| w.min(at)));
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
        self.rev += 1;
    }

    pub(crate) fn programs(&self) -> &Programs {
        &self.cfg.programs
    }

    pub(crate) fn notify(&self, kind: Kind, id: &str, title: &str, body: &str) {
        self.cfg.notify.post(kind, id, title, body);
    }

    pub(crate) fn acted(&mut self, workspace: &str, automation: &str, name: &str, act: Act) {
        let wname = self.workspace_name(workspace);
        let id = format!("automation-{automation}");
        match act {
            Act::Sent { terminal, text } => {
                self.said("sent", &format!("\"{name}\" in {wname}: sent to {terminal}: {}", crate::log::plain(&text, 120)));
                self.notify(Kind::Typed, &id, &format!("Automation sent a message in {wname}"), &format!("\u{201c}{name}\u{201d}: sent, the agent is working on it"));
            }
            Act::Held { terminal, text } => {
                self.said("held", &format!("\"{name}\" in {wname}: held for you for {terminal}: {}", crate::log::plain(&text, 120)));
                self.notify(Kind::Typed, &id, &format!("An automation has a message for an agent in {wname}"), &format!("\u{201c}{name}\u{201d}: held for you. Send it, edit it or discard it."));
            }
            Act::Started { program, enter, terminal } => {
                self.said("started", &format!("\"{name}\" in {wname}: started {program} in {}", terminal.unwrap_or_else(|| "a new terminal".to_owned())));
                self.notify(Kind::Typed, &id, &format!("Automation started an agent in {wname}"), &format!("\u{201c}{name}\u{201d} started {program} in a new tab{}", if enter { ": it is working on the message" } else { "" }));
            }
            Act::Paused { reason } => {
                self.said("paused", &format!("\"{name}\" in {wname}: {reason}"));
                self.notify(Kind::Paused, &id, "Automation paused", &format!("\u{201c}{name}\u{201d} in {wname}: {reason}"));
            }
        }
    }
}
