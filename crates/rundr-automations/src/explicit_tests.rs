//! The machine of a person's own send: every state against every event, then the rules (a terminal the core has no status for is asked about first, a blocked program is a refusal the person sees,
//! never forced, the text is one plain line).

use crate::explicit::{Answer, Effect, Event, MAY_HAVE_BEEN_SENT, SEND_WITHIN, Send, State, WAITING_AFTER, plain_text, step};
use crate::explicit_table::TABLE;
use crate::gate::{Ask, Cause, Why};
use crate::model::Delivered;
use rundr_testkit::machine_table::{self, Spec, outcome};

fn send() -> Send {
    Send { ticket: 1, terminal: "t1".into(), name: "Claude Code".into(), text: "[rundr] src/a.rs:12 (new side, all changes): why?".into() }
}

fn silent() -> Why {
    Why::new(Cause::Unknown, "Claude Code has not reported a status")
}

fn asks() -> Why {
    Why::new(Cause::Asks(Ask::Permission), "Claude Code is asking for permission")
}

fn delivered() -> Delivered {
    Delivered { status: Some("working".into()), started: Some(true), turn: 4, changed: false, uncertain: false }
}

fn label(state: &State) -> String {
    match state {
        State::Idle => "Idle".to_owned(),
        State::Confirming { why, .. } => format!("Confirming({})", why.words),
        State::Sending { .. } => "Sending".to_owned(),
        State::Waiting { .. } => "Waiting".to_owned(),
        State::Unsure { .. } => "Unsure".to_owned(),
        State::Refused { why, .. } => format!("Refused({})", why.words),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Send { terminal, text, .. } => format!("Send({terminal}, {} chars)", text.chars().count()),
        Effect::Ask { why, options, .. } => format!("Ask({}, {})", why.words, if options.anyway { "copy+anyway" } else { "copy" }),
        Effect::Copy { .. } => "Copy".to_owned(),
        Effect::Done { delivered, .. } => format!("Done(turn {})", delivered.turn),
        Effect::Failed { why, .. } => format!("Failed({})", why.words),
        Effect::Cancelled { .. } => "Cancelled".to_owned(),
        Effect::Unsure { gave_up, .. } => format!("Unsure({})", if *gave_up { "gave up" } else { "too long" }),
        Effect::WakeAt(t) => format!("Wake({t:.1})"),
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
        State::Confirming { .. } => "Confirming",
        State::Sending { .. } => "Sending",
        State::Waiting { .. } => "Waiting",
        State::Unsure { .. } => "Unsure",
        State::Refused { .. } => "Refused",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Start { .. } => "Start",
        Event::Answer { .. } => "Answer",
        Event::Sent { .. } => "Sent",
        Event::Dismiss => "Dismiss",
        Event::Tick { .. } => "Tick",
        Event::GiveUp => "GiveUp",
    }
}

const NOW: f64 = 10.0;

fn start(record: Result<(), Why>) -> Event {
    Event::Start { send: send(), record, now: NOW }
}

fn answer(answer: Answer) -> Event {
    Event::Answer { answer, now: NOW }
}

