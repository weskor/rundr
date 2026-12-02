//! The timer machine: every state against every event, then the rules of OpenCode's scheduling that tell a story.

use crate::machine_table::{self, Spec, outcome};
use crate::timer::{Ended, Effect, Event, Plan, State, Why, step};

const S: i64 = 1000;

fn once(catch_up: bool) -> Plan {
    Plan::Once { at: 100 * S, expires: None, catch_up }
}

fn every(expires: Option<i64>) -> Plan {
    Plan::Every { first: 100 * S, every: 60 * S, expires, catch_up: true }
}

fn label(state: &State) -> String {
    match state {
        State::Idle => "Idle".into(),
        State::Armed { due, .. } => format!("Armed({})", due / S),
        State::Running { due, .. } => format!("Running({})", due / S),
        State::Retry { due, at, .. } => format!("Retry({}@{})", due / S, at / S),
        State::Paused { due, running, .. } => format!("Paused({}{})", due / S, if *running { ", running" } else { "" }),
        State::Finished(Why::Done) => "Done".into(),
        State::Finished(Why::Expired) => "Expired".into(),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Wake(t) => format!("Wake({})", t / S),
        Effect::Next(Some(t)) => format!("Next({})", t / S),
        Effect::Next(None) => "Next(none)".into(),
        Effect::Fire { due, late } => format!("Fire({}{})", due / S, if *late { ", late" } else { "" }),
        Effect::Skip { due } => format!("Skip({})", due / S),
        Effect::Finish(Why::Done) => "Finish(done)".into(),
        Effect::Finish(Why::Expired) => "Finish(expired)".into(),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Armed { .. } => "Armed",
        State::Running { .. } => "Running",
        State::Retry { .. } => "Retry",
        State::Paused { .. } => "Paused",
        State::Finished(_) => "Finished",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Load { .. } => "Load",
        Event::Tick { .. } => "Tick",
        Event::Settled { .. } => "Settled",
        Event::Pause => "Pause",
        Event::Resume { .. } => "Resume",
    }
}

