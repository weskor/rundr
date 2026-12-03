//! Motion, through the real binary headless: frames drawn at fixed times on top of a scene, the
//! `--tree` dump's presented rects, and the statistics the run prints. Scenes have no core, so a
//! split starts a terminal that is only a name (`Rundr::spawn`).

use serde_json::Value;

mod common;

struct Run {
    tree: Value,
    stderr: String,
    /// The frame as `(width, height, RGBA)`, 2 pixels to a point, when `snap` asked for it.
    pixels: Option<(u32, u32, Vec<u8>)>,
}

const SCALE: usize = 2;

impl Run {
    fn rect(&self, key: &str) -> Option<[f64; 4]> {
        let e = self.tree["elements"].as_array()?.iter().find(|e| e["key"] == key)?;
        let r = e["rect"].as_array()?;
        Some([r[0].as_f64()?, r[1].as_f64()?, r[2].as_f64()?, r[3].as_f64()?])
    }

    /// The number after `label` in the run's output: "grid size changes" (the number before it).
    fn before(&self, label: &str) -> u32 {
        let at = self.stderr.find(label).unwrap_or_else(|| panic!("no {label:?} in\n{}", self.stderr));
        self.stderr[..at].split_whitespace().next_back().and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no number before {label:?}"))
    }

    /// The lowest opacity among the panes `except` isn't.
    fn faintest_pane_besides(&self, except: &str) -> f64 {
        let panes = self.tree["elements"].as_array().unwrap().iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("pane-") && k != except));
        panes.filter_map(|e| e["opacity"].as_f64()).fold(1.0, f64::min)
    }

    /// How many pixels of the point rect `[x, y, w, h]` are bright, as terminal text is on the
    /// dark theme (the terminal's own background is dark grey).
    fn bright_pixels(&self, [x, y, w, h]: [f64; 4]) -> usize {
        let (width, _, rgba) = self.pixels.as_ref().expect("a run with a snapshot");
        let (x0, y0, x1, y1) = ((x * SCALE as f64) as usize, (y * SCALE as f64) as usize, ((x + w) * SCALE as f64) as usize, ((y + h) * SCALE as f64) as usize);
        (y0..y1).flat_map(|py| (x0..x1).map(move |px| (px, py))).filter(|&(px, py)| rgba[(py * *width as usize + px) * 4..][..3].iter().all(|&c| c > 120)).count()
    }

    /// The number after `label`: "at-rest frames 132".
    fn after(&self, label: &str) -> u32 {
        let at = self.stderr.find(label).unwrap_or_else(|| panic!("no {label:?} in\n{}", self.stderr)) + label.len();
        self.stderr[at..].split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no number after {label:?}"))
    }
}

/// Draws `scene` with `script` and stops at `at` seconds.
fn at(scene: &str, script: &str, at: f64, env: &[(&str, &str)]) -> Run {
    render(scene, script, at, env, false)
}

/// [`at`], also keeping the frame's pixels.
fn snapped(scene: &str, script: &str, at: f64, env: &[(&str, &str)]) -> Run {
    render(scene, script, at, env, true)
}

fn render(scene: &str, script: &str, at: f64, env: &[(&str, &str)], snap: bool) -> Run {
    let dir = common::tmp::Tmp::new(&format!("motion-{scene}"));
    let (tree, events, png) = (dir.join("tree.json"), dir.join("events.json"), dir.join("frame.png"));
    std::fs::write(&events, script).unwrap();
    let at = at.to_string();
    let mut extra: Vec<&dyn AsRef<std::ffi::OsStr>> = vec![&"--tree", &tree, &"--script", &events, &"--at", &at];
    if snap {
        extra.extend([&"--snap" as &dyn AsRef<std::ffi::OsStr>, &png]);
    }
    let stderr = common::run_with(scene, "dark", &extra, env);
    let tree = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    let pixels = snap.then(|| common::read_png(&png));
    Run { tree, stderr, pixels }
}

const ZOOM: &str = r#"[{"t": 0.5, "type": "tap", "key": "zoom-p2"}]"#;
/// Splits the focused pane right: herdr-app's keys differ by platform (`cmd-d` on macOS, `ctrl-shift-o` elsewhere).
const SPLIT: &str = if cfg!(target_os = "macos") {
    r#"[{"t": 0.5, "type": "key", "name": "d", "cmd": true}]"#
} else {
    r#"[{"t": 0.5, "type": "key", "name": "o", "cmd": true, "shift": true}]"#
};
const NOTHING: &str = "[]";

