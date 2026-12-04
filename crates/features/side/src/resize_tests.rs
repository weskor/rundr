//! The divider's gesture: every state against every event.

use super::*;
use rundr_testkit::machine_table::{self, Spec, matrix, outcome};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Dragging { .. } => "Dragging",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Down { .. } => "Down",
        Event::Move { .. } => "Move",
        Event::Up { .. } => "Up",
    }
}

fn run(mut s: State, e: Event) -> String {
    let describe = |s: &State| match s {
        State::Idle => "Idle".to_owned(),
        State::Dragging { from, was } => format!("Dragging(from {from}, was {was:?})"),
    };
    let before = describe(&s);
    let effects = step(&mut s, e);
    outcome(&before, &describe(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

#[test]
fn every_state_meets_every_event() {
    let events = ["press", "double press", "move", "release", "cancel"];
    let table = matrix(&events, &[
        ("idle", &["Dragging(from 700, was Some(640.0))", "Idle [Reset]", "ignored", "ignored", "ignored"]),
        ("dragging", &["ignored", "ignored", "Dragging(from 700, was Some(640.0)) [Size(730.0)]", "Idle", "Idle [Restore(Some(640.0))]"]),
    ]);
    machine_table::check(Spec {
        what: "the divider between the terminals and the panel",
        states: vec![("idle", State::Idle), ("dragging", State::Dragging { from: 700.0, was: Some(640.0) })],
        events: vec![
            ("press", Event::Down { size: 700.0, stored: Some(640.0), clicks: 1 }),
            ("double press", Event::Down { size: 700.0, stored: Some(640.0), clicks: 2 }),
            ("move", Event::Move { by: 30.0 }),
            ("release", Event::Up { cancelled: false }),
            ("cancel", Event::Up { cancelled: true }),
        ],
        state_variant,
        event_variant,
        state_variants: &["Idle", "Dragging"],
        event_variants: &["Down", "Move", "Up"],
        run,
        table: &table,
    });
}
