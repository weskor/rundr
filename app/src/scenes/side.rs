//! Scenes of the side region: the Changes view and the Files pane beside the terminals. Each is a base scene (the Changes view of `change-review`, the Files pane of `files-tree`) with the
//! region put in a state; the window's size and the theme are the run's (`scripts/look.sh shell --size 1920x1080`; the narrow window's automatic maximise is `--size 700x500`).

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
    let panel = super::seam("RUNDR_PANEL_W");
    if panel.as_deref() == Some("max") { s.side_put("sp1", State::Maximised { tabs: Tabs::one(Changes), by: rundr_feature_side::By::Person }) }
    if let Some(w) = panel.and_then(|w| w.parse::<f32>().ok()) { s.ui.side.entry("sp1".to_owned()).or_default().terminal_width = Some(rundr_kernel::args::window_width() - 240.0 - 24.0 - w) }
    screen(s, "p1", "t1", TESTS);
    focus(s, "p1");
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
    if let Some(ui) = s.ui.change.get_mut("sp1").filter(|_| rundr_kernel::args::window_width() >= 1200.0) {
        ui.tree = rundr_change::tree::Pref::Shown;
    }
    s.ui.side.entry("sp1".to_owned()).or_default().terminal_width = Some(200.0);
}

/// The scenes the side region's poses start from: the panel in front beside the terminals, the keyboard in the terminals (F6 goes from there).
pub const SCENES: &[super::Scene] = &[
    ("change-side", |s| wide(s, "change-review", Changes)),
    ("change-overview-side", |s| wide(s, "change-discussion-overview", Changes)),
    ("side-agents", agents),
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

/// An agent's terminal with its changes beside it, and an agent in every state in the sidebar: the README's picture (`scripts/readme-images.sh`).
pub fn agents(s: &mut Rundr) {
    put(s, "change-review", beside(Changes, None, Focus::Panel));
    let agents = [("t1", "Fix the failing palette test", "working"), ("t10", "Remove the old toast code", "blocked"), ("t11", "Write the changelog", "working"), ("t12", "Name the socket after the user", "idle")];
    listing(s, agents.iter().map(|(t, title, word)| json!({ "address": t, "argv": ["claude"], "title": title, "state": "live", "status": { "state": word, "app": "claude-code" } })).collect());
    for (n, (t, _, word)) in agents.iter().enumerate() {
        if n > 0 { s.model.add_tab("sp2", rundr_core::model::Tab::new(&format!("tab1{n}"), "agent", &format!("p1{n}"), t)); }
        for (word, seen) in [("working", true), (*word, *word != "idle")] { s.model.set_word(t, Some(word.into()), Some("claude-code".into()), seen); }
    }
    s.model.select_tab("tab1");
    screen(s, "p1", "t1", AGENT_BUSY);
}

/// The divider being dragged: a line runs along it.
pub fn dragging(s: &mut Rundr) {
    put(s, "change-review", beside(Changes, None, Focus::Panel));
    s.side.resize = resize::State::Dragging { from: 700.0, was: None };
}
