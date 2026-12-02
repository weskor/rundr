//! The popover's transitions: every state against every event.

use super::*;
use crate::machine_table::{self, Spec, outcome};

fn open(space: &str) -> State {
    State::Open { space: space.to_owned() }
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Closed => "Closed",
        State::Open { .. } => "Open",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Open { .. } => "Open",
        Event::Close => "Close",
        Event::Seen { .. } => "Seen",
    }
}

fn show(s: &State) -> String {
    match s {
        State::Closed => "Closed".to_owned(),
        State::Open { space } => format!("Open({space})"),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

const TABLE: &[(&str, &str, &str)] = &[
    ("closed", "open for sp1", "Open(sp1) [Redraw]"),
    ("closed", "open for sp2", "Open(sp2) [Redraw]"),
    ("closed", "close", "ignored"),
    ("closed", "seen: sp1 in front with notices", "ignored"),
    ("closed", "seen: sp1 in front, none left", "ignored"),
    ("closed", "seen: sp2 in front", "ignored"),
    ("closed", "seen: no view in front", "ignored"),
    ("open for sp1", "open for sp1", "ignored"),
    ("open for sp1", "open for sp2", "Open(sp2) [Redraw]"),
    ("open for sp1", "close", "Closed [Redraw]"),
    ("open for sp1", "seen: sp1 in front with notices", "ignored"),
    ("open for sp1", "seen: sp1 in front, none left", "Closed [Redraw]"),
    ("open for sp1", "seen: sp2 in front", "Closed [Redraw]"),
    ("open for sp1", "seen: no view in front", "Closed [Redraw]"),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "the notices popover",
        states: vec![("closed", State::Closed), ("open for sp1", open("sp1"))],
        events: vec![
            ("open for sp1", Event::Open { space: "sp1".to_owned() }),
            ("open for sp2", Event::Open { space: "sp2".to_owned() }),
            ("close", Event::Close),
            ("seen: sp1 in front with notices", Event::Seen { front: Some("sp1".to_owned()), any: true }),
            ("seen: sp1 in front, none left", Event::Seen { front: Some("sp1".to_owned()), any: false }),
            ("seen: sp2 in front", Event::Seen { front: Some("sp2".to_owned()), any: true }),
            ("seen: no view in front", Event::Seen { front: None, any: false }),
        ],
        state_variant,
        event_variant,
        state_variants: &["Closed", "Open"],
        event_variants: &["Open", "Close", "Seen"],
        run,
        table: TABLE,
    });
}

#[test]
fn a_popover_whose_notices_are_gone_does_not_come_back_with_the_next_one() {
    // The flag stayed up with nothing to show, and opened the popover by itself when a notice returned.
    let mut s = open("sp1");
    step(&mut s, Event::Seen { front: Some("sp1".to_owned()), any: false });
    step(&mut s, Event::Seen { front: Some("sp1".to_owned()), any: true });
    assert_eq!(s, State::Closed);
}
