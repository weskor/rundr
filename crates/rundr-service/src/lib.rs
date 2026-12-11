//! The automation engine as its own process: `rundr automation serve`. Everything the window used to do for the engine, with no window: the schedule's ticks, the merge request watcher
//! (`gh` and `glab`, read-only), the `git` source, the agents' events from herdr-core's `events.subscribe`, the cursors, runs and history in the store, and the delivery through the core's
//! `terminal.send` and `terminal.run`. The agents live in herdr-core and keep working with the window closed; the engine that watches and sends lives as long as they do.
//!
//! What is here and what is not:
//!
//! * [`run`] is the host loop: one thread owns the [`Engine`](rundr_automations::engine::Engine), the lease, the picture of the core and the polls; it sleeps until the next time something is due
//!   (the engine's wake, a poll, the lease's renewal, at most [`Timing::reread`]) or a message comes (the core's event stream, a worker's answer, a command on the socket). No polling loop, so an idle
//!   engine costs a few wake-ups a minute.
//! * One engine per user ([`rundr_automations::lease`]); a second `serve` finds the lease taken and ends ([`Exit::Taken`]).
//! * The core is never started from here ([`link`]); the engine waits for it and reconnects.
//! * A run is journalled before its send ([`rundr_automations::engine`], "journal"): a stop in between is settled at the next start as "may have been sent", never sent again.
//! * Commands (create, pause, run now, send a held message) arrive on the engine's socket ([`rundr_automations::ipc`]); the store stays the truth.
//! * The words it prints are the log a person reads with `hc attach rundr-automations`: one line per event, run, refusal, with the time, plain text ([`log`]).
//!
//! The window's settings and the programs rundr knows come in through [`Config`]; this crate has no window and no settings crate.
#![deny(unsafe_code)]

pub mod agent_cli;
mod board;
pub mod board_cli;
pub mod process;
pub mod ensure;
pub mod exec;
mod layout;
pub mod forge;
pub mod life;
pub mod link;
pub mod log;
pub mod notify;
pub mod places;
mod pool;
pub mod reach;
mod run;
mod show;
pub mod show_cli;
mod socket;
pub mod why;

#[cfg(test)]
mod forge_tests;
#[cfg(test)]
mod life_tests;
#[cfg(test)]
mod link_tests;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rundr_automations::lease::Version;
use rundr_automations::model::Ms;
use rundr_core::hc::Core;
use serde_json::Value;

pub use life::Exit;
pub use log::{Log, Stdout};
pub use notify::{Kind, Notifier};
pub use run::{Handle, Outcome, run, start};

/// What rundr knows of programs, which this crate does not: how a core record is shaped (the word of its status, what program it runs), which agent programs rundr can start, and how.
pub struct Programs {
    /// Shapes a core terminal record the way the window does (`status` becomes its word, the program's own report is kept as `report`, `program` says what rundr makes of it).
    pub shape: fn(&mut serde_json::Map<String, Value>),
    /// The agent programs rundr knows, `(key, name)`.
    pub known: fn() -> Vec<(String, String)>,
    /// The command that starts a program by key.
    pub run_argv: fn(&str) -> Option<Vec<String>>,
    /// The command as it is started, from the one `run_argv` gave: what the person's settings add to it (the skills text of an agent) and the shell that stays. It reads settings and the disk, so it is
    /// called in the thread that starts the agent, and only when no template starts it.
    pub finish: fn(Vec<String>) -> Vec<String>,
}

/// How the engine finds and connects to a core. The real one probes the core's socket first and connects only when something listens ([`link`]); a test gives a fake core.
pub trait Connect: Send + Sync {
    /// Whether a core listens, without starting one. None: it cannot be told.
    fn listening(&self) -> Option<bool>;
    /// Connects to it: the core, ready to be called.
    fn connect(&self) -> Result<Arc<Core>, String>;
}

/// The clock, in milliseconds since the epoch: a test pins its own.
pub type Clock = Arc<dyn Fn() -> Ms + Send + Sync>;

