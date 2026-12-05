//! A lab: a fake core with the Automations scenes' two workspaces (rundr, herdr-core) and their agents, a store in a scratch folder, and the engine running on a thread of this process with a clock the
//! test moves. What the engine does is read back from the fake core (what it was sent), the store (what it wrote) and the log and notification seams (what it said).
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rundr_automations::engine::{By, Command, CoreFact, Reply, live};
use rundr_automations::ipc::{self, Client};
use rundr_automations::lease::Version;
use rundr_automations::model::{Action, Mode, Ms, Request, Scope, Source, Trigger};
use rundr_automations::scene_agent::SceneAgent;
use rundr_automations::store::Store;
use rundr_automations::workspace::Workspace;
use rundr_core::fake::{self, Fake, Options};
use rundr_core::hc::Core;
use rundr_core::mirror::Document;
use rundr_core::model::{FolderInfo, Model, Tab};
use rundr_service::{Config, Connect, Handle, Kind, Log, Notifier, Programs, Probes, Timing};
use rundr_testkit::tmp::Tmp;
use serde_json::{Value, json};

pub const T0: Ms = 1_800_000_000_000;

/// What the engine printed.
#[derive(Default)]
pub struct Said(pub Mutex<Vec<String>>);

impl Log for Said {
    fn line(&self, kind: &str, text: &str) {
        self.0.lock().unwrap().push(format!("{kind} {text}"));
    }
}

impl Said {
    pub fn lines(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }

    pub fn has(&self, needle: &str) -> bool {
        self.lines().iter().any(|l| l.contains(needle))
    }
}

/// The notifications the engine posted: `(kind, title, body)`.
#[derive(Default)]
pub struct Posted(pub Mutex<Vec<(Kind, String, String)>>);

impl Notifier for Posted {
    fn post(&self, kind: Kind, _id: &str, title: &str, body: &str) {
        self.0.lock().unwrap().push((kind, title.to_owned(), body.to_owned()));
    }
}

impl Posted {
    pub fn all(&self) -> Vec<(Kind, String, String)> {
        self.0.lock().unwrap().clone()
    }
}

/// The way to the fake core, which the test can make unreachable: what the real one is when no core runs. `connects` counts how many times the engine asked to connect.
pub struct Stub {
    pub core: Arc<Core>,
    pub listening: AtomicBool,
    pub connects: std::sync::atomic::AtomicUsize,
}

impl Connect for Stub {
    fn listening(&self) -> Option<bool> {
        Some(self.listening.load(Ordering::SeqCst))
    }

    fn connect(&self) -> Result<Arc<Core>, String> {
        self.connects.fetch_add(1, Ordering::SeqCst);
        Ok(self.core.clone())
    }
}

/// What the window's own `status_report` makes of a core record: `status` is the word, `report` is the program's report, `program` says what rundr makes of it.
fn shape(obj: &mut serde_json::Map<String, Value>) {
    let report = obj.remove("status").unwrap_or(Value::Null);
    let word = report.get("state").cloned().unwrap_or(Value::Null);
    obj.insert("status".into(), word);
    let argv0 = obj.get("argv").and_then(|a| a.get(0)).and_then(Value::as_str).unwrap_or_default().rsplit('/').next().unwrap_or_default().to_owned();
    let (key, name, agent, shell) = match (report.get("app").and_then(Value::as_str), argv0.as_str()) {
        (Some(_), _) => ("claude", "Claude Code", true, false),
        (None, "claude") => ("claude", "Claude Code", false, false),
        (None, other) => (if other.is_empty() { "shell" } else { other }, "Shell", false, true),
    };
    obj.insert("program".into(), json!({ "key": key, "name": name, "agent": agent, "shell": shell }));
    obj.insert("report".into(), report);
}

pub struct Lab {
    pub home: Tmp,
    pub bin: Tmp,
    pub fake: Fake,
    pub core: Arc<Core>,
    pub clock: Arc<AtomicI64>,
    pub said: Arc<Said>,
    pub posted: Arc<Posted>,
    pub stub: Arc<Stub>,
    pub agents: Vec<(String, Arc<Mutex<SceneAgent>>)>,
    pub forge_reads: Arc<Mutex<Vec<String>>>,
    pub version: Version,
    pub handle: Option<Handle>,
    pub stop: Arc<AtomicBool>,
}

