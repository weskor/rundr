//! Whether what a view shows is what the disk has: every state against every event, then what a person sees of them.

use super::*;
use crate::machine_table::{self, Spec, outcome};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Fresh { .. } => "Fresh",
        State::Behind => "Behind",
        State::Reloading => "Reloading",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Saw { .. } => "Saw",
        Event::Disagree => "Disagree",
        Event::Wanted { .. } => "Wanted",
        Event::Shown { .. } => "Shown",
    }
}

fn describe(s: &State) -> String {
    match s {
        State::Fresh { shown: None } => "Fresh(none)".into(),
        State::Fresh { shown: Some(print) } => format!("Fresh({print})"),
        State::Behind => "Behind".into(),
        State::Reloading => "Reloading".into(),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = describe(&s);
    let effects = step(&mut s, e);
    outcome(&before, &describe(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

const EVENTS: [&str; 7] = ["saw 1", "saw 2", "disagree", "wanted", "wanted while blocked", "shown 2", "shown none"];

#[rustfmt::skip]
const ROWS: &[(&str, &[&str])] = &[
    ("fresh, no look yet", &["Fresh(1)", "Fresh(2)", "Behind", "ignored", "ignored", "Fresh(2)", "ignored"]),
    ("fresh at 1", &["ignored", "Behind", "Behind", "ignored", "ignored", "Fresh(2)", "Fresh(none)"]),
    ("behind", &["ignored", "ignored", "ignored", "Reloading [Reload]", "ignored", "Fresh(2)", "Fresh(none)"]),
    ("reloading", &["ignored", "ignored", "ignored", "ignored", "ignored", "Fresh(2)", "Fresh(none)"]),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "whether the shown uncommitted changes are the disk's",
        states: vec![("fresh, no look yet", State::Fresh { shown: None }), ("fresh at 1", State::Fresh { shown: Some(1) }), ("behind", State::Behind), ("reloading", State::Reloading)],
        events: vec![
            ("saw 1", Event::Saw { print: 1 }),
            ("saw 2", Event::Saw { print: 2 }),
            ("disagree", Event::Disagree),
            ("wanted", Event::Wanted { blocked: false }),
            ("wanted while blocked", Event::Wanted { blocked: true }),
            ("shown 2", Event::Shown { print: Some(2) }),
            ("shown none", Event::Shown { print: None }),
        ],
        state_variant,
        event_variant,
        state_variants: &["Fresh", "Behind", "Reloading"],
        event_variants: &["Saw", "Disagree", "Wanted", "Shown"],
        run,
        table: &machine_table::matrix(&EVENTS, ROWS),
    });
}

#[test]
fn a_reload_waits_while_something_is_open_and_goes_ahead_once_it_is_not_and_only_one_at_a_time() {
    let mut s = State::Fresh { shown: Some(1) };
    step(&mut s, Event::Saw { print: 2 });
    assert!(s.behind());
    assert!(step(&mut s, Event::Wanted { blocked: true }).is_empty(), "a composer is open: the reload waits");
    assert!(s.behind());
    assert_eq!(step(&mut s, Event::Wanted { blocked: false }), [Effect::Reload]);
    assert!(step(&mut s, Event::Wanted { blocked: false }).is_empty(), "one reload at a time");
}

#[test]
fn a_look_while_a_reload_is_out_says_nothing_the_reload_has_the_fingerprint_it_took() {
    let mut s = State::Fresh { shown: Some(1) };
    step(&mut s, Event::Disagree);
    step(&mut s, Event::Wanted { blocked: false });
    step(&mut s, Event::Saw { print: 5 });
    assert_eq!(s, State::Reloading);
    step(&mut s, Event::Shown { print: Some(4) });
    assert_eq!(s, State::Fresh { shown: Some(4) }, "the next look says whether 5 is another change");
    step(&mut s, Event::Saw { print: 5 });
    assert!(s.behind());
}
