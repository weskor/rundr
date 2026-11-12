//! Motion, through the real binary headless: frames drawn at fixed times on top of a scene, the
//! `--tree` dump's presented rects, and the statistics the run prints. Scenes have no core, so a
//! split starts a terminal that is only a name (`Rundr::spawn`).

use serde_json::Value;
use std::path::PathBuf;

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

    /// The pixel at window point `(x, y)`.
    fn pixel(&self, x: f64, y: f64) -> [u8; 3] {
        let (w, _, rgba) = self.pixels.as_ref().expect("a run with a snapshot");
        let at = ((y * SCALE as f64) as usize * *w as usize + (x * SCALE as f64) as usize) * 4;
        [rgba[at], rgba[at + 1], rgba[at + 2]]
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

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rundr-motion-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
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
    static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = scratch(&format!("{scene}-{}", RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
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
    let _ = std::fs::remove_dir_all(&dir);
    Run { tree, stderr, pixels }
}

const ZOOM: &str = r#"[{"t": 0.5, "type": "tap", "key": "zoom-p2"}]"#;
const SPLIT: &str = r#"[{"t": 0.5, "type": "key", "name": "d", "cmd": true}]"#;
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
    const VSPLIT: &str = r#"[{"t": 0.5, "type": "key", "name": "d", "cmd": true, "shift": true}]"#;
    const VZOOM: &str = r#"[{"t": 0.3, "type": "key", "name": "d", "cmd": true, "shift": true}, {"t": 1.0, "type": "tap", "key": "zoom-p1"}]"#;
    let cases = [("split in two", VSPLIT, [0.52, 0.55, 0.6, 0.7]), ("zoom from a column", VZOOM, [1.05, 1.1, 1.15, 1.3])];
    for (what, script, times) in cases {
        for t in times {
            let frame = snapped("pane", script, t, &[]);
            let (below, height) = header_inset(&frame);
            // The header sits at most this far below the frame's top, and at most this much of it
            // is cropped, at the first frame of the flight; later frames hold closer.
            assert!(below < 16.0 && height > 21.0, "{what} at {t}s: the header starts {below} pt below the frame and shows {height} of {HEADER} pt");
        }
    }
}

const HEADER: f64 = 24.0;

/// `(points below the frame's top where the first pane's header starts, points of it shown)`,
/// read down a column right of the title where only the header's fill can be.
fn header_inset(frame: &Run) -> (f64, f64) {
    let (x, top) = (750.0, 44.0);
    let is_header = |y: f64| {
        let [r, g, b] = frame.pixel(x, y);
        r == g && g == b && matches!(r, 33..=39 | 43..=49)
    };
    let step = 1.0 / SCALE as f64;
    let mut y = top;
    while y < top + 300.0 && !is_header(y) {
        y += step;
    }
    let start = y;
    while is_header(y) {
        y += step;
    }
    (start - top, y - start)
}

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

/// The board's scene binds Ctrl+1 to Ctrl+6 to what the forge would say: Ctrl+1 a draft goes into review (w6, drafting →
/// in review), Ctrl+2 comments are answered (w1, needs fixing → in review, back through the fix loop), Ctrl+3 comments
/// arrive (w5, in review → needs fixing, out through the loop), Ctrl+4 a ready request is merged (w3), Ctrl+6 a
/// request is closed (w10, the exit).
fn key(n: u8) -> String {
    format!(r#"[{{"t": 0.5, "type": "key", "name": "{n}", "ctrl": true}}]"#)
}

impl Run {
    /// The opacity of the element with `key` (`None`: no such element).
    fn opacity(&self, key: &str) -> Option<f64> {
        self.tree["elements"].as_array()?.iter().find(|e| e["key"] == key).map(|e| e["opacity"].as_f64().unwrap_or(1.0))
    }

    /// The keys of the trip marks drawn now (`trip-spark-3`).
    fn trips(&self) -> Vec<String> {
        self.tree["elements"].as_array().unwrap().iter().filter_map(|e| e["key"].as_str()).filter(|k| k.starts_with("trip-spark-")).map(str::to_owned).collect()
    }

    /// How many pixels of `area` differ clearly from the same place in `rest`.
    fn changed_in(&self, rest: &Run, [x, y, w, h]: [f64; 4]) -> usize {
        let mut n = 0;
        for py in (y as usize)..((y + h) as usize) {
            for px in (x as usize)..((x + w) as usize) {
                let (a, b) = (self.pixel(px as f64, py as f64), rest.pixel(px as f64, py as f64));
                if a.iter().zip(b).any(|(a, b)| (*a as i32 - b as i32).abs() > 40) {
                    n += 1;
                }
            }
        }
        n
    }
}

/// A state change is seen as movement along the line: the old token leaves its station, a spark travels the line
/// between the stations and lights it, and the token settles in at the next station once the spark has arrived; then
/// the window stops drawing.
#[test]
fn an_items_token_travels_the_line_to_its_new_station_and_the_window_settles() {
    let script = key(1);
    let before = at("board", &script, 0.45, &[]);
    assert!(before.rect("token-w6@drafting").is_some() && before.trips().is_empty());
    let during = snapped("board", &script, 0.8, &[]);
    assert_eq!(during.trips().len(), 1, "one trip is under way: {:?}", during.trips());
    // The old token is going; the new one waits for the spark, so for a moment the item is at neither.
    assert!(during.opacity("token-w6@drafting").is_none_or(|o| o < 0.9), "{:?}", during.opacity("token-w6@drafting"));
    assert!(during.opacity("token-w6@in-review").is_none_or(|o| o < 0.5), "{:?}", during.opacity("token-w6@in-review"));
    // The spark is on the line between the two stations: pixels there differ from the line at rest.
    let rest = snapped("board", &script, 3.5, &[]);
    let (d, r) = (rest.rect("node-rundr-drafting").unwrap(), rest.rect("node-rundr-in-review").unwrap());
    let line = [d[0] + d[2] + 2.0, d[1] + d[3] / 2.0 - 5.0, r[0] - d[0] - d[2] - 4.0, 10.0];
    let lit = (0..6).map(|i| snapped("board", &script, 0.62 + 0.1 * i as f64, &[]).changed_in(&rest, line)).max().unwrap();
    assert!(lit > 30, "a spark travels the line between drafting and in review: {lit} pixels changed in {line:?}");
    assert_eq!(rest.changed_in(&rest, line), 0);
    // Landed: the token is at in review, in its column, and nothing of the trip is left.
    assert!(rest.trips().is_empty() && rest.opacity("token-w6@drafting").is_none());
    assert_eq!(rest.opacity("token-w6@in-review"), Some(1.0));
    assert!(rest.rect("token-w6@in-review").unwrap()[0] > before.rect("token-w6@drafting").unwrap()[0] + 100.0);
    let (soon, later) = (at("board", &script, 3.5, &[]), at("board", &script, 4.5, &[]));
    assert!(soon.after("animating frames") > 5, "{}", soon.stderr);
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "still animating after 3.5 s:\n{}\n{}", soon.stderr, later.stderr);
}

/// The fix cycle is a cycle: comments answered take the loop's way back up its right side into in review, not a
/// straight line from one station to the other; comments arriving take its way out down the left side.
#[test]
fn the_fix_cycle_travels_the_loop_in_both_directions() {
    let back = key(2);
    let rest = snapped("board", &back, 3.5, &[]);
    let (review, fixing) = (rest.rect("node-rundr-in-review").unwrap(), rest.rect("node-rundr-fixing").unwrap());
    let between = [review[1] + review[3] + 6.0, fixing[1] - 6.0];
    // The loop's two sides, left and right of the tokens (the tokens fill the middle).
    let right = [review[0] + review[2] + 6.0, between[0], 16.0, between[1] - between[0]];
    let left = [review[0] - 24.0, between[0], 16.0, between[1] - between[0]];
    let spark_at = |script: &str, area: [f64; 4]| (0..8).map(|i| snapped("board", script, 0.55 + 0.08 * i as f64, &[]).changed_in(&rest, area)).max().unwrap();
    let on_the_right = spark_at(&back, right);
    assert!(on_the_right > 20, "comments answered travel up the loop's right side: {on_the_right}");
    // Comments arriving (w5: in review → needs fixing) go out down the left side, and not up the right.
    let out = key(3);
    let rest_out = snapped("board", &out, 3.5, &[]);
    let on_the_left = (0..8).map(|i| snapped("board", &out, 0.55 + 0.08 * i as f64, &[]).changed_in(&rest_out, left)).max().unwrap();
    assert!(on_the_left > 20, "comments arriving travel out down the loop's left side: {on_the_left}");
    let wrong_side = (0..4).map(|i| snapped("board", &out, 0.55 + 0.08 * i as f64, &[]).changed_in(&rest_out, right)).max().unwrap();
    assert!(wrong_side < on_the_left / 4, "and not up the right side: {wrong_side}");
}

/// Merging: asked for in the detail, the request reads merged and the item's token travels to the end of the line and
/// settles there; the lead is told, and the news travels back along the line to the lead's node.
#[test]
fn a_merged_item_arrives_at_the_end_of_the_line_and_the_news_travels_back_to_the_lead() {
    let script = key(4);
    let soon = at("board", &script, 0.8, &[]);
    assert_eq!(soon.trips().len(), 1, "the move: {:?}", soon.trips());
    let later = at("board", &script, 1.6, &[]);
    assert_eq!(later.trips().len(), 2, "the move and the news to the lead: {:?}", later.trips());
    let landed = at("board", &script, 5.0, &[]);
    assert!(landed.rect("token-w3@merged").is_some() && landed.rect("token-w3@ready").is_none());
    assert!(landed.trips().is_empty(), "the trips are over: {:?}", landed.trips());
    let (a, b) = (at("board", &script, 5.0, &[]), at("board", &script, 6.0, &[]));
    assert_eq!(a.after("animating frames"), b.after("animating frames"), "the window settles");
}

/// A new item enters from its lead's node; a request that is closed leaves along the exit line.
#[test]
fn a_new_item_enters_from_its_lead_and_a_closed_one_takes_the_exit() {
    let entering = at("board", &key(5), 0.8, &[]);
    assert_eq!(entering.trips().len(), 1, "{:?}", entering.trips());
    let landed = at("board", &key(5), 3.5, &[]);
    assert!(landed.rect("token-w11@drafting").is_some(), "the lead's new item stands at drafting");
    assert_eq!(landed.rect("node-rundr-drafting").map(|_| ()), Some(()));
    let exit = at("board", &key(6), 3.5, &[]);
    assert!(exit.rect("token-w10@closed").is_some() && exit.rect("token-w10@in-review").is_none());
}

/// Reduce Motion: nothing travels. The item is at its new station at once, with no spark and no token that fades in
/// late; the window still settles.
#[test]
fn reduce_motion_lands_a_moved_token_without_travel() {
    let reduced = &[("RUNDR_REDUCE_MOTION", "1")];
    let script = key(1);
    for t in [0.6, 0.7, 0.8, 0.9, 1.2] {
        let run = at("board", &script, t, reduced);
        assert!(run.trips().is_empty(), "at {t}s a spark travels under Reduce Motion: {:?}", run.trips());
    }
    let soon = at("board", &script, 0.8, reduced);
    assert!(soon.rect("token-w6@in-review").is_some(), "the token is already at its new station");
    assert!(soon.opacity("token-w6@in-review").is_none_or(|o| o > 0.5) || soon.rect("token-w6@drafting").is_none(), "no late fade-in");
    let (a, b) = (at("board", &script, 3.0, reduced), at("board", &script, 4.0, reduced));
    assert_eq!(a.after("animating frames"), b.after("animating frames"), "settled");
}

/// Folding a project in the sidebar tree: its rows leave and what is below slides up on the kit's spring; the
/// window then goes back to drawing nothing. Under Reduce Motion it lands at once.
const FOLD: &str = r#"[{"t": 0.5, "type": "tap", "key": "project-fold-rundr"}]"#;

#[test]
fn folding_a_project_slides_what_is_below_and_the_window_settles() {
    let from = at("review", FOLD, 0.45, &[]).rect("project-herdr-core").unwrap()[1];
    let landed = at("review", FOLD, 3.0, &[]).rect("project-herdr-core").unwrap()[1];
    assert!(landed < from - 150.0, "the next project moved up: {from} {landed}");
    let moving: Vec<f64> = [0.54, 0.58, 0.62, 0.7].iter().filter_map(|&t| at("review", FOLD, t, &[]).rect("project-herdr-core")).map(|r| r[1]).collect();
    assert!(moving.iter().any(|&y| y < from - 10.0 && y > landed + 10.0), "partway on the way: {moving:?} ({from} to {landed})");
    let (soon, later) = (at("review", FOLD, 3.0, &[]), at("review", FOLD, 4.0, &[]));
    assert!(soon.after("animating frames") > 5, "{}", soon.stderr);
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "still animating after 3 s");
}

