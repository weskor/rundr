//! The tab preview machine: every state against every event, then the stories of OpenCode's rules (a delay, a streak while hopping across tabs, nothing after a key).

use rundr_testkit::machine_table::{self, Spec, outcome};
use crate::tab_preview::{Effect, Event, State, step};

fn label(s: &State) -> String {
    match s {
        State::Away => "Away".into(),
        State::Waiting { tab, due } => format!("Waiting({tab}@{due})"),
        State::Shown { tab } => format!("Shown({tab})"),
        State::Warm { until } => format!("Warm({until})"),
        State::Resting { tab } => format!("Resting({tab})"),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Draw => "Draw".into(),
        Effect::WakeAt(t) => format!("Wake({t})"),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Away => "Away",
        State::Waiting { .. } => "Waiting",
        State::Shown { .. } => "Shown",
        State::Warm { .. } => "Warm",
        State::Resting { .. } => "Resting",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Enter { .. } => "Enter",
        Event::Leave { .. } => "Leave",
        Event::Tick { .. } => "Tick",
        Event::Dismiss => "Dismiss",
    }
}

fn on(tab: &str) -> String {
    tab.to_owned()
}

#[test]
fn every_state_meets_every_event() {
    let states = vec![
        ("away", State::Away),
        ("waiting-a", State::Waiting { tab: on("a"), due: 10.75 }),
        ("shown-a", State::Shown { tab: on("a") }),
        ("warm", State::Warm { until: 10.5 }),
        ("resting-a", State::Resting { tab: on("a") }),
    ];
    let events = vec![
        ("enter-a", Event::Enter { tab: on("a"), now: 10.0 }),
        ("enter-b", Event::Enter { tab: on("b"), now: 10.0 }),
        ("leave-a", Event::Leave { tab: on("a"), now: 10.0 }),
        ("leave-b", Event::Leave { tab: on("b"), now: 10.0 }),
        ("tick-early", Event::Tick { now: 10.25 }),
        ("tick-due", Event::Tick { now: 11.0 }),
        ("dismiss", Event::Dismiss),
    ];
    let order = ["enter-a", "enter-b", "leave-a", "leave-b", "tick-early", "tick-due", "dismiss"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the tab preview machine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Away", "Waiting", "Shown", "Warm", "Resting"],
        event_variants: &["Enter", "Leave", "Tick", "Dismiss"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";
const WAIT_A: &str = "Waiting(a@10.75) [Wake(10.75)]";

/// One line per state, its outcomes in the order of the events. `Waiting(a@10.75)`: the card of tab `a` is due at second 10.75.
const TABLE: &[(&str, &[&str])] = &[
    ("away", &[WAIT_A, "Waiting(b@10.75) [Wake(10.75)]", I, I, I, I, I]),
    ("waiting-a", &[WAIT_A, "Waiting(b@10.75) [Wake(10.75)]", "Away", WAIT_A, WAIT_A, "Shown(a) [Draw]", "Resting(a)"]),
    ("shown-a", &[I, "Shown(b) [Draw]", "Warm(10.5) [Draw, Wake(10.5)]", I, I, I, "Resting(a) [Draw]"]),
    ("warm", &["Shown(a) [Draw]", "Shown(b) [Draw]", "Warm(10.5) [Wake(10.5)]", "Warm(10.5) [Wake(10.5)]", "Warm(10.5) [Wake(10.5)]", "Away", "Away"]),
    ("resting-a", &[I, "Waiting(b@10.75) [Wake(10.75)]", "Away", I, I, I, I]),
];

#[test]
fn an_idle_machine_asks_for_no_wake() {
    for state in [State::Away, State::Shown { tab: on("a") }, State::Resting { tab: on("a") }] {
        let mut state = state;
        assert!(step(&mut state, Event::Tick { now: 99.0 }).is_empty(), "a tick of a machine with nothing counting says nothing: {state:?}");
        assert!(state.is_quiet());
    }
}
