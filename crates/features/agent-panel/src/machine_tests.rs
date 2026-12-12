//! The form's phases: every state against every event.

use super::*;
use rundr_testkit::machine_table::{self, Spec, matrix, outcome};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Filling => "Filling",
        State::Settling(_) => "Settling",
        State::Sent => "Sent",
        State::Refused(_) => "Refused",
        State::Answered => "Answered",
        State::Ended => "Ended",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Send { .. } => "Send",
        Event::Refused(_) => "Refused",
        Event::Snapshot { .. } => "Snapshot",
        Event::Replaced { .. } => "Replaced",
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = format!("{s:?}");
    let effects = step(&mut s, e);
    outcome(&before, &format!("{s:?}"), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

const EVENTS: [&str; 7] = ["send", "send after the dwell", "refused", "snapshot says nothing new", "snapshot says answered", "snapshot says ended", "replaced"];

/// The instant the showing replaced another in the table: the dwell ends `DWELL_MS` later.
const AT: Ms = 1_000;

#[test]
fn every_state_meets_every_event() {
    let table = matrix(&EVENTS, &[
        ("filling", &["Sent [SendAnswer]", "Sent [SendAnswer]", "ignored", "ignored", "Answered", "Ended", "Settling(1400)"]),
        ("settling", &["ignored", "Sent [SendAnswer]", "ignored", "ignored", "Answered", "Ended", "ignored"]),
        ("sent", &["ignored", "ignored", "Refused(\"no\")", "ignored", "Answered", "Ended", "Settling(1400)"]),
        ("refused", &["Sent [SendAnswer]", "Sent [SendAnswer]", "ignored", "ignored", "Answered", "Ended", "Settling(1400)"]),
        ("answered", &["ignored", "ignored", "ignored", "ignored", "ignored", "Ended", "Settling(1400)"]),
        ("ended", &["ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "Settling(1400)"]),
    ]);
    machine_table::check(Spec {
        what: "the Agent panel's form",
        states: vec![
            ("filling", State::Filling),
            ("settling", State::Settling(AT + DWELL_MS)),
            ("sent", State::Sent),
            ("refused", State::Refused("the agent was replaced".into())),
            ("answered", State::Answered),
            ("ended", State::Ended),
        ],
        events: vec![
            ("send", Event::Send { now: AT }),
            ("send after the dwell", Event::Send { now: AT + DWELL_MS }),
            ("refused", Event::Refused("no".into())),
            ("snapshot says nothing new", Event::Snapshot { answered: false, ended: false }),
            ("snapshot says answered", Event::Snapshot { answered: true, ended: false }),
            ("snapshot says ended", Event::Snapshot { answered: false, ended: true }),
            ("replaced", Event::Replaced { now: AT }),
        ],
        state_variant,
        event_variant,
        state_variants: &["Filling", "Settling", "Sent", "Refused", "Answered", "Ended"],
        event_variants: &["Send", "Refused", "Snapshot", "Replaced"],
        run,
        table: &table,
    });
}

/// The harm: a press or a submit in the first 400 ms of a showing that replaced another is taken by nothing, and one at 400 ms is.
#[test]
fn a_replacing_showing_takes_nothing_for_the_dwell() {
    let mut s = State::default();
    step(&mut s, Event::Replaced { now: AT });
    assert!(s.is_live(), "drawn as live all the while");
    for now in [AT, AT + 1, AT + DWELL_MS - 1] {
        assert!(!s.takes(now) && step(&mut s, Event::Send { now }).is_empty(), "at {now}");
    }
    assert!(s.takes(AT + DWELL_MS) && !step(&mut s, Event::Send { now: AT + DWELL_MS }).is_empty());
}

/// The harm: the clock set back (a time more than a dwell before the instant the dwell ends) must not leave the controls dropping every press for ever.
#[test]
fn a_clock_set_back_does_not_keep_the_dwell() {
    let mut s = State::Settling(AT + DWELL_MS);
    assert!(!s.takes(AT) && !s.takes(AT + DWELL_MS - 1), "inside the dwell: nothing");
    assert!(s.takes(AT - 1), "before the showing arrived: the dwell is over");
    assert!(!step(&mut s, Event::Send { now: AT - 1 }).is_empty());
}