#[test]
fn reduce_motion_lands_a_fold_without_travel() {
    let reduced = &[("RUNDR_REDUCE_MOTION", "1")];
    let landed = at("review", FOLD, 3.0, reduced).rect("project-herdr-core").unwrap()[1];
    for t in [0.54, 0.6, 0.7] {
        let y = at("review", FOLD, t, reduced).rect("project-herdr-core").unwrap()[1];
        assert!(y == landed || y > landed + 150.0, "at {t}s the next project is at {y}: between its places ({landed}): it travelled");
    }
}

/// Switching to the urgency list moves rows to their new places on the springs and it settles too.
#[test]
fn the_urgency_list_settles_and_the_window_stops_drawing() {
    const SORT: &str = r#"[{"t": 0.5, "type": "tap", "key": "agents-sort"}]"#;
    let (soon, later) = (at("review", SORT, 3.0, &[]), at("review", SORT, 4.0, &[]));
    assert!(soon.after("animating frames") > 5, "{}", soon.stderr);
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "still animating after 3 s");
}

/// The review surface: picking another file in the tree scrolls the diff to it on the kit's motion, and the window goes back to
/// drawing nothing; under Reduce Motion the diff is at the file at once.
const PICK: &str = r#"[{"t": 0.5, "type": "tap", "key": "web/login.ts"}]"#;

