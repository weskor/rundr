//! When a pass over the disk begins: every state against every event.

use super::*;
use crate::machine_table::{self, IGNORED, Spec, outcome};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Idle { .. } => "Idle",
        State::Due { .. } => "Due",
        State::Running { .. } => "Running",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Soon => "Soon",
        Event::Turn { .. } => "Turn",
        Event::Landed => "Landed",
    }
}

fn show(s: &State) -> String {
    match s {
        State::Idle { last } => format!("Idle({last})"),
        State::Due { last } => format!("Due({last})"),
        State::Running { last, again: false } => format!("Running({last})"),
        State::Running { last, again: true } => format!("Running({last}, once more)"),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

#[rustfmt::skip]
const TABLE: &[(&str, &str, &str)] = &[
    ("idle, long ago", "soon", "Due(0)"),
    ("idle, long ago", "turn at 10", "Running(10) [Look, WakeIn(2.0)]"),
    ("idle, long ago", "landed", IGNORED),
    ("idle, just looked", "soon", "Due(9.5)"),
    ("idle, just looked", "turn at 10", "Idle(9.5) [WakeIn(1.5)]"),
    ("idle, just looked", "landed", IGNORED),
    ("due", "soon", IGNORED),
    ("due", "turn at 10", "Running(10) [Look, WakeIn(2.0)]"),
    ("due", "landed", IGNORED),
    ("running", "soon", "Running(9.5, once more)"),
    ("running", "turn at 10", IGNORED),
    ("running", "landed", "Idle(9.5)"),
    ("running, once more", "soon", IGNORED),
    ("running, once more", "turn at 10", IGNORED),
    ("running, once more", "landed", "Due(9.5)"),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "the Files pane's pass over the disk",
        states: vec![
            ("idle, long ago", State::Idle { last: 0.0 }),
            ("idle, just looked", State::Idle { last: 9.5 }),
            ("due", State::Due { last: 9.5 }),
            ("running", State::Running { last: 9.5, again: false }),
            ("running, once more", State::Running { last: 9.5, again: true }),
        ],
        events: vec![("soon", Event::Soon), ("turn at 10", Event::Turn { now: 10.0 }), ("landed", Event::Landed)],
        state_variant,
        event_variant,
        state_variants: &["Idle", "Due", "Running"],
        event_variants: &["Soon", "Turn", "Landed"],
        run,
        table: TABLE,
    });
}

#[test]
fn an_idle_pane_asks_for_one_wake_at_the_next_pass_and_nothing_else() {
    // The window kept drawing while idle because a clock asked for frames on every tick: here a turn that is too early sets one wake for the rest of the wait and
    // changes nothing, and a pass out asks for nothing at all.
    let mut s = State::Idle { last: 10.0 };
    for now in [10.2, 10.4, 11.9] {
        let asked = step(&mut s, Event::Turn { now });
        assert_eq!(s, State::Idle { last: 10.0 });
        assert!(matches!(asked.as_slice(), [Effect::WakeIn(secs)] if *secs <= POLL), "{asked:?}");
    }
    let asked = step(&mut s, Event::Turn { now: 12.0 });
    assert_eq!(asked, [Effect::Look, Effect::WakeIn(POLL)]);
    assert!(step(&mut s, Event::Turn { now: 12.5 }).is_empty(), "a pass is out: its landing is the next thing");
}

#[test]
fn a_look_asked_for_during_a_pass_follows_it_once() {
    let mut s = State::Running { last: 1.0, again: false };
    step(&mut s, Event::Soon);
    step(&mut s, Event::Soon);
    step(&mut s, Event::Landed);
    assert_eq!(s, State::Due { last: 1.0 });
    assert_eq!(step(&mut s, Event::Turn { now: 1.1 }), [Effect::Look, Effect::WakeIn(POLL)]);
    step(&mut s, Event::Landed);
    assert_eq!(s, State::Idle { last: 1.1 });
}