#[test]
fn every_state_meets_every_event() {
    // Sending and Waiting began at second 10; the core answers a blocked program with a refusal, a status that is not what it needs, or a terminal that is gone.
    let states = vec![
        ("idle", State::Idle),
        ("confirming", State::Confirming { send: send(), why: silent() }),
        ("sending", State::Sending { send: send(), since: NOW }),
        ("waiting", State::Waiting { send: send(), since: NOW }),
        ("unsure", State::Unsure { send: send() }),
        ("refused", State::Refused { send: send(), why: asks() }),
    ];
    let events = vec![
        ("start-reported", start(Ok(()))),
        ("start-silent", start(Err(silent()))),
        ("start-not-an-agent", start(Err(Why::new(Cause::NotAgent, "zsh is not a known agent")))),
        ("start-away", start(Err(Why::new(Cause::Away, "not available on vps: it is unreachable")))),
        ("answer-copy", answer(Answer::Copy)),
        ("answer-anyway", answer(Answer::Anyway)),
        ("answer-cancel", answer(Answer::Cancel)),
        ("sent", Event::Sent { result: Ok(delivered()) }),
        ("sent-blocked", Event::Sent { result: Err(asks()) }),
        ("sent-gone", Event::Sent { result: Err(Why::new(Cause::Away, "the terminal t1 has finished")) }),
        ("dismiss", Event::Dismiss),
        ("tick-early", Event::Tick { now: NOW + 0.5 }),
        ("tick-waiting", Event::Tick { now: NOW + WAITING_AFTER }),
        ("tick-late", Event::Tick { now: NOW + SEND_WITHIN }),
        ("give-up", Event::GiveUp),
    ];
    let order: Vec<&'static str> = events.iter().map(|(l, _)| *l).collect();
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "a person's own send",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Idle", "Confirming", "Sending", "Waiting", "Unsure", "Refused"],
        event_variants: &["Start", "Answer", "Sent", "Dismiss", "Tick", "GiveUp"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

fn play(state: &mut State, events: Vec<Event>) -> Vec<Effect> {
    events.into_iter().flat_map(|e| step(state, e)).collect()
}

/// The harm to rule out: a blocked program typed into by a person's own send. The refusal is the person's to see, and nothing in the machine can say `force`.
#[test]
fn a_blocked_program_is_a_refusal_that_cannot_be_forced_or_sent_anyway() {
    let mut state = State::Idle;
    let effects = play(&mut state, vec![start(Ok(())), Event::Sent { result: Err(asks()) }]);
    assert!(effects.iter().any(|e| matches!(e, Effect::Ask { options, .. } if options.copy && !options.anyway)), "{effects:?}");
    // Send anyway is not on offer for it, and answering it anyway does nothing.
    assert!(play(&mut state, vec![answer(Answer::Anyway)]).is_empty());
    assert!(matches!(state, State::Refused { .. }));
    assert!(matches!(play(&mut state, vec![answer(Answer::Copy)])[0], Effect::Copy { .. }));
}

/// Every send the machine asks for has no `if` and no `force`: the pattern names every field of the effect, so a field added for either stops compiling here.
#[test]
fn the_send_a_person_asks_for_has_no_force_and_no_if() {
    let mut state = State::Idle;
    let effects = play(&mut state, vec![start(Ok(()))]);
    let Effect::Send { ticket, terminal, text } = &effects[0] else { panic!("{effects:?}") };
    assert_eq!((*ticket, terminal.as_str()), (1, "t1"));
    assert!(!text.is_empty());
}

/// A terminal the core has no word for is asked about first, and what the person confirms is then the same call.
#[test]
fn a_terminal_the_core_has_no_status_for_is_asked_about_first() {
    let mut state = State::Idle;
    let first = play(&mut state, vec![start(Err(silent()))]);
    assert!(matches!(&first[0], Effect::Ask { options, .. } if options.copy && options.anyway), "{first:?}");
    assert!(first.iter().all(|e| !matches!(e, Effect::Send { .. })), "nothing is sent before the person says so");
    let then = play(&mut state, vec![answer(Answer::Anyway)]);
    assert!(matches!(&then[0], Effect::Send { terminal, .. } if terminal == "t1"), "{then:?}");
}

#[test]
fn a_person_who_gives_up_on_a_question_sends_nothing() {
    for answer in [answer(Answer::Cancel), Event::Dismiss] {
        let mut state = State::Idle;
        play(&mut state, vec![start(Err(silent()))]);
        let effects = play(&mut state, vec![answer]);
        assert!(matches!(effects.as_slice(), [Effect::Cancelled { .. }]), "{effects:?}");
        assert!(state.is_idle());
    }
}

#[test]
fn what_is_sent_has_no_control_character_in_it() {
    assert_eq!(plain_text("why?\r\n\u{1b}[31m\u{3}\u{7f} "), "why?[31m ");
    let mut state = State::Idle;
    let hostile = Send { text: "a\nb\r\u{1b}[201~c".into(), ..send() };
    let effects = play(&mut state, vec![Event::Start { send: hostile, record: Ok(()), now: NOW }]);
    let Effect::Send { text, .. } = &effects[0] else { panic!("{effects:?}") };
    assert!(!text.chars().any(char::is_control), "{text:?}");
    // Nothing left to send once it is made plain: the person is told, nothing is sent.
    let mut state = State::Idle;
    let effects = play(&mut state, vec![Event::Start { send: Send { text: "\r\n\u{1b}".into(), ..send() }, record: Ok(()), now: NOW }]);
    assert!(matches!(effects.as_slice(), [Effect::Failed { .. }]), "{effects:?}");
}

/// The window cannot cancel what the core holds, and `terminal.send` has no message id: a send that took too long, or that the person stopped waiting for, is never offered again. It is said to be
/// possibly sent, and an answer that comes later still lands.
#[test]
fn a_send_the_window_stopped_waiting_for_is_unsure_and_offers_no_retry_and_a_late_answer_still_lands() {
    let mut state = State::Idle;
    let effects = play(&mut state, vec![start(Ok(())), Event::Tick { now: NOW + WAITING_AFTER }]);
    assert!(state.is_waiting(), "after two seconds the core is holding it: {state:?}");
    assert!(effects.iter().any(|e| matches!(e, Effect::Send { .. })) && effects.contains(&Effect::WakeAt(NOW + SEND_WITHIN)));
    let effects = play(&mut state, vec![Event::GiveUp]);
    assert_eq!(effects, vec![Effect::Unsure { ticket: 1, gave_up: true }]);
    assert!(matches!(state, State::Unsure { .. }));
    assert!(MAY_HAVE_BEEN_SENT.contains("may have been sent"));
    // Nothing asks for the send again, from any event of the machine.
    for e in [Event::GiveUp, Event::Tick { now: NOW + 1000.0 }, Event::Dismiss, answer(Answer::Anyway), start(Ok(()))] {
        let mut s = state.clone();
        assert!(!play(&mut s, vec![e]).iter().any(|e| matches!(e, Effect::Send { .. })), "a send that may have gone is not sent again");
    }
    // The answer came after all.
    let effects = play(&mut state, vec![Event::Sent { result: Ok(delivered()) }]);
    assert!(matches!(effects.as_slice(), [Effect::Done { .. }]), "{effects:?}");
    // Or the wait ran out by itself.
    let mut state = State::Idle;
    play(&mut state, vec![start(Ok(()))]);
    assert_eq!(play(&mut state, vec![Event::Tick { now: NOW + SEND_WITHIN }]), vec![Effect::Unsure { ticket: 1, gave_up: false }]);
}
