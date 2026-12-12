//! One wait for an answer: every state against every event.

use std::collections::BTreeMap;

use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};

use crate::answer::{Answer, Did, Given};
use crate::panels::Wait;
use crate::waiting::{Effect, Event, Outcome, State, step};

fn answer() -> Answer {
    Answer { element: "go".into(), event: Did::Press, value: Given::One("fix".into()), values: BTreeMap::new() }
}

fn effect(e: &Effect) -> String {
    let Effect::Finish(o) = e;
    match o {
        Outcome::Answered(_) => "Answered",
        Outcome::NoAnswerYet { showing: None } => "NoAnswerYet",
        Outcome::NoAnswerYet { showing: Some(1) } => "NoAnswerYet 1",
        Outcome::NoAnswerYet { showing: Some(_) } => "NoAnswerYet of another",
        Outcome::Nothing => "Nothing",
        Outcome::Cleared => "Cleared",
        Outcome::Ended => "Ended",
        Outcome::Replaced => "Replaced",
        Outcome::NotHeard { showing: None } => "NotHeard",
        Outcome::NotHeard { showing: Some(1) } => "NotHeard 1",
        Outcome::NotHeard { showing: Some(_) } => "NotHeard of another",
    }
    .to_owned()
}

/// A state as a row says it: its word, and for a wait its showing, so that "waits for another one" is not "stayed".
fn label(state: &State) -> String {
    match state {
        State::Waiting { seq } => format!("waiting {seq}"),
        other => other.word().to_owned(),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Locating => "Locating",
        State::Waiting { .. } => "Waiting",
        State::Done => "Done",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Saw(_) => "Saw",
        Event::TimedOut => "TimedOut",
        Event::TimedOutUnheard => "TimedOutUnheard",
    }
}

const I: &str = IGNORED;
const ORDER: [&str; 8] = ["nothing", "pending", "pending-newer", "answered", "answered-newer", "ended", "timeout", "timeout-unheard"];

#[rustfmt::skip]
const TABLE: &[(&str, &[&str])] = &[
    //                nothing           pending         pending-newer        answered              answered-newer        ended            timeout                 timeout-unheard
    ("locating",   &["done [Nothing]", "waiting 1",    "waiting 2",         "done [Answered]",    "done [Answered]",    "done [Ended]",  "done [NoAnswerYet]",   "done [NotHeard]"]),
    ("waiting",    &["done [Cleared]", I,              "done [Replaced]",   "done [Answered]",    "done [Replaced]",    "done [Ended]",  "done [NoAnswerYet 1]", "done [NotHeard 1]"]),
    ("done",       &[I,                I,              I,                   I,                    I,                    I,               I,                      I]),
];

#[test]
fn every_state_meets_every_event() {
    let states = vec![("locating", State::Locating), ("waiting", State::for_showing(1)), ("done", State::Done)];
    let events = vec![
        ("nothing", Event::Saw(Wait::Nothing)),
        ("pending", Event::Saw(Wait::Pending { seq: 1 })),
        ("pending-newer", Event::Saw(Wait::Pending { seq: 2 })),
        ("answered", Event::Saw(Wait::Answered { seq: 1, answer: answer() })),
        ("answered-newer", Event::Saw(Wait::Answered { seq: 2, answer: answer() })),
        ("ended", Event::Saw(Wait::Ended)),
        ("timeout", Event::TimedOut),
        ("timeout-unheard", Event::TimedOutUnheard),
    ];
    let table = machine_table::matrix(&ORDER, TABLE);
    machine_table::check(Spec {
        what: "one `rundr show --wait`",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Locating", "Waiting", "Done"],
        event_variants: &["Saw", "TimedOut", "TimedOutUnheard"],
        run,
        table: &table,
    });
}
