//! Which model a run will use: every state against every event, then the stories the flag beside the state let go wrong.

use super::*;
use crate::machine_table::{self, Spec, outcome};
use rundr_explain::generator::llm::Reason;
use rundr_explain::model::Cli;

fn a() -> Key {
    (ExplainCli::Auto, String::new())
}

fn b() -> Key {
    (ExplainCli::Omp, "x".to_owned())
}

fn plan() -> Plan {
    Plan { cli: Cli::Omp, model: Some("anthropic/claude-sonnet-5-5".into()), thinking: None, auto: true, notes: Vec::new() }
}

fn error() -> ModelCliError {
    ModelCliError { reason: Reason::NotFound, detail: "omp is not on PATH".into(), cli: Cli::Omp, provider: None, model: None, fix: None }
}

fn ready() -> Shown {
    Shown::Ready(plan())
}

fn failed() -> Shown {
    Shown::Failed(error())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Loading { .. } => "Loading",
        State::Redo { .. } => "Redo",
        State::Found { .. } => "Found",
        State::Stale { .. } => "Stale",
        State::Looking { .. } => "Looking",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Wanted { .. } => "Wanted",
        Event::Answered { .. } => "Answered",
        Event::Forget => "Forget",
    }
}

fn key_of(k: &Key) -> &'static str {
    if *k == a() { "A" } else { "B" }
}

fn shown_of(s: &Shown) -> &'static str {
    match s {
        Shown::Ready(_) => "ready",
        Shown::Failed(_) => "failed",
    }
}

fn describe(s: &State) -> String {
    match s {
        State::Idle => "Idle".into(),
        State::Loading { key, id } => format!("Loading({},{id})", key_of(key)),
        State::Redo { key } => format!("Redo({})", key_of(key)),
        State::Found { key, shown } => format!("Found({},{})", key_of(key), shown_of(shown)),
        State::Stale { key, shown } => format!("Stale({},{})", key_of(key), shown_of(shown)),
        State::Looking { key, id, shown } => format!("Looking({},{id},{})", key_of(key), shown_of(shown)),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = describe(&s);
    let effects = step(&mut s, e);
    outcome(&before, &describe(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

fn states() -> Vec<(&'static str, State)> {
    vec![
        ("idle", State::Idle),
        ("loading", State::Loading { key: a(), id: 1 }),
        ("redo", State::Redo { key: a() }),
        ("found a plan", State::Found { key: a(), shown: ready() }),
        ("found a failure", State::Found { key: a(), shown: failed() }),
        ("stale", State::Stale { key: a(), shown: ready() }),
        ("looking again", State::Looking { key: a(), id: 1, shown: ready() }),
    ]
}

fn events() -> Vec<(&'static str, Event)> {
    vec![
        ("wanted for the same settings", Event::Wanted { key: a(), id: 2 }),
        ("wanted for other settings", Event::Wanted { key: b(), id: 2 }),
        ("answered: a plan", Event::Answered { id: 1, result: Ok(plan()) }),
        ("answered: no model", Event::Answered { id: 1, result: Err(error()) }),
        ("answered an older look", Event::Answered { id: 0, result: Ok(plan()) }),
        ("forget", Event::Forget),
    ]
}

const EVENTS: [&str; 6] = ["wanted for the same settings", "wanted for other settings", "answered: a plan", "answered: no model", "answered an older look", "forget"];

#[rustfmt::skip]
const ROWS: &[(&str, &[&str])] = &[
    ("idle", &[
        "Loading(A,2) [Look { id: 2, key: (Auto, \"\") }]", "Loading(B,2) [Look { id: 2, key: (Omp, \"x\") }]", "ignored", "ignored", "ignored", "ignored"]),
    ("loading", &[
        "ignored", "Loading(B,2) [Look { id: 2, key: (Omp, \"x\") }]", "Found(A,ready)", "Found(A,failed)", "ignored", "Redo(A)"]),
    ("redo", &[
        "Loading(A,2) [Look { id: 2, key: (Auto, \"\") }]", "Loading(B,2) [Look { id: 2, key: (Omp, \"x\") }]", "ignored", "ignored", "ignored", "ignored"]),
    ("found a plan", &[
        "ignored", "Loading(B,2) [Look { id: 2, key: (Omp, \"x\") }]", "ignored", "ignored", "ignored", "Stale(A,ready)"]),
    ("found a failure", &[
        "ignored", "Loading(B,2) [Look { id: 2, key: (Omp, \"x\") }]", "ignored", "ignored", "ignored", "Stale(A,failed)"]),
    ("stale", &[
        "Looking(A,2,ready) [Look { id: 2, key: (Auto, \"\") }]", "Loading(B,2) [Look { id: 2, key: (Omp, \"x\") }]", "ignored", "ignored", "ignored", "ignored"]),
    ("looking again", &[
        "ignored", "Loading(B,2) [Look { id: 2, key: (Omp, \"x\") }]", "Found(A,ready)", "Found(A,failed)", "ignored", "Stale(A,ready)"]),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "which model a run will use",
        states: states(),
        events: events(),
        state_variant,
        event_variant,
        state_variants: &["Idle", "Loading", "Redo", "Found", "Stale", "Looking"],
        event_variants: &["Wanted", "Answered", "Forget"],
        run,
        table: &machine_table::matrix(&EVENTS, ROWS),
    });
}

#[test]
fn something_forgotten_with_nothing_found_is_not_a_second_look_for_no_reason() {
    // The flag beside the state could be set with nothing found, and then asked again at the next poll whatever the first look said.
    let mut s = State::Idle;
    assert!(step(&mut s, Event::Forget).is_empty());
    assert_eq!(s, State::Idle);
    assert!(matches!(step(&mut s, Event::Wanted { key: a(), id: 1 }).as_slice(), [Effect::Look { id: 1, .. }]));
    assert!(step(&mut s, Event::Wanted { key: a(), id: 2 }).is_empty(), "one look at a time for one setting");
}

#[test]
fn a_person_who_logs_in_meanwhile_is_met_while_the_old_answer_stays_on_show_until_the_new_one_lands() {
    let mut s = State::Found { key: a(), shown: failed() };
    step(&mut s, Event::Forget);
    let asked = step(&mut s, Event::Wanted { key: a(), id: 2 });
    assert_eq!(asked, [Effect::Look { id: 2, key: a() }]);
    assert_eq!(s, State::Looking { key: a(), id: 2, shown: failed() }, "what was found stays until the answer");
    step(&mut s, Event::Answered { id: 2, result: Ok(plan()) });
    assert_eq!(s, State::Found { key: a(), shown: ready() });
}

#[test]
fn the_answer_to_the_settings_before_is_never_shown_for_the_settings_now() {
    let mut s = State::Idle;
    step(&mut s, Event::Wanted { key: a(), id: 1 });
    step(&mut s, Event::Wanted { key: b(), id: 2 });
    step(&mut s, Event::Answered { id: 1, result: Ok(plan()) });
    assert_eq!(s, State::Loading { key: b(), id: 2 }, "the first look was for settings the person has left");
}
