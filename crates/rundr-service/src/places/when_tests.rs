//! When the places are read: every state against every event.

use super::when::*;
use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Start => "Start",
        State::Idle { .. } => "Idle",
        State::Running { .. } => "Running",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Look { .. } => "Look",
        Event::Landed { .. } => "Landed",
    }
}

fn keys(keys: &[Key]) -> String {
    keys.iter().map(|(t, f)| format!("{t}@{f}")).collect::<Vec<_>>().join(",")
}

fn show(s: &State) -> String {
    match s {
        State::Start => "Start".into(),
        State::Idle { seen, at, nth } => format!("Idle([{}] at {at} #{nth})", keys(seen)),
        State::Running { seen, at, nth } => format!("Running([{}] at {at} #{nth})", keys(seen)),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

fn a() -> Key {
    ("1".into(), "/w/a".into())
}

fn b() -> Key {
    ("2".into(), "/w/b".into())
}

#[rustfmt::skip]
const TABLE: &[(&str, &str, &str)] = &[
    ("start", "look: none", "Running([] at 50000 #1) [Refresh { nth: 1 }]"),
    ("start", "look: a, 10 s on", "Running([1@/w/a] at 11000 #1) [Refresh { nth: 1 }]"),
    ("start", "look: a, 30 s on", "Running([1@/w/a] at 31000 #1) [Refresh { nth: 1 }]"),
    ("start", "look: a and b, 10 s on", "Running([1@/w/a,2@/w/b] at 11000 #1) [Refresh { nth: 1 }]"),
    ("start", "look: a, the clock back", "Running([1@/w/a] at 500 #1) [Refresh { nth: 1 }]"),
    ("start", "look: a, 5 min on", "Running([1@/w/a] at 301000 #1) [Refresh { nth: 1 }]"),
    ("start", "look: a and b, 5 min on", "Running([1@/w/a,2@/w/b] at 301000 #1) [Refresh { nth: 1 }]"),
    ("start", "look: none, 5 min on", "Running([] at 301000 #1) [Refresh { nth: 1 }]"),
    ("start", "landed: this read", IGNORED),
    ("start", "landed: an older read", IGNORED),
    ("start", "landed: a read that took 40 s", IGNORED),
    ("idle, none", "look: none", IGNORED),
    ("idle, none", "look: a, 10 s on", "Running([1@/w/a] at 11000 #4) [Refresh { nth: 4 }]"),
    ("idle, none", "look: a, 30 s on", "Running([1@/w/a] at 31000 #4) [Refresh { nth: 4 }]"),
    ("idle, none", "look: a and b, 10 s on", "Running([1@/w/a,2@/w/b] at 11000 #4) [Refresh { nth: 4 }]"),
    ("idle, none", "look: a, the clock back", "Running([1@/w/a] at 500 #4) [Refresh { nth: 4 }]"),
    ("idle, none", "look: a, 5 min on", "Running([1@/w/a] at 301000 #4) [Refresh { nth: 4 }]"),
    ("idle, none", "look: a and b, 5 min on", "Running([1@/w/a,2@/w/b] at 301000 #4) [Refresh { nth: 4 }]"),
    ("idle, none", "look: none, 5 min on", IGNORED),
    ("idle, none", "landed: this read", IGNORED),
    ("idle, none", "landed: an older read", IGNORED),
    ("idle, none", "landed: a read that took 40 s", IGNORED),
    ("idle, a", "look: none", "Running([] at 50000 #4) [Refresh { nth: 4 }]"),
    ("idle, a", "look: a, 10 s on", "Idle([1@/w/a] at 1000 #3) [WakeAt(31000)]"),
    ("idle, a", "look: a, 30 s on", "Running([1@/w/a] at 31000 #4) [Refresh { nth: 4 }]"),
    ("idle, a", "look: a and b, 10 s on", "Running([1@/w/a,2@/w/b] at 11000 #4) [Refresh { nth: 4 }]"),
    ("idle, a", "look: a, the clock back", "Running([1@/w/a] at 500 #4) [Refresh { nth: 4 }]"),
    ("idle, a", "look: a, 5 min on", "Running([1@/w/a] at 301000 #4) [Refresh { nth: 4 }]"),
    ("idle, a", "look: a and b, 5 min on", "Running([1@/w/a,2@/w/b] at 301000 #4) [Refresh { nth: 4 }]"),
    ("idle, a", "look: none, 5 min on", "Running([] at 301000 #4) [Refresh { nth: 4 }]"),
    ("idle, a", "landed: this read", IGNORED),
    ("idle, a", "landed: an older read", IGNORED),
    ("idle, a", "landed: a read that took 40 s", IGNORED),
    ("running, a", "look: none", "Running([1@/w/a] at 1000 #3) [WakeAt(301000)]"),
    ("running, a", "look: a, 10 s on", "Running([1@/w/a] at 1000 #3) [WakeAt(301000)]"),
    ("running, a", "look: a, 30 s on", "Running([1@/w/a] at 1000 #3) [WakeAt(301000)]"),
    ("running, a", "look: a and b, 10 s on", "Running([1@/w/a] at 1000 #3) [WakeAt(301000)]"),
    ("running, a", "look: a, the clock back", "Running([1@/w/a] at 500 #4) [Abandon, Refresh { nth: 4 }]"),
    ("running, a", "look: a, 5 min on", "Idle([1@/w/a] at 301000 #3) [Abandon, WakeAt(331000)]"),
    ("running, a", "look: a and b, 5 min on", "Running([1@/w/a,2@/w/b] at 301000 #4) [Abandon, Refresh { nth: 4 }]"),
    ("running, a", "look: none, 5 min on", "Running([] at 301000 #4) [Abandon, Refresh { nth: 4 }]"),
    ("running, a", "landed: this read", "Idle([1@/w/a] at 2000 #3) [Take]"),
    ("running, a", "landed: an older read", IGNORED),
    ("running, a", "landed: a read that took 40 s", "Idle([1@/w/a] at 41000 #3) [Take]"),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "when the tasks' places are read",
        states: vec![
            ("start", State::Start),
            ("idle, none", State::Idle { seen: vec![], at: 1000, nth: 3 }),
            ("idle, a", State::Idle { seen: vec![a()], at: 1000, nth: 3 }),
            ("running, a", State::Running { seen: vec![a()], at: 1000, nth: 3 }),
        ],
        events: vec![
            ("look: none", Event::Look { now: 50_000, keys: vec![] }),
            ("look: a, 10 s on", Event::Look { now: 11_000, keys: vec![a()] }),
            ("look: a, 30 s on", Event::Look { now: 31_000, keys: vec![a()] }),
            ("look: a and b, 10 s on", Event::Look { now: 11_000, keys: vec![a(), b()] }),
            ("look: a, the clock back", Event::Look { now: 500, keys: vec![a()] }),
            ("look: a, 5 min on", Event::Look { now: 301_000, keys: vec![a()] }),
            ("look: a and b, 5 min on", Event::Look { now: 301_000, keys: vec![a(), b()] }),
            ("look: none, 5 min on", Event::Look { now: 301_000, keys: vec![] }),
            ("landed: this read", Event::Landed { nth: 3, now: 2_000 }),
            ("landed: an older read", Event::Landed { nth: 2, now: 2_000 }),
            ("landed: a read that took 40 s", Event::Landed { nth: 3, now: 41_000 }),
        ],
        state_variant,
        event_variant,
        state_variants: &["Start", "Idle", "Running"],
        event_variants: &["Look", "Landed"],
        run,
        table: TABLE,
    });
}

