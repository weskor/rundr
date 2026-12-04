//! `rundr automation serve` and `rundr automation engine …`: the automation engine as a process with no window, and the commands that start, ask after and stop it.
//!
//! * `serve` is the engine (`rundr-service`): no window, no GPU, no rune runtime. It runs as a terminal in herdr-core (`terminal.run`, named `rundr-automations`), so the core is its process manager: the
//!   person can see it (`hc attach rundr-automations`), and it survives the window. It never starts a core. A second `serve` finds the lease held and exits with status 3.
//! * `serve --ensure` makes sure one runs: found, started in the core's terminal, or an older build handed over from. It never starts a core either: with none listening it says so and exits 1.
//! * `engine status` says whether it runs (exit 0) or not (exit 1); `engine stop` and `engine restart` ask the running one to end (a restart then starts one as `--ensure` does).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rundr_automations::engine::live::{self, EngineState};
use rundr_automations::lease;
use rundr_automations::store::Store;
use rundr_core::hc::Core;
use rundr_service::ensure::{self, Ensured};
use rundr_service::{Config, Outcome, Programs, RealCore, Stdout, Timing, notify};

/// How long `engine stop` waits for the engine to end, and `engine restart` for the run in flight to finish before the new one starts.
const STOP_WAIT: Duration = Duration::from_secs(15);
const HANDOVER_WAIT: Duration = Duration::from_secs(140);

/// The process exit code of a `serve` that found another engine running.
const TAKEN: i32 = 3;

/// The words and exit code of `rundr automation <rest>` for `serve` and `engine`, or none when `rest` is something else.
pub fn main(rest: &[String]) -> Option<i32> {
    match rest.first().map(String::as_str) {
        Some("serve") => Some(serve(&rest[1..])),
        Some("engine") => Some(engine(&rest[1..])),
        _ => None,
    }
}

/// What this build is.
pub fn this_build() -> lease::Version {
    rundr_service::build_of(env!("CARGO_PKG_VERSION"))
}

/// What the engine knows of programs, from the app's own tables.
pub(crate) fn programs() -> Programs {
    Programs { shape: crate::core_sync::shape_record, known: crate::programs::startable, run_argv: |key| rundr_core::launch::agent_argv(crate::programs::run_argv(key), None, None) }
}

/// A notification the Settings allow: the engine reads `settings.json` each time (it is small, and a change applies at once) and posts as the platform can without a window.
struct Notifications;

impl notify::Notifier for Notifications {
    fn post(&self, kind: notify::Kind, id: &str, title: &str, body: &str) {
        use rundr_settings::alerts::Kind;
        let settings = rundr_settings::Settings::load(&rundr_settings::home_dir().join("settings.json")).unwrap_or_default();
        let kind = match kind {
            notify::Kind::Typed => Kind::AutomationTyped,
            notify::Kind::Notice => Kind::AutomationNotice,
            notify::Kind::Paused => Kind::AutomationPaused,
        };
        if settings.notifications && settings.alert_choice(kind.id()).notify {
            notify::post_desktop(id, title, body);
        }
    }
}

/// What ends the engine: `hc kill` and `hc server stop` send SIGHUP, a person's Ctrl-C SIGINT, a service manager SIGTERM.
static STOP: std::sync::OnceLock<Arc<AtomicBool>> = std::sync::OnceLock::new();

extern "C" fn on_signal(_: libc::c_int) {
    if let Some(stop) = STOP.get() {
        stop.store(true, Ordering::SeqCst);
    }
}

fn install_signals(stop: Arc<AtomicBool>) {
    let _ = STOP.set(stop);
    for signal in [libc::SIGHUP, libc::SIGTERM, libc::SIGINT] {
        // SAFETY: the handler only stores into an atomic.
        unsafe {
            libc::signal(signal, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t);
        }
    }
}

