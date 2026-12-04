//! The start machine's table, and the rules about typing into a pane that is starting: what is held goes to its terminal and nowhere else, and nothing is delivered after a failure or a slow start.

use crate::start::{Effect, Event, HOLD_MAX, NOT_SENT, OUTER, SLOW_AFTER, State, TIMED_OUT, begin, step};
use rundr_testkit::machine_table::{self, Spec, outcome};

fn label(s: &State) -> String {
    match s {
        State::Starting { at, held } => format!("Starting({at:.1},{})", held.len()),
        State::Slow { at } => format!("Slow({at:.1})"),
        State::Failed { why } if why == TIMED_OUT => "Failed(timed out)".into(),
        State::Failed { .. } => "Failed(refused)".into(),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Send => "Send".into(),
        Effect::WakeAt(t) => format!("Wake({t:.2})"),
        Effect::Attach { address, typed } => format!("Attach({address},{})", typed.len()),
        Effect::Cancel => "Cancel".into(),
        Effect::Say(w) => format!("Say({})", match *w {
            crate::start::NOT_SENT => "NotSent",
            crate::start::TOO_MUCH => "TooMuch",
            crate::start::PASTE_NOT_HELD => "PasteNotHeld",
            crate::start::KEY_NOT_HELD => "KeyNotHeld",
            _ => "?",
        }),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Starting { .. } => "Starting",
        State::Slow { .. } => "Slow",
        State::Failed { .. } => "Failed",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Tick { .. } => "Tick",
        Event::Typed { .. } => "Typed",
        Event::Paste { .. } => "Paste",
        Event::Key => "Key",
        Event::Answered { .. } => "Answered",
        Event::Retry { .. } => "Retry",
        Event::Close => "Close",
    }
}

fn typed(s: &str) -> Event {
    Event::Typed { bytes: s.as_bytes().to_vec() }
}

fn paste(s: &str) -> Event {
    Event::Paste { text: s.to_owned() }
}

fn starting(held: &str) -> State {
    State::Starting { at: 10.0, held: held.as_bytes().to_vec() }
}

#[test]
fn every_state_meets_every_event() {
    let states = vec![
        ("starting", starting("")),
        ("starting-held", starting("ls")),
        ("starting-full", State::Starting { at: 10.0, held: vec![b'x'; HOLD_MAX - 1] }),
        ("slow", State::Slow { at: 10.0 }),
        ("failed", State::Failed { why: "cannot start a terminal: no".into() }),
    ];
    let events = vec![
        ("tick-early", Event::Tick { now: 10.5 }),
        ("tick-slow", Event::Tick { now: 10.0 + SLOW_AFTER }),
        ("tick-outer", Event::Tick { now: 10.0 + OUTER }),
        ("typed-a", typed("a")),
        ("typed-ab", typed("ab")),
        ("paste-line", paste("pwd")),
        ("paste-lines", paste("a\nb")),
        ("key", Event::Key),
        ("answered-ok", Event::Answered { now: 10.5, result: Ok("t5".into()) }),
        ("answered-late-ok", Event::Answered { now: 12.5, result: Ok("t5".into()) }),
        ("answered-err", Event::Answered { now: 10.5, result: Err("no".into()) }),
        ("retry", Event::Retry { now: 30.0 }),
        ("close", Event::Close),
    ];
    let order = ["tick-early", "tick-slow", "tick-outer", "typed-a", "typed-ab", "paste-line", "paste-lines", "key", "answered-ok", "answered-late-ok", "answered-err", "retry", "close"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the start machine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Starting", "Slow", "Failed"],
        event_variants: &["Tick", "Typed", "Paste", "Key", "Answered", "Retry", "Close"],
        run,
        table: &table,
    });
}

const I: &str = "ignored";

