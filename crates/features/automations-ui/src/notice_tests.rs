//! The first-quit notice: every state against every event.

use super::notice::{Effect, Event, Facts, State, step};
use rundr_testkit::machine_table::{self, Spec, outcome};

fn label(s: &State) -> String {
    format!("{s:?}")
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Show { holds_quit: true } => "Show(holds quit)".into(),
        Effect::Show { holds_quit: false } => "Show".into(),
        Effect::Persist => "Persist".into(),
        Effect::Quit => "Quit".into(),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Pending => "Pending",
        State::Owed => "Owed",
        State::Showing => "Showing",
        State::Done => "Done",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Quit(_) => "Quit",
        Event::Closed(_) => "Closed",
        Event::Launch(_) => "Launch",
        Event::Answered => "Answered",
        Event::Dismissed => "Dismissed",
    }
}

const DUE: Facts = Facts { keep: true, engine: true, active: true };
const OFF: Facts = Facts { keep: false, engine: true, active: true };
const IDLE: Facts = Facts { keep: true, engine: true, active: false };
const NO_ENGINE: Facts = Facts { keep: true, engine: false, active: true };

#[test]
fn every_state_meets_every_event() {
    let states = vec![("pending", State::Pending), ("owed", State::Owed), ("showing", State::Showing), ("done", State::Done)];
    let events = vec![
        ("quit-due", Event::Quit(DUE)),
        ("quit-setting-off", Event::Quit(OFF)),
        ("quit-nothing-active", Event::Quit(IDLE)),
        ("quit-no-engine", Event::Quit(NO_ENGINE)),
        ("closed-due", Event::Closed(DUE)),
        ("closed-nothing-active", Event::Closed(IDLE)),
        ("launch-due", Event::Launch(DUE)),
        ("launch-setting-off", Event::Launch(OFF)),
        ("answered", Event::Answered),
        ("dismissed", Event::Dismissed),
    ];
    let order = ["quit-due", "quit-setting-off", "quit-nothing-active", "quit-no-engine", "closed-due", "closed-nothing-active", "launch-due", "launch-setting-off", "answered", "dismissed"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the first-quit notice",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Pending", "Owed", "Showing", "Done"],
        event_variants: &["Quit", "Closed", "Launch", "Answered", "Dismissed"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";

/// A quit with the notice due is held and the notice shown; a close that cannot be held owes it to the next launch; the setting off or nothing running means there is nothing to tell.
const TABLE: &[(&str, &[&str])] = &[
    ("pending", &["Showing [Show(holds quit)]", "Done [Persist]", I, I, "Owed [Persist]", I, I, "Done [Persist]", I, I]),
    ("owed", &["Showing [Show(holds quit)]", "Done [Persist]", I, I, I, I, "Showing [Show]", "Done [Persist]", I, I]),
    ("showing", &["Done [Persist, Quit]", "Done [Persist, Quit]", "Done [Persist, Quit]", "Done [Persist, Quit]", I, I, I, I, "Done [Persist, Quit]", "Done [Persist]"]),
    ("done", &[I, I, I, I, I, I, I, I, I, I]),
];
