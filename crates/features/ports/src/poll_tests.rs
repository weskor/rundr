//! The poll machine: every state against every event, then what a person would notice: nothing is looked at while the window is hidden, a look is never doubled, and it comes back at once.

use crate::poll::{EVERY, Effect, Event, State, step};
use rundr_testkit::machine_table::{self, Spec, outcome};

fn label(s: &State) -> String {
    match s {
        State::Resting { due } => format!("Resting({due:.1})"),
        State::Looking => "Looking".into(),
        State::Hidden => "Hidden".into(),
        State::HiddenLooking => "HiddenLooking".into(),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Resting { .. } => "Resting",
        State::Looking => "Looking",
        State::Hidden => "Hidden",
        State::HiddenLooking => "HiddenLooking",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Shown => "Shown",
        Event::Hid => "Hid",
        Event::Tick { .. } => "Tick",
        Event::Answered { .. } => "Answered",
    }
}

const I: &str = "ignored";

#[test]
fn every_state_meets_every_event() {
    let states = vec![("resting", State::Resting { due: 10.0 }), ("looking", State::Looking), ("hidden", State::Hidden), ("hidden-looking", State::HiddenLooking)];
    let events = vec![("shown", Event::Shown), ("hid", Event::Hid), ("tick-early", Event::Tick { now: 9.0 }), ("tick-due", Event::Tick { now: 10.0 }), ("answered", Event::Answered { now: 20.0 })];
    let order = ["shown", "hid", "tick-early", "tick-due", "answered"];
    let table = machine_table::matrix(
        &order,
        &[
            ("resting", &[I, "Hidden", I, "Looking [Look]", I]),
            ("looking", &[I, "HiddenLooking", I, I, "Resting(22.0)"]),
            ("hidden", &["Resting(0.0)", I, I, I, I]),
            ("hidden-looking", &["Looking", I, I, I, "Hidden"]),
        ],
    );
    machine_table::check(Spec {
        what: "the ports' poll",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Resting", "Looking", "Hidden", "HiddenLooking"],
        event_variants: &["Shown", "Hid", "Tick", "Answered"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

fn looks(state: &mut State, events: &[Event]) -> usize {
    events.iter().map(|e| step(state, *e).iter().filter(|f| **f == Effect::Look).count()).sum()
}

#[test]
fn a_look_is_at_most_every_two_seconds_and_never_doubled() {
    let mut s = State::Resting { due: 0.0 };
    let ticks: Vec<Event> = (0..=10).map(|n| Event::Tick { now: f64::from(n) * 0.5 }).collect();
    assert_eq!(looks(&mut s, &ticks), 1, "the first look is out for the whole of those five seconds");
    assert_eq!(s, State::Looking);
    step(&mut s, Event::Answered { now: 5.0 });
    let ticks: Vec<Event> = (0..=8).map(|n| Event::Tick { now: 5.0 + f64::from(n) * 0.5 }).collect();
    assert_eq!(looks(&mut s, &ticks), 1, "the next is due at {}", 5.0 + EVERY);
}

#[test]
fn a_hidden_window_looks_at_nothing_and_looks_at_once_when_it_comes_back() {
    let mut s = State::Resting { due: 0.0 };
    step(&mut s, Event::Hid);
    let ticks: Vec<Event> = (0..100).map(|n| Event::Tick { now: 100.0 + f64::from(n) }).collect();
    assert_eq!(looks(&mut s, &ticks), 0);
    assert_eq!(looks(&mut s, &[Event::Shown, Event::Tick { now: 300.0 }]), 1);
}

#[test]
fn a_look_out_when_the_window_is_hidden_is_not_doubled_by_showing_it_again() {
    let mut s = State::Looking;
    assert_eq!(looks(&mut s, &[Event::Hid, Event::Shown, Event::Tick { now: 50.0 }, Event::Tick { now: 60.0 }]), 0, "its answer is still to come");
    step(&mut s, Event::Answered { now: 60.0 });
    assert_eq!(s, State::Resting { due: 60.0 + EVERY });
}
