//! `rundr automation serve` and `rundr automation engine …`: the automation engine as a process with no window, and the commands that start, ask after and stop it.
//!
//! * `serve` is the engine (`rundr-service`): no window, no GPU, no rune runtime. It runs as a terminal in herdr-core (`terminal.run`, named `rundr-automations`), so the core is its process manager: the
//!   person can see it (`hc attach rundr-automations`), and it survives the window. It never starts a core. A second `serve` finds the lease held and exits with status 3.
//! * `serve --ensure` makes sure one runs: found, started in the core's terminal, or an older build handed over from. It never starts a core either: with none listening it says so and exits 1.
//! * `engine status` says whether it runs (exit 0) or not (exit 1); `engine stop` and `engine restart` ask the running one to end (a restart then starts one as `--ensure` does).

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rundr_automations::lease;
use rundr_core::hc::Core;
use rundr_service::ensure::Ensured;
use rundr_service::{Config, Outcome, Programs, RealCore, Stdout, Timing, notify, process};

/// The process exit code of a `serve` that found another engine running.
const TAKEN: i32 = 3;

/// The words and exit code of `rundr automation <rest>` for `serve` and `engine`, or none when `rest` is something else.
pub fn main(rest: &[String]) -> Option<i32> {
    match rest.first().map(String::as_str) {
        Some("serve") => Some(serve(&rest[1..])),
        Some("engine") => Some(process::cli::engine(&rest[1..], &rundr_settings::home_dir(), &this_build())),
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

fn serve(args: &[String]) -> i32 {
    if let Some(bad) = args.iter().find(|a| a.as_str() != "--ensure") {
        eprintln!("rundr automation serve: unknown option {bad:?} (usage: rundr automation serve [--ensure])");
        return 2;
    }
    if args.iter().any(|a| a == "--ensure") {
        return process::cli::ensure_one(&rundr_settings::home_dir(), &this_build());
    }
    let stop = Arc::new(AtomicBool::new(false));
    process::cli::install_signals(stop.clone());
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

/// `ensure` over a core already connected (the window's worker has one).
pub fn ensure_over(core: &Core) -> Result<Ensured, String> {
    process::cli::ensure_over(core, &rundr_settings::home_dir(), &this_build())
}

/// Whether an engine runs, and the sentence that says so: what `why` says first.
pub fn status_words() -> (bool, String) {
    process::cli::status_words(&rundr_settings::home_dir(), &this_build())
}
