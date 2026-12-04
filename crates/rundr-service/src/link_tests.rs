//! The link to the core: every state against every event.

use crate::link::{Effect, Event, State, step};
use rundr_testkit::machine_table::{self, Spec, outcome};

fn label(s: &State) -> String {
    match s {
        State::Away { failures, next, .. } => format!("Away(f{failures}, next {next})"),
        State::Connecting { failures, .. } => format!("Connecting(f{failures})"),
        State::Up { id, .. } => format!("Up({id})"),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Connect => "Connect".into(),
        Effect::Wake(t) => format!("Wake({t})"),
        Effect::Said(_) => "Said".into(),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Away { .. } => "Away",
        State::Connecting { .. } => "Connecting",
        State::Up { .. } => "Up",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Tick { .. } => "Tick",
        Event::Connected { .. } => "Connected",
        Event::Lost { .. } => "Lost",
    }
}

#[test]
fn every_state_meets_every_event() {
    let away = |failures| State::Away { why: "waiting".into(), since: 0, failures, next: 1000 };
    let states = vec![("away", away(0)), ("away-failed", away(2)), ("connecting", State::Connecting { since: 1000, failures: 1 }), ("up", State::Up { id: "c1".into(), version: "0.1.22".into(), since: 1000 })];
    let events = vec![
        ("tick-listening", Event::Tick { now: 2000, listening: Some(true) }),
        ("tick-nothing-listens", Event::Tick { now: 2000, listening: Some(false) }),
        ("tick-cannot-tell", Event::Tick { now: 2000, listening: None }),
        ("tick-early", Event::Tick { now: 500, listening: Some(true) }),
        ("connected", Event::Connected { now: 2000, core: Ok(("c1".into(), "0.1.22".into())) }),
        ("connect-failed", Event::Connected { now: 2000, core: Err("no".into()) }),
        ("lost", Event::Lost { now: 2000, why: "gone".into() }),
    ];
    let order = ["tick-listening", "tick-nothing-listens", "tick-cannot-tell", "tick-early", "connected", "connect-failed", "lost"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the link to the core",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Away", "Connecting", "Up"],
        event_variants: &["Tick", "Connected", "Lost"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";

/// One line per state, its outcomes in the order of the events. A core that nothing listens for is waited for with a growing wait (2 s, doubling to 30 s) and **never started**: the only way to
/// `Connect` is a probe that says something listens (or cannot tell).
const TABLE: &[(&str, &[&str])] = &[
    ("away", &["Connecting(f0) [Connect]", "Away(f1, next 4000) [Wake(4000)]", "Connecting(f0) [Connect]", I, I, I, I]),
    ("away-failed", &["Connecting(f2) [Connect]", "Away(f3, next 10000) [Wake(10000)]", "Connecting(f2) [Connect]", I, I, I, I]),
    ("connecting", &[I, I, I, I, "Up(c1) [Said]", "Away(f2, next 6000) [Said, Wake(6000)]", "Away(f2, next 6000) [Wake(6000)]"]),
    ("up", &[I, I, I, I, I, I, "Away(f0, next 4000) [Said, Wake(4000)]"]),
];

#[test]
fn the_wait_for_a_core_that_is_not_there_grows_to_its_cap_and_a_core_that_comes_is_connected_to_at_once() {
    let mut state = State::start(0);
    let mut now = 0;
    let mut waits = Vec::new();
    for _ in 0..8 {
        let before = now;
        step(&mut state, Event::Tick { now, listening: Some(false) });
        now = state.wake().expect("it looks again");
        waits.push((now - before) / 1000);
    }
    assert_eq!(waits, [2, 4, 8, 16, 30, 30, 30, 30], "2 s doubling to a cap of 30 s");
    assert!(!state.is_up());
    // The core starts: the next look finds it and connects, whatever the wait was.
    let effects = step(&mut state, Event::Tick { now, listening: Some(true) });
    assert_eq!(effects, [Effect::Connect]);
}