#[test]
fn the_review_surface_scrolls_to_the_picked_file_and_the_window_settles() {
    let (soon, later) = (at("review-item", PICK, 3.0, &[]), at("review-item", PICK, 4.0, &[]));
    assert!(soon.after("animating frames") > 3, "the surface opens and scrolls: {}", soon.stderr);
    assert_eq!(soon.after("animating frames"), later.after("animating frames"), "still animating after 3 s:\n{}\n{}", soon.stderr, later.stderr);
    // The diff's own file header names the file picked once it has scrolled there.
    let tops = |run: &Run| run.tree["elements"].as_array().unwrap().iter().filter(|e| e["text"].as_str().is_some_and(|t| t == "web/login.ts") && e["path"].as_str().is_some_and(|p| p.contains("item-diff"))).count();
    assert!(tops(&soon) > 0, "the file picked is at the top of the diff");
}

#[test]
fn reduce_motion_lands_the_diff_at_the_picked_file_and_settles() {
    let reduced = &[("RUNDR_REDUCE_MOTION", "1")];
    let (a, b) = (at("review-item", PICK, 3.0, reduced), at("review-item", PICK, 4.0, reduced));
    assert_eq!(a.after("animating frames"), b.after("animating frames"), "settled");
    assert!(a.tree["elements"].as_array().unwrap().iter().any(|e| e["text"].as_str().is_some_and(|t| t == "web/login.ts") && e["path"].as_str().is_some_and(|p| p.contains("item-diff"))));
}

