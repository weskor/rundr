//! The agent-events machine: every state against every look.

use rundr_testkit::machine_table::{self, Spec, outcome};
use crate::sources::agent::{Effect, Event, Seen, State, step};

const MIN: i64 = 60_000;

fn seen(status: &str, since: i64) -> Seen {
    Seen { address: "t1".into(), name: "Claude Code".into(), status: status.into(), since }
}

fn label(s: &State) -> String {
    match s {
        State::Unseen => "Unseen".into(),
        State::Working => "Working".into(),
        State::Waiting { since, minutes } => format!("Waiting(since {}, {minutes} min told)", since / MIN),
        State::Blocked { since } => format!("Blocked(since {})", since / MIN),
    }
}

fn effect(e: &Effect) -> String {
    let Effect::Emit(ev) = e;
    match ev.event.as_str() {
        "idle" => format!("idle {}", ev.data["minutes"]),
        other => other.to_owned(),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Unseen => "Unseen",
        State::Working => "Working",
        State::Waiting { .. } => "Waiting",
        State::Blocked { .. } => "Blocked",
    }
}

fn event_variant(_: &Event) -> &'static str {
    "Look"
}

#[test]
fn every_state_meets_every_event() {
    let states = vec![
        ("unseen", State::Unseen),
        ("working", State::Working),
        ("waiting", State::Waiting { since: 10 * MIN, minutes: 2 }),
        ("blocked", State::Blocked { since: 10 * MIN }),
    ];
    let look = |status: &str, since: i64, now: i64| Event::Look { now, seen: seen(status, since) };
    let events = vec![
        ("working", look("working", 20 * MIN, 21 * MIN)),
        ("idle-just-now", look("idle", 20 * MIN, 20 * MIN + 5_000)),
        ("done-just-now", look("done", 20 * MIN, 20 * MIN + 5_000)),
        ("blocked", look("blocked", 20 * MIN, 20 * MIN + 5_000)),
        ("idle-same-minute", look("idle", 10 * MIN, 12 * MIN + 30_000)),
        ("idle-next-minute", look("idle", 10 * MIN, 13 * MIN + 1_000)),
        ("a-word-we-do-not-know", look("starting", 20 * MIN, 21 * MIN)),
    ];
    let order = ["working", "idle-just-now", "done-just-now", "blocked", "idle-same-minute", "idle-next-minute", "a-word-we-do-not-know"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the agent events machine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Unseen", "Working", "Waiting", "Blocked"],
        event_variants: &["Look"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";
const FRESH: &str = "Waiting(since 20, 0 min told)";
const STOPPED_FRESH: &str = "Waiting(since 20, 0 min told) [stopped]";
const W2: &str = "Waiting(since 10, 2 min told)";
const W3: &str = "Waiting(since 10, 3 min told)";

/// One line per state, its outcomes in the order of the events. A first look only fills in (`Unseen` raises nothing).
const TABLE: &[(&str, &[&str])] = &[
    ("unseen", &["Working", FRESH, FRESH, "Blocked(since 20)", W2, W3, I]),
    ("working", &[I, STOPPED_FRESH, STOPPED_FRESH, "Blocked(since 20) [stopped, needs_input]", "Waiting(since 10, 2 min told) [stopped]", "Waiting(since 10, 3 min told) [stopped]", I]),
    ("waiting", &["Working", "Waiting(since 10, 10 min told) [idle 10]", "Waiting(since 10, 10 min told) [idle 10]", "Blocked(since 20) [needs_input]", I, "Waiting(since 10, 3 min told) [idle 3]", I]),
    ("blocked", &["Working", FRESH, FRESH, I, W2, W3, I]),
];
