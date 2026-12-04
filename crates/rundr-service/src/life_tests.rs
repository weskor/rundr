//! The engine's own life: every phase against every event.

use crate::life::{Effect, Event, Exit, Phase, step};
use rundr_testkit::machine_table::{self, Spec, outcome};

fn label(p: &Phase) -> String {
    match p {
        Phase::Running => "Running".into(),
        Phase::Draining { handover: false, .. } => "Draining(stop)".into(),
        Phase::Draining { handover: true, .. } => "Draining(handover)".into(),
        Phase::Done(e) => format!("Done({e:?})"),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Release => "Release".into(),
        Effect::Said(_) => "Said".into(),
        Effect::Wake(t) => format!("Wake({t})"),
    }
}

fn run(mut phase: Phase, event: Event) -> String {
    let before = label(&phase);
    let effects = step(&mut phase, event);
    outcome(&before, &label(&phase), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(p: &Phase) -> &'static str {
    match p {
        Phase::Running => "Running",
        Phase::Draining { .. } => "Draining",
        Phase::Done(_) => "Done",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::StopAsked { .. } => "StopAsked",
        Event::Tick { .. } => "Tick",
        Event::LeaseLost => "LeaseLost",
    }
}

#[test]
fn every_state_meets_every_event() {
    let states = vec![
        ("running", Phase::Running),
        ("draining-stop", Phase::Draining { since: 1000, handover: false }),
        ("draining-handover", Phase::Draining { since: 1000, handover: true }),
        ("done", Phase::Done(Exit::Stopped)),
    ];
    let events = vec![
        ("stop-asked", Event::StopAsked { now: 1000, handover: false }),
        ("handover-asked", Event::StopAsked { now: 1000, handover: true }),
        ("tick-idle", Event::Tick { now: 1500, in_flight: 0 }),
        ("tick-busy", Event::Tick { now: 1500, in_flight: 2 }),
        ("tick-late-busy", Event::Tick { now: 10_000, in_flight: 2 }),
        ("lease-lost", Event::LeaseLost),
    ];
    let order = ["stop-asked", "handover-asked", "tick-idle", "tick-busy", "tick-late-busy", "lease-lost"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the engine's life",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Running", "Draining", "Done"],
        event_variants: &["StopAsked", "Tick", "LeaseLost"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";

/// A stop waits 3 s for what is in flight and a handover 120 s; then the lease is released either way, and what is still in flight is the journal's. Losing the lease releases nothing.
const TABLE: &[(&str, &[&str])] = &[
    ("running", &["Draining(stop) [Said, Wake(4000)]", "Draining(handover) [Said, Wake(121000)]", I, I, I, "Done(LeaseLost) [Said]"]),
    ("draining-stop", &[I, "Draining(handover)", "Done(Stopped) [Release, Said]", "Draining(stop) [Wake(4000)]", "Done(Stopped) [Release, Said]", "Done(LeaseLost) [Said]"]),
    ("draining-handover", &[I, I, "Done(Handover) [Release, Said]", "Draining(handover) [Wake(121000)]", "Draining(handover) [Wake(121000)]", "Done(LeaseLost) [Said]"]),
    ("done", &[I, I, I, I, I, I]),
];

#[test]
fn a_draining_engine_takes_no_new_run() {
    assert!(Phase::Running.takes_runs());
    assert!(!Phase::Draining { since: 0, handover: true }.takes_runs());
    assert!(!Phase::Done(Exit::Handover).takes_runs());
}
