//! The look at the working tree: every state against every event, then the story the flag let go wrong.

use super::*;
use rundr_testkit::machine_table::{self, Spec, outcome};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Looking { .. } => "Looking",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Ask { .. } => "Ask",
        Event::Answered { .. } => "Answered",
        Event::Moved { .. } => "Moved",
    }
}

fn describe(s: &State) -> String {
    match s {
        State::Idle => "Idle".into(),
        State::Looking { load_id } => format!("Looking({load_id})"),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = describe(&s);
    let effects = step(&mut s, e);
    outcome(&before, &describe(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

const EVENTS: [&str; 5] = ["ask for load 8", "answered for load 7", "answered for load 6", "load moved to 8", "load is 7"];

#[rustfmt::skip]
const ROWS: &[(&str, &[&str])] = &[
    ("idle", &["Looking(8) [Look]", "ignored", "ignored", "ignored", "ignored"]),
    ("looking for load 7", &["ignored", "Idle", "ignored", "Idle", "ignored"]),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "the look at the working tree",
        states: vec![("idle", State::Idle), ("looking for load 7", State::Looking { load_id: 7 })],
        events: vec![
            ("ask for load 8", Event::Ask { load_id: 8 }),
            ("answered for load 7", Event::Answered { load_id: 7 }),
            ("answered for load 6", Event::Answered { load_id: 6 }),
            ("load moved to 8", Event::Moved { load_id: 8 }),
            ("load is 7", Event::Moved { load_id: 7 }),
        ],
        state_variant,
        event_variant,
        state_variants: &["Idle", "Looking"],
        event_variants: &["Ask", "Answered", "Moved"],
        run,
        table: &machine_table::matrix(&EVENTS, ROWS),
    });
}

#[test]
fn a_look_for_a_load_that_a_refresh_replaced_is_let_go_of_and_the_next_one_is_asked_for() {
    // The refresh took another range: the look's answer is dropped (it is for the load before), and the flag used to say a look was out for good.
    let mut s = State::Idle;
    step(&mut s, Event::Ask { load_id: 3 });
    assert!(s.looking());
    step(&mut s, Event::Moved { load_id: 4 });
    assert!(!s.looking());
    assert_eq!(step(&mut s, Event::Ask { load_id: 4 }), [Effect::Look]);
}