/// The grid is fitted to the landed pane once, not to every frame of the animation on the way:
/// a program is told its terminal's size with SIGWINCH, and a redraw per frame would flicker it.
#[test]
fn a_split_resizes_the_terminal_once() {
    // The first fit of the one terminal, then the split halves it.
    let quiet = at("pane", NOTHING, 2.0, &[]);
    let split = at("pane", SPLIT, 2.0, &[]);
    assert_eq!(quiet.before("grid size changes"), 1);
    assert_eq!(split.before("grid size changes"), 2, "{}", split.stderr);
}

#[test]
fn a_zoom_resizes_the_zoomed_terminal_once_and_the_others_not_at_all() {
    let quiet = at("split", NOTHING, 2.0, &[]);
    let zoom = at("split", ZOOM, 2.0, &[]);
    assert_eq!(zoom.before("grid size changes"), quiet.before("grid size changes") + 1, "{}", zoom.stderr);
}

/// Splitting moves the old pane's frame to its half on a spring: partway there a little after the
/// split, and landed when it settles.
#[test]
fn a_split_slides_the_pane_to_its_half() {
    let before = at("pane", SPLIT, 0.45, &[]).rect("pane-p1").unwrap();
    let during = at("pane", SPLIT, 0.62, &[]).rect("pane-p1").unwrap();
    let after = at("pane", SPLIT, 2.0, &[]).rect("pane-p1").unwrap();
    assert!(before[2] > after[2] * 1.9, "the pane starts whole: {before:?} {after:?}");
    assert!(during[2] < before[2] - 20.0 && during[2] > after[2] + 5.0, "mid-way: {during:?}");
}

/// Zoom flies the pane from its place to the whole area, and it lands there.
#[test]
fn a_zoom_flies_the_pane_to_the_whole_area() {
    let from = at("split", ZOOM, 0.45, &[]).rect("pane-p2").unwrap();
    let during = at("split", ZOOM, 0.6, &[]).rect("pane-p2").unwrap();
    let after = at("split", ZOOM, 2.0, &[]).rect("pane-p2").unwrap();
    assert!(during[0] < from[0] - 5.0 && during[0] > after[0] + 5.0, "mid-way: {from:?} {during:?} {after:?}");
    assert!(after[2] > from[2] * 1.9);
}

/// Reduce Motion lands layout at once (no travel) and fades what comes and goes.
#[test]
fn reduce_motion_lands_the_pane_without_travel() {
    let reduced = &[("RUNDR_REDUCE_MOTION", "1")];
    let during = at("pane", SPLIT, 0.62, reduced).rect("pane-p1").unwrap();
    let after = at("pane", SPLIT, 2.0, reduced).rect("pane-p1").unwrap();
    assert_eq!(during, after, "a split lands at once");
    let new = at("pane", SPLIT, 0.52, reduced);
    assert!(new.faintest_pane_besides("pane-p1") < 0.5, "the new pane fades in where it lands");
    let during = at("split", ZOOM, 0.62, reduced).rect("pane-p2").unwrap();
    let after = at("split", ZOOM, 2.0, reduced).rect("pane-p2").unwrap();
    assert_eq!(during, after, "a zoom lands at once");
}

/// Zoom and unzoom each refit the one terminal that changes size, and nothing else.
#[test]
fn a_zoom_and_unzoom_resize_twice() {
    const BOTH: &str = r#"[{"t": 0.5, "type": "tap", "key": "zoom-p2"}, {"t": 1.5, "type": "tap", "key": "zoom-p2"}]"#;
    let quiet = at("split", NOTHING, 3.0, &[]).before("grid size changes");
    let both = at("split", BOTH, 3.0, &[]);
    assert_eq!(both.before("grid size changes"), quiet + 2, "{}", both.stderr);
}

/// A terminal is fitted once when it is first shown (the grid starts at a default size), also
/// the one on a peek card, and keeping the peek as a tab doesn't refit it.
#[test]
fn each_terminal_is_fitted_once_when_first_shown() {
    assert_eq!(at("split", NOTHING, 2.0, &[]).before("grid size changes"), 2, "two panes, two terminals");
    let peek = at("peek", NOTHING, 2.0, &[]);
    assert_eq!(peek.before("grid size changes"), 2, "the pane beside and the peeked terminal: {}", peek.stderr);
    let kept = at("peek", KEEP, 3.0, &[]);
    assert_eq!(kept.before("grid size changes"), 2, "{}", kept.stderr);
}

