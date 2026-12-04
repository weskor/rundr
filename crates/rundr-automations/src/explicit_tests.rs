//! The machine of a person's own send: every state against every event, then the rules (a terminal the core has no status for is asked about first, a blocked program is a refusal the person sees,
//! never forced, the text is one plain line).

use crate::explicit::{Answer, Effect, Event, Send, State, plain_text, step};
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
        State::Refused { .. } => "Refused",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Start { .. } => "Start",
        Event::Answer(_) => "Answer",
        Event::Sent { .. } => "Sent",
        Event::Dismiss => "Dismiss",
    }
}

#[test]
fn every_state_meets_every_event() {
    let states = vec![
        ("idle", State::Idle),
        ("confirming", State::Confirming { send: send(), why: silent() }),
        ("sending", State::Sending { send: send() }),
        ("refused", State::Refused { send: send(), why: asks() }),
    ];
    let events = vec![
        ("start-reported", Event::Start { send: send(), record: Ok(()) }),
        ("start-silent", Event::Start { send: send(), record: Err(silent()) }),
        ("start-not-an-agent", Event::Start { send: send(), record: Err(Why::new(Cause::NotAgent, "zsh is not a known agent")) }),
        ("start-away", Event::Start { send: send(), record: Err(Why::new(Cause::Away, "not available on vps: it is unreachable")) }),
        ("answer-copy", Event::Answer(Answer::Copy)),
        ("answer-anyway", Event::Answer(Answer::Anyway)),
        ("answer-cancel", Event::Answer(Answer::Cancel)),
        ("sent", Event::Sent { result: Ok(delivered()) }),
        ("sent-blocked", Event::Sent { result: Err(asks()) }),
        ("sent-gone", Event::Sent { result: Err(Why::new(Cause::Away, "the terminal t1 has finished")) }),
        ("dismiss", Event::Dismiss),
    ];
    let order: Vec<&'static str> = events.iter().map(|(l, _)| *l).collect();
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "a person's own send",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Idle", "Confirming", "Sending", "Refused"],
        event_variants: &["Start", "Answer", "Sent", "Dismiss"],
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
    let effects = play(&mut state, vec![Event::Start { send: send(), record: Ok(()) }, Event::Sent { result: Err(asks()) }]);
    assert!(matches!(&effects[1], Effect::Ask { options, .. } if options.copy && !options.anyway), "{effects:?}");
    // Send anyway is not on offer for it, and answering it anyway does nothing.
    assert!(play(&mut state, vec![Event::Answer(Answer::Anyway)]).is_empty());
    assert!(matches!(state, State::Refused { .. }));
    assert!(matches!(play(&mut state, vec![Event::Answer(Answer::Copy)])[0], Effect::Copy { .. }));
}

/// Every send the machine asks for has no `if` and no `force`: the pattern names every field of the effect, so a field added for either stops compiling here.
#[test]
fn the_send_a_person_asks_for_has_no_force_and_no_if() {
    let mut state = State::Idle;
    let effects = play(&mut state, vec![Event::Start { send: send(), record: Ok(()) }]);
    let Effect::Send { ticket, terminal, text } = &effects[0] else { panic!("{effects:?}") };
    assert_eq!((*ticket, terminal.as_str()), (1, "t1"));
    assert!(!text.is_empty());
}

/// A terminal the core has no word for is asked about first, and what the person confirms is then the same call.
#[test]
fn a_terminal_the_core_has_no_status_for_is_asked_about_first() {
    let mut state = State::Idle;
    let first = play(&mut state, vec![Event::Start { send: send(), record: Err(silent()) }]);
    assert!(matches!(&first[0], Effect::Ask { options, .. } if options.copy && options.anyway), "{first:?}");
    assert!(first.iter().all(|e| !matches!(e, Effect::Send { .. })), "nothing is sent before the person says so");
    let then = play(&mut state, vec![Event::Answer(Answer::Anyway)]);
    assert!(matches!(&then[0], Effect::Send { terminal, .. } if terminal == "t1"), "{then:?}");
}

#[test]
fn a_person_who_gives_up_on_a_question_sends_nothing() {
    for answer in [Event::Answer(Answer::Cancel), Event::Dismiss] {
        let mut state = State::Idle;
        play(&mut state, vec![Event::Start { send: send(), record: Err(silent()) }]);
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
    let effects = play(&mut state, vec![Event::Start { send: hostile, record: Ok(()) }]);
    let Effect::Send { text, .. } = &effects[0] else { panic!("{effects:?}") };
    assert!(!text.chars().any(char::is_control), "{text:?}");
    // Nothing left to send once it is made plain: the person is told, nothing is sent.
    let mut state = State::Idle;
    let effects = play(&mut state, vec![Event::Start { send: Send { text: "\r\n\u{1b}".into(), ..send() }, record: Ok(()) }]);
    assert!(matches!(effects.as_slice(), [Effect::Failed { .. }]), "{effects:?}");
}