/// Folding the sidebar to its rail with its toggle (at the top of the sidebar, as in herdr-app): the sidebar narrows on the kit's
/// folding spring, the tab strip starts at its edge the whole way, and the window then draws nothing. Under Reduce Motion it lands at once.
const TOGGLE: &str = r#"[{"t": 0.5, "type": "tap", "key": "sidebar-toggle"}]"#;
const WINDOW_HEIGHT: f64 = 640.0;

#[test]
fn folding_the_sidebar_moves_the_tab_strip_with_its_edge_and_the_window_settles() {
    for (what, env, rail) in [("plain", &[][..], 52.0), ("macOS traffic lights", &[("RUNDR_TRAFFIC_LIGHTS", "1")][..], 80.0)] {
        let landed = at("projects", TOGGLE, 3.0, env);
        assert_eq!(landed.rect("sidebar").unwrap(), [0.0, 0.0, rail, WINDOW_HEIGHT], "{what}: the rail, the window's whole height");
        assert_eq!(landed.rect("titlebar").unwrap()[0], rail, "{what}: the tab strip starts at the rail's edge");
        let mut partway = false;
        for t in [0.54, 0.58, 0.62, 0.7] {
            let run = at("projects", TOGGLE, t, env);
            let (side, bar) = (run.rect("sidebar").unwrap(), run.rect("titlebar").unwrap());
            assert!((bar[0] - (side[0] + side[2])).abs() < 1.0, "{what} at {t}s: the tab strip starts at the sidebar's edge: {side:?} {bar:?}");
            assert_eq!((side[1], side[3]), (0.0, WINDOW_HEIGHT), "{what} at {t}s: the sidebar keeps the window's whole height");
            partway |= side[2] > rail + 10.0 && side[2] < 258.0;
        }
        assert!(partway, "{what}: the sidebar is partway between open and the rail at some frame");
        let (soon, later) = (at("projects", TOGGLE, 3.0, env), at("projects", TOGGLE, 4.0, env));
        assert!(soon.after("animating frames") > 5, "{what}: {}", soon.stderr);
        assert_eq!(soon.after("animating frames"), later.after("animating frames"), "{what}: still animating after 3 s");
    }
}

