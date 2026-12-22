//! The drag machine on its own: what a press, a move, a hold, a release and an Escape do to it, and what a pointer at a point is over. Geometry is
//! given, never measured, so every transition is one line.

use super::machine::{Event, Geometry, Indicator, Intent, Source, SpaceRow, State, step};

/// A strip of three tabs 130 wide with 6 between them at y 8, a band 44 tall; two spaces' rows (the first is where the tabs are, so it takes none); two panes side by side.
fn geometry() -> Geometry {
    Geometry {
        strip: Some([0.0, 0.0, 1000.0, 44.0]),
        tabs: vec![("a".into(), [10.0, 8.0, 130.0, 28.0]), ("b".into(), [146.0, 8.0, 130.0, 28.0]), ("c".into(), [282.0, 8.0, 130.0, 28.0])],
        spaces: vec![
            SpaceRow { space: "sp1".into(), rect: [0.0, 60.0, 260.0, 28.0], accepts: false, parent: None, folder: None },
            SpaceRow { space: "sp2".into(), rect: [0.0, 90.0, 260.0, 28.0], accepts: true, parent: None, folder: None },
        ],
        folders: Vec::new(),
        panes: vec![("p1".into(), [270.0, 60.0, 400.0, 500.0]), ("p2".into(), [680.0, 60.0, 300.0, 500.0])],
    }
}

fn tab(id: &str) -> Source {
    Source::Tab { tab: id.into(), shown: false, alone: false }
}

/// Presses on `source` and drags to `at` (far enough to be a drag), at time `now`.
fn lift(source: Source, at: [f32; 2], now: f64) -> State {
    let mut state = State::Idle;
    step(&mut state, Event::Down { source, touch: false });
    step(&mut state, Event::Move { at, dx: 40.0, dy: 0.0, grab: [5.0, 5.0], geometry: Some(geometry()), now });
    state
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

