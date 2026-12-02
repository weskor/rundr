//! The drag machine on its own: what a press, a move, a hold, a release and an Escape do to it, and what a pointer at a point is over. Geometry is
//! given, never measured, so every transition is one line.

use super::machine::{COMBINE_DWELL_SECS, Dwell, Effect, Event, Geometry, Indicator, Intent, SLOP, Source, SpaceRow, State, step};
use rundr_core::layout::Edge;

/// A strip of three tabs 130 wide with 6 between them at y 8, a band 44 tall; two spaces' rows (the first is where the tabs are, so it takes none); two panes side by side.
fn geometry() -> Geometry {
    Geometry {
        strip: Some([0.0, 0.0, 1000.0, 44.0]),
        tabs: vec![("a".into(), [10.0, 8.0, 130.0, 28.0]), ("b".into(), [146.0, 8.0, 130.0, 28.0]), ("c".into(), [282.0, 8.0, 130.0, 28.0])],
        spaces: vec![
            SpaceRow { space: "sp1".into(), rect: [0.0, 60.0, 260.0, 28.0], accepts: false },
            SpaceRow { space: "sp2".into(), rect: [0.0, 90.0, 260.0, 28.0], accepts: true },
        ],
        panes: vec![("p1".into(), [270.0, 60.0, 400.0, 500.0]), ("p2".into(), [680.0, 60.0, 300.0, 500.0])],
    }
}

fn tab(id: &str) -> Source {
    Source::Tab { tab: id.into(), shown: false, alone: false }
}

fn pane(id: &str) -> Source {
    Source::Pane { pane: id.into(), only: false }
}

/// Presses on `source` and drags to `at` (far enough to be a drag), at time `now`.
fn lift(source: Source, at: [f32; 2], now: f64) -> State {
    let mut state = State::Idle;
    step(&mut state, Event::Down { source, touch: false });
    step(&mut state, Event::Move { at, dx: 40.0, dy: 0.0, grab: [5.0, 5.0], geometry: Some(geometry()), now });
    state
}

fn move_to(state: &mut State, at: [f32; 2], now: f64) -> Effect {
    step(state, Event::Move { at, dx: 80.0, dy: 0.0, grab: [5.0, 5.0], geometry: None, now })
}

#[test]
fn a_press_becomes_a_drag_only_past_the_slop_and_with_the_geometry_measured() {
    let mut state = State::Idle;
    assert_eq!(step(&mut state, Event::Down { source: tab("a"), touch: false }), Effect::None);
    assert!(matches!(state, State::Pending { .. }));
    // Under the slop: still a press.
    let near = Event::Move { at: [20.0, 20.0], dx: SLOP - 1.0, dy: 0.0, grab: [0.0; 2], geometry: Some(geometry()), now: 0.0 };
    assert_eq!(step(&mut state, near), Effect::None);
    assert!(matches!(state, State::Pending { .. }));
    // Past it, with no geometry to hit-test against: still a press (the host measures it when a press may become a drag).
    let blind = Event::Move { at: [20.0, 20.0], dx: SLOP + 1.0, dy: 0.0, grab: [0.0; 2], geometry: None, now: 0.0 };
    assert_eq!(step(&mut state, blind), Effect::None);
    assert!(matches!(state, State::Pending { .. }));
    let far = Event::Move { at: [20.0, 20.0], dx: SLOP + 1.0, dy: 0.0, grab: [0.0; 2], geometry: Some(geometry()), now: 0.0 };
    assert!(matches!(step(&mut state, far), Effect::Redraw { .. }));
    assert!(state.active());
    // A finger's slop is twice a mouse's.
    let mut touch = State::Idle;
    step(&mut touch, Event::Down { source: tab("a"), touch: true });
    let six = Event::Move { at: [20.0, 20.0], dx: 6.0, dy: 0.0, grab: [0.0; 2], geometry: Some(geometry()), now: 0.0 };
    step(&mut touch, six);
    assert!(!touch.active(), "6 points are a finger's wobble");
}

#[test]
fn a_press_that_never_travelled_is_a_click_and_the_one_after_a_drag_is_not() {
    let mut state = State::Idle;
    step(&mut state, Event::Down { source: tab("a"), touch: false });
    assert_eq!(step(&mut state, Event::Up), Effect::None, "a press released in place commits nothing");
    assert_eq!(step(&mut state, Event::Press), Effect::Click);
    let mut state = lift(tab("a"), [400.0, 20.0], 0.0);
    step(&mut state, Event::Up);
    assert_eq!(state, State::Dropped);
    assert_eq!(step(&mut state, Event::Press), Effect::None, "the click a drop leaves behind does nothing");
    step(&mut state, Event::Down { source: tab("b"), touch: false });
    assert!(matches!(state, State::Pending { .. }), "the next press starts again");
}