#[test]
fn the_toggle_opens_the_rail_again_wherever_it_is_and_reduce_motion_lands_both_at_once() {
    const BACK: &str = r#"[{"t": 0.5, "type": "tap", "key": "sidebar-toggle"}, {"t": 2.0, "type": "tap", "key": "sidebar-toggle"}]"#;
    for env in [&[][..], &[("RUNDR_TRAFFIC_LIGHTS", "1")][..]] {
        let open = at("projects", BACK, 4.0, env);
        assert_eq!(open.rect("sidebar").unwrap(), [0.0, 0.0, 268.0, WINDOW_HEIGHT], "{env:?}: open again, to the width it had");
        // On a rail under the traffic lights the toggle is in the head row; elsewhere in the top strip.
        let toggle = at("projects", TOGGLE, 3.0, env).rect("sidebar-toggle").unwrap();
        assert_eq!(toggle[1] > 44.0, !env.is_empty(), "{env:?}: the toggle's place on the rail: {toggle:?}");
    }
    let reduced = &[("RUNDR_REDUCE_MOTION", "1")];
    let landed = at("projects", TOGGLE, 3.0, reduced).rect("sidebar").unwrap()[2];
    for t in [0.54, 0.6, 0.7] {
        let width = at("projects", TOGGLE, t, reduced).rect("sidebar").unwrap()[2];
        assert!(width == landed || width > 258.0, "at {t}s the sidebar is {width} wide: between its widths: it travelled");
    }
}
