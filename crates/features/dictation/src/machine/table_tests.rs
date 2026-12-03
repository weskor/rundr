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
        Event::Release { .. } => "Release",
        Event::Escape => "Escape",
        Event::Tick { .. } => "Tick",
        Event::Heard { .. } => "Heard",
        Event::Inserted(_) => "Inserted",
    }
}

fn show(p: &Phase) -> String {
    match p {
        Phase::Idle => "Idle".to_owned(),
        Phase::Listening { attempt, ready, hold } => format!("Listening({attempt}, {}{})", if *ready { "ready" } else { "starting" }, if hold.is_some() { ", held" } else { "" }),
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
    }
}

fn run(phase: Phase, e: Event) -> String {
    let before = show(&phase);
    let mut m = Machine { phase, attempts: 5 };
    let effects = m.step(e);
    outcome(&before, &show(&m.phase), &effects.iter().map(effect).collect::<Vec<_>>())
}

const STOP: &str = "Transcribing(1, stopped at 10) [Stop]";
const INSERT: &str = "Inserting(1) [Insert hello]";
const START_HELD: &str = "Listening(6, starting, held) [Start 6]";
const START: &str = "Listening(6, starting) [Start 6]";
const SLOW: &str = "Failed(Hex took too long to answer) [Cancel]";
const I: &str = IGNORED;

#[test]
fn every_state_meets_every_event() {
    let labels = ["press with a key", "press of the button", "release after a tap", "release after a hold", "escape", "tick before the limit", "tick past the limit", "heard: ready", "heard: words", "heard: failure", "heard: words of an old recording", "inserted", "insert failed"];
    let events = vec![
        Event::Press { now: 10.0, held: true },
        Event::Press { now: 10.0, held: false },
        Event::Release { now: 10.1 },
        Event::Release { now: 11.0 },
        Event::Escape,
        Event::Tick { now: 12.0 },
        Event::Tick { now: 100.0 },
        Event::Heard { attempt: 1, heard: Heard::Ready },
        Event::Heard { attempt: 1, heard: Heard::Words("hello".to_owned()) },
        Event::Heard { attempt: 1, heard: Heard::Failed(Problem::says("bad")) },
        Event::Heard { attempt: 4, heard: Heard::Words("late".to_owned()) },
        Event::Inserted(None),
        Event::Inserted(Some(Problem::says("nowhere"))),
    ];
    // The press of a key that is held starts a push-to-talk; a short hold leaves the mic open for the next press, a long one ends it; Escape throws a recording away; the words
    // of a recording that was ended are not heard; Hex taking longer than its limit is a failure.
    let table = machine_table::matrix(
        &labels,
        &[
            ("idle", &[START_HELD, START, I, I, I, I, I, I, I, I, I, I, I]),
            ("starting, key held", &[STOP, STOP, "Listening(1, starting)", "Transcribing(1, stopped at 11) [Stop]", "Idle [Cancel]", I, I, "Listening(1, ready, held)", INSERT, "Failed(bad)", I, I, I]),
            ("listening, key up", &[STOP, STOP, I, I, "Idle [Cancel]", I, I, I, INSERT, "Failed(bad)", I, I, I]),
            ("transcribing", &[I, I, I, I, "Idle [Cancel]", I, SLOW, I, INSERT, "Failed(bad)", I, I, I]),
            ("inserting", &[I, I, I, I, I, I, I, I, I, "Failed(bad)", I, "Idle", "Failed(nowhere)"]),
            ("failed", &[START_HELD, START, I, I, "Idle", I, I, I, I, I, I, I, I]),
        ],
    );
    machine_table::check(Spec {
        what: "dictation",
        states: vec![
            ("idle", Phase::Idle),
            ("starting, key held", Phase::Listening { attempt: 1, ready: false, hold: Some(10.0) }),
            ("listening, key up", Phase::Listening { attempt: 1, ready: true, hold: None }),
            ("transcribing", Phase::Transcribing { attempt: 1, stopped: 10.0 }),
            ("inserting", Phase::Inserting { attempt: 1 }),
            ("failed", Phase::Failed(Problem::says("no"))),
        ],
        events: labels.into_iter().zip(events).collect(),
        state_variant,
        event_variant,
        state_variants: &["Idle", "Listening", "Transcribing", "Inserting", "Failed"],
        event_variants: &["Press", "Release", "Escape", "Tick", "Heard", "Inserted"],
        run,
        table: &table,
    });
}