/// A fake `claude` that records its argv, folder and environment and everything typed into it.
const FAKE_CLAUDE: &str = "#!/bin/sh\nlog=\"$FAKE_AGENT_LOG\"\n{ printf 'argv:'; for a in \"$@\"; do printf ' [%s]' \"$a\"; done; printf '\\n'; } >> \"$log\"\nsleep 0.3\nprintf 'READY\\r\\n'\ncat >> \"$log.stdin\"\n";

pub fn lab() -> Lab {
    use std::os::unix::fs::PermissionsExt;
    let home = Tmp::new("service");
    let bin = Tmp::new("service-bin");
    std::fs::write(bin.join("claude"), FAKE_CLAUDE).expect("the fake agent");
    std::fs::set_permissions(bin.join("claude"), std::fs::Permissions::from_mode(0o755)).expect("executable");
    let options = Options { path: vec![bin.to_path_buf()], ready: "READY".into(), report: Some("claude".into()), env: vec![("FAKE_AGENT_LOG".into(), bin.join("agent.log").to_string_lossy().into_owned())], ..Options::default() };
    let (core, fake) = fake::start(options).expect("a fake core");
    fake.add_terminal("t1", &["claude"], "/work/rundr", json!({ "herdr.space": "sp1", "herdr.tab": "tab1" }));
    fake.report("t1", "claude-code", "idle");
    fake.add_terminal("t2", &["claude"], "/work/herdr-core", json!({ "herdr.space": "sp2", "herdr.tab": "tab2" }));
    fake.report("t2", "claude-code", "idle");
    fake.add_terminal("t3", &["zsh"], "/work/herdr-core", json!({ "herdr.space": "sp2", "herdr.tab": "tab3" }));
    let agents = vec![("t1".to_owned(), drive(&fake, "t1")), ("t2".to_owned(), drive(&fake, "t2"))];
    let mut model = Model::default();
    model.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "", "p1", "t1"));
    model.add_space("sp2", "herdr-core", "/work/herdr-core", Tab::new("tab2", "", "p2", "t2"));
    let cx = model.spaces.iter().position(|s| s.id == "sp2").expect("sp2");
    model.add_tab("sp2", Tab::new("tab3", "", "p3", "t3"));
    let _ = cx;
    fake.set_document(serde_json::to_value(Document::capture(&model, None)).expect("a document"));
    let stub = Arc::new(Stub { core: core.clone(), listening: AtomicBool::new(true), connects: Default::default() });
    Lab { home, bin, fake, core, clock: Arc::new(AtomicI64::new(T0)), said: Arc::new(Said::default()), posted: Arc::new(Posted::default()), stub, agents, forge_reads: Arc::new(Mutex::new(Vec::new())), version: Version { semver: "0.1.0".into(), built: 1 }, handle: None, stop: Arc::new(AtomicBool::new(false)) }
}

/// A program of the test's own behind the fake core's terminal: Claude Code's idle screen, with what is typed into it shown and Enter sending it.
fn drive(fake: &Fake, address: &str) -> Arc<Mutex<SceneAgent>> {
    let shared = Arc::new(Mutex::new(SceneAgent::idle()));
    let first = shared.lock().expect("the agent").paint().into_bytes();
    let inside = shared.clone();
    fake.drive(address, first, move |bytes| {
        let mut agent = inside.lock().expect("the agent");
        agent.apply(bytes);
        agent.paint().into_bytes()
    });
    shared
}

pub fn programs() -> Programs {
    // `hollow` is a program whose table entry has no command: it is not an agent rundr knows how to start.
    Programs { shape, known: || vec![("claude".to_owned(), "Claude Code".to_owned()), ("hollow".to_owned(), "Hollow".to_owned())], run_argv: |key| match key { "claude" => Some(vec!["claude".to_owned()]), "hollow" => Some(Vec::new()), _ => None }, finish: |argv| argv }
}

impl Lab {
    pub fn store(&self) -> Store {
        Store::at_home(&self.home)
    }

    pub fn dir(&self) -> PathBuf {
        rundr_automations::lease::dir_of(self.store().root())
    }

    pub fn now(&self) -> Ms {
        self.clock.load(Ordering::SeqCst)
    }