fn serve(args: &[String]) -> i32 {
    if let Some(bad) = args.iter().find(|a| a.as_str() != "--ensure") {
        eprintln!("rundr automation serve: unknown option {bad:?} (usage: rundr automation serve [--ensure])");
        return 2;
    }
    if args.iter().any(|a| a == "--ensure") {
        return ensure_one();
    }
    let stop = Arc::new(AtomicBool::new(false));
    install_signals(stop.clone());
    let zone = rundr_automations::time::system_zone();
    let now: rundr_service::Clock = Arc::new(rundr_service::system_now);
    let config = Config {
        home: rundr_settings::home_dir(),
        version: this_build(),
        now: now.clone(),
        zone: zone.clone(),
        connect: Arc::new(RealCore),
        log: Arc::new(Stdout { now, zone }),
        notify: Arc::new(Notifications),
        programs: programs(),
        probes: rundr_service::real_probes(),
        timing: Timing::default(),
        stop,
    };
    match rundr_service::run(config) {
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

/// Makes sure an engine of this build runs, over a core that is already there.
fn ensure_one() -> i32 {
    match ensure_now() {
        Ok(Ensured::Found { pid, since, version }) => {
            println!("the automation engine runs: pid {pid}, since {}, {}", rundr_automations::model::iso(since), version.words());
            0
        }
        Ok(Ensured::Started { address }) => {
            println!("the automation engine was started in {address}");
            0
        }
        Ok(Ensured::Replaced { address, old }) => {
            println!("the automation engine of {} handed over; the new one runs in {address}", old.words());
            0
        }
        Err(why) => {
            eprintln!("{why}");
            1
        }
    }
}

/// `ensure` over the real core: never starts one.
pub fn ensure_now() -> Result<Ensured, String> {
    if rundr_core::core_bin::listening() == Some(false) {
        return Err("herdr-core is not running: the automation engine lives in it, and rundr does not start one for it (start herdr, or `hc server start`)".to_owned());
    }
    let core = Core::connect().map_err(|e| format!("cannot reach herdr-core: {e:#}"))?;
    ensure_over(&core)
}

/// `ensure` over a core already connected (the window's worker has one).
pub fn ensure_over(core: &Core) -> Result<Ensured, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot tell which program this is: {e}"))?;
    ensure::ensure(core, &rundr_settings::home_dir(), &exe, &this_build())
}

/// Whether an engine runs, and the sentence that says so: what `engine status` prints and what `why` says first.
pub fn status_words() -> (bool, String) {
    let now = rundr_service::system_now();
    match live::state_of(Store::at_home(&rundr_settings::home_dir()).root(), now, &this_build(), &lease::pid_alive) {
        EngineState::Running { pid, since, version, core, draining, older, .. } => {
            let core = match core {
                Some(live::CoreFact::Connected { version, .. }) => format!("on herdr-core {version}"),
                Some(live::CoreFact::Waiting { why, .. }) => format!("waiting for herdr-core ({why})"),
                None => "no word of its core yet".to_owned(),
            };
            (true, format!("running: pid {pid}, since {}, {}, {core}{}{}", rundr_automations::model::iso(since), version.words(), if draining { ", handing over" } else { "" }, if older { " (older than this build)" } else { "" }))
        }
        EngineState::NotRunning(why) => (false, format!("not running: {}", why.words())),
    }
}

fn engine(args: &[String]) -> i32 {
    let home = rundr_settings::home_dir();
    match args.first().map(String::as_str) {
        Some("status") => {
            let (running, words) = status_words();
            println!("{words}");
            if running { 0 } else { 1 }
        }
        Some("stop") => match ensure::stop(&home, false, STOP_WAIT) {
            Ok(true) => {
                println!("the automation engine is stopped");
                0
            }
            Ok(false) => {
                eprintln!("the automation engine did not stop in time");
                1
            }
            Err(why) => {
                eprintln!("{why}");
                1
            }
        },
        Some("restart") => match ensure::stop(&home, true, HANDOVER_WAIT) {
            Ok(true) => ensure_one(),
            Ok(false) => {
                eprintln!("the automation engine did not stop in time");
                1
            }
            Err(why) => {
                eprintln!("{why}");
                1
            }
        },
        _ => {
            eprintln!("usage: rundr automation engine status | stop | restart");
            2
        }
    }
}