#[test]
fn every_state_meets_every_event() {
    let states = vec![
        ("idle", State::Idle),
        ("armed", State::Armed { plan: once(true), due: 100 * S }),
        ("armed-no-catch-up", State::Armed { plan: once(false), due: 100 * S }),
        ("armed-every", State::Armed { plan: every(None), due: 100 * S }),
        ("running", State::Running { plan: every(None), due: 100 * S }),
        ("running-once", State::Running { plan: once(true), due: 100 * S }),
        ("retry", State::Retry { plan: once(true), due: 100 * S, at: 400 * S }),
        ("paused", State::Paused { plan: once(true), due: 100 * S, running: false }),
        ("paused-every", State::Paused { plan: every(None), due: 100 * S, running: false }),
        ("paused-running", State::Paused { plan: every(None), due: 100 * S, running: true }),
        ("done", State::Finished(Why::Done)),
        ("expired", State::Finished(Why::Expired)),
    ];
    let events = vec![
        ("load", Event::Load { now: 10 * S, plan: once(true), due: None }),
        ("tick-early", Event::Tick { now: 50 * S }),
        ("tick-due", Event::Tick { now: 100 * S }),
        ("tick-late", Event::Tick { now: 1000 * S }),
        ("tick-retry", Event::Tick { now: 400 * S }),
        ("ran", Event::Settled { now: 110 * S, ended: Ended::Ran { done: false } }),
        ("ran-done", Event::Settled { now: 110 * S, ended: Ended::Ran { done: true } }),
        ("passed", Event::Settled { now: 110 * S, ended: Ended::Passed }),
        ("unsettled", Event::Settled { now: 110 * S, ended: Ended::Unsettled }),
        ("pause", Event::Pause),
        ("resume-early", Event::Resume { now: 50 * S }),
        ("resume-late", Event::Resume { now: 1000 * S }),
    ];
    let order = ["load", "tick-early", "tick-due", "tick-late", "tick-retry", "ran", "ran-done", "passed", "unsettled", "pause", "resume-early", "resume-late"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the timer machine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Idle", "Armed", "Running", "Retry", "Paused", "Finished"],
        event_variants: &["Load", "Tick", "Settled", "Pause", "Resume"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";

/// One line per state, its outcomes in the order of the events. `Armed(100)`: waiting for second 100.
const TABLE: &[(&str, &[&str])] = &[
    ("idle", &["Armed(100) [Next(100), Wake(100)]", I, I, I, I, I, I, I, I, I, I, I]),
    ("armed", &[I, I, "Running(100) [Fire(100)]", "Running(100) [Fire(100, late)]", "Running(100) [Fire(100, late)]", I, I, I, I, "Paused(100)", I, I]),
    ("armed-no-catch-up", &[I, I, "Running(100) [Fire(100)]", "Done [Skip(100), Next(none), Finish(done)]", "Done [Skip(100), Next(none), Finish(done)]", I, I, I, I, "Paused(100)", I, I]),
    ("armed-every", &[I, I, "Running(100) [Fire(100)]", "Running(100) [Fire(100, late)]", "Running(100) [Fire(100, late)]", I, I, I, I, "Paused(100)", I, I]),
    ("running", &[I, I, I, I, I, "Armed(160) [Next(160), Wake(160)]", "Done [Next(none), Finish(done)]", "Armed(160) [Next(160), Wake(160)]", "Retry(100@410) [Wake(410)]", "Paused(100, running)", I, I]),
    ("running-once", &[I, I, I, I, I, "Done [Next(none), Finish(done)]", "Done [Next(none), Finish(done)]", "Done [Next(none), Finish(done)]", "Retry(100@410) [Wake(410)]", "Paused(100, running)", I, I]),
    ("retry", &[I, I, I, "Running(100) [Fire(100, late)]", "Running(100) [Fire(100, late)]", I, I, I, I, "Paused(100)", I, I]),
    ("paused", &[I, I, I, I, I, I, I, I, I, I, "Armed(100) [Next(100), Wake(100)]", "Armed(100) [Next(100), Wake(100)]"]),
    ("paused-every", &[I, I, I, I, I, I, I, I, I, I, "Armed(100) [Next(100), Wake(100)]", "Armed(1060) [Next(1060), Wake(1060)]"]),
    ("paused-running", &[I, I, I, I, I, "Paused(160) [Next(160)]", "Done [Next(none), Finish(done)]", "Paused(160) [Next(160)]", "Paused(100)", I, I, I]),
    ("done", &[I, I, I, I, I, I, I, I, I, I, I, I]),
    ("expired", &[I, I, I, I, I, I, I, I, I, I, I, I]),
];

// ---- OpenCode's scheduling, as stories ------------------------------------------------------------------------------------------------

fn effects(state: &mut State, event: Event) -> Vec<String> {
    step(state, event).iter().map(effect).collect()
}

#[test]
fn a_missed_slot_runs_once_late_and_the_phase_is_kept() {
    // "runs once after downtime, marked late, and keeps the phase": an interval of a minute, due at 100 s, found at 1000 s.
    let mut state = State::Idle;
    effects(&mut state, Event::Load { now: 10 * S, plan: every(None), due: Some(100 * S) });
    assert_eq!(effects(&mut state, Event::Tick { now: 1000 * S }), ["Fire(100, late)"]);
    // The run ends at 1000 s: the next slot is the first one of the original phase after it (100 + 16 * 60 = 1060), so the slots missed in between do not run in a burst.
    assert_eq!(effects(&mut state, Event::Settled { now: 1000 * S, ended: Ended::Ran { done: false } }), ["Next(1060)", "Wake(1060)"]);
}

#[test]
fn a_slot_that_only_comes_up_after_expires_never_runs() {
    let mut state = State::Idle;
    effects(&mut state, Event::Load { now: 10 * S, plan: every(Some(500 * S)), due: Some(100 * S) });
    assert_eq!(effects(&mut state, Event::Tick { now: 1000 * S }), ["Next(none)", "Finish(expired)"]);
    assert_eq!(label(&state), "Expired");
    // On time, before expiry, it runs; the last slot before expires finishes the automation.
    let mut state = State::Idle;
    effects(&mut state, Event::Load { now: 10 * S, plan: every(Some(150 * S)), due: Some(100 * S) });
    assert_eq!(effects(&mut state, Event::Tick { now: 100 * S }), ["Fire(100)"]);
    assert_eq!(effects(&mut state, Event::Settled { now: 101 * S, ended: Ended::Ran { done: false } }), ["Next(none)", "Finish(done)"], "the next slot (160) is after expires (150)");
}

#[test]
fn a_run_that_cannot_be_settled_waits_five_minutes_and_tries_the_same_slot() {
    let mut state = State::Idle;
    effects(&mut state, Event::Load { now: 10 * S, plan: every(None), due: Some(100 * S) });
    effects(&mut state, Event::Tick { now: 100 * S });
    assert_eq!(effects(&mut state, Event::Settled { now: 100 * S, ended: Ended::Unsettled }), ["Wake(400)"]);
    assert_eq!(effects(&mut state, Event::Tick { now: 399 * S }), Vec::<String>::new());
    assert_eq!(effects(&mut state, Event::Tick { now: 400 * S }), ["Fire(100, late)"]);
}

#[test]
fn resume_runs_a_missed_at_once_and_a_repeating_timer_at_its_next_slot() {
    let mut once_state = State::Paused { plan: once(true), due: 100 * S, running: false };
    assert_eq!(effects(&mut once_state, Event::Resume { now: 1000 * S }), ["Next(100)", "Wake(100)"], "its slot is kept: it runs, late, on the next tick");
    assert_eq!(effects(&mut once_state, Event::Tick { now: 1000 * S }), ["Fire(100, late)"]);
    let mut repeating = State::Paused { plan: every(None), due: 100 * S, running: false };
    assert_eq!(effects(&mut repeating, Event::Resume { now: 1000 * S }), ["Next(1060)", "Wake(1060)"]);
    // An expired automation is done on resume.
    let mut expired = State::Paused { plan: every(Some(500 * S)), due: 100 * S, running: false };
    assert_eq!(effects(&mut expired, Event::Resume { now: 1000 * S }), ["Next(none)", "Finish(expired)"]);
}

#[test]
fn a_late_slot_is_skipped_when_the_automation_does_not_catch_up() {
    let mut state = State::Idle;
    effects(&mut state, Event::Load { now: 10 * S, plan: Plan::Every { first: 100 * S, every: 60 * S, expires: None, catch_up: false }, due: Some(100 * S) });
    assert_eq!(effects(&mut state, Event::Tick { now: 1000 * S }), ["Skip(100)", "Next(1060)", "Wake(1060)"]);
    // A slot a few seconds late is not late (under a minute): it runs.
    assert_eq!(effects(&mut state, Event::Tick { now: 1070 * S }), ["Fire(1060)"]);
}