#[test]
fn a_set_that_does_not_change_is_read_every_thirty_seconds_and_an_empty_one_never() {
    let mut s = State::Start;
    assert_eq!(step(&mut s, Event::Look { now: 0, keys: vec![a()] }), [Effect::Refresh { nth: 1 }]);
    step(&mut s, Event::Landed { nth: 1, now: 0 });
    let mut reads = 0;
    for now in (1_000..=95_000).step_by(1_000) {
        if let [Effect::Refresh { nth }] = step(&mut s, Event::Look { now, keys: vec![a()] })[..] {
            reads += 1;
            step(&mut s, Event::Landed { nth, now });
        }
    }
    assert_eq!(reads, 3, "at 30, 60 and 90 s");
    assert!(matches!(step(&mut s, Event::Look { now: 96_000, keys: vec![] })[..], [Effect::Refresh { .. }]), "the set emptied: one read clears the file");
    step(&mut s, Event::Landed { nth: 5, now: 96_000 });
    for now in (97_000..=400_000).step_by(1_000) {
        assert!(step(&mut s, Event::Look { now, keys: vec![] }).is_empty(), "an idle board costs nothing, at {now}");
    }
}

#[test]
fn a_read_that_never_answers_is_given_up_and_its_late_answer_is_dropped() {
    let mut s = State::Start;
    assert_eq!(step(&mut s, Event::Look { now: 0, keys: vec![a()] }), [Effect::Refresh { nth: 1 }]);
    assert_eq!(step(&mut s, Event::Look { now: LIMIT - 1, keys: vec![a()] }), [Effect::WakeAt(LIMIT)], "not yet");
    assert_eq!(step(&mut s, Event::Look { now: LIMIT, keys: vec![a()] }), [Effect::Abandon, Effect::WakeAt(LIMIT + EVERY)]);
    assert_eq!(step(&mut s, Event::Look { now: LIMIT + EVERY, keys: vec![a()] }), [Effect::Refresh { nth: 2 }]);
    assert!(step(&mut s, Event::Landed { nth: 1, now: LIMIT + EVERY }).is_empty(), "the abandoned read's answer, while the next one is out");
    assert_eq!(step(&mut s, Event::Landed { nth: 2, now: LIMIT + EVERY }), [Effect::Take]);
    assert!(step(&mut s, Event::Landed { nth: 1, now: LIMIT + EVERY }).is_empty(), "and after it");
}

#[test]
fn a_read_that_took_thirty_seconds_or_more_is_not_followed_by_another_at_once() {
    let mut s = State::Start;
    assert_eq!(step(&mut s, Event::Look { now: 0, keys: vec![a()] }), [Effect::Refresh { nth: 1 }]);
    assert_eq!(step(&mut s, Event::Landed { nth: 1, now: 45_000 }), [Effect::Take]);
    assert_eq!(step(&mut s, Event::Look { now: 45_000, keys: vec![a()] }), [Effect::WakeAt(75_000)], "30 s after it landed");
    assert_eq!(step(&mut s, Event::Look { now: 75_000, keys: vec![a()] }), [Effect::Refresh { nth: 2 }]);
}
