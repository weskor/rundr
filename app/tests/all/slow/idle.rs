//! An idle window draws nothing. The real binary runs headless on a scene with a script on top and stops at two times; what it drew by the first is all it draws by the second (the
//! run's own statistics: `animating frames`). A window that kept drawing frames once everything has landed would burn a core and a battery for nothing. Each case is one test (they run
//! side by side), and a case that is meant to move says so (`Moves`: the script did make the window animate, so the comparison is of a window that had something to settle).
//!
//! A terminal's grid is told its size once per layout change and not once per frame of the animation on the way (a program gets one SIGWINCH): `each_terminal_is_fitted_once_when_first_shown_and_once_per_layout_change`.

use crate::common;

/// What a case expects of the window at the first time.
#[derive(Clone, Copy, PartialEq)]
enum Expect {
    /// It has drawn nothing at all.
    Quiet,
    /// The script moved things: it drew frames, and they are what it draws at the second time too.
    Moves,
    /// Only that it has stopped by the second time.
    Settles,
}

struct Case {
    scene: &'static str,
    script: &'static str,
    size: Option<&'static str>,
    env: &'static [(&'static str, &'static str)],
    /// The two times (seconds on the app's clock) the frame counts are read at.
    at: (f64, f64),
    expect: Expect,
}