    pub fn config(&self) -> Config {
        let clock = self.clock.clone();
        let reads = self.forge_reads.clone();
        let base = self.home.to_string_lossy().into_owned();
        let probes = Probes {
            forge: Arc::new(move |top, _| {
                reads.lock().unwrap().push(top.to_string_lossy().into_owned());
                Ok(rundr_service::forge::Reply { step: rundr_explain::forge::watch::Step::NoRequest, viewer: None })
            }),
            git: Arc::new(|_| None),
            // Where the fake terminals say they work (`/work/rundr`) is a real folder under the lab's own, so a command that runs there has somewhere to run.
            folder: Arc::new(move |cwd| {
                let top = format!("{base}{cwd}");
                let _ = std::fs::create_dir_all(&top);
                FolderInfo { repo: format!("{top}/.git"), top, branch: Some("main".into()), ..Default::default() }
            }),
        };
        Config {
            home: self.home.to_path_buf(),
            version: self.version.clone(),
            now: Arc::new(move || clock.load(Ordering::SeqCst)),
            zone: "UTC".into(),
            connect: self.stub.clone(),
            log: self.said.clone(),
            notify: self.posted.clone(),
            programs: programs(),
            probes,
            timing: Timing { renew: 20_000, reread: 200, live_debounce: 10, git_every: 30_000, layout_every: 300_000, board_silence: 4 * 60 * 60_000 },
            stop: self.stop.clone(),
        }
    }

    /// Starts the engine on a thread and waits until it has the core and the workspaces.
    pub fn start(&mut self) {
        let config = self.config();
        self.start_with(config);
    }

    /// [`Lab::start`] with a configuration the test changed (a probe of its own).
    pub fn start_with(&mut self, config: Config) {
        // What a previous engine of this lab wrote must not stand in for this one's.
        let _ = std::fs::remove_file(self.dir().join("live.json"));
        self.stop.store(false, Ordering::SeqCst);
        self.handle = Some(rundr_service::start(config));
        assert!(self.until(10.0, |l| matches!(live::read(&l.dir()).map(|s| s.engine.core), Some(CoreFact::Connected { .. })) && l.store_workspaces() == 2), "the engine is up, on the core, with its workspaces: {:?} live={:?} workspaces={:?}", self.said.lines(), std::fs::read_to_string(self.dir().join("live.json")), std::fs::read_to_string(self.dir().join("workspaces.json")));
    }

    /// How many workspaces the engine has written down.
    pub fn store_workspaces(&self) -> usize {
        std::fs::read_to_string(self.dir().join("workspaces.json")).ok().and_then(|t| serde_json::from_str::<Vec<Workspace>>(&t).ok()).map_or(0, |l| l.len())
    }

