//! The loading hold: every state against every event, then the cases that tell the story (content at 0.26 s does not flash a skeleton; fast work shows nothing; long work goes at once).

use crate::loading::{Effect, Event, State, gate, step, take_wake, tick};
use rundr_testkit::machine_table::{self, Spec, outcome};

fn label(s: &State) -> String {
    match s {
        State::Hidden => "Hidden".into(),
        State::Waiting { since } => format!("Waiting({since:.2})"),
        State::Holding { until } => format!("Holding({until:.2})"),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::WakeAt(t) => format!("Wake({t:.2})"),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Hidden => "Hidden",
        State::Waiting { .. } => "Waiting",
        State::Holding { .. } => "Holding",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Work { .. } => "Work",
        Event::Idle { .. } => "Idle",
    }
}

#[test]
fn every_state_meets_every_event() {
    let states = vec![("hidden", State::Hidden), ("waiting", State::Waiting { since: 10.0 }), ("holding", State::Holding { until: 10.55 })];
    let events = vec![
        ("work-early", Event::Work { now: 10.1 }),
        ("work-late", Event::Work { now: 10.6 }),
        ("idle-early", Event::Idle { now: 10.1 }),
        ("idle-shown", Event::Idle { now: 10.26 }),
        ("idle-over", Event::Idle { now: 10.6 }),
    ];
    let order = ["work-early", "work-late", "idle-early", "idle-shown", "idle-over"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the loading hold",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Hidden", "Waiting", "Holding"],
        event_variants: &["Work", "Idle"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";

/// `Waiting(10.00)`: the work began at second 10, the indicator shows from 10.25; `Holding(10.55)`: it stays until 10.55 (0.25 s of delay, then 0.3 s on screen).
const TABLE: &[(&str, &[&str])] = &[
    ("hidden", &["Waiting(10.10)", "Waiting(10.60)", I, I, I]),
    ("waiting", &[I, I, "Hidden", "Holding(10.55) [Wake(10.55)]", "Hidden"]),
    ("holding", &["Waiting(10.00)", "Waiting(10.60)", I, I, "Hidden"]),
];

fn ask(key: &str, working: bool, now: f64) -> bool {
    tick(now);
    gate(key, working)
}

#[test]
fn content_that_lands_just_after_the_delay_does_not_flash_a_skeleton() {
    // Work from 0 s; at 0.26 s the indicator has been up for one frame and the content lands: the skeleton stays until 0.55 s, then goes.
    assert!(ask("land-a", true, 0.0));
    assert!(ask("land-a", true, 0.1));
    assert!(ask("land-a", false, 0.26), "held: it has shown, and shows for 0.3 s");
    assert!(ask("land-a", false, 0.5));
    assert!(!ask("land-a", false, 0.56), "the hold is over");
}

#[test]
fn work_done_before_the_delay_shows_nothing_and_work_done_long_after_it_goes_at_once() {
    assert!(ask("land-b", true, 5.0));
    assert!(!ask("land-b", false, 5.2), "never seen: the content is there at once");
    assert!(ask("land-c", true, 5.0));
    assert!(!ask("land-c", false, 7.0), "two seconds of skeleton are enough: no hold on top");
}

#[test]
fn a_hold_asks_for_one_wake_and_one_build_at_its_end_and_a_quiet_site_asks_for_none() {
    assert!(!tick(20.0));
    assert!(ask("land-d", true, 20.0));
    assert_eq!(take_wake(), None, "work going on needs no wake: the indicator animates by itself");
    assert!(ask("land-d", false, 20.3));
    let wait = take_wake().expect("the hold needs a build when it ends");
    assert!((wait - 0.25).abs() < 1e-6, "0.55 s after the start, 0.25 s from now: {wait}");
    assert_eq!(take_wake(), None, "asked once");
    assert!(!tick(20.4), "not over");
    assert!(tick(20.56), "over: build once more");
    assert!(!tick(20.57), "and said once");
    assert!(!gate("land-d", false), "the build lets go of the indicator");
}
