//! The three machines, every state against every event; then that a round is never doubled and that leaving the page keeps to the slow pace.

use crate::{making, poll};
use rundr_testkit::machine_table::{self, Spec, outcome};

const I: &str = "ignored";

fn poll_label(s: &poll::State) -> String {
    match s {
        poll::State::Away { due } => format!("Away({due:.0})"),
        poll::State::Front { due } => format!("Front({due:.0})"),
        other => format!("{other:?}"),
    }
}

mod reading {
    use super::*;
    use crate::poll::{Effect, Event, State, step};

    #[test]
    fn every_state_meets_every_event() {
        let states = vec![("away", State::Away { due: 10.0 }), ("away-reading", State::AwayReading), ("front", State::Front { due: 10.0 }), ("front-reading", State::FrontReading)];
        let events = vec![
            ("opened", Event::Opened),
            ("left", Event::Left),
            ("early", Event::Tick { now: 9.0 }),
            ("due", Event::Tick { now: 10.0 }),
            ("refresh", Event::Refresh),
            ("answered", Event::Answered { now: 100.0, limited: false }),
            ("limited", Event::Answered { now: 100.0, limited: true }),
        ];
        let order = ["opened", "left", "early", "due", "refresh", "answered", "limited"];
        let table = machine_table::matrix(
            &order,
            &[
                ("away", &["Front(0)", I, I, "AwayReading [Read]", "Away(0)", I, I]),
                ("away-reading", &["FrontReading", I, I, I, I, "Away(1000)", "Away(1000)"]),
                ("front", &[I, "Away(730)", I, "FrontReading [Read]", "Front(0)", I, I]),
                ("front-reading", &[I, "AwayReading", I, I, I, "Front(280)", "Front(1000)"]),
            ],
        );
        machine_table::check(Spec {
            what: "the reading of the forges",
            states,
            events,
            state_variant: |s| match s {
                State::Away { .. } => "Away",
                State::AwayReading => "AwayReading",
                State::Front { .. } => "Front",
                State::FrontReading => "FrontReading",
            },
            event_variant: |e| match e {
                Event::Opened => "Opened",
                Event::Left => "Left",
                Event::Tick { .. } => "Tick",
                Event::Refresh => "Refresh",
                Event::Answered { .. } => "Answered",
            },
            state_variants: &["Away", "AwayReading", "Front", "FrontReading"],
            event_variants: &["Opened", "Left", "Tick", "Refresh", "Answered"],
            run: |mut s, e| {
                let before = poll_label(&s);
                let effects = step(&mut s, e);
                outcome(&before, &poll_label(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
            },
            table: &table,
        });
    }

    #[test]
    fn a_round_is_never_doubled_however_often_the_page_opens() {
        let mut s = State::Away { due: 0.0 };
        let mut reads = 0;
        for event in [Event::Tick { now: 1.0 }, Event::Opened, Event::Tick { now: 2.0 }, Event::Left, Event::Opened, Event::Refresh, Event::Tick { now: 9.0 }] {
            reads += step(&mut s, event).iter().filter(|e| **e == Effect::Read).count();
        }
        assert_eq!(reads, 1);
    }
}

mod checkout {
    use super::*;
    use crate::making::{Event, State};

    fn label(s: &State) -> String {
        match s {
            State::Idle => "Idle".to_owned(),
            State::Making { repo, number } => format!("Making({repo} {number})"),
        }
    }

    #[test]
    fn every_state_meets_every_event() {
        let states = vec![("idle", State::Idle), ("making", State::Making { repo: "a".into(), number: 1 })];
        let events = vec![("pressed", Event::Pressed { repo: "b".into(), number: 2 }), ("ended", Event::Ended)];
        let table = machine_table::matrix(&["pressed", "ended"], &[("idle", &["Making(b 2) [Make]", I]), ("making", &[I, "Idle"])]);
        machine_table::check(Spec {
            what: "the checkout of a request",
            states,
            events,
            state_variant: |s| match s {
                State::Idle => "Idle",
                State::Making { .. } => "Making",
            },
            event_variant: |e| match e {
                Event::Pressed { .. } => "Pressed",
                Event::Ended => "Ended",
            },
            state_variants: &["Idle", "Making"],
            event_variants: &["Pressed", "Ended"],
            run: |mut s, e| {
                let before = label(&s);
                let effects = making::step(&mut s, e);
                outcome(&before, &label(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
            },
            table: &table,
        });
    }
}

mod summaries {
    use super::*;
    use crate::summing::{Event, State, step};

    #[test]
    fn every_state_meets_every_event() {
        let table = machine_table::matrix(&["pressed", "ended"], &[("idle", &["Asking [Ask]", I]), ("asking", &["Stopping [Stop]", "Idle"]), ("stopping", &[I, "Idle"])]);
        machine_table::check(Spec {
            what: "the model asked for summaries",
            states: vec![("idle", State::Idle), ("asking", State::Asking), ("stopping", State::Stopping)],
            events: vec![("pressed", Event::Pressed), ("ended", Event::Ended)],
            state_variant: |s| match s {
                State::Idle => "Idle",
                State::Asking => "Asking",
                State::Stopping => "Stopping",
            },
            event_variant: |e| match e {
                Event::Pressed => "Pressed",
                Event::Ended => "Ended",
            },
            state_variants: &["Idle", "Asking", "Stopping"],
            event_variants: &["Pressed", "Ended"],
            run: |mut s, e| {
                let before = format!("{s:?}");
                let effects = step(&mut s, e);
                outcome(&before, &format!("{s:?}"), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
            },
            table: &table,
        });
    }
}
