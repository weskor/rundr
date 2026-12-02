//! The mark's transitions: every state against every event (the table, checked whole by `machine_table`), then what the person's keystrokes mean.

use super::mark::*;
use crate::machine_table::{self, IGNORED, Spec, outcome};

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
fn a_line_that_waits_stays_marked_through_edits_and_clears_when_it_is_submitted_or_cleared() {
    let mut s = State::default();
    step(&mut s, Event::Typed { by: "Pipeline failed".into(), at: 1, enter: false });
    assert_eq!(s.header(), Some("Automation typed a message \u{b7} press Enter to send or clear it"));
    for typed in [&b"x"[..], b"\x7f", b"\x1b[D", b"some more words"] {
        assert!(step(&mut s, Event::Person(Keys::of(typed))).is_empty(), "{typed:?}");
    }
    assert!(s.header().is_some(), "editing the line is not submitting it");
    step(&mut s, Event::Person(Keys::of(b"\r")));
    assert_eq!(s, State::Clear);
    step(&mut s, Event::Typed { by: "a".into(), at: 2, enter: false });
    step(&mut s, Event::Person(Keys::of(&[0x15])));
    assert_eq!(s, State::Clear);
    step(&mut s, Event::Typed { by: "a".into(), at: 3, enter: false });
    step(&mut s, Event::Person(Keys::of(&[0x03])));
    assert_eq!(s, State::Clear);
}

#[test]
fn a_sent_message_has_no_header_but_a_mark_that_says_who_and_when_and_it_goes_after_half_an_hour() {
    let mut s = State::default();
    step(&mut s, Event::Typed { by: "Reviewer commented".into(), at: 1_000, enter: true });
    assert_eq!(s.header(), None);
    assert_eq!(s.by(), Some(("Reviewer commented", 1_000, true)));
    assert!(step(&mut s, Event::Tick { now: 1_000 + SENT_MS - 1 }).is_empty());
    assert_eq!(step(&mut s, Event::Tick { now: 1_000 + SENT_MS }), [Effect::Redraw]);
    assert_eq!(s.by(), None);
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
