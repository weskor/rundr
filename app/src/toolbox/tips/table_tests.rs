//! The pacing's transitions: every phase against every event.

use super::*;
use crate::machine_table::{self, IGNORED, Spec, outcome};

type Pacing = (Phase, History);

fn state_variant(s: &Pacing) -> &'static str {
    match s.0 {
        Phase::Idle => "Idle",
        Phase::Showing { .. } => "Showing",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Tick(_) => "Tick",
        Event::Opened { .. } => "Opened",
        Event::Closed { .. } => "Closed",
        Event::Forced(_) => "Forced",
    }
}

fn show(s: &Pacing) -> String {
    match s.0 {
        Phase::Idle => "Idle".to_owned(),
        Phase::Showing { tip, toast } => format!("Showing({}, {toast})", tip.id()),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Show { tip, history: Some(_) } => format!("Show {} (day started)", tip.id()),
        Effect::Show { tip, history: None } => format!("Show {}", tip.id()),
        Effect::Hide(toast) => format!("Hide {toast}"),
        Effect::Write(_) => "Write".to_owned(),
    }
}

fn run(mut s: Pacing, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s.0, &mut s.1, e);
    outcome(&before, &show(&s), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn facts(enabled: bool, shown: bool, idle: bool, dialog: bool) -> Event {
    Event::Tick(Facts { now: 10_000_000, enabled, shown, idle, dialog, env: Env::default() })
}

const TABLE: &[(&str, &str, &str)] = &[
    ("idle", "a card opened", "Showing(files, 9)"),
    ("idle", "its card closed", IGNORED),
    ("idle", "another card closed", IGNORED),
    ("idle", "shown at once", "Idle [Show files]"),
    ("idle", "tick: all clear", "Idle [Show keys (day started)]"),
    ("idle", "tick: the person is busy", IGNORED),
    ("idle", "tick: tips off", IGNORED),
    ("idle", "tick: window hidden", IGNORED),
    ("idle", "tick: a dialog is open", IGNORED),
    ("showing", "a card opened", "Showing(files, 9)"),
    ("showing", "its card closed", "Idle [Write]"),
    ("showing", "another card closed", IGNORED),
    ("showing", "shown at once", "Showing(keys, 7) [Show files]"),
    ("showing", "tick: all clear", IGNORED),
    ("showing", "tick: the person is busy", IGNORED),
    ("showing", "tick: tips off", "Idle [Hide 7]"),
    ("showing", "tick: window hidden", "Idle [Hide 7]"),
    ("showing", "tick: a dialog is open", "Idle [Hide 7]"),
];

#[test]
fn every_state_meets_every_event() {
    let due = History { used_ms: FIRST_AFTER_MS, ..History::default() };
    machine_table::check(Spec {
        what: "the tips' pacing",
        states: vec![("idle", (Phase::Idle, due.clone())), ("showing", (Phase::Showing { tip: Tip::Keys, toast: 7 }, due))],
        events: vec![
            ("a card opened", Event::Opened { tip: Tip::Files, toast: 9 }),
            ("its card closed", Event::Closed { toast: 7, now: 5 }),
            ("another card closed", Event::Closed { toast: 8, now: 5 }),
            ("shown at once", Event::Forced(Tip::Files)),
            ("tick: all clear", facts(true, true, true, false)),
            ("tick: the person is busy", facts(true, true, false, false)),
            ("tick: tips off", facts(false, true, true, false)),
            ("tick: window hidden", facts(true, false, true, false)),
            ("tick: a dialog is open", facts(true, true, true, true)),
        ],
        state_variant,
        event_variant,
        state_variants: &["Idle", "Showing"],
        event_variants: &["Tick", "Opened", "Closed", "Forced"],
        run,
        table: TABLE,
    });
}