#[test]
fn a_tab_over_the_far_half_of_a_tab_lands_after_it_with_a_line_at_the_seam() {
    let state = lift(tab("a"), [400.0, 20.0], 0.0);
    assert_eq!(state.intent(), Some(&Intent::PlaceTab { tab: "a".into(), anchor: "c".into(), before: false }));
    assert_eq!(state.indicator(), Some(&Indicator::Line { x: 415.0, y: 12.0, h: 20.0 }));
    let state = lift(tab("c"), [150.0, 20.0], 0.0);
    assert_eq!(state.intent(), Some(&Intent::PlaceTab { tab: "c".into(), anchor: "b".into(), before: true }), "the near half of b");
    assert_eq!(state.indicator(), Some(&Indicator::Line { x: 143.0, y: 12.0, h: 20.0 }));
    // Past the last tab, and before the first: the ends.
    assert_eq!(lift(tab("a"), [900.0, 20.0], 0.0).intent(), Some(&Intent::PlaceTab { tab: "a".into(), anchor: "c".into(), before: false }));
    assert_eq!(lift(tab("c"), [2.0, 20.0], 0.0).intent(), Some(&Intent::PlaceTab { tab: "c".into(), anchor: "a".into(), before: true }));
    // In the gap between two: before the one that follows it.
    assert_eq!(lift(tab("c"), [143.0, 20.0], 0.0).intent(), Some(&Intent::PlaceTab { tab: "c".into(), anchor: "b".into(), before: true }));
}

#[test]
fn a_place_a_tab_already_has_is_no_target_and_a_release_there_does_nothing() {
    // b is between a and c: before c, after a, and over itself are all where it is.
    for at in [[300.0, 20.0], [120.0, 20.0], [200.0, 20.0]] {
        let mut state = lift(tab("b"), at, 0.0);
        assert_eq!((state.intent(), state.indicator()), (None, None), "{at:?}");
        assert_eq!(step(&mut state, Event::Up), Effect::Cancelled);
        assert!(!state.active());
    }
}

#[test]
fn a_tab_on_a_space_row_joins_that_space_unless_it_is_its_own_or_its_last_tab() {
    let state = lift(tab("a"), [100.0, 100.0], 0.0);
    assert_eq!(state.intent(), Some(&Intent::JoinSpace { tab: "a".into(), space: "sp2".into() }));
    assert!(matches!(state.indicator(), Some(Indicator::JoinSpace { space, .. }) if space == "sp2"));
    assert_eq!(lift(tab("a"), [100.0, 70.0], 0.0).intent(), None, "its own space's row takes nothing");
    let alone = Source::Tab { tab: "a".into(), shown: false, alone: true };
    assert_eq!(lift(alone, [100.0, 100.0], 0.0).intent(), None, "a space keeps at least one tab");
}

#[test]
fn a_tab_held_over_another_for_the_dwell_combines_with_it_and_moving_off_forgets_it() {
    // c is the shown... no: a is lifted over c's middle.
    let mut state = lift(tab("a"), [347.0, 20.0], 1.0);
    assert_eq!(state.indicator().map(|i| matches!(i, Indicator::Line { .. })), Some(true), "until it has been held, the line");
    assert!(matches!(&state, State::Dragging { dwell: Dwell::Waiting { tab, .. }, .. } if tab == "c"));
    let due = state.dwell_due().unwrap();
    assert!((due - (1.0 + COMBINE_DWELL_SECS)).abs() < 1e-9);
    // Before the due time a tick only waits (and asks to be woken for what is left).
    match step(&mut state, Event::Tick { now: 1.1 }) {
        Effect::Redraw { wake_after: Some(left) } => assert!((left.as_secs_f64() - 0.12).abs() < 0.01),
        other => panic!("{other:?}"),
    }
    assert!(!state.armed("c"));
    // At it, armed: the ring, and the release combines.
    assert_eq!(step(&mut state, Event::Tick { now: 1.23 }), Effect::Redraw { wake_after: None });
    assert!(state.armed("c"));
    assert!(matches!(state.indicator(), Some(Indicator::CombineTab { tab, .. }) if tab == "c"));
    assert_eq!(step(&mut state, Event::Up), Effect::Commit { intent: Intent::CombineTabs { source: "a".into(), target: "c".into() } });
    // Off it before the due time: the count starts again on whatever it is over.
    let mut state = lift(tab("a"), [347.0, 20.0], 1.0);
    move_to(&mut state, [800.0, 20.0], 1.1);
    assert_eq!(state.dwell_due(), None);
    assert_eq!(step(&mut state, Event::Tick { now: 1.3 }), Effect::None, "no count, nothing to arm");
    // Over the seam of a tab (not its middle) it never arms.
    let state = lift(tab("a"), [283.0, 20.0], 1.0);
    assert_eq!(state.dwell_due(), None);
}

