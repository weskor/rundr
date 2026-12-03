//! The dictation machine's transitions: every phase against every event.

use super::*;
use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};

fn state_variant(p: &Phase) -> &'static str {
    match p {
        Phase::Idle => "Idle",
        Phase::Listening { .. } => "Listening",
        Phase::Transcribing { .. } => "Transcribing",
        Phase::Inserting { .. } => "Inserting",
        Phase::Failed(_) => "Failed",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Press { .. } => "Press",
        Event::Repeat => "Repeat",
        Event::Release { .. } => "Release",
        Event::Escape => "Escape",
        Event::Tick { .. } => "Tick",
        Event::Moved { .. } => "Moved",
        Event::Halt(_) => "Halt",
        Event::Heard { .. } => "Heard",
        Event::Inserted(_) => "Inserted",
    }
}

fn key(k: &Key) -> String {
    match k {
        Key::Command(c) => c.to_string(),
        Key::Text(t) => t.clone(),
        other => format!("{other:?}"),
    }
}

fn show(p: &Phase) -> String {
    match p {
        Phase::Idle => "Idle".to_owned(),
        Phase::Listening { attempt, ready, since, held, place } => format!(
            "Listening({attempt}, {}, since {since}{}, {})",
            if *ready { "ready" } else { "starting" },
            held.as_ref().map(|k| format!(", held {}", key(k))).unwrap_or_default(),
            place.as_ref().map_or("no pane".to_owned(), |p| format!("at {p}")),
        ),
        Phase::Transcribing { attempt, stopped } => format!("Transcribing({attempt}, stopped at {stopped})"),
        Phase::Inserting { attempt } => format!("Inserting({attempt})"),
        Phase::Failed(problem) => format!("Failed({})", problem.says),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Start(n) => format!("Start {n}"),
        Effect::Stop => "Stop".to_owned(),
        Effect::Cancel => "Cancel".to_owned(),
        Effect::Insert(words) => format!("Insert {words}"),
        Effect::Limit(secs) => format!("Limit {secs}"),
    }
}

fn run(phase: Phase, e: Event) -> String {
    let before = show(&phase);
    let mut m = Machine { phase, attempts: 5 };
    let effects = m.step(e);
    outcome(&before, &show(&m.phase), &effects.iter().map(effect).collect::<Vec<_>>())
}

const M: char = 'm';
const PANE: &str = "p";

/// The states the table meets: a recording whose key is still down, one whose key is up, one that began where no pane has the keyboard, and each other phase.
fn states() -> Vec<(&'static str, Phase)> {
    let listening = |ready, held: Option<Key>, place: Option<&str>| Phase::Listening { attempt: 1, ready, since: 10.0, held, place: place.map(str::to_owned) };
    vec![
        ("idle", Phase::Idle),
        ("starting, key held", listening(false, Some(Key::Command(M)), Some(PANE))),
        ("listening, key up", listening(true, None, Some(PANE))),
        ("listening, no pane", listening(true, None, None)),
        ("transcribing", Phase::Transcribing { attempt: 1, stopped: 10.0 }),
        ("inserting", Phase::Inserting { attempt: 1 }),
        ("failed", Phase::Failed(Problem::says("no"))),
    ]
}

const LABELS: [&str; 22] = [
    "press with a key",
    "press of the button",
    "key repeat",
    "release of the key after a tap",
    "release of the key after a hold",
    "release of another key",
    "escape",
    "tick before the limits",
    "tick past Hex's limit",
    "tick past the maximum",
    "keyboard in its place",
    "keyboard in another pane",
    "keyboard in no pane",
    "window loses focus",
    "dictation turned off",
    "app quits",
    "heard: ready",
    "heard: words",
    "heard: failure",
    "heard: words of an old recording",
    "inserted",
    "insert failed",
];

fn events() -> Vec<Event> {
    let press = |key| Event::Press { now: 10.0, key, place: Some(PANE.to_owned()) };
    let tick = |now| Event::Tick { now, max: 120.0 };
    let moved = |place: Option<&str>| Event::Moved { place: place.map(str::to_owned) };
    vec![
        press(Some(Key::Command(M))),
        press(None),
        Event::Repeat,
        Event::Release { key: Key::Command(M), now: 10.1 },
        // Shift made it a capital: the same key.
        Event::Release { key: Key::Text("M".to_owned()), now: 11.0 },
        Event::Release { key: Key::Command('n'), now: 11.0 },
        Event::Escape,
        tick(12.0),
        tick(100.0),
        tick(200.0),
        moved(Some(PANE)),
        moved(Some("q")),
        moved(None),
        Event::Halt(Halt::Focus),
        Event::Halt(Halt::Off),
        Event::Halt(Halt::Quit),
        Event::Heard { attempt: 1, heard: Heard::Ready },
        Event::Heard { attempt: 1, heard: Heard::Words("hello".to_owned()) },
        Event::Heard { attempt: 1, heard: Heard::Failed(Problem::says("bad")) },
        Event::Heard { attempt: 4, heard: Heard::Words("late".to_owned()) },
        Event::Inserted(None),
        Event::Inserted(Some(Problem::says("nowhere"))),
    ]
}

