//! A command to the engine in flight: every state against every event, and what the window never does: wait.

use super::calls::{Calls, Effect, Event, State, TIMED_OUT, TIMEOUT, step};
use rundr_testkit::machine_table::{self, Spec, outcome};

fn label(s: &State) -> String {
    match s {
        State::Idle => "Idle".into(),
        State::Pending { ticket, .. } => format!("Pending({ticket})"),
        State::TimedOut { ticket } => format!("TimedOut({ticket})"),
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
        State::TimedOut { .. } => "TimedOut",
        State::Failed { .. } => "Failed",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Send { .. } => "Send",
        Event::Answered { .. } => "Answered",
        Event::Tick { .. } => "Tick",
        Event::Confirmed { .. } => "Confirmed",
        Event::Dismiss => "Dismiss",
        Event::Leave => "Leave",
    }
}

const I: &str = "ignored";

#[test]
fn every_state_meets_every_event() {
    // Pending is command 1, sent at 10 s; TimedOut is command 1 unanswered; Failed is command 1's refusal. The ticket of a new command is 2.
    let states = vec![
        ("idle", State::Idle),
        ("pending", State::Pending { ticket: 1, since: 10.0 }),
        ("timed-out", State::TimedOut { ticket: 1 }),
        ("failed", State::Failed { ticket: 1, why: "no".into() }),
    ];
    let events = vec![
        ("send", Event::Send { now: 11.0, ticket: 2 }),
        ("yes", Event::Answered { ticket: 1, result: Ok(()) }),
        ("yes-old", Event::Answered { ticket: 0, result: Ok(()) }),
        ("no", Event::Answered { ticket: 1, result: Err("refused".into()) }),
        ("tick-early", Event::Tick { now: 11.0 }),
        ("tick-late", Event::Tick { now: 12.0 }),
        ("confirmed", Event::Confirmed { ticket: 1 }),
        ("confirmed-old", Event::Confirmed { ticket: 0 }),
        ("dismiss", Event::Dismiss),
        ("leave", Event::Leave),
    ];
    let order = ["send", "yes", "yes-old", "no", "tick-early", "tick-late", "confirmed", "confirmed-old", "dismiss", "leave"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "a command to the automation engine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Idle", "Pending", "TimedOut", "Failed"],
        event_variants: &["Send", "Answered", "Tick", "Confirmed", "Dismiss", "Leave"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

/// One command at a time (a second press while it waits is the same press); a yes of the command in flight, or a late yes of one that failed or was unanswered, is idle and carries on; a no is a failure
/// (the engine did nothing); two seconds of silence is **timed out**: unknown, and the store showing the request done ends it as a yes does; "Try again" sends the command again as an attempt of its own
/// (the request id is the same); an answer for an older command changes nothing; leaving forgets everything.
const TABLE: &[(&str, &[&str])] = &[
    ("idle", &["Pending(2) [Run(2), WakeAt]", I, I, I, I, I, I, I, I, I]),
    ("pending", &[I, "Idle [Done]", I, "Failed(1,refused)", I, "TimedOut(1)", "Idle [Done]", I, I, "Idle"]),
    ("timed-out", &["Pending(2) [Run(2), WakeAt]", "Idle [Done]", I, "Failed(1,refused)", I, I, "Idle [Done]", I, "Idle", "Idle"]),
    ("failed", &["Pending(2) [Run(2), WakeAt]", "Idle [Done]", I, I, I, I, I, I, "Idle", "Idle"]),
];

#[test]
fn a_command_that_is_never_answered_is_unknown_at_the_timeout_and_a_late_yes_or_the_store_settles_it() {
    let mut calls: Calls<&str> = Calls::default();
    let (ticket, request) = calls.send("pause:a:", 100.0, "pause").expect("the first press sends");
    assert!(calls.is_pending("pause:a:"), "pending at once");
    assert_eq!(calls.send("pause:a:", 100.1, "pause"), None, "a second press while it waits sends nothing");
    assert!(!calls.tick(100.0 + TIMEOUT - 0.01), "not yet");
    assert!(calls.tick(100.0 + TIMEOUT), "at the timeout the row says it does not know");
    assert_eq!(calls.failure("pause:a:"), Some(TIMED_OUT));
    assert_eq!(calls.unknown(), vec![("pause:a:".to_owned(), ticket, request.clone())], "what the window looks for in the store");
    // The store shows the engine did it: no longer unknown, the caller carries on.
    assert!(calls.confirmed("pause:a:", ticket));
    assert_eq!((calls.failure("pause:a:"), calls.unknown().len()), (None, 0));
    // Or the answer was only late.
    let (ticket, _) = calls.send("pause:b:", 200.0, "pause").expect("sent");
    calls.tick(203.0);
    assert!(calls.answered("pause:b:", ticket, Ok(())), "the engine did it after all: the failure goes and the caller carries on");
    assert_eq!(calls.failure("pause:b:"), None);
}

#[test]
fn try_again_is_an_attempt_of_its_own_with_the_same_request_id_and_a_new_press_is_a_new_request() {
    let mut calls: Calls<&str> = Calls::default();
    let (first, request) = calls.send("delete:a", 1.0, "delete a").expect("sent");
    assert!(!calls.answered("delete:a", first, Err("nope".into())));
    assert_eq!(calls.failure("delete:a"), Some("nope"));
    let (again, command, same) = calls.retry("delete:a", 2.0).expect("Try again sends");
    assert_eq!(command, "delete a", "the same command");
    assert_eq!(same, request, "the engine knows it by the same id: it does it once");
    assert_ne!(first, again, "an attempt of its own");
    assert!(!calls.answered("delete:a", first, Ok(())), "the first one's answer is not the second's");
    assert!(calls.is_pending("delete:a"));
    assert!(calls.answered("delete:a", again, Ok(())));
    assert!(!calls.is_pending("delete:a") && calls.failure("delete:a").is_none(), "nothing is kept of a command that went through");
    // Pressing the control again later is a new thing the person asked for.
    let (_, another) = calls.send("delete:a", 5.0, "delete a").expect("sent");
    assert_ne!(another, request);
    // An unanswered command is retried with its id too.
    let (_, unanswered) = calls.send("pause:a:", 6.0, "pause").expect("sent");
    calls.tick(9.0);
    assert_eq!(calls.retry("pause:a:", 9.5).map(|(_, _, id)| id), Some(unanswered));
}
