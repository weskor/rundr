//! The page's transitions: every state against every event (the table, checked whole by `machine_table`).

use super::mode::*;
use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};

fn variant(s: &State) -> &'static str {
    match s {
        State::Closed => "Closed",
        State::Open => "Open",
        State::Detail => "Detail",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Open => "Open",
        Event::Leave => "Leave",
        Event::Pick => "Pick",
        Event::Back => "Back",
    }
}

fn run(mut s: State, e: Event) -> String {
    let show = |s: &State| variant(s).to_owned();
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

#[test]
fn every_state_meets_every_event() {
    let table = machine_table::matrix(
        &["open", "leave", "pick", "back"],
        &[
            ("closed", &["Open [Fresh]", IGNORED, IGNORED, IGNORED]),
            ("open", &[IGNORED, "Closed", "Detail", IGNORED]),
            ("detail", &[IGNORED, "Closed", IGNORED, "Open"]),
        ],
    );
    machine_table::check(Spec {
        what: "the Board page",
        states: vec![("closed", State::Closed), ("open", State::Open), ("detail", State::Detail)],
        events: vec![("open", Event::Open), ("leave", Event::Leave), ("pick", Event::Pick), ("back", Event::Back)],
        state_variant: variant,
        event_variant,
        state_variants: &["Closed", "Open", "Detail"],
        event_variants: &["Open", "Leave", "Pick", "Back"],
        run,
        table: &table,
    });
}
