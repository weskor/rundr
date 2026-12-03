//! The tab preview machine: every state against every event, then the stories of OpenCode's rules (a delay, a streak while hopping across tabs, nothing after a key).

use crate::machine_table::{self, Spec, outcome};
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

fn feed(state: &mut State, events: impl IntoIterator<Item = Event>) -> Vec<Effect> {
    events.into_iter().flat_map(|e| step(state, e)).collect()
}

#[test]
fn a_card_waits_for_the_delay_and_a_pointer_that_leaves_first_cancels_it() {
    let mut state = State::Away;
    feed(&mut state, [Event::Enter { tab: on("a"), now: 1.0 }, Event::Tick { now: 1.5 }]);
    assert_eq!(state.shown(), None, "0.5 s is under the 0.75 s delay");
    feed(&mut state, [Event::Leave { tab: on("a"), now: 1.6 }, Event::Tick { now: 2.0 }]);
    assert_eq!((state.shown(), state.is_quiet()), (None, true), "the pointer left first: no card, and nothing left to wake for");
    feed(&mut state, [Event::Enter { tab: on("a"), now: 3.0 }, Event::Tick { now: 3.75 }]);
    assert_eq!(state.shown(), Some("a"), "resting 0.75 s shows it");
}

#[test]
fn hopping_to_the_next_tab_within_the_streak_shows_its_card_at_once_and_a_pause_costs_the_delay_again() {
    let mut state = State::Away;
    feed(&mut state, [Event::Enter { tab: on("a"), now: 0.0 }, Event::Tick { now: 0.75 }]);
    assert_eq!(state.shown(), Some("a"));
    // Leaving a closes its card; b is entered 0.2 s later, inside the 0.5 s streak.
    feed(&mut state, [Event::Leave { tab: on("a"), now: 1.0 }, Event::Enter { tab: on("b"), now: 1.2 }]);
    assert_eq!(state.shown(), Some("b"), "no delay for the second card");
    // The pointer leaves everything for longer than the streak: the next tab waits the whole delay again.
    feed(&mut state, [Event::Leave { tab: on("b"), now: 2.0 }, Event::Tick { now: 2.5 }]);
    assert!(state.is_quiet() && state.shown().is_none(), "the streak is over");
    feed(&mut state, [Event::Enter { tab: on("a"), now: 3.0 }, Event::Tick { now: 3.2 }]);
    assert_eq!(state.shown(), None);
}

#[test]
fn a_key_keeps_the_card_away_until_the_pointer_has_left_and_come_back() {
    let mut state = State::Away;
    feed(&mut state, [Event::Enter { tab: on("a"), now: 0.0 }, Event::Tick { now: 0.75 }, Event::Dismiss]);
    assert_eq!(state.shown(), None, "gone on a key");
    feed(&mut state, [Event::Enter { tab: on("a"), now: 1.0 }, Event::Tick { now: 5.0 }]);
    assert_eq!(state.shown(), None, "the same hover does not ask again, however long it lasts");
    feed(&mut state, [Event::Leave { tab: on("a"), now: 6.0 }, Event::Enter { tab: on("a"), now: 6.1 }, Event::Tick { now: 6.85 }]);
    assert_eq!(state.shown(), Some("a"), "back on the tab, it asks again");
}

#[test]
fn an_idle_machine_asks_for_no_wake() {
    for state in [State::Away, State::Shown { tab: on("a") }, State::Resting { tab: on("a") }] {
        let mut state = state;
        assert!(step(&mut state, Event::Tick { now: 99.0 }).is_empty(), "a tick of a machine with nothing counting says nothing: {state:?}");
        assert!(state.is_quiet());
    }
}