const KEEP: &str = r#"[{"t": 0.5, "type": "tap", "key": "peek-keep"}]"#;

/// The kept peek flies into its tab: the new tab's element is the flight (a card-sized rect)
/// on the way, and a tab's size once it lands.
#[test]
fn keeping_a_peek_flies_the_card_into_the_new_tab() {
    let tabs = |run: &Run| -> Vec<(String, [f64; 4])> {
        let all = run.tree["elements"].as_array().unwrap().iter();
        all.filter_map(|e| Some((e["key"].as_str()?.strip_prefix("t-")?.to_owned(), e["rect"].as_array()?.iter().filter_map(Value::as_f64).collect::<Vec<_>>().try_into().ok()?))).collect()
    };
    let before = tabs(&at("peek", KEEP, 0.45, &[]));
    let new_tab = |run: &Run| tabs(run).into_iter().find(|(k, _)| !before.iter().any(|(b, _)| b == k));
    let flying = [0.6, 0.64, 0.68].iter().filter_map(|&t| new_tab(&at("peek", KEEP, t, &[]))).map(|(_, r)| r[3]).fold(0.0, f64::max);
    let (_, landed) = new_tab(&at("peek", KEEP, 3.0, &[])).expect("the kept terminal's tab");
    assert!(flying > 100.0, "the tab is the peek card on the way: {flying}");
    assert!(landed[3] < 40.0, "and a tab once it lands: {landed:?}");
}

/// Under Reduce Motion a zoom cross-fades the old frames and the new one in place, and every
/// copy of a terminal in that frame shows its screen: one terminal drawn twice used to share a
/// buffer, so one copy drew nothing.
#[test]
fn reduce_motion_cross_fade_draws_every_terminal_copy() {
    let frame = snapped("split", ZOOM, 0.6, &[("RUNDR_REDUCE_MOTION", "1")]);
    let (first, second) = (frame.rect("pane-p1").unwrap(), frame.rect("pane-p2").unwrap());
    assert!(frame.faintest_pane_besides("pane-p2") > 0.5, "the other pane is still on screen: mid-fade");
    for (name, [x, y, w, h]) in [("left pane", first), ("right pane", second)] {
        let text = frame.bright_pixels([x, y + 24.0, w, h - 24.0]);
        assert!(text > 100, "the {name} shows terminal text mid-fade: {text} bright pixels");
    }
}

/// The header of a pane whose height changes stays whole just inside the frame's top on the way,
/// instead of floating mid-frame or being cropped off (rune centres a flight's content on the
/// moving frame; the pane holds it up). Measured in pixels down a column inside the header.
#[test]
fn a_pane_keeps_its_header_in_its_frame_while_it_changes_height() {
    // Splits it down: `cmd-shift-d` on macOS, `ctrl-shift-e` elsewhere.
    const VSPLIT: &str = if cfg!(target_os = "macos") {
        r#"[{"t": 0.5, "type": "key", "name": "d", "cmd": true, "shift": true}]"#
    } else {
        r#"[{"t": 0.5, "type": "key", "name": "e", "cmd": true, "shift": true}]"#
    };
    const VZOOM: &str = if cfg!(target_os = "macos") {
        r#"[{"t": 0.3, "type": "key", "name": "d", "cmd": true, "shift": true}, {"t": 1.0, "type": "tap", "key": "zoom-p1"}]"#
    } else {
        r#"[{"t": 0.3, "type": "key", "name": "e", "cmd": true, "shift": true}, {"t": 1.0, "type": "tap", "key": "zoom-p1"}]"#
    };
    let cases = [("split in two", VSPLIT, [0.52, 0.55, 0.6, 0.7]), ("zoom from a column", VZOOM, [1.05, 1.1, 1.15, 1.3])];
    for (what, script, times) in cases {
        for t in times {
            let frame = snapped("pane", script, t, &[]);
            let (pane, head) = (frame.rect("pane-p1").expect("the first pane"), frame.rect("header-p1").expect("its header"));
            // The header sits at most this far below the frame's top (and no more than the hold's overshoot above it), and its words are drawn whole (not cropped away), at the first frame of the flight; later frames hold closer.
            let (below, words) = (head[1] - pane[1], frame.bright_pixels([head[0] + 28.0, head[1], 160.0, HEADER]));
            assert!((-4.0..16.0).contains(&below) && words > 20, "{what} at {t}s: the header starts {below} pt below the frame and shows {words} pixels of its words");
        }
    }
}