    /// Polls until `done`, for at most `secs`.
    pub fn until(&self, secs: f64, mut done: impl FnMut(&Lab) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            if done(self) {
                return true;
            }
            if Instant::now() > end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Lets the engine run for a while with nothing expected: what a test that something is not done must not skip.
    pub fn quiet(&self, ms: u64) {
        for _ in 0..ms / 20 {
            self.nudge();
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn nudge(&self) {
        if let Some(h) = &self.handle {
            h.nudge();
        }
    }

    /// The machine woke from sleep, as the system tells the engine.
    pub fn woke(&self) {
        if let Some(h) = &self.handle {
            h.woke();
        }
    }

    /// The heartbeat the engine's lease holds now.
    pub fn heartbeat(&self) -> Ms {
        let text = std::fs::read_to_string(self.dir().join("lease.json")).expect("the lease file");
        serde_json::from_str::<rundr_automations::lease::Record>(&text).expect("a lease record").heartbeat
    }

    /// The clock goes on by `ms`, and the engine looks at it.
    pub fn advance(&self, ms: Ms) {
        self.clock.fetch_add(ms, Ordering::SeqCst);
        self.nudge();
    }

    /// The clock goes on by `ms`, and this waits until the engine finished a turn at the new time with no poll in flight: a test that counts what an hour of small steps does must not depend on how
    /// fast the engine's thread gets a turn on a busy machine.
    pub fn step(&self, ms: Ms) {
        self.advance(ms);
        let end = Instant::now() + Duration::from_secs(20);
        while self.handle.as_ref().is_some_and(|h| h.settled() < self.now()) {
            assert!(Instant::now() < end, "the engine did not finish a turn at {} within 20 s", self.now());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    pub fn stop(&mut self) -> Option<rundr_service::Outcome> {
        let handle = self.handle.take()?;
        handle.stop();
        Some(handle.join())
    }

    /// A command to the running engine, as the window's page (`By::Window`) or the command line (`By::Cli`) gives it.
    pub fn command(&self, by: By, command: Command) -> Result<Reply, String> {
        let (mut client, _) = Client::to_running(self.store().root(), self.now(), Duration::from_secs(10)).map_err(|e| e.to_string())?;
        // A window has its session, as the app's client has.
        if by == By::Window {
            client.open_session().map_err(|e| e.to_string())?;
        }
        client.command(by, command).map_err(|e| e.to_string())
    }

    /// A command to the running engine as the window's page gives it, under the request id `request` (the same id again is done once).
    pub fn window_once(&self, command: Command, request: &str) -> Result<Reply, String> {
        let (mut client, _) = Client::to_running(self.store().root(), self.now(), Duration::from_secs(10)).map_err(|e| e.to_string())?;
        client.open_session().map_err(|e| e.to_string())?;
        client.command_once(By::Window, command, Some(request)).map_err(|e| e.to_string())
    }

    /// A command as a caller that only claims to be the window gives it: no session. What the engine says of it.
    pub fn claim(&self, by: By, command: Command, token: Option<&str>, confirmed: bool) -> Result<Reply, String> {
        let (client, _) = Client::to_running(self.store().root(), self.now(), Duration::from_secs(10)).map_err(|e| e.to_string())?;
        let mut client = client.with_token(token.map(str::to_owned));
        if confirmed {
            client = client.confirmed();
        }
        client.command(by, command).map_err(|e| e.to_string())
    }

    pub fn window(&self, command: Command) -> Result<Reply, String> {
        self.command(By::Window, command)
    }

    /// The key of the workspace called `name`.
    pub fn key(&self, name: &str) -> String {
        Workspace::key_of(None, &self.folder(name))
    }

    /// The folder of the workspace called `name`.
    pub fn folder(&self, name: &str) -> String {
        format!("{}/work/{name}", self.home.display())
    }

    /// Makes an automation of one workspace, as the page does (active), and returns its id.
    pub fn make(&self, workspace: &str, name: &str, trigger: Trigger, action: Action, mode: Mode) -> String {
        let dir = self.folder(workspace);
        let request = Request { name: name.to_owned(), trigger, action, expires: None, directory: Some(dir.clone()), session_id: None, scope: Some(Scope::Workspace), mode: Some(mode), catch_up: None, max_runs: None, wait_turn: None, tell_parent: None };
        match self.window(Command::Create { request, source: Source::User, directory: Some(dir), workspace_name: workspace.to_owned(), paused: false }).expect("created") {
            Reply::Created { definition } => definition.id,
            other => panic!("not a created definition: {other:?}"),
        }
    }

    /// Runs an automation now on a sample event of its trigger, as the page's "Run now" does: a real run, under the delivery rules.
    pub fn run_now(&self, workspace: &str, id: &str, event_id: &str) {
        let def = self.store().load().expect("the store").automations.into_iter().find(|d| d.id == id).expect("a definition");
        let mut event = rundr_automations::events::sample_for(&def.trigger, self.now());
        if let Some(e) = event.as_mut() {
            e.id = event_id.to_owned();
        }
        self.window(Command::RunNow { id: id.to_owned(), workspace: self.key(workspace), event }).expect("run now");
    }

    pub fn history(&self, workspace: &str) -> Vec<rundr_automations::model::Run> {
        self.store().load_history(&self.key(workspace), "").map(|h| h.runs).unwrap_or_default()
    }

    pub fn sends(&self) -> Vec<fake::SendCall> {
        self.fake.sends()
    }

    pub fn agent(&self, address: &str) -> Arc<Mutex<SceneAgent>> {
        self.agents.iter().find(|(a, _)| a == address).map(|(_, a)| a.clone()).unwrap_or_else(|| panic!("no agent behind {address}"))
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        if let Some(h) = self.handle.take() {
            h.stop();
            let _ = h.join();
        }
    }
}

pub fn checks_failed() -> Trigger {
    Trigger::Event { server: "forge".into(), event: "checks.failed".into(), args: None }
}

pub fn prompt(text: &str) -> Action {
    Action::Prompt { prompt: text.to_owned(), to: None }
}

pub fn socket_path(lab: &Lab) -> PathBuf {
    ipc::socket_path(lab.store().root())
}