const STOP: &str = "Transcribing(1, stopped at 10) [Stop]";
const LET_GO: &str = "Listening(1, starting, since 10, at p)";
const HOLD_END: &str = "Transcribing(1, stopped at 11) [Stop]";
const LIMIT: &str = "Transcribing(1, stopped at 200) [Stop, Limit 120]";
const CANCEL: &str = "Idle [Cancel]";
const INSERT: &str = "Inserting(1) [Insert hello]";
const BAD: &str = "Failed(bad)";
const READY: &str = "Listening(1, ready, since 10, held m, at p)";
const START_HELD: &str = "Listening(6, starting, since 10, held m, at p) [Start 6]";
const START: &str = "Listening(6, starting, since 10, at p) [Start 6]";
const SLOW: &str = "Failed(Hex took too long to answer) [Cancel]";
const I: &str = IGNORED;

#[test]
fn every_state_meets_every_event() {
    // A press starts a recording and, while one is on, ends it; a key repeating presses nothing; only the release of the key that started a recording ends it, and only after a
    // hold; Escape, the window losing focus, Dictation being turned off, the app quitting and the keyboard leaving the place the recording began in all end it with nothing kept;
    // the maximum ends it as a release would; a failure from Hex ends it; the words of a recording that was ended are not heard; Hex taking longer than its limit is a failure.
    let table = machine_table::matrix(
        &LABELS,
        &[
            ("idle", &[START_HELD, START, I, I, I, I, I, I, I, I, I, I, I, I, I, I, I, I, I, I, I, I]),
            ("starting, key held", &[STOP, STOP, I, LET_GO, HOLD_END, I, CANCEL, I, I, LIMIT, I, CANCEL, CANCEL, CANCEL, CANCEL, CANCEL, READY, INSERT, BAD, I, I, I]),
            ("listening, key up", &[STOP, STOP, I, I, I, I, CANCEL, I, I, LIMIT, I, CANCEL, CANCEL, CANCEL, CANCEL, CANCEL, I, INSERT, BAD, I, I, I]),
            ("listening, no pane", &[STOP, STOP, I, I, I, I, CANCEL, I, I, LIMIT, CANCEL, CANCEL, I, CANCEL, CANCEL, CANCEL, I, INSERT, BAD, I, I, I]),
            ("transcribing", &[I, I, I, I, I, I, CANCEL, I, SLOW, SLOW, I, I, I, CANCEL, CANCEL, CANCEL, I, INSERT, BAD, I, I, I]),
            ("inserting", &[I, I, I, I, I, I, I, I, I, I, I, I, I, I, I, I, I, I, BAD, I, "Idle", "Failed(nowhere)"]),
            ("failed", &[START_HELD, START, I, I, I, I, "Idle", I, I, I, I, I, I, I, I, I, I, I, I, I, I, I]),
        ],
    );
    machine_table::check(Spec {
        what: "dictation",
        states: states(),
        events: LABELS.into_iter().zip(events()).collect(),
        state_variant,
        event_variant,
        state_variants: &["Idle", "Listening", "Transcribing", "Inserting", "Failed"],
        event_variants: &["Press", "Repeat", "Release", "Escape", "Tick", "Moved", "Halt", "Heard", "Inserted"],
        run,
        table: &table,
    });
}

/// The microphone is on exactly in the listening phase, whatever state and event came before: `is_recording` is true in a state exactly when it is a recording, and after every step of
/// every pair the table meets, and what says "recording" (the status words by the mic) says it exactly then. A mic that is on but not shown, or shown when off, is the harm.
#[test]
fn recording_is_on_exactly_in_the_listening_phase() {
    for (label, phase) in states() {
        let listening = state_variant(&phase) == "Listening";
        assert_eq!(phase.is_recording(), listening, "{label}");
        assert_eq!(crate::status(&phase).is_some_and(|w| w.starts_with("Recording")), listening, "{label}: the words");
        for (event, e) in LABELS.iter().zip(events()) {
            let mut m = Machine { phase: phase.clone(), attempts: 5 };
            m.step(e);
            let now = state_variant(&m.phase) == "Listening";
            assert_eq!(m.is_recording(), now, "{label} x {event}");
            assert_eq!(m.phase.is_recording(), now, "{label} x {event}");
            assert_eq!(crate::status(&m.phase).is_some_and(|w| w.starts_with("Recording")), now, "{label} x {event}: the words");
        }
    }
}