const HEADER: f64 = 24.0;

/// A moving window is drawing frames; a settled one draws none: what it drew by 3 s is all it
/// draws by 4 s.
#[test]
fn animations_settle_and_the_window_stops_drawing() {
    let quiet = at("split", NOTHING, 3.0, &[]);
    assert_eq!(quiet.after("animating frames"), 0, "{}", quiet.stderr);
    for (scene, script) in [("pane", SPLIT), ("split", ZOOM), ("peek", KEEP), ("needs-you", r#"[{"t": 0.5, "type": "tap", "key": "agents-sort"}]"#)] {
        let (soon, later) = (at(scene, script, 3.0, &[]), at(scene, script, 4.0, &[]));
        assert!(soon.after("animating frames") > 5, "{scene} moves: {}", soon.stderr);
        assert_eq!(soon.after("animating frames"), later.after("animating frames"), "{scene} still animates after 3 s:\n{}\n{}", soon.stderr, later.stderr);
    }
}

/// Switching the agents' sort moves rows to their new places on the springs and it settles too.
#[test]
fn the_agents_sort_settles_and_the_window_stops_drawing() {
    const SORT: &str = r#"[{"t": 0.5, "type": "tap", "key": "agents-sort"}]"#;
    let (soon, later) = (at("sidebar", SORT, 3.0, &[]), at("sidebar", SORT, 4.0, &[]));
    assert!(soon.after("animating frames") > 5, "{}", soon.stderr);
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "still animating after 3 s");
}

/// Folding the sidebar to its rail with its toggle (at the top of the sidebar, as in herdr-app): the sidebar narrows on the kit's
/// folding spring, the tab strip starts at its edge the whole way, and the window then draws nothing. Under Reduce Motion it lands at once.
const TOGGLE: &str = r#"[{"t": 0.5, "type": "tap", "key": "sidebar-toggle"}]"#;
const WINDOW_HEIGHT: f64 = 640.0;
/// The rail of a run that asks for nothing: on macOS rune's headless window has the traffic lights whatever the environment says
/// (`RUNDR_TRAFFIC_LIGHTS` only adds them elsewhere), so the rail is as wide as they need; elsewhere it is the plain 52 points.
const PLAIN_RAIL: f64 = if cfg!(target_os = "macos") { 80.0 } else { 52.0 };

#[test]
fn folding_the_sidebar_moves_the_tab_strip_with_its_edge_and_the_window_settles() {
    for (what, env, rail) in [("plain", &[][..], PLAIN_RAIL), ("macOS traffic lights", &[("RUNDR_TRAFFIC_LIGHTS", "1")][..], 80.0)] {
        let landed = at("sidebar", TOGGLE, 3.0, env);
        assert_eq!(landed.rect("sidebar").unwrap(), [0.0, 0.0, rail, WINDOW_HEIGHT], "{what}: the rail, the window's whole height");
        assert_eq!(landed.rect("titlebar").unwrap()[0], rail, "{what}: the tab strip starts at the rail's edge");
        let mut partway = false;
        for t in [0.54, 0.58, 0.62, 0.7] {
            let run = at("sidebar", TOGGLE, t, env);
            let (side, bar) = (run.rect("sidebar").unwrap(), run.rect("titlebar").unwrap());
            assert!((bar[0] - (side[0] + side[2])).abs() < 1.0, "{what} at {t}s: the tab strip starts at the sidebar's edge: {side:?} {bar:?}");
            assert_eq!((side[1], side[3]), (0.0, WINDOW_HEIGHT), "{what} at {t}s: the sidebar keeps the window's whole height");
            partway |= side[2] > rail + 10.0 && side[2] < 258.0;
        }
        assert!(partway, "{what}: the sidebar is partway between open and the rail at some frame");
        let (soon, later) = (at("sidebar", TOGGLE, 3.0, env), at("sidebar", TOGGLE, 4.0, env));
        assert!(soon.after("animating frames") > 5, "{what}: {}", soon.stderr);
        assert_eq!(soon.after("animating frames"), later.after("animating frames"), "{what}: still animating after 3 s");
    }
}

