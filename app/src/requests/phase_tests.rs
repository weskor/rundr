//! The poll health machine: every state against every event, and the counts that tell the story.

use super::phase::{Effect, Event, State, step};
use rundr_testkit::machine_table::{self, Spec, outcome};

fn label(s: &State) -> String {
    match s {
        State::Healthy => "Healthy".into(),
        State::Failing { failures, hard } => format!("Failing({failures}, {hard} hard)"),
        State::GivenUp => "GivenUp".into(),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Backoff { failures } => format!("Backoff({failures})"),
        Effect::GiveUp => "GiveUp".into(),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Healthy => "Healthy",
        State::Failing { .. } => "Failing",
        State::GivenUp => "GivenUp",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Landed => "Landed",
        Event::Soft => "Soft",
        Event::Hard => "Hard",
        Event::Refresh => "Refresh",
        Event::Elsewhere => "Elsewhere",
    }
}

#[test]
fn every_state_meets_every_event() {
    let states = vec![
        ("healthy", State::Healthy),
        ("failing-soft", State::Failing { failures: 2, hard: 0 }),
        ("failing-hard", State::Failing { failures: 3, hard: 3 }),
        ("one-hard-from-giving-up", State::Failing { failures: 7, hard: 7 }),
        ("given-up", State::GivenUp),
    ];
    let events = vec![("landed", Event::Landed), ("soft", Event::Soft), ("hard", Event::Hard), ("refresh", Event::Refresh), ("elsewhere", Event::Elsewhere)];
    let order = ["landed", "soft", "hard", "refresh", "elsewhere"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the poll health machine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Healthy", "Failing", "GivenUp"],
        event_variants: &["Landed", "Soft", "Hard", "Refresh", "Elsewhere"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";

/// One line per state, its outcomes in the order of the events.
const TABLE: &[(&str, &[&str])] = &[
    ("healthy", &[I, "Failing(1, 0 hard) [Backoff(1)]", "Failing(1, 1 hard) [Backoff(1)]", I, I]),
    ("failing-soft", &["Healthy", "Failing(3, 0 hard) [Backoff(3)]", "Failing(3, 1 hard) [Backoff(3)]", "Healthy", I]),
    ("failing-hard", &["Healthy", "Failing(4, 3 hard) [Backoff(4)]", "Failing(4, 4 hard) [Backoff(4)]", "Healthy", "Failing(3, 0 hard)"]),
    ("one-hard-from-giving-up", &["Healthy", "Failing(8, 7 hard) [Backoff(8)]", "GivenUp [Backoff(8), GiveUp]", "Healthy", "Failing(7, 0 hard)"]),
    ("given-up", &[I, I, I, "Healthy", "Healthy"]),
];
