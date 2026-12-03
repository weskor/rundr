//! The mark's transitions: every state against every event (the table, checked whole by `machine_table`), then what the person's keystrokes mean.

use super::mark::*;
use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};

fn variant(s: &State) -> &'static str {
    match s {
        State::Clear => "Clear",
        State::Waiting { .. } => "Waiting",
        State::Sent { .. } => "Sent",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Typed { .. } => "Typed",
        Event::Person(_) => "Person",
        Event::Gone => "Gone",
        Event::Tick { .. } => "Tick",
    }
}

fn show(s: &State) -> String {
    match s {
        State::Clear => "Clear".to_owned(),
        State::Waiting { by, at } => format!("Waiting({by} @{at})"),
        State::Sent { by, at } => format!("Sent({by} @{at})"),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effects.iter().map(|_| "Redraw".to_owned()).collect::<Vec<_>>())
}

const SENT_MS: i64 = SENT_FOR.as_millis() as i64;

#[test]
fn every_state_meets_every_event() {
    let table = machine_table::matrix(
        &["typed, waits", "typed, entered", "person: enter", "person: clear", "person: other", "gone", "tick soon", "tick late"],
        &[
            ("clear", &["Waiting(b @5) [Redraw]", "Sent(b @5) [Redraw]", IGNORED, IGNORED, IGNORED, IGNORED, IGNORED, IGNORED]),
            ("waiting", &["Waiting(b @5) [Redraw]", "Sent(b @5) [Redraw]", "Clear [Redraw]", "Clear [Redraw]", IGNORED, "Clear [Redraw]", IGNORED, IGNORED]),
            ("sent", &["Waiting(b @5) [Redraw]", "Sent(b @5) [Redraw]", "Clear [Redraw]", "Clear [Redraw]", "Clear [Redraw]", "Clear [Redraw]", IGNORED, "Clear [Redraw]"]),
        ],
    );
    machine_table::check(Spec {
        what: "an agent terminal's mark",
        states: vec![("clear", State::Clear), ("waiting", State::Waiting { by: "a".into(), at: 1 }), ("sent", State::Sent { by: "a".into(), at: 1 })],
        events: vec![
            ("typed, waits", Event::Typed { by: "b".into(), at: 5, enter: false }),
            ("typed, entered", Event::Typed { by: "b".into(), at: 5, enter: true }),
            ("person: enter", Event::Person(Keys::Submit)),
            ("person: clear", Event::Person(Keys::Clear)),
            ("person: other", Event::Person(Keys::Other)),
            ("gone", Event::Gone),
            ("tick soon", Event::Tick { now: 1 + SENT_MS - 1 }),
            ("tick late", Event::Tick { now: 1 + SENT_MS }),
        ],
        state_variant: variant,
        event_variant,
        state_variants: &["Clear", "Waiting", "Sent"],
        event_variants: &["Typed", "Person", "Gone", "Tick"],
        run,
        table: &table,
    });
}

#[test]
fn a_keystroke_is_read_from_its_bytes() {
    assert_eq!(Keys::of(b"\r"), Keys::Submit);
    assert_eq!(Keys::of(b"fix it\n"), Keys::Submit, "a paste with a line break submits");
    assert_eq!(Keys::of(&[0x03]), Keys::Clear);
    assert_eq!(Keys::of(&[0x15]), Keys::Clear);
    assert_eq!(Keys::of(b"a"), Keys::Other);
    assert_eq!(Keys::of(b""), Keys::Other);
}
