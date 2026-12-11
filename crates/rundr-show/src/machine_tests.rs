//! A terminal's content: every state against every event.

use std::collections::BTreeMap;

use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};
use serde_json::json;

use crate::answer::{Answer, Did, Given};
use crate::machine::{Effect, Event, Refusal, Shown, State, step};
use crate::spec::check_value;

fn shown(seq: u64) -> Shown {
    let spec = check_value(json!({ "root": "go", "elements": { "go": { "type": "Button", "props": { "label": "Go" } } } })).expect("a Button passes");
    Shown { seq, at: 1_000, spec }
}

fn answer(value: &str) -> Answer {
    Answer { element: "go".into(), event: Did::Press, value: Given::One(value.into()), values: BTreeMap::new() }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Changed => "Changed".into(),
        Effect::Refused(Refusal::Nothing) => "Refused nothing".into(),
        Effect::Refused(Refusal::Replaced) => "Refused replaced".into(),
        Effect::Refused(Refusal::Answered) => "Refused answered".into(),
        Effect::Refused(Refusal::Ended) => "Refused ended".into(),
        Effect::Refused(Refusal::Invalid(_)) => "Refused invalid".into(),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

/// A state as a row says it: its word, and for a showing its number, so that "replaced by a new one" is not "stayed".
fn label(state: &State) -> String {
    match state.shown() {
        Some(shown) => format!("{} {}", state.word(), shown.seq),
        None => state.word().to_owned(),
    }
}

fn state_variant(s: &State) -> &'static str {
    s.word()
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Show(_) => "Show",
        Event::Answer { .. } => "Answer",
        Event::Clear => "Clear",
        Event::Gone => "Gone",
    }
}

const I: &str = IGNORED;
const ORDER: [&str; 6] = ["show", "answer", "answer-old", "answer-bad", "clear", "gone"];

#[rustfmt::skip]
const TABLE: &[(&str, &[&str])] = &[
    //               show                 answer                           answer-old                       answer-bad                      clear              gone
    ("empty",      &["shown 2 [Changed]", "empty [Refused nothing]",       "empty [Refused nothing]",       "empty [Refused nothing]",      I,                 I]),
    ("shown",      &["shown 2 [Changed]", "answered 1 [Changed]",          "shown 1 [Refused replaced]",    "shown 1 [Refused invalid]",    "empty [Changed]", "ended 1 [Changed]"]),
    ("answered",   &["shown 2 [Changed]", "answered 1 [Refused answered]", "answered 1 [Refused answered]", "answered 1 [Refused answered]", "empty [Changed]", "ended 1 [Changed]"]),
    ("ended",      &["shown 2 [Changed]", "ended 1 [Refused ended]",       "ended 1 [Refused ended]",       "ended 1 [Refused ended]",      "empty [Changed]", I]),
    ("ended-said", &["shown 2 [Changed]", "ended 1 [Refused ended]",       "ended 1 [Refused ended]",       "ended 1 [Refused ended]",      "empty [Changed]", I]),
];

#[test]
fn every_state_meets_every_event() {
    let states = vec![
        ("empty", State::Empty),
        ("shown", State::Shown(shown(1))),
        ("answered", State::Answered(shown(1), answer("go"))),
        ("ended", State::Ended(shown(1), None)),
        ("ended-said", State::Ended(shown(1), Some(answer("go")))),
    ];
    let events = vec![
        ("show", Event::Show(shown(2))),
        ("answer", Event::Answer { seq: 1, answer: answer("go") }),
        ("answer-old", Event::Answer { seq: 0, answer: answer("go") }),
        ("answer-bad", Event::Answer { seq: 1, answer: answer("something else") }),
        ("clear", Event::Clear),
        ("gone", Event::Gone),
    ];
    let table = machine_table::matrix(&ORDER, TABLE);
    machine_table::check(Spec {
        what: "a terminal's content in the Agent panel",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["empty", "shown", "answered", "ended"],
        event_variants: &["Show", "Answer", "Clear", "Gone"],
        run,
        table: &table,
    });
}

/// An ended terminal keeps the answer it had, so the one who waits for it still reads it.
#[test]
fn an_answer_given_before_the_terminal_ended_is_kept() {
    let mut state = State::Answered(shown(1), answer("go"));
    step(&mut state, Event::Gone);
    assert_eq!(state.answer(), Some(&answer("go")));
}
