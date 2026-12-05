//! What `rundr automation serve` and `rundr automation engine status | stop | restart` need that is not the app's: ending on a signal, making sure an engine runs, saying whether one does. The app gives
//! what only it knows (the programs, the build, the notifier that reads Settings) and calls these.
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rundr_automations::engine::live::{self, EngineState};
use rundr_automations::lease::{self, Version};
use rundr_automations::store::Store;
use rundr_core::hc::Core;

use crate::ensure::{self, Ensured};

/// How long `engine stop` waits for the engine to end, and `engine restart` for the run in flight to finish before the new one starts.
const STOP_WAIT: Duration = Duration::from_secs(15);
const HANDOVER_WAIT: Duration = Duration::from_secs(140);

/// What ends the engine: `hc kill` and `hc server stop` send SIGHUP, a person's Ctrl-C SIGINT, a service manager SIGTERM.
static STOP: std::sync::OnceLock<Arc<AtomicBool>> = std::sync::OnceLock::new();

extern "C" fn on_signal(_: libc::c_int) {
    if let Some(stop) = STOP.get() {
        stop.store(true, Ordering::SeqCst);
    }
}

// The one `unsafe` in this crate: registering a signal handler that only stores into an atomic.
#[allow(unsafe_code)]
pub fn install_signals(stop: Arc<AtomicBool>) {
    let _ = STOP.set(stop);
    for signal in [libc::SIGHUP, libc::SIGTERM, libc::SIGINT] {
        // SAFETY: the handler only stores into an atomic.
        unsafe {
            libc::signal(signal, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t);
        }
    }
}

/// Makes sure an engine of `build` runs, over a core that is already there.
pub fn ensure_one(home: &Path, build: &Version) -> i32 {
    match ensure_now(home, build) {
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
pub fn ensure_now(home: &Path, build: &Version) -> Result<Ensured, String> {
    if rundr_core::core_bin::listening() == Some(false) {
        return Err("herdr-core is not running: the automation engine lives in it, and rundr does not start one for it (start herdr, or `hc server start`)".to_owned());
    }
    let core = Core::connect().map_err(|e| format!("cannot reach herdr-core: {e:#}"))?;
    ensure_over(&core, home, build)
}

/// `ensure` over a core already connected (the window's worker has one).
pub fn ensure_over(core: &Core, home: &Path, build: &Version) -> Result<Ensured, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot tell which program this is: {e}"))?;
    ensure::ensure(core, home, &exe, build)
}

/// Whether an engine runs, and the sentence that says so: what `engine status` prints and what `why` says first.
pub fn status_words(home: &Path, build: &Version) -> (bool, String) {
    let now = crate::system_now();
    match live::state_of(Store::at_home(home).root(), now, build, &lease::pid_alive) {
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

/// `rundr automation engine status | stop | restart`: the exit code, with its words on the standard streams.
pub fn engine(args: &[String], home: &Path, build: &Version) -> i32 {
    match args.first().map(String::as_str) {
        Some("status") => {
            let (running, words) = status_words(home, build);
            println!("{words}");
            if running { 0 } else { 1 }
        }
        Some("stop") => match ensure::stop(home, false, STOP_WAIT) {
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
        Some("restart") => match ensure::stop(home, true, HANDOVER_WAIT) {
            Ok(true) => ensure_one(home, build),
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
