//! Starting the engine: every state against every event.

use super::start::{Effect, Event, State, step};
use rundr_testkit::machine_table::{self, Spec, outcome};

fn label(s: &State) -> String {
    match s {
        State::Idle => "Idle".into(),
        State::Starting => "Starting".into(),
        State::Failed { why } => format!("Failed({why})"),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Begin => "Begin".into(),
        Effect::Toast(_) => "Toast".into(),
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
        State::Starting => "Starting",
        State::Failed { .. } => "Failed",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Ask { .. } => "Ask",
        Event::Answered(_) => "Answered",
    }
}

#[test]
fn every_state_meets_every_event() {
    let states = vec![("idle", State::Idle), ("starting", State::Starting), ("failed", State::Failed { why: "no core".into() })];
    let events = vec![("ask-needed", Event::Ask { needed: true }), ("ask-running", Event::Ask { needed: false }), ("answered-ok", Event::Answered(Ok("started".into()))), ("answered-err", Event::Answered(Err("no core".into())))];
    let order = ["ask-needed", "ask-running", "answered-ok", "answered-err"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "starting the automation engine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Idle", "Starting", "Failed"],
        event_variants: &["Ask", "Answered"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";

/// One ask at a time; a failure says why once; an engine that runs again forgets it.
const TABLE: &[(&str, &[&str])] = &[
    ("idle", &["Starting [Begin]", I, I, I]),
    ("starting", &[I, I, "Idle", "Failed(no core) [Toast]"]),
    ("failed", &["Starting [Begin]", "Idle", I, I]),
];
