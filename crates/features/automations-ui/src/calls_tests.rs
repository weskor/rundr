//! A command to the engine in flight: every state against every event, and what the window never does: wait.

use super::calls::{Calls, Effect, Event, State, TIMED_OUT, TIMEOUT, step};
use rundr_testkit::machine_table::{self, Spec, outcome};

fn label(s: &State) -> String {
    match s {
        State::Idle => "Idle".into(),
        State::Pending { ticket, .. } => format!("Pending({ticket})"),
        State::Failed { ticket, why } => format!("Failed({ticket},{why})"),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Run { ticket } => format!("Run({ticket})"),
        Effect::WakeAt(_) => "WakeAt".into(),
        Effect::Done => "Done".into(),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Pending { .. } => "Pending",
        State::Failed { .. } => "Failed",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Send { .. } => "Send",
        Event::Answered { .. } => "Answered",
        Event::Tick { .. } => "Tick",
        Event::Dismiss => "Dismiss",
        Event::Leave => "Leave",
    }
}

const I: &str = "ignored";

#[test]
fn every_state_meets_every_event() {
    // Pending is command 1, sent at 10 s; Failed is command 1's refusal. The ticket of a new command is 2.
    let states = vec![("idle", State::Idle), ("pending", State::Pending { ticket: 1, since: 10.0 }), ("failed", State::Failed { ticket: 1, why: "no".into() })];
    let events = vec![
        ("send", Event::Send { now: 11.0, ticket: 2 }),
        ("yes", Event::Answered { ticket: 1, result: Ok(()) }),
        ("yes-old", Event::Answered { ticket: 0, result: Ok(()) }),
        ("no", Event::Answered { ticket: 1, result: Err("refused".into()) }),
        ("tick-early", Event::Tick { now: 11.0 }),
        ("tick-late", Event::Tick { now: 12.0 }),
        ("dismiss", Event::Dismiss),
        ("leave", Event::Leave),
    ];
    let order = ["send", "yes", "yes-old", "no", "tick-early", "tick-late", "dismiss", "leave"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "a command to the automation engine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Idle", "Pending", "Failed"],
        event_variants: &["Send", "Answered", "Tick", "Dismiss", "Leave"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

/// One command at a time (a second press while it waits is the same press); a yes of the command in flight, or a late yes of one that failed, is idle and carries on; a no or two seconds of
/// silence is a failure that "Try again" sends again as a new command; an answer for an older command changes nothing; leaving forgets everything.
const TABLE: &[(&str, &[&str])] = &[
    ("idle", &["Pending(2) [Run(2), WakeAt]", I, I, I, I, I, I, I]),
    ("pending", &[I, "Idle [Done]", I, "Failed(1,refused)", I, "Failed(1,The automation engine did not answer in 2 seconds)", I, "Idle"]),
    ("failed", &["Pending(2) [Run(2), WakeAt]", "Idle [Done]", I, I, I, I, "Idle", "Idle"]),
];

#[test]
fn a_command_that_is_never_answered_fails_at_the_timeout_and_a_late_yes_forgets_the_failure() {
    let mut calls: Calls<&str> = Calls::default();
    let ticket = calls.send("pause:a:", 100.0, "pause").expect("the first press sends");
    assert!(calls.is_pending("pause:a:"), "pending at once");
    assert_eq!(calls.send("pause:a:", 100.1, "pause"), None, "a second press while it waits sends nothing");
    assert!(!calls.tick(100.0 + TIMEOUT - 0.01), "not yet");
    assert!(calls.tick(100.0 + TIMEOUT), "at the timeout it fails");
    assert_eq!(calls.failure("pause:a:"), Some(TIMED_OUT));
    assert!(calls.answered("pause:a:", ticket, Ok(())), "the engine did it after all: the failure goes and the caller carries on");
    assert_eq!(calls.failure("pause:a:"), None);
}

#[test]
fn try_again_is_a_new_command_and_the_answer_of_the_old_one_is_dropped() {
    let mut calls: Calls<&str> = Calls::default();
    let first = calls.send("delete:a", 1.0, "delete a").expect("sent");
    assert!(!calls.answered("delete:a", first, Err("nope".into())));
    assert_eq!(calls.failure("delete:a"), Some("nope"));
    let (again, command) = calls.retry("delete:a", 2.0).expect("Try again sends");
    assert_eq!(command, "delete a", "the same command");
    assert_ne!(first, again, "a command of its own");
    assert!(!calls.answered("delete:a", first, Ok(())), "the first one's answer is not the second's");
    assert!(calls.is_pending("delete:a"));
    assert!(calls.answered("delete:a", again, Ok(())));
    assert!(!calls.is_pending("delete:a") && calls.failure("delete:a").is_none(), "nothing is kept of a command that went through");
}