#[test]
fn the_toggle_opens_the_rail_again_wherever_it_is_and_reduce_motion_lands_both_at_once() {
    const BACK: &str = r#"[{"t": 0.5, "type": "tap", "key": "sidebar-toggle"}, {"t": 2.0, "type": "tap", "key": "sidebar-toggle"}]"#;
    for env in [&[][..], &[("RUNDR_TRAFFIC_LIGHTS", "1")][..]] {
        let open = at("sidebar", BACK, 4.0, env);
        assert_eq!(open.rect("sidebar").unwrap(), [0.0, 0.0, 240.0, WINDOW_HEIGHT], "{env:?}: open again, to the width it had");
        // On a rail under the traffic lights the toggle is in the head row; elsewhere in the top strip.
        let toggle = at("sidebar", TOGGLE, 3.0, env).rect("sidebar-toggle").unwrap();
        assert_eq!(toggle[1] > 44.0, !env.is_empty() || cfg!(target_os = "macos"), "{env:?}: the toggle's place on the rail: {toggle:?}");
    }
    let reduced = &[("RUNDR_REDUCE_MOTION", "1")];
    let landed = at("sidebar", TOGGLE, 3.0, reduced).rect("sidebar").unwrap()[2];
    for t in [0.54, 0.6, 0.7] {
        let width = at("sidebar", TOGGLE, t, reduced).rect("sidebar").unwrap()[2];
        assert!(width == landed || width > 230.0, "at {t}s the sidebar is {width} wide: between its widths: it travelled");
    }
}

// ---- dragging tabs and panes, and the narrow drawer: they move, they land, and then the window draws nothing -------------------------

/// [`at`] at a window size, which the other runs of this file leave at the harness's 1000x640.
fn sized(scene: &str, script: &str, at: f64, size: &str) -> Run {
    let dir = common::tmp::Tmp::new(&format!("motion-sized-{scene}"));
    let (tree, events) = (dir.join("tree.json"), dir.join("events.json"));
    std::fs::write(&events, script).unwrap();
    let at = at.to_string();
    let stderr = common::run_with(scene, "dark", &[&"--tree", &tree, &"--script", &events, &"--at", &at, &"--size", &size], &[]);
    Run { tree: serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap(), stderr, pixels: None }
}

/// A tab carried over the strip to the far end and let go; the same carried and given up with Escape; one held over another tab long enough for its ring.
const DROP: &str = r#"[{"t": 0.5, "type": "down", "key": "t-tab1"}, {"t": 0.6, "type": "move", "x": 900, "y": 22}, {"t": 0.75, "type": "move", "x": 860, "y": 22}, {"t": 0.8, "type": "up", "x": 860, "y": 22}]"#;
const GIVE_UP: &str = r#"[{"t": 0.5, "type": "down", "key": "t-tab1"}, {"t": 0.6, "type": "move", "x": 900, "y": 22}, {"t": 0.75, "type": "move", "x": 860, "y": 22}, {"t": 1.0, "type": "key", "name": "Escape"}]"#;
const HOLD: &str = r#"[{"t": 0.5, "type": "down", "key": "t-tab3"}, {"t": 0.6, "type": "move", "x": 400, "y": 22}, {"t": 0.7, "type": "move", "key": "t-tab1"}]"#;

fn tab_x(run: &Run, tab: &str) -> f64 {
    run.rect(&format!("t-{tab}")).unwrap_or_else(|| panic!("no tab {tab}"))[0]
}

#[test]
fn a_tab_dropped_lands_and_a_tab_given_up_with_escape_goes_back_and_either_way_the_window_stops_drawing() {
    let at_rest = |scene: &str, script: &str| {
        let (soon, later) = (at(scene, script, 3.0, &[]), at(scene, script, 4.0, &[]));
        assert!(soon.after("animating frames") > 5, "the drag moves things: {}", soon.stderr);
        assert_eq!(soon.after("animating frames"), later.after("animating frames"), "still drawing after 3 s:\n{}\n{}", soon.stderr, later.stderr);
        soon
    };
    let dropped = at_rest("drag", DROP);
    assert!(tab_x(&dropped, "tab1") > tab_x(&dropped, "tab3"), "tab1 went to the end");
    let gave_up = at_rest("drag", GIVE_UP);
    assert!(tab_x(&gave_up, "tab1") < tab_x(&gave_up, "tab2") && tab_x(&gave_up, "tab2") < tab_x(&gave_up, "tab3"), "Escape put the order back");
    assert!(gave_up.rect("drag-lifted-tab").is_none() && gave_up.rect("drag-line").is_none(), "and nothing of the drag is left drawn");
}

