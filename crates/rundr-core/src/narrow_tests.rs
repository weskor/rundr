//! The narrow window's transitions: every state against every event.

use super::*;
use rundr_testkit::machine_table::{self, Spec, outcome};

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


// A pane the window would shrink under its least width is a pane nobody can read; the widths it is judged by are the dividers' and the weights' arithmetic.
#[test]
fn panes_share_what_the_dividers_leave_by_their_weights_and_a_column_gives_each_its_whole_width() {
    use crate::model::{Model, Tab};
    let mut m = Model::default();
    m.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    m.split("p1", crate::layout::Axis::Row, "p2", "t2");
    m.split("p2", crate::layout::Axis::Row, "p3", "t3");
    let root = &m.tabs().next().expect("one tab").root;
    let widths: Vec<(String, f32)> = pane_widths(root, 1000.0, None, 10.0);
    let ids: Vec<&str> = widths.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["p1", "p2", "p3"]);
    // Splitting the second half again gives weights 2, 1 and 1 in one row: 1000 less two dividers, shared.
    assert_eq!(widths.iter().map(|(_, w)| w.round() as i32).collect::<Vec<_>>(), [490, 245, 245]);
    assert_eq!(pane_widths(root, 1000.0, Some("p3"), 10.0).len(), 2, "the floating pane is not in the tree's widths");
}
