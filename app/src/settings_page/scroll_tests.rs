//! The page's owed scroll: every state against every event.

use super::*;
use crate::machine_table::{self, IGNORED, Spec, outcome};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::None => "None",
        State::To(_) => "To",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::To(_) => "To",
        Event::Laid(_) => "Laid",
        Event::Leave => "Leave",
    }
}

fn show(s: &State) -> String {
    match s {
        State::None => "None".to_owned(),
        State::To(k) => format!("To({k})"),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effects.iter().map(|Effect::Center(k)| format!("Center {k}")).collect::<Vec<_>>())
}

const TABLE: &[(&str, &str, &str)] = &[
    ("none", "to b", "To(b)"),
    ("none", "laid a", IGNORED),
    ("none", "laid b", IGNORED),
    ("none", "leave", IGNORED),
    ("to a", "to b", "To(b)"),
    ("to a", "laid a", "None [Center a]"),
    ("to a", "laid b", IGNORED),
    ("to a", "leave", "None"),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "the Settings page's owed scroll",
        states: vec![("none", State::None), ("to a", State::To("a".to_owned()))],
        events: vec![("to b", Event::To("b".to_owned())), ("laid a", Event::Laid("a".to_owned())), ("laid b", Event::Laid("b".to_owned())), ("leave", Event::Leave)],
        state_variant,
        event_variant,
        state_variants: &["None", "To"],
        event_variants: &["To", "Laid", "Leave"],
        run,
        table: TABLE,
    });
}

#[test]
fn a_scroll_is_made_once_however_often_the_row_is_laid_out() {
    // The page reports the key on every frame it is laid out: only the first is a scroll, or the reader could never scroll away.
    let mut s = State::To("a".to_owned());
    assert_eq!(step(&mut s, Event::Laid("a".to_owned())), [Effect::Center("a".to_owned())]);
    assert!(step(&mut s, Event::Laid("a".to_owned())).is_empty());
}