#[test]
fn a_tab_held_over_another_rings_it_once_and_the_ring_then_costs_no_frames() {
    let (soon, later) = (at("drag", HOLD, 3.0, &[]), at("drag", HOLD, 4.0, &[]));
    assert!(soon.rect("drag-combine").is_some(), "the dwell passed: the target rings\n{}", soon.stderr);
    assert!(soon.rect("drag-line").is_none());
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "a held pointer draws no more frames once the ring has landed");
}

/// The narrow drawer: it slides in over the content on the sheet's spring, the toggle brings it back, and neither leaves the window drawing.
#[test]
fn the_narrow_drawer_opens_and_closes_on_its_spring_and_the_window_settles() {
    const OPEN: &str = r#"[{"t": 0.5, "type": "tap", "key": "titlebar-sidebar-toggle"}]"#;
    const OPEN_CLOSE: &str = r#"[{"t": 0.5, "type": "tap", "key": "titlebar-sidebar-toggle"}, {"t": 2.0, "type": "tap", "key": "sidebar-toggle"}]"#;
    let shut = sized("drag", "[]", 3.0, "640x800");
    assert!(shut.rect("drawer").is_none() && shut.rect("sidebar").is_none(), "closed it draws nothing");
    assert_eq!(shut.after("animating frames"), 0, "{}", shut.stderr);
    let (soon, later) = (sized("drag", OPEN, 3.0, "640x800"), sized("drag", OPEN, 4.0, "640x800"));
    assert_eq!(soon.rect("drawer").unwrap(), [0.0, 0.0, 240.0, 800.0], "landed over the left edge");
    assert!(soon.after("animating frames") > 5, "{}", soon.stderr);
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "still drawing after 3 s");
    let (soon, later) = (sized("drag", OPEN_CLOSE, 4.0, "640x800"), sized("drag", OPEN_CLOSE, 5.0, "640x800"));
    assert!(soon.rect("drawer").is_none(), "the drawer's own toggle closed it (the titlebar's is under the drawer)");
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "closed, it stopped drawing");
}

/// A narrow window that has had a tip card (dismissed), a drawer (opened over a list that scrolls, the wheel moved it, then closed) draws nothing once it has settled: the
/// scroller's pill holds for its 0.8 s and is gone, the card and the drawer leave, and the scroller's measuring and the card's timers leave no frame behind.
#[test]
fn a_narrow_window_with_a_scroller_a_dismissed_tip_card_and_a_closed_drawer_draws_no_frames() {
    const SCRIPT: &str = r#"[{"t": 0.5, "type": "tap", "key": "toast-dismiss"}, {"t": 1.5, "type": "tap", "key": "titlebar-sidebar-toggle"}, {"t": 2.5, "type": "wheel", "key": "agents-list", "dy": -60}, {"t": 3.5, "type": "tap", "key": "sidebar-toggle"}]"#;
    let before = sized("tools-tip-long", "[]", 1.0, "640x400");
    assert!(before.rect("toast-title").is_some(), "the card is up before it is dismissed");
    // While the drawer is open its list scrolls: the strip is held and the pill is there.
    let open = sized("tools-tip-long", SCRIPT, 3.0, "640x400");
    assert!(open.rect("toast-title").is_none(), "the card was dismissed");
    assert!(open.rect("drawer").is_some() && open.rect("agents-list-gutter").is_some(), "the drawer is open over a list that overflows");
    let (soon, later) = (sized("tools-tip-long", SCRIPT, 6.0, "640x400"), sized("tools-tip-long", SCRIPT, 7.0, "640x400"));
    assert!(soon.rect("drawer").is_none() && soon.rect("toast-title").is_none(), "the drawer is closed and the card is gone");
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "still drawing after 6 s:\n{}\n{}", soon.stderr, later.stderr);
}

