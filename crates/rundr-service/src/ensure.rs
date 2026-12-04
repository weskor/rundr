//! Making sure an engine runs: what `rundr automation serve --ensure`, `engine restart` and the window's launch do.
//!
//! The engine runs **as a terminal in herdr-core**: `terminal.run` with the fixed name [`NAME`], the label `rundr.role=engine`, no parent, not `keep`, in the person's home, with the environment that
//! names the store. A core terminal lives as long as the core does, shows in `hc ls`, reads with `hc read rundr-automations` and attaches with `hc attach rundr-automations`; its screen is the engine's log.
//! Measured on an isolated core 0.1.22: `hc server stop` (SIGHUP) ends it, `hc server restart` does not, a crash leaves a finished terminal with its exit reason and is **not** started again (`keep` would
//! put a shell in its place and never re-run the command: not used). So a stopped or crashed engine is started again by the next `ensure`, and the Automations page says it is not running until then.
//!
//! A running engine of an **older build** than the asker's is asked to hand over (`Stop { handover: true }`): it takes no new run, finishes the one in flight, releases the lease and exits; the new
//! one is started when the lease is free.

use std::path::Path;
use std::time::{Duration, Instant};

use rundr_automations::engine::live::{self, EngineState};
use rundr_automations::ipc::{Ask, Client};
use rundr_automations::lease::{self, Version};
use rundr_automations::model::Ms;
use rundr_core::calls::{CoreError, Kind, Start};
use rundr_core::hc::Core;
use rundr_automations::store::Store;

/// The terminal's name in herdr-core.
pub const NAME: &str = "rundr-automations";

/// What `ensure` found or did.
#[derive(Clone, Debug, PartialEq)]
pub enum Ensured {
    /// An engine of this build (or a newer one) was running.
    Found { pid: u32, since: Ms, version: Version },
    /// None ran: one was started, in this terminal.
    Started { address: String },
    /// An older build ran: it was asked to hand over and a new one was started, in this terminal.
    Replaced { address: String, old: Version },
}

/// The environment the engine's terminal is given: the store, and the switches that make rundr quiet.
/// The only variables of this process the engine's terminal gets: where rundr's folder is and the switches of the tests. Never a secret (the window's session token is a file, `docs/automations.md`, "Trust").
pub const ENVIRONMENT: [&str; 4] = ["RUNDR_HOME", "RUNDR_NO_NOTIFY", "RUNDR_NO_SOUND", "RUNDR_NOTIFY_LOG"];

fn environment() -> std::collections::BTreeMap<String, String> {
    ENVIRONMENT.iter().filter_map(|k| std::env::var(k).ok().map(|v| ((*k).to_owned(), v))).collect()
}

fn state(home: &Path, now: Ms, mine: &Version) -> EngineState {
    live::state_of(Store::at_home(home).root(), now, mine, &lease::pid_alive)
}

fn clock() -> Ms {
    crate::system_now()
}

/// Waits for `done` for at most `limit`.
fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + limit;
    loop {
        if done() {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Asks the running engine to stop (`handover`: let the run in flight finish) and waits until its lease is released. False when it did not end within `limit`.
pub fn stop(home: &Path, handover: bool, limit: Duration) -> Result<bool, String> {
    let store = Store::at_home(home);
    let (mut client, _) = match Client::to_running(store.root(), clock(), Duration::from_secs(5)) {
        Ok(c) => c,
        Err(rundr_automations::ipc::Error::NotRunning) => return Ok(true),
        Err(e) => return Err(e.to_string()),
    };
    client.ask(Ask::Stop { handover }).map_err(|e| e.to_string())?;
    Ok(wait_for(limit, || !matches!(lease::look(&lease::dir_of(store.root()), clock(), &lease::pid_alive), lease::Seen::Running(_))))
}

/// Starts the engine in a terminal of `core`: `exe automation serve`. A live terminal of that name that holds no lease (a hung engine, or one still starting) is waited for briefly, then ended and
/// replaced.
fn start(core: &Core, home: &Path, exe: &Path, mine: &Version) -> Result<String, String> {
    let launch = || {
        core.start(&Start {
            argv: vec![exe.to_string_lossy().into_owned(), "automation".into(), "serve".into()],
            cwd: Some(rundr_core::core_bin::home().to_string_lossy().into_owned()),
            labels: [("rundr.role".to_owned(), "engine".to_owned())].into(),
            name: Some(NAME.to_owned()),
            no_notify: true,
            keep: false,
            env: environment(),
            ..Start::default()
        })
    };
    let started = match launch() {
        Ok(s) => s,
        Err(CoreError::Refused { kind: Kind::NameTaken, .. }) => {
            // Something of that name lives: an engine that is starting claims the lease within moments; one that does not is ended.
            if wait_for(Duration::from_secs(5), || state(home, clock(), mine).is_running()) {
                return Err("an engine is already running".to_owned());
            }
            let _ = core.call("terminal.kill", serde_json::json!({ "terminal": NAME }));
            wait_for(Duration::from_secs(3), || core.get(NAME).map_or(true, |r| r["state"] != "live"));
            launch().map_err(|e| e.to_string())?
        }
        Err(e) => return Err(e.to_string()),
    };
    if !wait_for(Duration::from_secs(15), || state(home, clock(), mine).is_running()) {
        return Err(format!("the engine was started in {} ({}) but did not take the lease: look at it with `hc read {NAME}`", started.address, NAME));
    }
    Ok(started.address)
}

/// Makes sure one engine of this build or a newer one runs, over `core`. `exe`: this program (what the terminal runs). Idempotent: an engine that runs is found, not restarted.
pub fn ensure(core: &Core, home: &Path, exe: &Path, mine: &Version) -> Result<Ensured, String> {
    match state(home, clock(), mine) {
        EngineState::Running { older: false, pid, since, version, draining: false, .. } => Ok(Ensured::Found { pid, since, version }),
        EngineState::Running { older, version, .. } => {
            let old = version;
            if !older {
                // Draining already (another asker is handing it over): wait for it to be gone, then start.
            } else if !stop(home, true, Duration::from_secs(140))? {
                return Err("the older engine did not hand over in time".to_owned());
            }
            if !wait_for(Duration::from_secs(140), || !state(home, clock(), mine).is_running()) {
                return Err("the older engine did not let go of the lease".to_owned());
            }
            Ok(Ensured::Replaced { address: start(core, home, exe, mine)?, old })
        }
        EngineState::NotRunning(_) => Ok(Ensured::Started { address: start(core, home, exe, mine)? }),
    }
}
