//! A timer that came due while the engine was not running: one run when it is back, never one per missed slot, and a run that was in flight when the engine stopped is not repeated.

use rundr_automations::engine::{By, Command};
use rundr_automations::model::{Mode, Trigger};

use crate::common::*;

fn every_hour() -> Trigger {
    Trigger::Every { every: "1 hour".into(), tz: None }
}

/// Five hours stopped, an hourly timer: the engine's first look finds five slots past and runs **one** (late), because a catch-up is about what is still true, not about a count.
#[test]
fn an_hourly_timer_missed_for_five_hours_runs_once_when_the_engine_is_back() {
    let mut lab = lab();
    lab.start();
    let id = lab.make("rundr", "Hourly look", every_hour(), prompt("Look at the build."), Mode::Enter);
    lab.stop();
    lab.advance(5 * 3_600_000 + 60_000);
    lab.start();
    assert!(lab.until(10.0, |l| l.agent("t1").lock().unwrap().submitted.len() == 1), "the missed slot ran: {:?}", lab.said.lines());
    lab.advance(1_000);
    lab.quiet(800);
    assert_eq!(lab.sends().len(), 1, "once, not once per missed hour: {:?}", lab.sends());
    let runs: Vec<_> = lab.history("rundr").into_iter().filter(|r| r.automation == id).collect();
    assert_eq!(runs.len(), 1, "{runs:?}");
}

/// The Settings switch "Catch up missed timers on start" off: the missed slot is skipped, nothing is sent.
#[test]
fn a_missed_timer_is_skipped_when_catching_up_is_off() {
    let mut lab = lab();
    lab.start();
    let mut settings = lab.store().load().expect("the store").settings;
    settings.catch_up = false;
    lab.window(Command::ApplySettings { settings }).expect("settings");
    let _ = By::Window;
    lab.make("rundr", "Hourly look", every_hour(), prompt("Look at the build."), Mode::Enter);
    lab.stop();
    lab.advance(5 * 3_600_000 + 60_000);
    lab.start();
    lab.quiet(800);
    assert!(lab.sends().is_empty(), "nothing was sent: {:?}", lab.sends());
}