/// A poll of a workspace's request ([`forge::poll_forge`]).
pub type ForgeProbe = dyn Fn(&std::path::Path, &forge::Ask) -> Result<forge::Reply, rundr_explain::forge::ForgeError> + Send + Sync;

/// What git says of a checkout, for the `git` source.
pub type GitProbe = dyn Fn(&std::path::Path) -> Option<rundr_automations::sources::git::Facts> + Send + Sync;

/// The seams the poll workers call: the forge's read, git's facts, what git says of a folder. Tests give ones that start no process.
#[derive(Clone)]
pub struct Probes {
    pub forge: Arc<ForgeProbe>,
    pub git: Arc<GitProbe>,
    /// What git says of a folder: its checkout's top, repository and branch (empty where it is not a repository).
    pub folder: Arc<dyn Fn(&str) -> rundr_core::model::FolderInfo + Send + Sync>,
}

/// How often things happen, for a test to speed up. [`Timing::default`] is the real pace.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// The lease is renewed this often.
    pub renew: Ms,
    /// The store is looked at again at least this often (a change made by another process is seen, a clock jump is caught).
    pub reread: Ms,
    /// What the windows read (`live.json`) is written at most this often.
    pub live_debounce: Ms,
    /// Git is asked about a workspace this often, where a `git` automation listens.
    pub git_every: Ms,
    /// The layout and the folders' git facts are read again this often (and at once when the layout document changes).
    pub layout_every: Ms,
    /// A working holder's claim is extended only while the holder writes: after this long without a write of its own the engine stops (`board::HOLDER_SILENCE`).
    pub board_silence: Ms,
}

impl Default for Timing {
    fn default() -> Self {
        Timing { renew: rundr_automations::lease::RENEW, reread: 30_000, live_debounce: 250, git_every: 30_000, layout_every: 300_000, board_silence: crate::board::HOLDER_SILENCE }
    }
}

/// Everything the host loop needs.
pub struct Config {
    /// `$RUNDR_HOME`: the store is `automations/` under it.
    pub home: PathBuf,
    /// What build this engine is.
    pub version: Version,
    /// The clock, in milliseconds since the epoch.
    pub now: Clock,
    /// The zone of the log's stamps and of `at`/`cron` triggers without one of their own.
    pub zone: String,
    pub connect: Arc<dyn Connect>,
    pub log: Arc<dyn Log>,
    pub notify: Arc<dyn Notifier>,
    pub programs: Programs,
    pub probes: Probes,
    pub timing: Timing,
    /// Set by a signal handler: the engine stops (what `hc kill` and `hc server stop` send).
    pub stop: Arc<AtomicBool>,
}

/// The wall clock.
pub fn system_now() -> Ms {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as Ms)
}

/// The build this program is: `semver` (the package version) and when its executable was written, which tells two builds of one version apart.
pub fn build_of(semver: &str) -> Version {
    let built = std::env::current_exe().ok().and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as Ms);
    Version { semver: semver.to_owned(), built }
}

/// The real way to a core: probe its socket, connect through `hc connect`, and check it is one rundr can use.
pub struct RealCore;

impl Connect for RealCore {
    fn listening(&self) -> Option<bool> {
        rundr_core::core_bin::listening()
    }

    fn connect(&self) -> Result<Arc<Core>, String> {
        let core = Core::connect().map_err(|e| format!("{e:#}"))?;
        rundr_core::hc::check(&core.hello).map_err(|m| format!("{m:?}"))?;
        Ok(core)
    }
}

/// The real probes: `gh`/`glab`, `git`.
pub fn real_probes() -> Probes {
    Probes {
        forge: Arc::new(forge::poll_forge),
        git: Arc::new(|dir| {
            let f = rundr_explain::change::target_facts(dir).ok()?;
            Some(rundr_automations::sources::git::Facts { head: f.head, branch: f.branch, target: f.target, target_sha: f.target_sha, behind: f.behind, dirty: f.dirty })
        }),
        folder: Arc::new(|cwd| rundr_core::git::local(cwd).0),
    }
}
