//! Scenes of the floating pane over a split tab (agent `p9`): over the terminals, over the Changes panel maximised, the capsule, the card being moved. The size and theme are the run's
//! (`scripts/look.sh shell --size 1920x1080`); the card is placed in the main area a window that size has.

use crate::scenes::side;
use crate::state::Rundr;
use rundr_feature_float::{Event, grip};
use rundr_feature_side::{By, State, Tabs};
use rundr_ui::window::Panel::Changes;

fn put(s: &mut Rundr, side: State, then: impl FnOnce(&mut Rundr)) {
    // The sidebar is 240 wide beside the terminals and a 52 wide rail over the panel; the main area is 8 in from it.
    let rail = if side == State::Closed { 240.0 } else { 52.0 };
    // `split` builds the window (once: building it twice lists every space and tab twice).
    side::split(s);
    s.side_put("sp1", side);
    let size = std::env::args().skip_while(|a| a != "--size").nth(1).and_then(|v| v.split_once('x').and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?]))).unwrap_or([1280.0, 800.0]);
    let area = [size[0] - rail - 8.0, size[1] - 36.0];
    s.ui.float.area = [rail + 8.0, 36.0, area[0], area[1]];
    s.ui.float.step("sp1", Event::Float { pane: "p9".into(), area });
    then(s);
}

pub fn terminals(s: &mut Rundr) { put(s, State::Closed, |_| {}) }
pub fn over_changes(s: &mut Rundr) { put(s, State::Maximised { tabs: Tabs::one(Changes), by: By::Person }, |_| {}) }
pub fn capsule(s: &mut Rundr) { put(s, State::Closed, |s| drop(s.ui.float.step("sp1", Event::Minimise))) }

pub fn dragging(s: &mut Rundr) {
    put(s, State::Closed, |s| {
        let from = s.float_state().floating().map_or([0.0; 4], |(_, r)| r);
        s.ui.float.grip = grip::State::Active { grip: grip::Grip::Move, press: [0.0, 0.0], from };
    });
}

/// A tab whose only pane floats: the tab shows its empty state with the way back, and the card draws the pane's terminal once.
pub fn only_pane(s: &mut Rundr) {
    side::put(s, "change-review", State::Closed);
    s.side_put("sp1", State::Closed);
    // The layout of a one-pane tab is the pane itself, not a row around it.
    if let Some(tab) = s.model.tab_mut("tab1")
        && let Some(pane) = tab.root.find("p1").cloned()
    {
        tab.root = pane;
    }
    s.ui.float.area = [248.0, 36.0, 1024.0, 764.0];
    s.ui.float.step("sp1", Event::Float { pane: "p1".into(), area: [1024.0, 764.0] });
}
