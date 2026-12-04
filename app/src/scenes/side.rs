//! Scenes of the side region: the Changes view and the Files pane beside the terminals. Each is a base scene (the Changes view of `change-review`, the Files pane of `files-tree`) with the
//! region put in a state; the window's size and the theme are the run's (`scripts/look.sh shell --size 1920x1080`; the narrow window's automatic maximise is `--size 700x500`). The scenes
//! from before the region draw their panel maximised, as the tab was (`side::hosts`); these are the ones that are about it.

use super::{AGENT_BUSY, TESTS, focus, listing, screen};
use crate::state::Rundr;
use rundr_core::layout::Axis;
use rundr_feature_side::{Focus, State, Tabs, resize};
use rundr_ui::window::Panel::{self, Changes};
use serde_json::json;

/// `base`'s scene, its space's terminals drawn, and `sp1`'s region in `state`.
pub fn put(s: &mut Rundr, base: &str, state: State) {
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == base).unwrap_or_else(|| panic!("no scene {base}"));
    build(s);
    s.side_put("sp1", state);
    // `RUNDR_PANEL_W=352` draws the region's panel that wide (the terminals take the rest of a window `--size` wide), `max` maximises it: what the bar gives up at each width, looked at.
    let window = std::env::args().skip_while(|a| a != "--size").nth(1).and_then(|v| v.split('x').next().and_then(|w| w.parse::<f32>().ok())).unwrap_or(1280.0);
    match super::seam("RUNDR_PANEL_W").as_deref() {
        Some("max") => s.side_put("sp1", State::Maximised { tabs: Tabs::one(Changes), by: rundr_feature_side::By::Person }),
        Some(w) => {
            if let Ok(w) = w.parse::<f32>() {
                s.ui.side.entry("sp1".to_owned()).or_default().terminal_width = Some(window - 240.0 - 24.0 - w);
            }
        }
        None => {}
    }
    screen(s, "p1", "t1", TESTS);
    focus(s, "p1");
}

/// Open beside the terminals: `front`, and `behind` if both are open, with the keyboard in `focus`.
pub const fn beside(front: Panel, behind: Option<Panel>, focus: Focus) -> State {
    State::Open { tabs: Tabs { front, behind }, focus }
}

/// A tab of two panes and the agent's, with the Changes view beside them.
pub fn split(s: &mut Rundr) {
    put(s, "change-review", beside(Changes, None, Focus::Panel));
    let shell = |t: &str| json!({ "address": t, "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" });
    listing(s, json!([shell("t1"), shell("t2"), json!({ "address": "t9", "argv": ["claude"], "title": "agent", "state": "live", "status": { "state": "working", "app": "claude-code" } })]));
    s.model.split("p1", Axis::Row, "p9", "t9");
    screen(s, "p9", "t9", AGENT_BUSY);
}

/// The divider being dragged: the pill is `icon` and a line runs along it.
pub fn dragging(s: &mut Rundr) {
    put(s, "change-review", beside(Changes, None, Focus::Panel));
    s.side.resize = resize::State::Dragging { from: 700.0, was: None };
}
