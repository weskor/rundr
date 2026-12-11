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
    let window = window_width();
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

/// The width of the window this run draws (`--size`).
fn window_width() -> f32 {
    std::env::args().skip_while(|a| a != "--size").nth(1).and_then(|v| v.split('x').next().and_then(|w| w.parse::<f32>().ok())).unwrap_or(1280.0)
}

/// Open beside the terminals: `front`, and `behind` if both are open, with the keyboard in `focus`.
pub const fn beside(front: Panel, behind: Option<Panel>, focus: Focus) -> State {
    State::Open { tabs: Tabs { front, behind, last: None }, focus }
}

/// The panel in front beside the terminals, wide enough for what it holds (the Changes view's tree is the person's to open under 900 pt: it is open here, and the sidebar is the rail), the keyboard in the terminals: the scene
/// the region's poses start from.
pub fn wide(s: &mut Rundr, base: &str, panel: Panel) {
    put(s, base, beside(panel, None, Focus::Terminal));
    s.ui.sidebar_width = crate::state::SIDEBAR_MIN;
    // Under about 1200 pt the card is under the 768 the tree needs: opened by hand it would be a sheet over the diff, which is another state.
    if let Some(ui) = s.ui.change.get_mut("sp1").filter(|_| window_width() >= 1200.0) {
        ui.tree = rundr_change::tree::Pref::Shown;
    }
    s.ui.side.entry("sp1".to_owned()).or_default().terminal_width = Some(200.0);
}

/// The scenes the side region's poses start from: the panel in front beside the terminals, the keyboard in the terminals (F6 goes from there).
pub const SCENES: &[super::Scene] = &[
    ("change-side", |s| wide(s, "change-review", Changes)),
    ("change-overview-side", |s| wide(s, "change-discussion-overview", Changes)),
    ("files-side", |s| wide(s, "files-tree", Panel::Files)),
];

/// A tab of two panes and the agent's, with the Changes view beside them.
pub fn split(s: &mut Rundr) {
    put(s, "change-review", beside(Changes, None, Focus::Panel));
    let shell = |t: &str| json!({ "address": t, "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" });
    listing(s, json!([shell("t1"), shell("t2"), json!({ "address": "t9", "argv": ["claude"], "title": "agent", "state": "live", "status": { "state": "working", "app": "claude-code" } })]));
    s.model.split("p1", Axis::Row, "p9", "t9");
    screen(s, "p9", "t9", AGENT_BUSY);
}

/// The divider being dragged: a line runs along it.
pub fn dragging(s: &mut Rundr) {
    put(s, "change-review", beside(Changes, None, Focus::Panel));
    s.side.resize = resize::State::Dragging { from: 700.0, was: None };
}