/// An idle window with active automations and a message waiting to be typed (the person typed in that terminal a moment ago; or the machine is down) draws no frames: the engine's
/// retry and quiet times are timers the window sleeps until, not a loop that redraws.
#[test]
fn an_idle_window_with_active_automations_and_a_pending_delivery_draws_no_frames() {
    for (scene, row) in [("automations-waiting", "auto-waiting-words"), ("automations-unavailable", "auto-waiting-words")] {
        let (soon, later) = (at(scene, NOTHING, 3.0, &[]), at(scene, NOTHING, 8.0, &[]));
        assert!(soon.rect(row).is_some(), "{scene}: a delivery is waiting and the row says so");
        assert_eq!(soon.after("animating frames"), later.after("animating frames"), "{scene} still drawing after 3 s:\n{}\n{}", soon.stderr, later.stderr);
    }
}

/// The presented opacity of the element keyed `key`.
fn opacity(run: &Run, key: &str) -> Option<f64> {
    run.tree["elements"].as_array()?.iter().find(|e| e["key"] == key)?["opacity"].as_f64()
}

/// What *appears* on hover fades (`tokens::motion::HOVER_FADE`, 0.15 s) and nothing keeps drawing once it has landed: a pane header's zoom button is hidden at rest, part way
/// a few hundredths of a second after the pointer arrives, whole after a quarter second, hidden again after the pointer leaves, and the window draws no more frames after either.
#[test]
fn a_pane_headers_zoom_fades_in_and_out_over_the_hover_fade_and_the_window_stops_drawing() {
    let rest = at("split", NOTHING, 1.0, &[]);
    let head = rest.rect("header-p1").expect("the first pane's header");
    assert_eq!((opacity(&rest, "zoom-p1"), opacity(&rest, "grip-p1")), (Some(0.0), Some(0.0)), "the zoom button and the grip are hidden at rest");
    assert!(rest.rect("close-p1").is_some() && opacity(&rest, "close-p1") == Some(1.0), "close stays");
    let (x, y) = (head[0] + head[2] / 2.0, head[1] + head[3] / 2.0);
    let enter = format!(r#"[{{"t": 1.0, "type": "move", "x": {x}, "y": {y}}}]"#);
    let mid = opacity(&at("split", &enter, 1.05, &[]), "zoom-p1").expect("the zoom button");
    assert!(mid > 0.0 && mid < 1.0, "part way through the fade, not at once: {mid}");
    let (soon, later) = (at("split", &enter, 1.5, &[]), at("split", &enter, 6.0, &[]));
    assert_eq!((opacity(&soon, "zoom-p1"), opacity(&soon, "grip-p1")), (Some(1.0), Some(1.0)), "whole under the pointer");
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "a held pointer draws no more frames once the fade has landed:\n{}\n{}", soon.stderr, later.stderr);
    let leave = format!(r#"[{{"t": 1.0, "type": "move", "x": {x}, "y": {y}}}, {{"t": 2.0, "type": "move", "x": 640.0, "y": 600.0}}]"#);
    let (gone, after) = (at("split", &leave, 2.6, &[]), at("split", &leave, 6.0, &[]));
    assert_eq!(opacity(&gone, "zoom-p1"), Some(0.0), "hidden again once the pointer has left");
    assert_eq!(gone.after("animating frames"), after.after("animating frames"), "and nothing draws after it has gone:\n{}\n{}", gone.stderr, after.stderr);
}

/// What opens lands and costs no frames after it: the palette, a dialog and the toasts, once shown, draw not one more frame a second and a half on.
#[test]
fn the_palette_a_dialog_and_the_toasts_cost_no_frames_once_shown() {
    const OPEN: &str = r#"[{"t": 0.5, "type": "key", "name": "p", "cmd": true, "shift": true}]"#;
    let (opened, soon, later) = (at("split", OPEN, 0.58, &[]), at("split", OPEN, 2.5, &[]), at("split", OPEN, 4.0, &[]));
    assert!(opened.rect("palette-input").is_some(), "the palette is open");
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "and stops drawing once it has landed:\n{}\n{}", soon.stderr, later.stderr);
    for scene in ["confirm", "toast", "toasts"] {
        let (soon, later) = (at(scene, NOTHING, 2.5, &[]), at(scene, NOTHING, 4.0, &[]));
        assert_eq!(soon.after("animating frames"), later.after("animating frames"), "{scene} still draws after it landed:\n{}\n{}", soon.stderr, later.stderr);
    }
}
