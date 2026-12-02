//! The narrow window's transitions: every state against every event.

use super::*;
use crate::machine_table::{self, Spec, outcome};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Wide => "Wide",
        State::Narrow => "Narrow",
        State::DrawerOpen => "DrawerOpen",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Toggle => "Toggle",
        Event::Scrim => "Scrim",
        Event::Escape => "Escape",
        Event::Chose => "Chose",
        Event::Measured { .. } => "Measured",
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = state_variant(&s);
    let effects = step(&mut s, e);
    outcome(before, state_variant(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

#[rustfmt::skip]
const TABLE: &[(&str, &str, &str)] = &[
    ("wide", "toggle", "ignored"),
    ("wide", "scrim", "ignored"),
    ("wide", "escape", "ignored"),
    ("wide", "chose", "ignored"),
    ("wide", "measured narrow", "Narrow"),
    ("wide", "measured wide", "ignored"),
    ("narrow", "toggle", "DrawerOpen [Animate]"),
    ("narrow", "scrim", "ignored"),
    ("narrow", "escape", "ignored"),
    ("narrow", "chose", "ignored"),
    ("narrow", "measured narrow", "ignored"),
    ("narrow", "measured wide", "Wide"),
    ("drawer open", "toggle", "Narrow [Animate, FocusTerminal]"),
    ("drawer open", "scrim", "Narrow [Animate, FocusTerminal]"),
    ("drawer open", "escape", "Narrow [Animate, FocusTerminal]"),
    ("drawer open", "chose", "Narrow [Animate, FocusTerminal]"),
    ("drawer open", "measured narrow", "ignored"),
    ("drawer open", "measured wide", "Wide [FocusTerminal]"),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "the narrow window and its drawer",
        states: vec![("wide", State::Wide), ("narrow", State::Narrow), ("drawer open", State::DrawerOpen)],
        events: vec![
            ("toggle", Event::Toggle),
            ("scrim", Event::Scrim),
            ("escape", Event::Escape),
            ("chose", Event::Chose),
            ("measured narrow", Event::Measured { narrow: true }),
            ("measured wide", Event::Measured { narrow: false }),
        ],
        state_variant,
        event_variant,
        state_variants: &["Wide", "Narrow", "DrawerOpen"],
        event_variants: &["Toggle", "Scrim", "Escape", "Chose", "Measured"],
        run,
        table: TABLE,
    });
}

#[test]
fn every_way_the_drawer_closes_gives_the_keyboard_back() {
    // The toggle, a choice and the window growing past the breakpoint closed it without moving the focus: only the scrim and Escape did.
    for out in [Event::Toggle, Event::Scrim, Event::Escape, Event::Chose, Event::Measured { narrow: false }] {
        let mut s = State::DrawerOpen;
        assert!(step(&mut s, out).contains(&Effect::FocusTerminal), "{out:?}");
        assert_ne!(s, State::DrawerOpen, "{out:?}");
    }
}