/// One line per state, its outcomes in the order of the events. `Starting(10.0,2)`: asked at second 10, two bytes held. A pane that is over (`Attach`, `Cancel`) leaves its state as it was: the driver forgets it.
const TABLE: &[(&str, &[&str])] = &[
    ("starting", &[I, "Slow(10.0) [Wake(20.00)]", "Failed(timed out)", "Starting(10.0,1)", "Starting(10.0,2)", "Starting(10.0,3)", "Starting(10.0,0) [Say(PasteNotHeld)]", "Starting(10.0,0) [Say(KeyNotHeld)]", "Starting(10.0,0) [Attach(t5,0)]", "Starting(10.0,0) [Attach(t5,0)]", "Failed(refused)", I, "Starting(10.0,0) [Cancel]"]),
    (
        "starting-held",
        &[I, "Slow(10.0) [Say(NotSent), Wake(20.00)]", "Failed(timed out) [Say(NotSent)]", "Starting(10.0,3)", "Starting(10.0,4)", "Starting(10.0,5)", "Starting(10.0,2) [Say(PasteNotHeld)]", "Starting(10.0,2) [Say(KeyNotHeld)]", "Starting(10.0,2) [Attach(t5,2)]", "Starting(10.0,2) [Say(NotSent), Attach(t5,0)]", "Failed(refused) [Say(NotSent)]", I, "Starting(10.0,2) [Say(NotSent), Cancel]"],
    ),
    (
        "starting-full",
        &[I, "Slow(10.0) [Say(NotSent), Wake(20.00)]", "Failed(timed out) [Say(NotSent)]", "Starting(10.0,256)", "Starting(10.0,255) [Say(TooMuch)]", "Starting(10.0,255) [Say(TooMuch)]", "Starting(10.0,255) [Say(PasteNotHeld)]", "Starting(10.0,255) [Say(KeyNotHeld)]", "Starting(10.0,255) [Attach(t5,255)]", "Starting(10.0,255) [Say(NotSent), Attach(t5,0)]", "Failed(refused) [Say(NotSent)]", I, "Starting(10.0,255) [Say(NotSent), Cancel]"],
    ),
    ("slow", &[I, I, "Failed(timed out)", "Slow(10.0) [Say(NotSent)]", "Slow(10.0) [Say(NotSent)]", "Slow(10.0) [Say(NotSent)]", "Slow(10.0) [Say(NotSent)]", "Slow(10.0) [Say(KeyNotHeld)]", "Slow(10.0) [Attach(t5,0)]", "Slow(10.0) [Attach(t5,0)]", "Failed(refused)", I, "Slow(10.0) [Cancel]"]),
    (
        "failed",
        &[I, I, I, "Failed(refused) [Say(NotSent)]", "Failed(refused) [Say(NotSent)]", "Failed(refused) [Say(NotSent)]", "Failed(refused) [Say(NotSent)]", "Failed(refused) [Say(KeyNotHeld)]", "Failed(refused) [Attach(t5,0)]", "Failed(refused) [Attach(t5,0)]", I, "Starting(30.0,0) [Send, Wake(32.00)]", "Failed(refused) [Cancel]"],
    ),
];

fn attached(effects: &[Effect]) -> Option<(&str, &[u8])> {
    effects.iter().find_map(|e| if let Effect::Attach { address, typed } = e { Some((address.as_str(), typed.as_slice())) } else { None })
}

#[test]
fn what_is_typed_while_a_terminal_starts_goes_to_it_in_order_as_one_write() {
    let (mut state, effects) = begin(10.0);
    assert_eq!(effects, vec![Effect::Send, Effect::WakeAt(10.0 + SLOW_AFTER)]);
    for key in ["l", "s"] {
        assert!(step(&mut state, typed(key)).is_empty());
    }
    assert!(step(&mut state, Event::Typed { bytes: b"\r".to_vec() }).is_empty());
    let effects = step(&mut state, Event::Answered { now: 10.2, result: Ok("t9".into()) });
    assert_eq!(attached(&effects), Some(("t9", b"ls\r".as_slice())));
}

#[test]
fn nothing_typed_is_delivered_once_the_start_is_slow_or_has_failed() {
    // Slow: what was held is let go, said, and a late yes brings the terminal without it.
    let (mut state, _) = begin(10.0);
    step(&mut state, typed("rm"));
    let effects = step(&mut state, Event::Tick { now: 10.0 + SLOW_AFTER });
    assert!(effects.contains(&Effect::Say(NOT_SENT)));
    assert_eq!(state, State::Slow { at: 10.0 });
    let effects = step(&mut state, Event::Answered { now: 15.0, result: Ok("t9".into()) });
    assert_eq!(attached(&effects), Some(("t9", [].as_slice())), "nothing held is delivered after the delay");
    // An answer that comes before the tick but after the delay is no better than the tick.
    let (mut state, _) = begin(10.0);
    step(&mut state, typed("rm"));
    let effects = step(&mut state, Event::Answered { now: 12.1, result: Ok("t9".into()) });
    assert_eq!(attached(&effects), Some(("t9", [].as_slice())));
    assert!(effects.contains(&Effect::Say(NOT_SENT)));
    // Failed: what was held is discarded with the words, and a try again starts with nothing held.
    let (mut state, _) = begin(10.0);
    step(&mut state, typed("rm"));
    let effects = step(&mut state, Event::Answered { now: 10.1, result: Err("no".into()) });
    assert_eq!(effects, vec![Effect::Say(NOT_SENT)]);
    step(&mut state, Event::Retry { now: 20.0 });
    assert_eq!(state, State::Starting { at: 20.0, held: Vec::new() });
}

#[test]
fn a_paste_larger_than_the_bound_is_refused_with_the_note_and_not_truncated() {
    let (mut state, _) = begin(0.0);
    step(&mut state, typed("ab"));
    let big = "x".repeat(HOLD_MAX);
    let effects = step(&mut state, paste(&big));
    assert_eq!(effects, vec![Effect::Say(crate::start::TOO_MUCH)]);
    // Not a byte of it was kept: what was held before it is all there is.
    let effects = step(&mut state, Event::Answered { now: 0.1, result: Ok("t1".into()) });
    assert_eq!(attached(&effects), Some(("t1", b"ab".as_slice())));
    // Exactly the bound fits.
    let (mut state, _) = begin(0.0);
    assert!(step(&mut state, paste(&"y".repeat(HOLD_MAX))).is_empty());
}

#[test]
fn a_pane_has_no_deadline_once_it_has_failed() {
    let (mut state, _) = begin(0.0);
    step(&mut state, Event::Answered { now: 0.1, result: Err("no".into()) });
    assert_eq!(state.wake(), None, "an idle window draws no frames");
    assert!(step(&mut state, Event::Tick { now: 1000.0 }).is_empty());
}