#[test]
fn an_armed_tab_stays_armed_for_a_wobble_and_is_let_go_of_when_the_pointer_leaves() {
    let mut state = lift(tab("a"), [347.0, 20.0], 1.0);
    step(&mut state, Event::Tick { now: 1.3 });
    move_to(&mut state, [340.0, 24.0], 1.4);
    assert!(state.armed("c"));
    move_to(&mut state, [800.0, 24.0], 1.5);
    assert!(!state.armed("c"));
    assert_eq!(state.intent().map(|i| matches!(i, Intent::PlaceTab { .. })), Some(true));
}

#[test]
fn a_tab_on_the_edge_of_a_pane_of_the_shown_tab_splits_it_and_not_in_the_middle_or_on_its_own_panes() {
    let state = lift(tab("b"), [275.0, 300.0], 0.0);
    assert_eq!(state.intent(), Some(&Intent::SplitInto { tab: "b".into(), pane: "p1".into(), edge: Edge::Left }));
    assert!(matches!(state.indicator(), Some(Indicator::Zone { pane, edge: Some(Edge::Left), rect }) if pane == "p1" && *rect == [270.0, 60.0, 200.0, 500.0]));
    let state = lift(tab("b"), [975.0, 300.0], 0.0);
    assert_eq!(state.intent(), Some(&Intent::SplitInto { tab: "b".into(), pane: "p2".into(), edge: Edge::Right }));
    assert_eq!(lift(tab("b"), [470.0, 300.0], 0.0).intent(), None, "the middle of a pane is not a place for a tab");
    let shown = Source::Tab { tab: "a".into(), shown: true, alone: false };
    assert_eq!(lift(shown, [275.0, 300.0], 0.0).intent(), None, "the shown tab is these panes");
}

#[test]
fn a_pane_on_another_panes_edge_moves_beside_it_and_on_its_middle_swaps() {
    assert_eq!(lift(pane("p1"), [975.0, 300.0], 0.0).intent(), Some(&Intent::MovePane { pane: "p1".into(), target: "p2".into(), edge: Some(Edge::Right) }));
    assert_eq!(lift(pane("p1"), [830.0, 300.0], 0.0).intent(), Some(&Intent::MovePane { pane: "p1".into(), target: "p2".into(), edge: None }));
    let state = lift(pane("p1"), [830.0, 300.0], 0.0);
    assert!(matches!(state.indicator(), Some(Indicator::Zone { edge: None, rect, .. }) if *rect == [680.0, 60.0, 300.0, 500.0]));
    assert_eq!(lift(pane("p1"), [400.0, 300.0], 0.0).intent(), None, "over itself");
    assert_eq!(lift(pane("p1"), [5.0, 300.0], 0.0).intent(), None, "over nothing");
}

#[test]
fn a_pane_header_on_the_strip_becomes_a_tab_between_two_and_a_lone_pane_does_not() {
    let state = lift(pane("p1"), [300.0, 20.0], 0.0);
    assert_eq!(state.intent(), Some(&Intent::PaneToTab { pane: "p1".into(), anchor: "c".into(), before: true }));
    assert_eq!(lift(pane("p1"), [900.0, 20.0], 0.0).intent(), Some(&Intent::PaneToTab { pane: "p1".into(), anchor: "c".into(), before: false }));
    let lone = Source::Pane { pane: "p1".into(), only: true };
    assert_eq!(lift(lone, [300.0, 20.0], 0.0).intent(), None);
}

#[test]
fn escape_and_a_release_over_nothing_end_the_drag_without_an_intent() {
    for at in [[300.0, 20.0], [100.0, 100.0], [275.0, 300.0]] {
        let mut state = lift(tab("a"), at, 0.0);
        assert!(state.intent().is_some(), "{at:?} is a target");
        assert_eq!(step(&mut state, Event::Cancel), Effect::Cancelled);
        assert!(!state.active() && state.indicator().is_none() && state.pointer().is_none(), "nothing of the drag is left");
    }
    let mut state = lift(pane("p1"), [5.0, 300.0], 0.0);
    assert_eq!(step(&mut state, Event::Up), Effect::Cancelled, "over nothing");
    // A cancel before the press became a drag is nothing.
    let mut pending = State::Idle;
    step(&mut pending, Event::Down { source: tab("a"), touch: false });
    assert_eq!(step(&mut pending, Event::Cancel), Effect::None);
    assert_eq!(pending, State::Idle);
}

#[test]
fn the_lifted_thing_hangs_from_the_pointer_where_it_was_taken() {
    let mut state = lift(tab("a"), [400.0, 20.0], 0.0);
    move_to(&mut state, [420.0, 30.0], 0.1);
    assert_eq!(state.pointer(), Some(([420.0, 30.0], [5.0, 5.0])));
    assert_eq!(state.dragging_tab(), Some("a"));
    assert_eq!(state.dragging_pane(), None);
}
