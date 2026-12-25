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
    use rundr_core::model::{Model, Tab};
    let mut m = Model::default();
    m.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    m.split("p1", rundr_core::layout::Axis::Row, "p2", "t2");
    m.split("p2", rundr_core::layout::Axis::Row, "p3", "t3");
    let root = &m.tabs().next().expect("one tab").root;
    let widths: Vec<(String, f32)> = pane_widths(root, 2000.0, None, 10.0);
    let ids: Vec<&str> = widths.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["p1", "p2", "p3"]);
    // Splitting the second half again gives weights 2, 1 and 1 in one row: 2000 less two dividers, shared (wide enough that no floor holds).
    assert_eq!(widths.iter().map(|(_, w)| w.round() as i32).collect::<Vec<_>>(), [990, 495, 495]);
    assert_eq!(pane_widths(root, 2000.0, Some("p3"), 10.0).len(), 2, "the floating pane is not in the tree's widths");
}

// At a laptop's width a three-way split keeps all its panes, each at its floor; one is shown alone only when the floors and the seams do not fit.
#[test]
fn every_pane_keeps_its_floor_while_the_floors_fit_and_the_split_is_judged_by_them_alone() {
    use rundr_core::layout::Axis;
    use rundr_core::model::{Model, Tab};
    let tab = |nested: bool| {
        let mut m = Model::default();
        m.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
        m.split("p1", Axis::Row, "p2", "t2");
        m.split("p2", if nested { Axis::Column } else { Axis::Row }, "p3", "t3");
        m.tabs().next().expect("one tab").root.clone()
    };
    let gap = 10.0;
    // The room is the window less the sidebar (240) and the margins (2 x 8): 1280, 1000 and 860 wide.
    for (window, fits_three_in_a_row) in [(1280.0, true), (1000.0, false), (860.0, false)] {
        let room = window - 240.0 - 16.0;
        let row = tab(false);
        let widths = pane_widths(&row, room, None, gap);
        assert_eq!(widths.len(), 3);
        assert_eq!(min_width(&row, None, gap) <= room, fits_three_in_a_row, "three in a row at {window}");
        if fits_three_in_a_row {
            assert!(widths.iter().all(|(_, w)| *w >= PANE_MIN_W - 0.01), "every pane is held at its floor at {window}: {widths:?}");
            assert!((widths.iter().map(|(_, w)| w).sum::<f32>() + 2.0 * gap - room).abs() < 0.1, "and the room is shared whole");
        }
        // One pane beside a column of two: the column needs one floor, so it fits wherever two columns fit.
        let nested = tab(true);
        let widths = pane_widths(&nested, room, None, gap);
        assert_eq!(min_width(&nested, None, gap) <= room, room >= 2.0 * PANE_MIN_W + gap, "nested at {window}");
        assert!(widths.iter().all(|(_, w)| *w >= PANE_MIN_W - 0.01), "every pane of the nested split is at or over its floor at {window}: {widths:?}");
    }
    // The floor takes its room from the largest sibling: weights 4, 1, 1 in 1000 would give 653, 163, 163.
    let mut root = tab(false);
    let weights = [4.0, 1.0, 1.0];
    for (c, w) in root.children_mut().expect("a row").iter_mut().zip(weights) {
        c.size = Some(Size::Weight { weight: w });
    }
    let widths = pane_widths(&root, 1000.0, None, gap);
    assert_eq!(widths.iter().map(|(_, w)| w.round() as i32).collect::<Vec<_>>(), [340, 320, 320]);
}
