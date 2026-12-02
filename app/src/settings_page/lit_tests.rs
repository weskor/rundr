//! The wash's transitions: every state against every event.

use super::*;
use crate::machine_table::{self, IGNORED, Spec, outcome};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Pending(_) => "Pending",
        State::On { .. } => "On",
        State::Fading { .. } => "Fading",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Ask(_) => "Ask",
        Event::Tick { .. } => "Tick",
        Event::Leave => "Leave",
    }
}

fn show(s: &State) -> String {
    match s {
        State::Idle => "Idle".to_owned(),
        State::Pending(k) => format!("Pending({k})"),
        State::On { key, since } => format!("On({key} since {since})"),
        State::Fading { key, since, alpha } => format!("Fading({key} since {since}, {alpha:.2})"),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::WakeAfter(d) => format!("WakeAfter {}ms", d.as_millis()),
        Effect::Redraw => "Redraw".to_owned(),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effects.iter().map(effect).collect::<Vec<_>>())
}

#[rustfmt::skip]
const TABLE: &[(&str, &str, &str)] = &[
    ("idle", "ask", "Pending(b)"),
    ("idle", "tick, page open", IGNORED),
    ("idle", "tick, page closed", IGNORED),
    ("idle", "leave", IGNORED),
    ("pending", "ask", "Pending(b)"),
    ("pending", "tick, page open", "On(a since 10) [WakeAfter 50ms, Redraw]"),
    ("pending", "tick, page closed", "Idle"),
    ("pending", "leave", "Idle"),
    ("lit, just now", "ask", "Pending(b)"),
    ("lit, just now", "tick, page open", "On(a since 9.96875) [WakeAfter 18ms]"),
    ("lit, just now", "tick, page closed", "On(a since 9.96875) [WakeAfter 18ms]"),
    ("lit, just now", "leave", "Idle"),
    ("lit, long enough", "ask", "Pending(b)"),
    ("lit, long enough", "tick, page open", "Fading(a since 10, 1.00) [WakeAfter 16ms, Redraw]"),
    ("lit, long enough", "tick, page closed", "Fading(a since 10, 1.00) [WakeAfter 16ms, Redraw]"),
    ("lit, long enough", "leave", "Idle"),
    ("fading, half way", "ask", "Pending(b)"),
    ("fading, half way", "tick, page open", "Fading(a since 9.1, 0.25) [WakeAfter 16ms, Redraw]"),
    ("fading, half way", "tick, page closed", "Fading(a since 9.1, 0.25) [WakeAfter 16ms, Redraw]"),
    ("fading, half way", "leave", "Idle"),
    ("fading, done", "ask", "Pending(b)"),
    ("fading, done", "tick, page open", "Idle [Redraw]"),
    ("fading, done", "tick, page closed", "Idle [Redraw]"),
    ("fading, done", "leave", "Idle"),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "the revealed row's wash",
        states: vec![
            ("idle", State::Idle),
            ("pending", State::Pending("a".to_owned())),
            ("lit, just now", State::On { key: "a".to_owned(), since: 9.96875 }),
            ("lit, long enough", State::On { key: "a".to_owned(), since: 9.0 }),
            ("fading, half way", State::Fading { key: "a".to_owned(), since: 9.1, alpha: 0.5 }),
            ("fading, done", State::Fading { key: "a".to_owned(), since: 7.0, alpha: 0.1 }),
        ],
        events: vec![
            ("ask", Event::Ask("b".to_owned())),
            ("tick, page open", Event::Tick { now: 10.0, open: true }),
            ("tick, page closed", Event::Tick { now: 10.0, open: false }),
            ("leave", Event::Leave),
        ],
        state_variant,
        event_variant,
        state_variants: &["Idle", "Pending", "On", "Fading"],
        event_variants: &["Ask", "Tick", "Leave"],
        run,
        table: TABLE,
    });
}

#[test]
fn a_wash_asked_for_and_never_shown_is_gone_when_the_page_closes() {
    // Asked for, the page closed before the next turn: nothing is lit, nothing is kept, no wake is asked for.
    let mut s = State::Pending("a".to_owned());
    step(&mut s, Event::Leave);
    assert_eq!(s, State::Idle);
    assert!(step(&mut s, Event::Tick { now: 1.0, open: true }).is_empty());
}