const NOTHING: &str = "[]";
/// The buttons a header reveals are built only while the pointer is over it: the pointer goes there first.
const ZOOM: &str = r#"[{"t": 0.3, "type": "move", "key": "header-p2"}, {"t": 0.5, "type": "tap", "key": "zoom-p2"}]"#;
/// Splits the focused pane right: herdr-app's keys differ by platform (`cmd-d` on macOS, `ctrl-shift-o` elsewhere).
const SPLIT: &str = if cfg!(target_os = "macos") { r#"[{"t": 0.5, "type": "key", "name": "d", "cmd": true}]"# } else { r#"[{"t": 0.5, "type": "key", "name": "o", "cmd": true, "shift": true}]"# };
const KEEP: &str = r#"[{"t": 0.5, "type": "tap", "key": "peek-keep"}]"#;
const SORT: &str = r#"[{"t": 0.5, "type": "tap", "key": "agents-sort"}]"#;
const TOGGLE: &str = r#"[{"t": 0.5, "type": "tap", "key": "sidebar-toggle"}]"#;
/// A tab carried over the strip to the far end and let go; the same carried and given up with Escape; one held over another tab long enough for its ring.
const DROP: &str = r#"[{"t": 0.5, "type": "down", "key": "t-tab1"}, {"t": 0.6, "type": "move", "x": 900, "y": 22}, {"t": 0.75, "type": "move", "x": 860, "y": 22}, {"t": 0.8, "type": "up", "x": 860, "y": 22}]"#;
const GIVE_UP: &str = r#"[{"t": 0.5, "type": "down", "key": "t-tab1"}, {"t": 0.6, "type": "move", "x": 900, "y": 22}, {"t": 0.75, "type": "move", "x": 860, "y": 22}, {"t": 1.0, "type": "key", "name": "Escape"}]"#;
const HOLD: &str = r#"[{"t": 0.5, "type": "down", "key": "t-tab3"}, {"t": 0.6, "type": "move", "x": 400, "y": 22}, {"t": 0.7, "type": "move", "key": "t-tab1"}]"#;
const DRAWER_OPEN: &str = r#"[{"t": 0.5, "type": "tap", "key": "titlebar-sidebar-toggle"}]"#;
const DRAWER_OPEN_CLOSE: &str = r#"[{"t": 0.5, "type": "tap", "key": "titlebar-sidebar-toggle"}, {"t": 2.0, "type": "tap", "key": "sidebar-toggle"}]"#;
/// A narrow window that has had a tip card (dismissed), a drawer (opened over a list that scrolls, the wheel moved it, then closed).
const TIP_SCROLLER_DRAWER: &str = r#"[{"t": 0.5, "type": "tap", "key": "toast-dismiss"}, {"t": 1.5, "type": "tap", "key": "titlebar-sidebar-toggle"}, {"t": 2.5, "type": "wheel", "key": "agents-list", "dy": -60}, {"t": 3.5, "type": "tap", "key": "sidebar-toggle"}]"#;
const PALETTE: &str = r#"[{"t": 0.5, "type": "key", "name": "p", "cmd": true, "shift": true}]"#;
/// The pointer on a pane's header (the zoom button and the grip fade in); the same, then away from it (they fade out).
const HEADER_OVER: &str = r#"[{"t": 1.0, "type": "move", "key": "header-p1"}]"#;
const HEADER_OVER_AND_AWAY: &str = r#"[{"t": 1.0, "type": "move", "key": "header-p1"}, {"t": 2.0, "type": "move", "x": 640.0, "y": 600.0}]"#;
const HEADER_P2_OVER: &str = r#"[{"t": 0.3, "type": "move", "key": "header-p2"}]"#;
const SEAM_OVER: &str = r#"[{"t": 0.3, "type": "move", "key": "divider-tab1-0"}]"#;
// The same seam, pressed and dragged: it refits the terminals, so the quiet seam above was reached by its key and not missed by a renamed one.
const SEAM_DRAG: &str = r#"[{"t": 0.3, "type": "down", "key": "divider-tab1-0"}, {"t": 0.5, "type": "move", "x": 700, "y": 400}, {"t": 0.8, "type": "up", "x": 700, "y": 400}]"#;
/// The pointer rests on a tab: its card shows after 0.75 s.
const TAB_CARD: &str = r#"[{"t": 0.2, "type": "move", "key": "t-tab2"}]"#;
/// The first space is pressed.
const SELECT_SPACE: &str = r#"[{"t": 0.3, "type": "tap", "key": "space-sp1"}]"#;
/// A wheel over the Settings page, then the pointer away from it so only the scroll holds the scroller's pill up.
const SCROLL_SETTINGS_AND_LEAVE: &str = r#"[{"t": 0.5, "type": "wheel", "key": "settings-body-detail-scroll", "dy": -200}, {"t": 0.6, "type": "move", "x": 100, "y": 500}]"#;
/// The first separator of the review, pressed by its words (the kit opens twenty lines at each end). A key that is not there fails the run (`script: no element with key`), and a press that opens nothing
/// draws no frames: the case expects it to move.
const OPEN_GAP: &str = r#"[{"t": 0.8, "type": "tap", "key": "words"}]"#;
/// "Settings: Walkthrough layout" from the palette: the page scrolls to the row and a wash is behind it for two seconds.
const REVEAL_ROW: &str = r#"[{"t": 0.3, "type": "type", "text": "walkthrough layout"}, {"t": 1.5, "type": "key", "name": "Enter"}]"#;

impl Case {
    const fn new(scene: &'static str, script: &'static str, at: (f64, f64), expect: Expect) -> Case {
        Case { scene, script, size: None, env: &[], at, expect }
    }

    const fn sized(mut self, size: &'static str) -> Case {
        self.size = Some(size);
        self
    }

    const fn env(mut self, env: &'static [(&'static str, &'static str)]) -> Case {
        self.env = env;
        self
    }

    /// The `animating frames` the run printed when it stopped at `at` seconds.
    fn frames(&self, at: f64) -> (u32, String) {
        let dir = common::tmp::Tmp::new(&format!("idle-{}", self.scene));
        let events = dir.join("events.json");
        std::fs::write(&events, self.script).unwrap();
        let at = at.to_string();
        let mut extra: Vec<&dyn AsRef<std::ffi::OsStr>> = vec![&"--script", &events, &"--at", &at];
        if let Some(size) = &self.size {
            extra.extend([&"--size" as &dyn AsRef<std::ffi::OsStr>, size]);
        }
        let stderr = common::run_with(self.scene, "dark", &extra, self.env);
        let label = "animating frames";
        let found = stderr.find(label).unwrap_or_else(|| panic!("no {label:?} in\n{stderr}")) + label.len();
        let n = stderr[found..].split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no number after {label:?} in\n{stderr}"));
        (n, stderr)
    }

    fn settles(&self) {
        let ((soon, said), (later, then)) = (self.frames(self.at.0), self.frames(self.at.1));
        match self.expect {
            Expect::Quiet => assert_eq!(soon, 0, "{}: drew frames with nothing to do:\n{said}", self.scene),
            Expect::Moves => assert!(soon > 5, "{}: the script was meant to move things:\n{said}", self.scene),
            Expect::Settles => {}
        }
        assert_eq!(soon, later, "{} still draws frames after {} s:\n{said}\n{then}", self.scene, self.at.0);
    }
}

use Expect::{Moves, Quiet, Settles};

macro_rules! idle {
    ($($name:ident: $case:expr;)*) => {
        $(
            #[test]
            fn $name() {
                $case.settles();
            }
        )*
    };
}

idle! {
    a_window_with_nothing_to_do_draws_no_frames: Case::new("split", NOTHING, (3.0, 4.0), Quiet);
    a_split_settles: Case::new("pane", SPLIT, (3.0, 4.0), Settles);
    a_zoom_settles: Case::new("split", ZOOM, (3.0, 4.0), Settles);
    keeping_a_peek_as_a_tab_settles: Case::new("peek", KEEP, (3.0, 4.0), Settles);
    the_agents_sort_settles_on_the_needs_you_scene: Case::new("needs-you", SORT, (3.0, 4.0), Settles);
    the_agents_sort_settles_on_the_sidebar_scene: Case::new("sidebar", SORT, (3.0, 4.0), Settles);
    folding_the_sidebar_settles: Case::new("sidebar", TOGGLE, (3.0, 4.0), Settles);
    folding_the_sidebar_settles_with_the_macos_traffic_lights: Case::new("sidebar", TOGGLE, (3.0, 4.0), Settles).env(&[("RUNDR_TRAFFIC_LIGHTS", "1")]);
    a_tab_dropped_settles: Case::new("drag", DROP, (3.0, 4.0), Moves);
    a_tab_given_up_with_escape_settles: Case::new("drag", GIVE_UP, (3.0, 4.0), Moves);
    a_tab_held_over_another_rings_it_once_and_settles: Case::new("drag", HOLD, (3.0, 4.0), Settles);
    a_narrow_window_with_its_drawer_closed_draws_no_frames: Case::new("drag", NOTHING, (3.0, 4.0), Quiet).sized("640x800");
    the_narrow_drawer_open_settles: Case::new("drag", DRAWER_OPEN, (3.0, 4.0), Moves).sized("640x800");
    the_narrow_drawer_opened_and_closed_again_settles: Case::new("drag", DRAWER_OPEN_CLOSE, (4.0, 5.0), Settles).sized("640x800");
    a_narrow_window_with_a_scroller_a_dismissed_tip_card_and_a_closed_drawer_settles: Case::new("tools-tip-long", TIP_SCROLLER_DRAWER, (6.0, 7.0), Settles).sized("640x400");
    the_automations_page_settles: Case::new("automations", NOTHING, (3.0, 4.0), Settles).sized("1280x800");
    the_automations_editor_settles: Case::new("automations-editor-event", NOTHING, (3.0, 4.0), Settles).sized("1280x800");
    the_automations_workspace_page_settles: Case::new("automations-workspace", NOTHING, (3.0, 4.0), Settles).sized("1280x800");
    a_message_waiting_to_be_typed_costs_no_frames: Case::new("automations-waiting", NOTHING, (3.0, 8.0), Settles);
    a_machine_that_is_down_with_a_message_waiting_costs_no_frames: Case::new("automations-unavailable", NOTHING, (3.0, 8.0), Settles);
    a_header_fading_in_under_the_pointer_settles: Case::new("split", HEADER_OVER, (1.5, 6.0), Settles);
    a_header_fading_out_after_the_pointer_left_settles: Case::new("split", HEADER_OVER_AND_AWAY, (2.6, 6.0), Settles);
    a_header_under_the_pointer_in_the_wide_window_settles: Case::new("split", HEADER_P2_OVER, (3.0, 4.0), Moves).sized("1280x800");
    a_seam_under_the_pointer_draws_no_frames: Case::new("split", SEAM_OVER, (3.0, 4.0), Quiet).sized("1280x800");
    the_palette_once_shown_costs_no_frames: Case::new("split", PALETTE, (2.5, 4.0), Settles);
    a_confirm_once_shown_costs_no_frames: Case::new("confirm", NOTHING, (2.5, 4.0), Settles);
    a_toast_once_shown_costs_no_frames: Case::new("toast", NOTHING, (2.5, 4.0), Settles);
    toasts_once_shown_cost_no_frames: Case::new("toasts", NOTHING, (2.5, 4.0), Settles);
    a_tab_card_that_is_up_draws_nothing_more: Case::new("drag", TAB_CARD, (3.0, 4.0), Settles).sized("1280x800");
    selecting_a_space_settles: Case::new("sidebar", SELECT_SPACE, (3.0, 4.0), Settles).sized("1280x800");
    the_scrollers_pill_holding_and_going_costs_no_frames: Case::new("settings", SCROLL_SETTINGS_AND_LEAVE, (3.0, 4.0), Settles);
    the_review_drawn_by_the_kit_settles_once_its_syntax_colour_has_arrived: Case::new("change-review", NOTHING, (3.0, 4.0), Settles).env(&[("RUNDR_DIFF", "kit")]);
    the_review_drawn_by_the_kit_settles_when_a_gap_is_opened: Case::new("change-review", OPEN_GAP, (3.0, 4.0), Moves).env(&[("RUNDR_DIFF", "kit")]);
    the_review_drawn_by_the_vendored_viewer_settles: Case::new("change-review", NOTHING, (3.0, 4.0), Settles).env(&[("RUNDR_DIFF", "old")]);
    the_review_drawn_by_the_vendored_viewer_settles_when_a_gap_is_opened: Case::new("change-review", OPEN_GAP, (3.0, 4.0), Moves).env(&[("RUNDR_DIFF", "old")]);
    a_row_revealed_by_the_palette_and_its_wash_fading_away_costs_no_frames: Case::new("palette", REVEAL_ROW, (6.0, 7.0), Settles);
}

/// The number before `label` in a run's output: "2 grid size changes".
fn grid_changes(scene: &str, script: &str, at: f64) -> u32 {
    let dir = common::tmp::Tmp::new(&format!("grid-{scene}"));
    let events = dir.join("events.json");
    std::fs::write(&events, script).unwrap();
    let at = at.to_string();
    let stderr = common::run(scene, "dark", &[&"--script", &events, &"--at", &at]);
    let label = "grid size changes";
    let found = stderr.find(label).unwrap_or_else(|| panic!("no {label:?} in\n{stderr}"));
    stderr[..found].split_whitespace().next_back().and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no number before {label:?} in\n{stderr}"))
}

// The seam `a_seam_under_the_pointer_draws_no_frames` moves the pointer to is the seam that resizes the panes when it is pressed: a renamed key would leave that test passing with nothing under the pointer.
#[test]
fn the_seam_the_quiet_test_points_at_is_there_and_resizes_the_panes_when_dragged() {
    assert!(grid_changes("split", SEAM_DRAG, 3.0) > grid_changes("split", NOTHING, 3.0), "dragging the seam refits a terminal");
}

/// A terminal's grid is fitted when it is first shown and again once for each layout change that resizes it, never for the frames of the animation on the way: a program is told its
/// size with SIGWINCH, and a redraw per frame would flicker it. One terminal on a pane: once; a split halves it: twice; a zoom refits the one terminal that changes size and an unzoom
/// the same one again, and no other; the terminal on a peek card is fitted once and keeping the peek as a tab does not refit it.
#[test]
fn each_terminal_is_fitted_once_when_first_shown_and_once_per_layout_change() {
    const ZOOM_AND_BACK: &str = r#"[{"t": 0.3, "type": "move", "key": "header-p2"}, {"t": 0.5, "type": "tap", "key": "zoom-p2"}, {"t": 1.5, "type": "tap", "key": "zoom-p2"}]"#;
    assert_eq!(grid_changes("pane", NOTHING, 2.0), 1, "the one terminal is fitted once, when it first fills its card");
    assert_eq!(grid_changes("pane", SPLIT, 2.0), 2, "the split halves it: one more");
    let quiet = grid_changes("split", NOTHING, 2.0);
    assert_eq!(quiet, 2, "two panes, two terminals");
    assert_eq!(grid_changes("split", ZOOM, 2.0), quiet + 1, "a zoom refits only the zoomed terminal");
    assert_eq!(grid_changes("split", ZOOM_AND_BACK, 3.0), quiet + 2, "and the unzoom refits it again");
    assert_eq!(grid_changes("peek", NOTHING, 2.0), 2, "the pane beside and the peeked terminal");
    assert_eq!(grid_changes("peek", KEEP, 3.0), 2, "keeping the peek as a tab does not refit it");
}
