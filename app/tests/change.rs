//! The Change view, through the real binary headless: scene `change-review` with key scripts on top, and after each step
//! the cursor's row (file, hunk, line), the row count, the header texts and the tab strip read back from `--tree`. A
//! scene has no git and no core, so nothing here needs a repository; a real one is `app/src/change/tests.rs`'s.
//!
//! One run draws one frame at a time, so a step is a run: the same events up to that step, stopped a moment after it.
//! Row keys are `f<file>` (a file's header), `f<file>.h<hunk>` (a hunk's header), `f<file>.h<hunk>.l<line>`,
//! `f<file>.g<gap>` (the bar of collapsed lines before a hunk) and `f<file>.c<line>` (an unchanged line that was opened).

use serde_json::{Value, json};
use std::path::PathBuf;

mod common;

/// What a run of the scene drew.
struct Tree(Value);

impl Tree {
    fn elements(&self) -> &Vec<Value> {
        self.0["elements"].as_array().expect("a tree with elements")
    }

    fn with_key(&self, key: &str) -> Vec<&Value> {
        self.elements().iter().filter(|e| e["key"] == key).collect()
    }

    fn has(&self, key: &str) -> bool {
        !self.with_key(key).is_empty()
    }

    /// Whether the Change view is in front: its tab is the selected one. (The titlebar's "Open changes" button is drawn only while no view is
    /// open, so it cannot say.)
    fn changes_active(&self) -> bool {
        self.selected_tabs() == [CHANGES_TAB]
    }

    /// The tabs the strip draws, left to right, by id (each is the element `t-<id>`, role `tab`).
    fn strip(&self) -> Vec<String> {
        let mut tabs: Vec<(f64, String)> = self
            .elements()
            .iter()
            .filter(|e| e["role"] == "tab" && e["exiting"] != true)
            .filter_map(|e| Some((e["rect"][0].as_f64()?, e["key"].as_str()?.strip_prefix("t-")?.to_owned())))
            .collect();
        tabs.sort_by(|a, b| a.0.total_cmp(&b.0));
        tabs.into_iter().map(|t| t.1).collect()
    }

    /// The ids of the tabs the strip draws as selected.
    fn selected_tabs(&self) -> Vec<String> {
        let wanted = self.strip();
        wanted.into_iter().filter(|id| self.with_key(&format!("t-{id}")).iter().any(|e| e["itemSelected"] == true)).collect()
    }

    /// Whether the strip has the Changes tab (the view is open, in front or behind).
    fn has_changes_tab(&self) -> bool {
        self.strip().last().is_some_and(|id| id == CHANGES_TAB)
    }

    /// Whether the Changes tab is the selected one: the view is in front.
    fn changes_tab_selected(&self) -> bool {
        self.selected_tabs() == [CHANGES_TAB]
    }

    /// The text of the one element with `key`.
    fn text(&self, key: &str) -> String {
        let found = self.with_key(key);
        assert_eq!(found.len(), 1, "{key}: {} elements", found.len());
        found[0]["text"].as_str().unwrap_or_default().to_owned()
    }

    /// The text of the one element with `key` inside the element with `container`'s key.
    fn text_in(&self, container: &str, key: &str) -> String {
        let found: Vec<&Value> = self.with_key(key).into_iter().filter(|e| e["path"].as_str().is_some_and(|p| common::within(p, container))).collect();
        assert_eq!(found.len(), 1, "{container}/{key}: {} elements", found.len());
        found[0]["text"].as_str().unwrap_or_default().to_owned()
    }

    /// The texts of every element with `key`, top to bottom.
    fn texts(&self, key: &str) -> Vec<String> {
        self.with_key(key).iter().filter_map(|e| e["text"].as_str().map(str::to_owned)).collect()
    }

    /// The key of the row the cursor is on: the cursor's mark is inside it. The list keeps rows it built before the
    /// cursor left them while they are off screen (they are built again as they scroll back); only the shown one counts.
    fn cursor(&self) -> String {
        let height = self.0["viewport"][1].as_f64().expect("a viewport");
        let marks: Vec<&Value> = self.with_key("cursor").into_iter().filter(|m| m["rect"][1].as_f64().is_some_and(|y| y >= 0.0 && y < height)).collect();
        assert_eq!(marks.len(), 1, "one cursor row on screen: {:?}", marks.iter().map(|m| &m["path"]).collect::<Vec<_>>());
        marks[0]["path"].as_str().unwrap().rsplit('/').nth(1).unwrap().to_owned()
    }

    /// `row N of M`: the cursor's row (from 1) and how many rows there are. The footer no longer prints the implementation's row number; it is the
    /// tooltip of the footer's position.
    fn rows(&self) -> (usize, usize) {
        let found = self.with_key("change-position");
        assert_eq!(found.len(), 1, "one position in the footer");
        let words = found[0]["help"].as_str().unwrap_or_default();
        let numbers: Vec<usize> = words.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        (numbers[0], numbers[1])
    }

    /// Where the player is, as its footer used to say and the strip and the transport say now: `Step 1 of 3 · 1x · paused`.
    fn walk_position(&self) -> String {
        let inside = |key: &str| {
            let marker = format!("/{key}/");
            self.elements().iter().find(|e| e["path"].as_str().is_some_and(|p| p.contains(&marker)) && e["text"].is_string()).map(|e| e["text"].as_str().unwrap().to_owned()).unwrap_or_else(|| panic!("no text in {key}"))
        };
        let play = self.with_key("walk-play");
        assert_eq!(play.len(), 1, "one play button");
        format!("{} \u{b7} {} \u{b7} {}", self.text("step-count"), inside("walk-speed"), if play[0]["label"] == "Pause" { "playing" } else { "paused" })
    }

    fn rect(&self, key: &str) -> [f64; 4] {
        let e = self.with_key(key)[0];
        let r = e["rect"].as_array().unwrap();
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
    }

    /// The rect (x, y, width, height) of the one element with `key` inside the row whose element is keyed `row`.
    fn rect_in(&self, row: &str, key: &str) -> [f64; 4] {
        let found: Vec<&Value> = self.with_key(key).into_iter().filter(|e| e["path"].as_str().is_some_and(|p| common::within(p, row))).collect();
        assert_eq!(found.len(), 1, "{row}/{key}: {} elements", found.len());
        let r = found[0]["rect"].as_array().unwrap();
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
    }

    /// The keys of the rows whose lines are selected (each holds a `selected` mark), top to bottom.
    fn selected(&self) -> Vec<String> {
        self.with_key("selected").iter().filter_map(|e| e["path"].as_str()).map(|p| p.rsplit('/').nth(1).unwrap().to_owned()).collect()
    }

    /// The path of the element that has the keyboard, if one has.
    fn focused(&self) -> Option<String> {
        self.elements().iter().find(|e| e["focused"] == true).map(|e| e["path"].as_str().unwrap_or_default().to_owned())
    }

    /// The fill (`#rrggbbaa`) of the one element with `key` inside the row keyed `row`, or of the row itself with `key` equal to `row`.
    fn fill_in(&self, row: &str, key: &str) -> String {
        let found: Vec<&Value> = self.with_key(key).into_iter().filter(|e| key == row || e["path"].as_str().is_some_and(|p| common::within(p, row))).collect();
        assert_eq!(found.len(), 1, "{row}/{key}: {} elements", found.len());
        found[0]["fill"].as_str().unwrap().to_owned()
    }

    /// The text of the element `key` whose path has `inside` in it, for keys that repeat (`title`, `anchor`).
    fn texts_in(&self, inside: &str, key: &str) -> Vec<String> {
        self.with_key(key).into_iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains(inside))).filter_map(|e| e["text"].as_str().map(str::to_owned)).collect()
    }

    /// The text of the field of the composer (what is typed in it).
    fn composer_text(&self) -> String {
        let found: Vec<&Value> = self.with_key("input").into_iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("/change-note-input/"))).collect();
        assert_eq!(found.len(), 1, "one composer field");
        found[0]["text"].as_str().unwrap_or_default().to_owned()
    }
}

fn scratch() -> common::tmp::Tmp {
    common::tmp::Tmp::new("change")
}

/// A script of timed events: each added a little after the last, so a step has settled before the next.
#[derive(Default)]
struct Script {
    events: Vec<Value>,
    t: f64,
}

/// Seconds between steps: past the 250 ms a held `]` waits, so the one before has fired.
const STEP: f64 = 0.4;

impl Script {
    fn new() -> Script {
        Script { events: Vec::new(), t: 0.3 }
    }

    fn push(&mut self, event: Value) -> &mut Script {
        self.events.push(event);
        self.t += STEP;
        self
    }

    /// A key by its name as the script writes it (`j`, `Enter`, `Escape`), with its modifiers.
    fn key(&mut self, name: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "key", "name": name }))
    }

    fn shifted(&mut self, name: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "key", "name": name, "shift": true }))
    }

    /// The platform's primary modifier with a key (Ctrl here, Command on macOS): the one the global keys use.
    fn primary(&mut self, name: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "key", "name": name, "cmd": true }))
    }

    fn ctrl(&mut self, name: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "key", "name": name, "ctrl": true }))
    }

    /// Two keys quickly one after the other (inside a held `]`'s wait).
    fn quickly(&mut self, first: &str, second: &str) -> &mut Script {
        let t = self.t;
        self.events.push(json!({ "t": t, "type": "key", "name": first }));
        self.events.push(json!({ "t": t + 0.05, "type": "key", "name": second }));
        self.t += STEP;
        self
    }

    fn tap(&mut self, key: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "tap", "key": key }))
    }

    /// A press with the middle button, which closes a tab that closes.
    fn middle(&mut self, key: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "tap", "key": key, "button": "middle" }))
    }

    /// A drag from the element's centre `dx` points along the strip.
    fn drag(&mut self, key: &str, dx: f64) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "drag", "key": key, "dx": dx, "dy": 0.0, "dur": 0.3 }))
    }

    /// The key the platform has for `tab.close`: Ctrl+Shift+W, and Command+W on a Mac.
    fn close_tab_key(&mut self) -> &mut Script {
        let t = self.t;
        let shift = !cfg!(target_os = "macos");
        self.push(json!({ "t": t, "type": "key", "name": "w", "cmd": true, "shift": shift }))
    }

    /// Holds modifiers down (`"shift"`) until a `hold("")` lets them go: what a Shift-press needs.
    fn hold(&mut self, mods: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "hold": mods }))
    }

    /// A press on a line's number with Shift held: the selection stretches to it.
    fn shift_tap(&mut self, key: &str) -> &mut Script {
        self.hold("shift").tap(key).hold("")
    }

    fn type_text(&mut self, text: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "type", "text": text, "every": 0.03 }));
        self.t += 0.03 * text.chars().count() as f64;
        self
    }

    /// The scene after the script so far, and the tree it drew.
    fn tree(&self, scene: &str) -> Tree {
        self.tree_run(scene, &Run::default())
    }

    /// Waits `secs` before the next step (and before the frame the tree is read at).
    fn wait(&mut self, secs: f64) -> &mut Script {
        self.t += secs;
        self
    }

    /// [`Script::tree`] in a window `run.size` big, over `run.home` when it has one, stopped at `run.at` when it has one.
    fn tree_run(&self, scene: &str, run: &Run) -> Tree {
        let dir = scratch();
        let (tree, events) = (dir.join("tree.json"), dir.join("events.json"));
        std::fs::write(&events, serde_json::to_string(&self.events).unwrap()).unwrap();
        // The scroll that follows a move runs on a spring (about half a second); rows shown meanwhile are the ones before it.
        let at = run.at.unwrap_or(self.t + 0.4).to_string();
        let size = run.size.unwrap_or("1000x640");
        let mut env: Vec<(&str, &str)> = run.home.map(|h| ("RUNDR_HOME", h.to_str().unwrap())).into_iter().collect();
        env.extend(run.dwell_ms.map(|ms| ("RUNDR_EXPLAIN_DWELL_LINE_MS", ms)));
        env.extend(run.wpm.map(|w| ("RUNDR_EXPLAIN_WPM", w)));
        env.extend(run.step_ms.map(|ms| ("RUNDR_EXPLAIN_DWELL_STEP_MS", ms)));
        env.extend(run.env.iter().copied());
        common::run_with(scene, "dark", &[&"--tree", &tree, &"--script", &events, &"--at", &at, &"--size", &size], &env);
        let tree = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
        Tree(tree)
    }
}

/// How a run differs from the default.
#[derive(Default)]
struct Run<'a> {
    /// `1000x640` unless given.
    size: Option<&'a str>,
    /// A folder to keep `$RUNDR_HOME` in, to run again over it.
    home: Option<&'a std::path::Path>,
    /// The time to stop at, in seconds: the script's last step and 0.4 s more unless given.
    at: Option<f64>,
    /// `RUNDR_EXPLAIN_DWELL_LINE_MS`: the dwell, 600 ms unless given.
    dwell_ms: Option<&'a str>,
    /// `RUNDR_EXPLAIN_WPM`: how fast the player reads the narration, 170 words a minute unless given.
    wpm: Option<&'a str>,
    /// `RUNDR_EXPLAIN_DWELL_STEP_MS`: how long a step arrived at by hand is shown before its lines count as seen, 1500 ms unless given.
    step_ms: Option<&'a str>,
    /// More variables for the process (`RUNDR_CHANGE_REPO`, `RUNDR_TEST_CLAUDE_DIR`).
    env: &'a [(&'a str, &'a str)],
}

const REVIEW: &str = "change-review";

/// The id of the Changes tab in the tab strip (its element is `t-rundr:changes`).
const CHANGES_TAB: &str = "rundr:changes";

const PARSE_FIRST: &str = "pub fn read_header(text: &str) -> Option<Header> {";
const PARSE_SECOND: &str = "pub fn read_line(raw: &str) -> Option<Line> {";
const FOLD_FIRST: &str = "pub fn label(file: &File, hidden: usize) -> String {";

#[test]
fn the_scene_starts_on_the_first_file_with_its_header_its_hunks_named_and_its_counts() {
    let tree = Script::new().tree(REVIEW);
    assert_eq!(tree.cursor(), "f0", "the cursor starts on the first file's header");
    assert_eq!(tree.rows(), (1, 41));
    assert_eq!(tree.text("change-position"), "file 1 of 4");
    // The hunk headers say what they are in, never the `@@` numbers; the lock file and the deleted file are folded.
    assert_eq!(tree.texts("title"), [PARSE_FIRST, PARSE_SECOND, FOLD_FIRST]);
    assert!(tree.texts("title").iter().all(|t| !t.contains("@@")));
    assert_eq!(tree.texts("bar-text"), ["6 unchanged lines", "21 unchanged lines", "26 unchanged lines"]);
    assert_eq!(tree.texts("folded"), ["collapsed", "collapsed"]);
    // The header: the change and its commits, the coverage (nothing seen yet, the lock file and deletion left out), and its title; in a window with the room
    // the label too (at 1000 pt the label has given way to the title: `the_label_leaves_the_header_first…`).
    assert!(!tree.has("change-label") && tree.rect("change-title")[2] >= 112.0, "at the default 1000 pt the label has given way to the title, which keeps 16 characters and its ellipsis (`the_label_leaves_the_header_first…`)");
    let wide = Script::new().tree_run(REVIEW, &Run { size: Some(WIDE), ..Run::default() });
    assert_eq!(wide.text("change-label"), "feature/hunk-signatures", "the label is the branch: the repository is the sidebar's row, and in the label's tooltip");
    assert_eq!(wide.text("change-title"), "Name each hunk by the signature above it");
    assert_eq!(tree.text("change-commits"), "3 commits \u{b7} vs origin/main");
    assert_eq!(tree.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed", "the lines and the hunks are the files figure's tooltip");
    assert_eq!(tree.text("change-files-viewed"), "0 of 2 files viewed", "the sub-bar's one measure: the files viewed (the lock file and the deletion are not counted)");
    // The mode switch has the two modes, Review selected.
    assert_eq!(tree.texts("label").iter().filter(|t| *t == "Walkthrough" || *t == "Review").count(), 2);
    // The tab strip has the Changes tab after the real ones, selected: no real tab is, and the Changes button is the active one too.
    assert_eq!(tree.strip(), ["tab1", "tab2", CHANGES_TAB]);
    assert_eq!(tree.selected_tabs(), [CHANGES_TAB]);
    assert!(tree.changes_active());
    assert!(!tree.has("main"), "the panes are not drawn while the view is in front");
}

#[test]
fn j_and_k_move_a_row_and_gg_and_g_the_ends() {
    let mut s = Script::new();
    let check = |s: &Script, row: &str, n: usize| {
        let tree = s.tree(REVIEW);
        assert_eq!(tree.cursor(), row);
        assert_eq!(tree.rows().0, n, "{row}: the footer's row");
    };
    check(s.key("j"), "f0.g0", 2);
    check(s.key("j"), "f0.h0", 3);
    check(s.key("j"), "f0.h0.l0", 4);
    check(s.key("k"), "f0.h0", 3);
    check(s.shifted("G"), "f3", 41);
    check(s.quickly("j", "j"), "f3", 41);
    check(s.quickly("g", "g"), "f0", 1);
}

#[test]
fn ctrl_d_and_ctrl_u_move_half_a_page_and_stop_at_the_ends() {
    let mut s = Script::new();
    let down = s.ctrl("d").tree(REVIEW);
    let moved = down.rows().0 - 1;
    assert!((6..20).contains(&moved), "half of what fits: {moved} rows");
    let again = s.ctrl("d").tree(REVIEW);
    assert_eq!(again.rows().0 - 1, 2 * moved);
    s.ctrl("u").ctrl("u").ctrl("u");
    assert_eq!(s.tree(REVIEW).cursor(), "f0", "ctrl-u stops at the top");
}

#[test]
fn bracket_c_moves_between_hunks_and_bracket_between_files_and_a_collapsed_file_is_one_stop() {
    let mut s = Script::new();
    let check = |s: &Script, row: &str| {
        assert_eq!(s.tree(REVIEW).cursor(), row);
    };
    check(s.quickly("]", "c"), "f0.h0");
    check(s.quickly("]", "c"), "f0.h1");
    check(s.quickly("]", "c"), "f1.h0");
    check(s.quickly("]", "c"), "f1.h0");
    check(s.quickly("[", "c"), "f0.h1");
    // A bare `]` waits for a `c`, then goes to the next file.
    check(s.key("]"), "f1");
    check(s.key("]"), "f2");
    check(s.key("]"), "f3");
    check(s.key("]"), "f3");
    check(s.key("["), "f2");
    check(s.key("["), "f1");
    // `] j` is next file, then down: the file after f1 is the lock file, folded, and down from it is the deleted one.
    check(s.quickly("]", "j"), "f3");
    // `[ [` is two files back: the first at once, the second when its own wait ends.
    check(s.shifted("G").quickly("[", "["), "f1");
}

#[test]
fn an_unfinished_sequence_shows_in_the_footer_and_escape_drops_it_without_closing() {
    let mut s = Script::new();
    s.key("g");
    let tree = s.tree(REVIEW);
    assert_eq!(tree.text("change-pending"), "g");
    s.key("Escape");
    let tree = s.tree(REVIEW);
    assert_eq!(tree.text("change-pending"), "");
    assert!(tree.has("change"), "Escape with a sequence pending does not close the view");
    // z a on the first file folds it (the header's row stays under the cursor), and again opens it.
    s.key("z").key("a");
    let folded = s.tree(REVIEW);
    assert_eq!((folded.cursor().as_str(), folded.rows().1), ("f0", 41 - 26), "the file's 26 rows under its header are gone");
    s.key("z").key("a");
    assert_eq!(s.tree(REVIEW).rows().1, 41);
}

#[test]
fn the_cursor_keeps_four_rows_of_margin_to_the_edge_it_moves_towards() {
    // Thirty `j` at once: the cursor is well below the first screen, and has scrolled the list to keep rows under it.
    let mut s = Script::new();
    let t = s.t;
    s.push(json!({ "t": t, "type": "type", "text": "j".repeat(30), "every": 0.02 }));
    let down = s.tree(REVIEW);
    assert_eq!(down.rows().0, 31);
    let (list, row) = (down.rect("scroll"), cursor_rect(&down));
    assert!(row[1] + row[3] <= list[1] + list[3] - 4.0 * 20.0 + 1.0, "four rows under the cursor: row {row:?} in {list:?}");
    // Back up twelve: the cursor is mid-list, and keeps four rows above it.
    let t = s.t;
    s.push(json!({ "t": t, "type": "type", "text": "k".repeat(12), "every": 0.02 }));
    let up = s.tree(REVIEW);
    assert_eq!(up.rows().0, 19);
    let (list, row) = (up.rect("scroll"), cursor_rect(&up));
    assert!(row[1] >= list[1] + 4.0 * 20.0 - 1.0, "four rows above the cursor: row {row:?} in {list:?}");
}

fn cursor_rect(tree: &Tree) -> [f64; 4] {
    let height = tree.0["viewport"][1].as_f64().unwrap();
    let mark = tree.with_key("cursor").into_iter().find(|m| m["rect"][1].as_f64().is_some_and(|y| y >= 0.0 && y < height)).expect("a cursor row on screen");
    let r = mark["rect"].as_array().unwrap();
    [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
}

#[test]
fn tab_is_never_bound() {
    let mut s = Script::new();
    s.key("j").key("Tab");
    let tree = s.tree(REVIEW);
    assert!(tree.has("change"), "the view is where it was");
    assert_eq!(tree.rows().0, 2, "and so is the cursor");
}

#[test]
fn pressing_a_bar_opens_its_lines_and_the_rows_grow_by_them() {
    let before = Script::new().tree(REVIEW);
    let (_, rows) = before.rows();
    let mut s = Script::new();
    let after = s.tap("f0.g1").tree(REVIEW);
    // 21 unmodified lines become 21 rows and the bar's own row is gone.
    assert_eq!(after.rows().1, rows + 21 - 1);
    assert_eq!(after.cursor(), "f0.c17", "the cursor is on the first line that opened");
    assert_eq!(after.texts("bar-text"), ["6 unchanged lines", "26 unchanged lines"]);
    // The lines are the file's own: the old and new number of the first, and its code.
    let shown: Vec<String> = after.elements().iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("/f0.c17/")) && e["role"] == "text").filter_map(|e| e["text"].as_str().map(str::to_owned)).collect();
    assert!(shown.contains(&"fn split_range(range: &str) -> Option<(u32, u32)> {".to_owned()), "{shown:?}");
    assert_eq!(shown.iter().filter(|t| *t == "17").count(), 2, "17 on both sides: {shown:?}");
    // The first bar: 6 lines. The keyboard opens one too: Enter on the bar, and `z o`.
    let enter = Script::new().key("j").key("Enter").tree(REVIEW);
    assert_eq!(enter.rows().1, rows + 6 - 1, "Enter on the bar");
    let zo = Script::new().key("j").key("z").key("o").tree(REVIEW);
    assert_eq!(zo.rows().1, rows + 6 - 1, "z o on the bar");
}

#[test]
fn pressing_a_hunk_header_or_enter_on_it_opens_the_code_around_the_hunk() {
    let rows = Script::new().tree(REVIEW).rows().1;
    let pressed = Script::new().tap("f0.h1").tree(REVIEW);
    assert_eq!(pressed.cursor(), "f0.h1");
    assert_eq!(pressed.rows().1, rows + 20, "twenty of the 21 lines above it; nothing is below it: the file ends");
    assert_eq!(pressed.texts("bar-text"), ["6 unchanged lines", "1 unchanged line", "26 unchanged lines"]);
    // From the keyboard: the cursor on the first header, Enter.
    let enter = Script::new().key("j").key("j").key("Enter").tree(REVIEW);
    assert_eq!(enter.cursor(), "f0.h0");
    assert_eq!(enter.rows().1, rows + 5 + 20, "the 6 lines above it (a bar less) and twenty below");
    // The second file's first hunk: three hunks on, then Enter. Its 26 lines above open 20 at a time.
    let second = Script::new().quickly("]", "c").quickly("]", "c").quickly("]", "c").key("Enter").tree(REVIEW);
    assert_eq!(second.cursor(), "f1.h0");
    assert_eq!(second.rows().1, rows + 20 + 9, "twenty of the 26 above it, and the nine below it that end the file (nothing is left to collapse there)");
}

#[test]
fn slash_searches_enter_keeps_it_n_goes_on_and_escape_puts_the_cursor_back() {
    let mut s = Script::new();
    s.key("j").key("j");
    s.key("/");
    let open = s.tree(REVIEW);
    assert!(open.has("change-search"), "the input opens under the diff");
    // Typing moves to the first match at or after where `/` was pressed: smart case, so `section` also finds the lower-case ones.
    s.type_text("section");
    let typed = s.tree(REVIEW);
    assert_eq!(typed.cursor(), "f0.h0.l4");
    assert_eq!(typed.text("change-search-count"), "3 matches");
    s.key("Enter");
    let kept = s.tree(REVIEW);
    assert_eq!(kept.cursor(), "f0.h0.l4");
    assert!(!kept.has("change-search"), "Enter closes the input and keeps the query");
    assert_eq!(kept.text("change-position"), "file 1 of 4 \u{b7} hunk 1 of 5 (3 counted) \u{b7} line 10");
    // The matches are tinted in the rows that show them.
    s.key("n");
    assert_eq!(s.tree(REVIEW).cursor(), "f0.h0.l8", "n: the next match, on the next changed line");
    s.key("n");
    assert_eq!(s.tree(REVIEW).cursor(), "f0.h0.l8", "two matches in one line are two steps");
    s.key("n");
    assert_eq!(s.tree(REVIEW).cursor(), "f0.h0.l4", "and it wraps");
    s.shifted("N");
    assert_eq!(s.tree(REVIEW).cursor(), "f0.h0.l8", "N goes back, wrapping the other way");
    // Escape puts everything back as `/` found it.
    s.key("/").type_text("tail");
    let moving = s.tree(REVIEW);
    assert_ne!(moving.cursor(), "f0.h0.l8");
    s.key("Escape");
    let back = s.tree(REVIEW);
    assert_eq!(back.cursor(), "f0.h0.l8");
    assert!(back.has("change"), "Escape in the input closes the input, not the view");
    assert!(!back.has("change-search"));
}

#[test]
fn a_search_that_finds_nothing_leaves_the_cursor_where_it_was() {
    let mut s = Script::new();
    s.key("j").key("/").type_text("no such words").key("Enter");
    let tree = s.tree(REVIEW);
    assert_eq!(tree.cursor(), "f0.g0");
    assert!(!tree.has("change-search"));
}

#[test]
fn one_and_two_switch_the_mode_and_the_walkthrough_is_a_plain_state_for_now() {
    let mut s = Script::new();
    s.key("j").key("j");
    let walk = s.key("1").tree(REVIEW);
    assert!(walk.has("change-walkthrough"), "no diff in this mode");
    assert_eq!(walk.texts("title"), ["No walkthrough yet"]);
    assert!(walk.has("change-footer") && walk.text("change-hint").is_empty(), "a state draws the footer band, blank");
    let review = s.key("2").tree(REVIEW);
    assert!(!review.has("change-walkthrough"));
    assert_eq!(review.cursor(), "f0.h0", "the cursor is where it was");
    // The segmented control presses too: Walkthrough, Review, Overview in that order, so the n-th segment is key n.
    let mut p = Script::new();
    let pressed = p.tap("segment0").tree(REVIEW);
    assert!(pressed.has("change-walkthrough"));
    assert!(p.tap("segment1").tree(REVIEW).has("rows"));
    assert!(p.tap("segment2").tree(REVIEW).has("overview"), "and the third segment is the Overview");
}

#[test]
fn q_closes_the_tab_and_the_tab_that_was_shown_before_it_is_back_and_escape_does_not_close_it() {
    let closed = Script::new().key("q").tree(REVIEW);
    assert!(!closed.has("change") && closed.has("main"), "the panes are back");
    assert!(!closed.changes_active() && !closed.has_changes_tab(), "and the Changes tab is gone from the strip: no view is open");
    assert_eq!(closed.strip(), ["tab1", "tab2"]);
    assert_eq!(closed.selected_tabs(), ["tab1"], "the tab shown before the view is the selected one");
    // Escape leaves it: the view, its tab, selected.
    let escaped = Script::new().key("Escape").tree(REVIEW);
    assert!(escaped.has("change") && !escaped.has("main"), "Escape does not close the view");
    assert_eq!(escaped.strip(), ["tab1", "tab2", CHANGES_TAB]);
    assert!(escaped.changes_tab_selected());
    // Escape with a selection clears the selection and nothing else; q, with the selection gone, closes it.
    let mut v = Script::new();
    v.type_text("jjjjj").shifted("V");
    assert!(!v.tree(REVIEW).selected().is_empty());
    let cleared = v.key("Escape").tree(REVIEW);
    assert!(cleared.selected().is_empty() && cleared.has("change") && cleared.has_changes_tab());
    assert!(v.key("Escape").tree(REVIEW).has("change"), "a second Escape finds nothing to take off and still does not close it");
    assert!(!v.key("q").tree(REVIEW).has("change"));
    // The view's own close button closes the tab too.
    let button = Script::new().tap("change-close").tree(REVIEW);
    assert!(!button.has("change") && !button.has_changes_tab());
    // Pressing a real tab shows it; the view stays open and its tab stays in the strip, and pressing that brings the view back with its cursor.
    let mut t = Script::new();
    t.key("j").key("j");
    let left = t.tap("t-tab2").tree(REVIEW);
    assert!(!left.has("change") && left.has("main") && !left.changes_active());
    assert_eq!(left.strip(), ["tab1", "tab2", CHANGES_TAB]);
    assert_eq!(left.selected_tabs(), ["tab2"], "the pressed tab is the selected one and the Changes tab is not");
    let back = t.tap(&format!("t-{CHANGES_TAB}")).tree(REVIEW);
    assert!(back.has("change") && !back.has("main"));
    assert!(back.changes_tab_selected());
    assert_eq!(back.cursor(), "f0.h0", "the view comes back as it was left");
    // The key for the first tab, and the one for the position after the last: the Changes tab is the third.
    let key = Script::new().primary("1").tree(REVIEW);
    assert!(!key.has("change") && key.has_changes_tab(), "tab.select:1 shows the first tab and leaves the Changes tab where it is");
    assert_eq!(key.selected_tabs(), ["tab1"]);
    let last = Script::new().primary("2").primary("3").tree(REVIEW);
    assert!(last.has("change") && last.changes_tab_selected(), "tab.select:3 is the Changes tab (two real tabs and one more)");
}

#[test]
fn the_changes_tab_closes_by_its_close_button_by_a_middle_press_and_by_the_close_key() {
    // The close button in the tab's status slot (it shows under the pointer, which the press moves there first).
    let by_button = Script::new().tap(&format!("t-{CHANGES_TAB}/pill/status/close")).tree(REVIEW);
    assert!(!by_button.has("change") && by_button.has("main") && !by_button.has_changes_tab());
    assert_eq!(by_button.selected_tabs(), ["tab1"]);
    // With the second tab shown before it, the second tab is the one that is back.
    let mut after = Script::new();
    after.tap("t-tab2").tap(&format!("t-{CHANGES_TAB}")).tap(&format!("t-{CHANGES_TAB}/pill/status/close"));
    let back = after.tree(REVIEW);
    assert!(!back.has("change") && !back.has_changes_tab());
    assert_eq!(back.strip(), ["tab1", "tab2"], "no real tab closed");
    assert_eq!(back.selected_tabs(), ["tab2"], "the tab shown before the view is back");
    // A middle press, as on the real tabs.
    let by_middle = Script::new().middle(&format!("t-{CHANGES_TAB}")).tree(REVIEW);
    assert!(!by_middle.has("change") && !by_middle.has_changes_tab() && by_middle.has("main"));
    // The key the platform has for tab.close (Ctrl+Shift+W, Command+W on a Mac) closes it while it is in front, and no real tab.
    let by_key = Script::new().close_tab_key().tree(REVIEW);
    assert_eq!(by_key.strip(), ["tab1", "tab2"], "the key closed the view's tab and no real one");
    assert!(!by_key.has("change") && by_key.has("main"));
}

#[test]
fn the_open_changes_button_opens_the_tab_and_is_gone_while_it_is_there_and_the_tabs_go_back_and_forth_with_the_view_kept() {
    let mut s = Script::new();
    // Closed: no tab, a quiet "Open changes" button. Pressing it opens the selected space's view, in front of the panes, as a selected tab.
    let closed = s.key("q").tree(REVIEW);
    assert!(closed.has("main") && !closed.changes_active() && !closed.has_changes_tab());
    assert_eq!(closed.with_key("titlebar-changes")[0]["label"], "Open changes");
    let opened = s.tap("titlebar-changes").tree(REVIEW);
    assert!(opened.has("change") && !opened.has("main"), "the press opens the view");
    assert!(opened.changes_active() && opened.changes_tab_selected(), "its tab is the selected one");
    assert!(!opened.has("titlebar-changes"), "and no second Changes beside the tab: the button is only the way in");
    assert_eq!(opened.strip(), ["tab1", "tab2", CHANGES_TAB]);
    assert_eq!(opened.with_key("space-sp1")[0]["itemSelected"], true, "of the selected space");
    // A press on the real tab that was shown before shows it; the Changes tab stays in the strip, the button stays away.
    s.key("j");
    let back_to_tabs = s.tap("t-tab1").tree(REVIEW);
    assert!(!back_to_tabs.has("change") && back_to_tabs.has("main"), "the panes are back");
    assert!(!back_to_tabs.changes_active() && back_to_tabs.has_changes_tab(), "the view is open behind: its tab is in the strip");
    assert!(!back_to_tabs.has("titlebar-changes") && !back_to_tabs.has("changes-open"), "the tab says a view is open, the button is for a closed one");
    assert_eq!(back_to_tabs.selected_tabs(), ["tab1"], "the tab that was shown before is shown again");
    // Another tab, then the Changes tab: selected, with the view where it was left.
    let other = s.primary("2").tree(REVIEW);
    assert!(!other.has("change") && other.has_changes_tab());
    assert_eq!(other.selected_tabs(), ["tab2"]);
    let again = s.tap(&format!("t-{CHANGES_TAB}")).tree(REVIEW);
    assert!(again.has("change") && !again.has("main") && again.changes_active() && again.changes_tab_selected());
    assert_eq!(again.cursor(), "f0.g0", "the view comes back as it was left");
    // A real tab leaves it again, and the Changes tab brings it back.
    let by_tab = s.tap("t-tab2").tree(REVIEW);
    assert!(!by_tab.has("change") && by_tab.has_changes_tab() && !by_tab.changes_active());
    assert_eq!(by_tab.selected_tabs(), ["tab2"]);
    let by_changes_tab = s.tap(&format!("t-{CHANGES_TAB}")).tree(REVIEW);
    assert!(by_changes_tab.has("change") && by_changes_tab.changes_tab_selected());
}

#[test]
fn the_new_tab_button_while_the_changes_tab_is_in_front_makes_a_real_tab_shows_it_and_the_changes_tab_stays_last() {
    let mut s = Script::new();
    let tree = s.tap("new-tab").tree(REVIEW);
    assert!(!tree.has("change") && tree.has("main"), "the new tab is shown, not the view");
    let strip = tree.strip();
    assert_eq!(strip.len(), 4, "{strip:?}");
    assert_eq!(strip.last().map(String::as_str), Some(CHANGES_TAB), "the Changes tab is still last");
    let new: Vec<String> = strip.iter().filter(|id| !["tab1", "tab2", CHANGES_TAB].contains(&id.as_str())).cloned().collect();
    assert_eq!(tree.selected_tabs(), new, "the new tab, whichever place the strip gave it among the real ones, is the selected one");
}

#[test]
fn the_tab_is_not_draggable_and_real_tabs_reorder_among_themselves_but_never_after_it() {
    // A real tab dragged past the Changes tab lands last among the real ones, in front of it.
    let dragged = Script::new().drag("t-tab1", 700.0).tree(REVIEW);
    assert_eq!(dragged.strip(), ["tab2", "tab1", CHANGES_TAB]);
    // Dragged back towards the front it reorders as it always did.
    let mut back = Script::new();
    back.drag("t-tab1", 700.0).wait(0.6).drag("t-tab1", -300.0);
    assert_eq!(back.tree(REVIEW).strip(), ["tab1", "tab2", CHANGES_TAB]);
    // The Changes tab is not lifted by a drag: dragged towards the front it stays last, and nothing is reordered.
    let mut s = Script::new();
    s.tap("t-tab2").drag(&format!("t-{CHANGES_TAB}"), -500.0);
    let held = s.tree(REVIEW);
    assert_eq!(held.strip(), ["tab1", "tab2", CHANGES_TAB], "the Changes tab did not move, and no real tab moved for it");
}

#[test]
fn the_changes_button_is_there_for_a_space_the_view_cannot_read_and_says_so_inside_the_view() {
    // The scene's spaces have folders that are not on this disk: no disabled button, the view's own plain state.
    let tree = Script::new().tree("split");
    assert!(!tree.has("change") && !tree.changes_active() && !tree.has_changes_tab());
    assert!(tree.with_key("titlebar-changes")[0]["focusable"] == true, "a button that can be pressed");
    let pressed = Script::new().tap("titlebar-changes").tree("split");
    assert!(pressed.has("change") && !pressed.has("main") && pressed.changes_active() && pressed.has_changes_tab());
    assert!(pressed.has("change-failed"), "the view's plain state says why: {:?}", pressed.texts("title"));
}

#[test]
fn the_tab_says_changes_and_the_key_and_with_a_request_its_number_and_the_title_in_the_tooltip() {
    let key = if cfg!(target_os = "macos") { "\u{2318} \u{21e7} R" } else { "Ctrl Shift D" };
    let plain = Script::new().tree(REVIEW);
    let tab = plain.with_key(&format!("t-{CHANGES_TAB}"))[0];
    assert_eq!(tab["label"], "Changes");
    assert_eq!(tab["help"], format!("Changes {key}"));
    // `change-request` is the same space with a merge request: the tab is called by its number.
    let with = Script::new().tree("change-request");
    let tab = with.with_key(&format!("t-{CHANGES_TAB}"))[0];
    assert_eq!(tab["label"], "!565");
    assert_eq!(tab["help"], format!("Changes \u{b7} !565 \u{b7} Carry the section git prints after the second @@ {key}"));
    assert_eq!(with.strip(), ["tab1", "tab2", CHANGES_TAB]);
}

/// The titlebar holds the tabs' new-tab button and the Changes button and no other control: the palette, machines and
/// settings have their keys, the palette's entries and the sidebar's footer instead.
#[test]
fn the_titlebar_has_the_new_tab_button_the_changes_button_and_the_files_button_and_nothing_else_to_press() {
    let tree = Script::new().tree("split");
    let bar = tree.rect("titlebar");
    let inside = |r: [f64; 4]| r[0] >= bar[0] && r[1] >= bar[1] && r[0] + r[2] <= bar[0] + bar[2] && r[1] + r[3] <= bar[1] + bar[3];
    let mut buttons: Vec<String> = tree
        .elements()
        .iter()
        .filter(|e| e["role"] == "button" && e["rect"].as_array().is_some_and(|r| inside([r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()])))
        .filter_map(|e| e["key"].as_str().map(str::to_owned))
        .collect();
    buttons.sort();
    assert_eq!(buttons, ["new-tab", "titlebar-changes", "titlebar-files"], "the controls of the titlebar");
    for gone in ["palette", "machines", "settings", "tools"] {
        assert!(!tree.has(gone), "{gone} is not in the titlebar any more");
    }
    // Its tooltip: the label, then the keycaps of `change.open`'s key (the key's label in this keymap is `Ctrl+Shift+D`, the Mac's `\u{2318}\u{21e7}R`).
    let help = tree.with_key("titlebar-changes")[0]["help"].as_str().unwrap().to_owned();
    let key = if cfg!(target_os = "macos") { "\u{2318} \u{21e7} R" } else { "Ctrl Shift D" };
    assert_eq!(help, format!("Open changes {key}"));
    // Nothing to review on the empty window: no button; and with the view open its tab is in the strip and the button is not.
    assert!(!Script::new().tree("empty").has("titlebar-changes"));
    assert!(!Script::new().tree(REVIEW).has("titlebar-changes"), "no second Changes beside the Changes tab");
}

#[test]
fn the_open_command_brings_the_view_back_in_front_of_the_panes() {
    let mut s = Script::new();
    s.key("q");
    let t = s.tree(REVIEW);
    assert!(t.has("main"));
    // ctrl-shift-d off macOS, cmd-shift-r on it (cmd-shift-d splits the pane down there).
    let (name, at) = (if cfg!(target_os = "macos") { "r" } else { "d" }, s.t);
    let t = s.push(json!({ "t": at, "type": "key", "name": name, "cmd": true, "shift": true })).tree(REVIEW);
    assert!(t.has("change") && !t.has("main"), "the key opens the view of the selected space");
}

#[test]
fn the_other_scenes_draw_with_no_git_and_no_network() {
    let loading = Script::new().tree("change-loading");
    assert_eq!(loading.text_in("change-loading", "title"), "Loading the change\u{2026}");
    assert!(loading.has("change-loading") && loading.changes_active());
    let empty = Script::new().tree("change-empty");
    assert_eq!(empty.text_in("change-empty", "title"), "Nothing ahead of origin/main");
    assert_eq!(empty.text_in("change-empty", "detail"), "This branch has no changes beyond origin/main. Commit some work and it shows here.");
    assert_eq!(empty.text("change-commits"), "0 commits \u{b7} vs origin/main");
    assert!(empty.has("change-footer") && empty.text("change-hint").is_empty(), "a state draws the footer band, blank");
    // The keys that close the view work in a state with no diff.
    assert!(!Script::new().key("q").tree("change-empty").has("change"));
    assert!(!Script::new().key("q").tree("change-loading").has("change"));
}

#[test]
fn the_palette_and_the_space_menu_open_a_change_and_the_keys_help_lists_its_keys() {
    // The palette: "Open change" brings a closed view back.
    let mut s = Script::new();
    s.key("q");
    assert!(Script::new().key("q").tree(REVIEW).has("main"));
    let t = s.t;
    s.push(json!({ "t": t, "type": "key", "name": "p", "cmd": true, "shift": true })).type_text("open ch").key("Enter");
    let opened = s.tree(REVIEW);
    assert!(opened.has("change") && !opened.has("main"), "the palette's Open change");
    // The space menu: a space with no view yet gets one (here it fails: its folder is not on this machine's disk).
    let mut m = Script::new();
    let t = m.t;
    m.push(json!({ "t": t, "type": "secondary-click", "key": "space-sp2" }));
    let t = m.t + 0.4;
    m.push(json!({ "t": t, "type": "tap", "key": "popup-item-change" }));
    let menu = m.tree(REVIEW);
    assert!(menu.has("change") && menu.changes_active(), "Open change in the space menu opens a view for that space");
    assert_eq!(menu.text_in("change-failed", "title"), "Can\u{2019}t read this change");
    assert_eq!(menu.with_key("space-sp2")[0]["itemSelected"], true, "and that space is the selected one");
    assert_eq!(menu.text_in("change-failed", "detail"), "/work/herdr-core is not a directory.", "with the reason, in the words of the load");
    // The keys help lists the view's single keys (the keymap's) and the sequences (the sequencer's): a list that scrolls under a search, so the keys further down are found by typing.
    let found = |word: &str| {
        let mut h = Script::new();
        let t = h.t;
        h.push(json!({ "t": t, "type": "key", "name": "/", "cmd": true, "shift": true }));
        if !word.is_empty() {
            h.push(json!({ "t": t + 0.4, "type": "type", "text": word }));
        }
        h.tree(REVIEW)
    };
    let help = found("");
    assert!(help.has("help-search") && help.elements().iter().any(|e| e["text"] == "Everywhere"), "the help has a search and Everywhere");
    assert!((0..8).all(|n| help.has(&format!("help-key-{n}"))), "and a row for each of the first keys");
    let described = |t: &Tree| -> Vec<String> { t.elements().iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("help-key-")) && e["role"] == "text").filter_map(|e| e["text"].as_str().map(str::to_owned)).collect() };
    let top = found("go to the top");
    assert!(top.elements().iter().any(|e| e["text"] == "In Review") && described(&top).iter().any(|t| t == "Go to the top"), "{:?}", described(&top));
    assert!(described(&found("next hunk")).iter().any(|t| t.starts_with("Next hunk")), "{:?}", described(&found("next hunk")));
}

/// The Review's column grid (`app/src/change/layout.rs`): for one row of each kind in `tree`, the leading icon slot (A), the
/// gutter (B), the text (C) and the counts (D) are where every other kind of row puts them.
fn assert_one_grid(tree: &Tree, file: &str, bar: &str, hunk: &str, code: &str, changed: &str) {
    let at = |row: &str, key: &str| tree.rect_in(row, key);
    let centre_y = |r: [f64; 4]| r[1] + r[3] / 2.0;
    let right = |r: [f64; 4]| r[0] + r[2];
    let eps = 0.001;
    let same = |what: &str, got: &[f64]| assert!(got.iter().all(|v| (v - got[0]).abs() < eps), "{what}: {got:?}");

    // A: the file's chevron, the collapsed run's expand icon and the hunk's chevron are one size at one x, whole points
    // (so whole pixels at scale 1); their slots, and the seen mark's slot of a line of code, are one column.
    let icons = [at(file, "lead-icon"), at(bar, "lead-icon"), at(hunk, "lead-icon")];
    same("leading icon x", &icons.map(|r| r[0]));
    same("leading icon width", &icons.map(|r| r[2]));
    same("leading icon height", &icons.map(|r| r[3]));
    assert!(icons.iter().all(|r| r[0].fract() == 0.0 && r[1].fract() == 0.0), "icons on whole points: {icons:?}");
    let slots = [at(file, "toggle"), at(bar, "slot"), at(hunk, "slot"), at(code, "mark")];
    same("slot x", &slots.map(|r| r[0]));
    same("slot width", &slots.map(|r| r[2]));
    assert!(slots[0][0] + (slots[0][2] - icons[0][2]) / 2.0 - icons[0][0] < eps, "the icon is centred in its slot");

    // B: the two numbers' cells, and the same room on every row, with the file-type icon at the new numbers' right edge.
    let (no, nn) = (at(code, "no"), at(code, "nn"));
    assert!((no[0] + no[2] - nn[0]).abs() < eps, "the new numbers follow the old");
    for row in [file, bar, hunk] {
        let kind = at(row, "kind");
        assert!((kind[0] - no[0]).abs() < eps && (kind[2] - (no[2] + nn[2])).abs() < eps, "{row}: B is the gutter's width: {kind:?} against {no:?} {nn:?}");
    }
    let file_icon = at(file, "file-icon");
    assert!((right(file_icon) - (right(nn) - 8.0)).abs() < eps, "the file-type icon ends where the new numbers do: {file_icon:?} {nn:?}");
    assert!(file_icon[0].fract() == 0.0 && file_icon[1].fract() == 0.0, "on whole points: {file_icon:?}");
    // The change bar and the cursor's bar take no room: a removed line's gutter starts where a context line's does.
    let (plain, marked) = (at(code, "gutter"), at(changed, "gutter"));
    assert!((plain[0] - marked[0]).abs() < eps && (plain[2] - marked[2]).abs() < eps, "the bar shifts nothing: {plain:?} {marked:?}");
    assert!((at(changed, "no")[0] - no[0]).abs() < eps && (at(changed, "nn")[0] - nn[0]).abs() < eps);

    // C: the path, the collapsed text, the signature and the code start at one x, 12 points after the gutter.
    let starts = [at(file, "path")[0], at(bar, "bar-text")[0], at(hunk, "title")[0], at(code, "text")[0], at(changed, "text")[0]];
    same("text column x", &starts);
    assert!((starts[0] - (right(nn) + 12.0)).abs() < eps, "column C starts 12 after the gutter: {starts:?} {nn:?}");

    // D: `+N −M` ends at one x, whatever else a row carries before it (a file's figures, a hunk's count).
    let (file_counts, hunk_counts) = (at(file, "delta"), at(hunk, "delta"));
    assert!((right(file_counts) - right(hunk_counts)).abs() < eps, "counts end at one x: {file_counts:?} {hunk_counts:?}");
    assert_eq!(tree.rect_in(file, "dels")[0] + tree.rect_in(file, "dels")[2], right(at(hunk, "dels")), "and so do the removed counts");

    // Every icon and every line of text is centred on its row.
    for (row, items) in [(file, vec!["lead-icon", "path", "delta", "file-icon"]), (bar, vec!["lead-icon", "bar-text"]), (hunk, vec!["lead-icon", "title", "delta"])] {
        let middle = centre_y(at(row, "lead"));
        for key in items {
            assert!((centre_y(at(row, key)) - middle).abs() < eps, "{row}/{key} is centred on its row ({middle})");
        }
    }
}

#[test]
fn every_kind_of_row_puts_its_icon_gutter_text_and_counts_on_the_same_grid_columns() {
    // The first file (the cursor is on its row), and the second, which is renamed (the cursor is on that one).
    let first = Script::new().tree(REVIEW);
    assert_eq!(first.cursor(), "f0");
    assert_one_grid(&first, "f0", "f0.g0", "f0.h0", "f0.h0.l0", "f0.h0.l3");
    let mut s = Script::new();
    let second = s.key("]").tree(REVIEW);
    assert_eq!(second.cursor(), "f1");
    assert_one_grid(&second, "f1", "f1.g0", "f1.h0", "f1.h0.l0", "f1.h0.l3");
    // The rename: the new path starts column C, then the arrow back and the old path, after the file name.
    let name = second.rect_in("f1", "name");
    let (arrow, old) = (second.rect_in("f1", "arrow"), second.rect_in("f1", "old"));
    assert!(arrow[0] >= name[0] + name[2] && old[0] >= arrow[0] + arrow[2], "new path, arrow, old path: {name:?} {arrow:?} {old:?}");
    assert_eq!(second.texts("old"), ["collapse.rs"], "the old file name is whole");
    assert_eq!(second.texts("old-dir"), ["src/review/"], "and what is cut, when the row is short, is the directory");
    assert_eq!(second.texts("status").iter().filter(|t| *t == "Renamed").count(), 1);
    assert_eq!(second.rect_in("f1", "path")[0], second.rect_in("f1", "new")[0]);
    // A plain file has its directory and its name in two pieces, the name after the directory.
    let (dir, base) = (first.rect_in("f0", "dir"), first.rect_in("f0", "name"));
    assert_eq!(dir[0] + dir[2], base[0]);
}

// ---- reading: coverage, its saving, the rail of steps, the sidebar's chip -----------------------------------------------

/// A window short enough that the first screen holds the first hunk's changed lines and nothing of the second (the header's two rows are 72 pt).
const SMALL: &str = "1000x348";
/// The same with the rail's strip above the diff: the first screen holds the same two changed lines.
const SMALL_STEPS: &str = "1280x388";
const STEPS: &str = "change-steps";
const STEPS_SEEN: &str = "change-steps-seen";

impl Tree {
    /// The keys of the rows whose changed lines carry the thin "seen" mark in the gutter.
    fn seen_rows(&self) -> Vec<String> {
        let mut rows: Vec<String> = self.with_key("seen").iter().filter_map(|e| e["path"].as_str()).filter_map(|p| p.split('/').rev().nth(3)).map(str::to_owned).collect();
        rows.sort();
        rows
    }

    /// The sub-bar's measure of the lines and the hunks, the tooltip of the files-viewed figure: `N of M lines seen · H of K hunks viewed`.
    fn figure(&self) -> String {
        let found = self.with_key("change-files-viewed");
        assert_eq!(found.len(), 1, "change-files-viewed: {} elements", found.len());
        found[0]["help"].as_str().unwrap_or_default().to_owned()
    }

    /// The tooltip's numbers of the chip on `space`'s sidebar row: the files viewed and the files that count, then the lines seen and the lines that count (the chip is a
    /// ring and says its numbers in its tooltip: "Open changes · 1 of 3 files viewed · 12 of 40 lines seen").
    fn chip_numbers(&self, space: &str) -> [String; 4] {
        let found = self.with_key(&format!("change-chip-{space}"));
        assert_eq!(found.len(), 1, "the chip of {space}");
        let numbers: Vec<String> = found[0]["help"].as_str().unwrap_or_default().split_whitespace().filter(|w| w.chars().all(|c| c.is_ascii_digit())).map(str::to_owned).collect();
        assert_eq!(numbers.len(), 4, "the tooltip has the four figures: {:?}", found[0]["help"]);
        [numbers[0].clone(), numbers[1].clone(), numbers[2].clone(), numbers[3].clone()]
    }

    /// The chip's files figure as `viewed/total`: what the ring is the share of.
    fn chip(&self, space: &str) -> String {
        let n = self.chip_numbers(space);
        format!("{}/{}", n[0], n[1])
    }

    /// The chip's tooltip's lines figure as `seen/total`.
    fn chip_lines(&self, space: &str) -> String {
        let n = self.chip_numbers(space);
        format!("{}/{}", n[2], n[3])
    }

    /// Whether the row keyed `row` holds an element keyed `key`.
    fn has_in(&self, row: &str, key: &str) -> bool {
        self.with_key(key).iter().any(|e| e["path"].as_str().is_some_and(|p| common::within(p, row)))
    }

    /// Whether any text on screen holds `words`.
    fn says(&self, words: &str) -> bool {
        self.elements().iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains(words)))
    }
}

/// When the key at `at` seconds into a script has been used and the dwell is over (the dwell is 600 ms and a poll comes within a frame).
const READ_BY: f64 = 0.9;

#[test]
fn a_changed_line_is_seen_after_the_dwell_in_view_and_not_before_and_only_once_a_key_has_been_pressed() {
    // A key, then time: the two changed lines the first screen holds are seen, and the header and the sidebar say so.
    let mut s = Script::new();
    let t = s.t;
    s.key("j");
    let read = s.tree_run(REVIEW, &Run { size: Some(SMALL), at: Some(t + READ_BY), ..Run::default() });
    assert_eq!(read.seen_rows(), ["f0.h0.l3", "f0.h0.l4"], "the context lines never are");
    assert_eq!(read.figure(), "2 of 10 lines seen \u{b7} 0 of 3 hunks viewed");
    assert_eq!((read.chip("sp1"), read.chip_lines("sp1")), ("0/2".to_owned(), "2/10".to_owned()), "the ring counts viewed files: two lines seen make none");
    // Just short of the dwell nothing is.
    let early = s.tree_run(REVIEW, &Run { size: Some(SMALL), at: Some(t + 0.5), ..Run::default() });
    assert_eq!(early.seen_rows(), Vec::<String>::new());
    assert_eq!(early.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed");
    // No key since the view was opened: waiting marks nothing.
    let idle = Script::new().wait(4.0).tree_run(REVIEW, &Run { size: Some(SMALL), ..Run::default() });
    assert_eq!(idle.seen_rows(), Vec::<String>::new());
    assert_eq!(idle.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed");
    // A key the view does not use (Tab) is not one that starts it.
    let tab = Script::new().key("Tab").wait(3.0).tree_run(REVIEW, &Run { size: Some(SMALL), ..Run::default() });
    assert_eq!(tab.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed");
    // A mode key and back, and a hop between the sources, are not movement either: the dwell waits for one.
    let mode = Script::new().key("1").key("2").wait(3.0).tree_run(REVIEW, &Run { size: Some(SMALL), ..Run::default() });
    assert_eq!((mode.seen_rows(), mode.figure()), (Vec::<String>::new(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed".to_owned()));
    let hop = Script::new().key("]").key("g").wait(3.0).tree_run(REVIEW, &Run { size: Some(SMALL), ..Run::default() });
    assert_eq!(hop.seen_rows(), Vec::<String>::new());
}

#[test]
fn the_wheel_is_a_movement_that_starts_the_dwell_and_waiting_alone_is_not() {
    // No key at all: a wheel scroll moves the view, and what comes into view is seen after the dwell (and waiting ten dwells with no wheel is not).
    let mut w = Script::new();
    let t = w.t;
    w.push(json!({ "t": t, "type": "wheel", "key": "scroll", "dy": -120 })).wait(1.5);
    let wheeled = w.tree_run(REVIEW, &Run { size: Some(SMALL), ..Run::default() });
    assert!(!wheeled.seen_rows().is_empty(), "the lines the wheel brought into view are seen: {}", wheeled.figure());
    assert!(!wheeled.figure().starts_with("0 of 10 lines seen"), "{}", wheeled.figure());
    let still = Script::new().wait(6.0).tree_run(REVIEW, &Run { size: Some(SMALL), ..Run::default() });
    assert!(still.seen_rows().is_empty(), "no wheel, no key: nothing");
}

#[test]
fn a_jump_that_takes_the_lines_out_of_view_before_the_dwell_marks_nothing() {
    let mut s = Script::new();
    let t = s.t;
    s.key("j").shifted("G");
    // G came 0.4 s after the first key: the first hunk's lines had 0.2 s of their 0.6 s.
    let landed = s.tree_run(REVIEW, &Run { size: Some(SMALL), at: Some(t + 0.7), ..Run::default() });
    assert_eq!(landed.cursor(), "f3");
    assert_eq!(landed.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed");
    // Later, what stayed in view at the end is seen (the last screen: the second file's three changed lines), and what
    // left early still is not.
    let later = s.tree_run(REVIEW, &Run { size: Some(SMALL), at: Some(t + 2.5), ..Run::default() });
    assert_eq!(later.seen_rows(), ["f1.h0.l3", "f1.h0.l4", "f1.h0.l5"]);
    assert_eq!(later.figure(), "3 of 10 lines seen \u{b7} 0 of 3 hunks viewed", "all three lines of a hunk are seen, and the hunk is not viewed by it");
}

/// Where the first `session` under `home` keeps its files.
fn session_in(home: &std::path::Path) -> PathBuf {
    let sessions = home.join("explain").join("sessions");
    let repo = std::fs::read_dir(&sessions).unwrap().next().expect("a repo folder").unwrap().path();
    std::fs::read_dir(repo).unwrap().next().expect("a session folder").unwrap().path()
}

#[test]
fn what_was_read_is_there_after_the_process_exits_and_the_scene_runs_again_over_the_same_home() {
    let home = scratch();
    let small = Run { size: Some(SMALL), home: Some(&home), ..Run::default() };
    let mut s = Script::new();
    s.key("j").wait(1.0);
    let first = s.tree_run(REVIEW, &small);
    assert_eq!(first.seen_rows(), ["f0.h0.l3", "f0.h0.l4"]);
    assert_eq!((first.figure().as_str(), first.chip("sp1").as_str(), first.chip_lines("sp1").as_str()), ("2 of 10 lines seen \u{b7} 0 of 3 hunks viewed", "0/2", "2/10"));
    // The session on disk: its change, and the lines (by the hunk's id) with the way they were read.
    let dir = session_in(&home);
    assert!(dir.join("session.json").is_file());
    let coverage: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("coverage.json")).unwrap()).unwrap();
    let hunks = coverage["hunks"].as_object().unwrap();
    assert_eq!(hunks.len(), 1);
    let entry = hunks.values().next().unwrap();
    assert_eq!(entry["seen"], json!([3, 4]));
    assert_eq!(entry["via"]["review"], true);
    // The scene again, with no keys at all and a long wait: the same lines, header and chip, and nothing more is marked.
    let again = Script::new().wait(4.0).tree_run(REVIEW, &small);
    assert_eq!(again.seen_rows(), first.seen_rows());
    assert_eq!((again.figure(), again.chip("sp1"), again.chip_lines("sp1")), (first.figure(), first.chip("sp1"), first.chip_lines("sp1")));
    let after: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("coverage.json")).unwrap()).unwrap();
    assert_eq!(after, coverage, "a relaunch marks nothing");
}

/// A dwell no test waits out: only what `m` and `M` mark counts.
const NO_DWELL: Run<'static> = Run { size: None, home: None, at: None, dwell_ms: Some("600000"), wpm: None, step_ms: None, env: &[] };

#[test]
fn m_marks_a_hunk_and_shift_m_every_hunk_of_the_file_and_a_lock_file_cannot_be_marked() {
    // On the first hunk's header: `m` reads that hunk (its four changed lines and a check on its header).
    let mut s = Script::new();
    s.key("j").key("j").key("m");
    let one = s.tree_run(REVIEW, &NO_DWELL);
    assert_eq!(one.figure(), "4 of 10 lines seen \u{b7} 1 of 3 hunks viewed");
    assert!(!one.has("figure"), "no fraction on a hunk header: a check when it is read, and the numbers in the row's tooltip");
    assert_eq!(one.with_key("f0.h0")[0]["help"], "Viewed \u{b7} 4 of 4 lines seen");
    assert!(one.with_key("read").iter().any(|e| e["path"].as_str().is_some_and(|p| p.contains("/f0.h0/"))), "a check on the read hunk's header");
    assert_eq!(one.with_key("f0.h1")[0]["help"], "0 of 3 lines seen");
    assert_eq!(one.seen_rows(), ["f0.h0.l3", "f0.h0.l4", "f0.h0.l7", "f0.h0.l8"]);
    // `m` again takes the mark off.
    let off = s.key("m").tree_run(REVIEW, &NO_DWELL);
    assert_eq!(off.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed");
    // `M` marks both hunks of the file, from a line of either.
    let all = s.shifted("M").tree_run(REVIEW, &NO_DWELL);
    assert_eq!(all.figure(), "7 of 10 lines seen \u{b7} 2 of 3 hunks viewed");
    assert_eq!((all.chip("sp1"), all.chip_lines("sp1")), ("1/2".to_owned(), "7/10".to_owned()), "parse.rs is viewed: one file of the two that count");
    assert!(!all.has_in("f0", "coverage"), "a file's row has its box and no bar of its own");
    // The lock file: `]` twice reaches its header, Enter opens it, and the cursor goes to its hunk; neither key counts it.
    let mut l = Script::new();
    l.key("]").key("]").key("Enter").key("j").key("j").key("m");
    let lock = l.tree_run(REVIEW, &NO_DWELL);
    assert_eq!(lock.cursor(), "f2.h0");
    assert_eq!(lock.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed", "unchanged");
    assert!(lock.text("change-hint").starts_with("not counted: m and M have nothing to mark"), "the footer says why: {}", lock.text("change-hint"));
    assert!(!lock.says("is not counted toward coverage"), "and there is no toast for it");
    assert!(lock.with_key("f2.h0").iter().all(|e| e["help"].is_null()), "no figures on a hunk that is not counted");
    assert_eq!(lock.text_in("f2", "not-counted"), "not counted", "the lock file's row says so, where the bar would be");
    let upper = l.shifted("M").tree_run(REVIEW, &NO_DWELL);
    assert_eq!(upper.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed", "M on it neither");
}

/// The key of the box in a step's row (`done`, `open` or `context`).
fn box_of(tree: &Tree, step: usize) -> String {
    let row = format!("/step-{step}/");
    let boxes: Vec<String> = tree.elements().iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains(&row) && p.contains("/status-mark/"))).filter_map(|e| e["key"].as_str().map(str::to_owned)).collect();
    assert_eq!(boxes.len(), 1, "one box in step {step}: {boxes:?}");
    boxes[0].clone()
}

#[test]
fn with_no_walkthrough_there_is_no_rail_and_the_diff_has_the_whole_width() {
    // 1700 wide (over 1440): the card keeps the tree its saved width beside the rail (it gives width up only where the code would get less than 720).
    let big = Run { size: Some("1700x800"), ..Run::default() };
    let plain = Script::new().tree_run(REVIEW, &big);
    assert!(!plain.has("rail") && !plain.has("step-strip") && !plain.has("step-0"));
    let with = Script::new().tree_run(STEPS, &big);
    assert!(with.has("rail") && with.has("step-strip"));
    let (plain_diff, with_diff) = (plain.rect("chg-diff"), with.rect("chg-diff"));
    let rail = with.rect("rail");
    assert!((rail[2] - 280.0).abs() < 0.001, "the rail is 280 wide: {rail:?}");
    assert!((plain_diff[2] - with_diff[2] - rail[2]).abs() < 0.001, "the diff gives the rail its width and no more: {plain_diff:?} {with_diff:?}");
    assert_eq!(with.rect("rows")[0], with_diff[0], "and the rows start at the diff's left edge");
    // Pressing the mode switch away and back keeps it either way.
    assert!(Script::new().key("1").key("2").tree_run(STEPS, &big).has("rail"));
    // Walkthrough mode is the player now: the same rail, over a stage and no diff.
    let player = Script::new().key("1").tree_run(STEPS, &big);
    assert!(player.has("rail") && player.has("walk-stage") && !player.has("chg-diff"), "the player has Review's rail and no diff");
}

#[test]
fn the_rail_lists_each_step_with_its_number_title_and_file_and_the_strip_names_the_step_that_owns_the_cursor() {
    let tree = Script::new().tree_run(STEPS, &wide());
    assert_eq!(tree.texts("number"), ["1", "2", "3"]);
    let titles: Vec<String> = ["step-0", "step-1", "step-2"].iter().map(|k| tree.with_key(k)[0]["label"].as_str().unwrap().to_owned()).collect();
    assert_eq!(titles, ["Step 1: Keep the section git finds, parse.rs, not done yet", "Step 2: Carry it in the header, parse.rs, not done yet", "Step 3: Read the surroundings, fold.rs, context only"]);
    assert!(tree.says("Keep the section git finds") && tree.says("parse.rs") && tree.says("fold.rs"));
    // The file's header belongs to no step: the strip is never blank, it names the nearest, in muted words that a press goes to.
    assert!(tree.text("step-count").starts_with("Step ") && tree.text("step-title").starts_with('\u{b7}') && tree.has("step-nearest"));
    let strip = tree.rect("step-strip");
    // On the first hunk's header: the first step on it. On line 7 of the hunk (row 10): the second.
    let mut s = Script::new();
    s.key("j").key("j");
    let header = s.tree_run(STEPS, &wide());
    assert_eq!((header.text("step-count").as_str(), header.text("step-title").as_str()), ("Step 1 of 3", "Keep the section git finds"));
    assert_eq!(header.rect("step-strip")[3], strip[3], "the strip does not change height as steps come and go");
    let mut t = Script::new();
    for _ in 0..10 {
        t.key("j");
    }
    let second = t.tree_run(STEPS, &wide());
    assert_eq!(second.cursor(), "f0.h0.l7");
    assert_eq!((second.text("step-count").as_str(), second.text("step-title").as_str()), ("Step 2 of 3", "Carry it in the header"));
    // The second hunk of parse.rs has no step.
    let mut u = Script::new();
    u.quickly("]", "c").quickly("]", "c");
    let none = u.tree_run(STEPS, &wide());
    assert_eq!(none.cursor(), "f0.h1");
    assert!(none.text("step-count").starts_with("Step ") && none.text("step-title").starts_with('\u{b7}') && none.has("step-nearest"), "no step has the second hunk: the strip names the nearest");
}

#[test]
fn a_step_is_not_checked_by_scrolling_past_its_hunk_and_a_context_only_step_is_a_dash_until_its_hunk_is_marked() {
    // Nothing is checked at first; the third step (unchanged lines) has the dash and its tooltip.
    let first = Script::new().tree_run(STEPS, &Run { size: Some(SMALL_STEPS), ..Run::default() });
    assert_eq!((0..3).map(|n| box_of(&first, n)).collect::<Vec<_>>(), ["open", "open", "context"]);
    assert_eq!(first.with_key("context")[0]["help"], "context only");
    // A key, then the dwell on the screen that holds the first step's two changed lines (and not the second step's): they are seen, and no step is done by it.
    let mut s = Script::new();
    let t = s.t;
    s.key("j");
    let before = s.tree_run(STEPS, &Run { size: Some(SMALL_STEPS), at: Some(t + 0.5), ..Run::default() });
    assert_eq!((0..3).map(|n| box_of(&before, n)).collect::<Vec<_>>(), ["open", "open", "context"], "not before the dwell");
    let after = s.tree_run(STEPS, &Run { size: Some(SMALL_STEPS), at: Some(t + READ_BY), ..Run::default() });
    assert_eq!(after.seen_rows(), ["f0.h0.l3", "f0.h0.l4"], "the lines are seen");
    assert_eq!((0..3).map(|n| box_of(&after, n)).collect::<Vec<_>>(), ["open", "open", "context"], "a step is done by a manual arrival or a mark, not by scrolling past it");
    // `m` on the fold.rs hunk checks the context-only step (nothing of it could be seen), and `m` again puts the dash back.
    let mut m = Script::new();
    m.key("]").key("j").key("j").key("m");
    let marked = m.tree_run(STEPS, &NO_DWELL_RAILED);
    assert_eq!(marked.cursor(), "f1.h0");
    assert_eq!((0..3).map(|n| box_of(&marked, n)).collect::<Vec<_>>(), ["open", "open", "done"]);
    assert_eq!(marked.figure(), "3 of 10 lines seen \u{b7} 1 of 3 hunks viewed");
    let unmarked = m.key("m").tree_run(STEPS, &NO_DWELL_RAILED);
    assert_eq!(box_of(&unmarked, 2), "context");
}

#[test]
fn space_s_moves_the_keys_to_the_rail_where_j_k_and_enter_work_and_a_press_on_a_step_moves_the_cursor() {
    // `space s`: j goes down the rail, not the diff; the rail's cursor is drawn on its row.
    let mut s = Script::new();
    s.key(" ").key("s");
    let on_rail = s.tree_run(STEPS, &NO_DWELL_RAILED);
    assert!(on_rail.has("rail-cursor"));
    assert_eq!(on_rail.cursor(), "f0", "the diff's cursor has not moved");
    s.key("j").key("j");
    let down = s.tree_run(STEPS, &NO_DWELL_RAILED);
    assert_eq!(down.cursor(), "f0", "j moved the rail's cursor");
    assert!(down.rect_in("step-2", "rail-cursor")[3] > 0.0);
    // Enter on the third step (in fold.rs, folded first) puts the cursor on its first excerpt line and gives the keys back.
    let enter = s.key("Enter").tree_run(STEPS, &NO_DWELL_RAILED);
    assert_eq!(enter.cursor(), "f1.h0.l0");
    assert!(!enter.has("rail-cursor"), "the diff has the keys again");
    assert_eq!((enter.text("step-count").as_str(), enter.text("step-title").as_str()), ("Step 3 of 3", "Read the surroundings"));
    // And space s again moves them back, Escape too.
    let back = s.key(" ").key("s").key("Escape").tree_run(STEPS, &NO_DWELL_RAILED);
    assert!(!back.has("rail-cursor"));
    assert!(back.has("change"), "Escape in the rail gives the keys back; it does not close the view");
    // k goes up the rail; Enter on the first step goes to line 3, the first of its excerpt.
    let mut k = Script::new();
    k.key(" ").key("s").key("j").key("k").key("Enter");
    assert_eq!(k.tree_run(STEPS, &NO_DWELL_RAILED).cursor(), "f0.h0.l3");
    // A press on a step does the same.
    let pressed = Script::new().tap("step-1").tree_run(STEPS, &NO_DWELL_RAILED);
    assert_eq!(pressed.cursor(), "f0.h0.l7");
    // With no rail `space s` does nothing.
    assert!(!Script::new().key(" ").key("s").tree(REVIEW).has("rail-cursor"));
}

#[test]
fn a_step_in_a_folded_file_opens_it_when_the_cursor_goes_to_it() {
    let mut s = Script::new();
    s.key("]").key("Enter");
    let folded = s.tree_run(STEPS, &NO_DWELL_RAILED);
    assert_eq!(folded.cursor(), "f1", "fold.rs folded: its header only");
    assert!(!folded.has("f1.h0"));
    let shown = s.tap("step-2").tree_run(STEPS, &NO_DWELL_RAILED);
    assert_eq!(shown.cursor(), "f1.h0.l0");
    assert!(shown.has("f1.h0"), "and its hunk is open");
}

#[test]
fn pressing_a_chip_in_the_sidebar_opens_that_space_s_view_and_pressing_its_row_only_selects_the_space() {
    let tree = Script::new().tree(STEPS_SEEN);
    // The chip is at the trailing edge of the row, after the commits ahead, and says what it is.
    assert_eq!((tree.chip("sp2"), tree.chip_lines("sp2")), ("1/3".to_owned(), "12/40".to_owned()));
    assert_eq!(tree.with_key("change-chip-sp2")[0]["help"], "Open changes \u{b7} 1 of 3 files viewed \u{b7} 12 of 40 lines seen");
    assert_eq!((tree.chip("sp1"), tree.chip_lines("sp1")), ("0/2".to_owned(), "5/10".to_owned()));
    let (row, tail, chip, ahead) = (tree.rect("space-sp1"), tree.rect("tail-sp1"), tree.rect("change-chip-sp1"), tree.rect("ahead"));
    assert!(chip[0] >= ahead[0] + ahead[2], "after the ahead count: {chip:?} {ahead:?}");
    assert!(chip[0] + chip[2] <= row[0] + row[2] && tail[0] + tail[2] <= row[0] + row[2], "inside the row");
    // The row's words (the repository and branch) do not fit beside the figure in a sidebar this wide: they are gone, not a bare "…".
    let words: Vec<String> = tree.elements().iter().filter(|e| e["role"] == "text" && e["path"].as_str().is_some_and(|p| p.contains("/tail-sp1/"))).filter_map(|e| e["text"].as_str().map(str::to_owned)).collect();
    assert_eq!(words, ["\u{2191}3"], "the counts, and a chip that is a ring and has no text: {words:?}");
    // Pressing the chip of the other space opens its Change view and selects it.
    let opened = Script::new().tap("change-chip-sp2").tree(STEPS_SEEN);
    assert!(opened.has("change") && !opened.has("main"), "the view is in front of the panes");
    assert!(opened.changes_active());
    assert_eq!(opened.with_key("space-sp2")[0]["itemSelected"], true);
    // Pressing the row (not the chip) is `space.select` and nothing more: the space's panes.
    let selected = Script::new().tap("space-sp2").tree(STEPS_SEEN);
    assert!(selected.has("main") && !selected.has("change"), "the row selects: no view opened");
    assert_eq!(selected.with_key("space-sp2")[0]["itemSelected"], true);
}

#[test]
fn the_keys_help_lists_the_mark_keys_and_the_bar_keys() {
    let mut h = Script::new();
    let t = h.t;
    h.push(json!({ "t": t, "type": "key", "name": "/", "cmd": true, "shift": true }));
    let help = h.tree(REVIEW);
    assert!(help.says("Mark the hunk as viewed") && help.says("Mark the file as viewed"), "m and M are in the change section");
    let described: Vec<String> = help.elements().iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("help-key-")) && e["role"] == "text").filter_map(|e| e["text"].as_str().map(str::to_owned)).collect();
    assert!(described.iter().any(|t| t.contains("show 20 more lines, up")) && described.iter().any(|t| t.contains("show 20 more lines, down")), "{described:?}");
}

#[test]
fn the_keys_help_lists_the_note_the_selection_and_the_file_keys_and_the_space_sequences() {
    let mut h = Script::new();
    let t = h.t;
    h.push(json!({ "t": t, "type": "key", "name": "/", "cmd": true, "shift": true }));
    let help = h.tree(REVIEW);
    for words in ["Write a note on the line", "Write a note on the hunk", "Edit the note under the cursor", "Start a selection of lines", "Jump to any file of the repository", "Step back"] {
        assert!(help.says(words), "{words} is bound in the change section");
    }
    let described: Vec<String> = help.elements().iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("help-key-")) && e["role"] == "text").filter_map(|e| e["text"].as_str().map(str::to_owned)).collect();
    for part in ["List the notes", "Jump to any file", "Search the whole repository", "The summary, and exporting the notes", "Delete the note"] {
        assert!(described.iter().any(|t| t.contains(part)), "{part}: {described:?}");
    }
}

// ---- the bar of unmodified lines ---------------------------------------------------------------------------------------

/// A bar's button by its key (`slot`: all of it; `up` and `down`: a chunk), as the path the script finds it by.
fn button(bar: &str, key: &str) -> String {
    match key {
        "slot" => format!("{bar}/inner/lead/slot"),
        key => format!("{bar}/inner/cell/{key}"),
    }
}

#[test]
fn a_bar_reads_its_unchanged_lines_and_their_range_and_has_three_buttons_each_with_a_tooltip() {
    let tree = Script::new().tree(REVIEW);
    assert_eq!(tree.texts("bar-text"), ["6 unchanged lines", "21 unchanged lines", "26 unchanged lines"]);
    assert_eq!(tree.texts("bar-range"), ["1\u{2013}6", "17\u{2013}37", "1\u{2013}26"]);
    let help = |bar: &str, key: &str| tree.with_key(key).into_iter().find(|e| e["path"].as_str().is_some_and(|p| p.contains(&format!("/{bar}/")))).unwrap_or_else(|| panic!("{bar}/{key}"))["help"].as_str().unwrap().to_owned();
    assert_eq!((help("f0.g1", "slot").as_str(), help("f0.g1", "up").as_str(), help("f0.g1", "down").as_str()), ("Show all 21 lines", "Show 20 lines above", "Show 20 lines below"));
    assert_eq!((help("f0.g0", "up").as_str(), help("f0.g0", "down").as_str()), ("Show 6 lines above", "Show 6 lines below"), "a chunk is never more than what is left");
    // On the grid: the text from column C, the range after it, then the two chunk buttons; all three are 24 points square.
    let (text, range) = (tree.rect_in("f0.g1", "bar-text"), tree.rect_in("f0.g1", "bar-range"));
    let (all, up, down) = (tree.rect_in("f0.g1", "slot"), tree.rect_in("f0.g1", "up"), tree.rect_in("f0.g1", "down"));
    assert!(range[0] >= text[0] + text[2] && up[0] >= range[0] + range[2] && down[0] >= up[0] + up[2], "text, range, up, down: {text:?} {range:?} {up:?} {down:?}");
    assert!([all, up, down].iter().all(|r| r[2] == 24.0 && r[3] == 24.0), "24 points square: {all:?} {up:?} {down:?}");
    let middle = |r: [f64; 4]| r[1] + r[3] / 2.0;
    assert!([text, range, all, up, down].iter().all(|r| (middle(*r) - middle(all)).abs() < 0.001), "one line through the middle of the row");
}

#[test]
fn each_chunk_press_opens_twenty_lines_and_shrinks_the_bar_and_the_last_chunk_removes_it() {
    let rows = Script::new().tree(REVIEW).rows().1;
    // Down on the 21 lines between the hunks: the twenty under the first hunk open, one is left (the last: line 37).
    let mut s = Script::new();
    s.tap(&button("f0.g1", "down"));
    let one = s.tree(REVIEW);
    assert_eq!(one.rows().1, rows + 20);
    assert_eq!((one.texts("bar-text"), one.texts("bar-range")), (["6 unchanged lines", "1 unchanged line", "26 unchanged lines"].map(str::to_owned).to_vec(), ["1\u{2013}6", "37", "1\u{2013}26"].map(str::to_owned).to_vec()));
    assert_eq!(one.cursor(), "f0.g1", "the cursor is on the bar that was pressed");
    // Down again: the last line opens too and the bar is gone.
    let two = s.tap(&button("f0.g1", "down")).tree(REVIEW);
    assert_eq!(two.rows().1, rows + 21 - 1);
    assert_eq!(two.texts("bar-text"), ["6 unchanged lines", "26 unchanged lines"]);
    // Up on the 26 lines above fold.rs's hunk (the third bar, below the second file's header): twenty, then the six left.
    let mut u = Script::new();
    u.key("]").wait(0.8).tap(&button("f1.g0", "up"));
    let up = u.tree(REVIEW);
    // (Reading the file's text shows how many lines follow its hunk: nine, a bar of their own, one row more.)
    assert_eq!(up.rows().1, rows + 20 + 1);
    assert_eq!((up.texts("bar-text")[2].as_str(), up.texts("bar-range")[2].as_str()), ("6 unchanged lines", "1\u{2013}6"));
    let last = u.wait(0.4).tap(&button("f1.g0", "up")).tree(REVIEW);
    assert_eq!(last.rows().1, rows + 26 - 1 + 1);
    assert_eq!(last.texts("bar-text"), ["6 unchanged lines", "21 unchanged lines", "9 unchanged lines"]);
    // All of it: column A's button.
    let all = Script::new().tap(&button("f0.g1", "slot")).tree(REVIEW);
    assert_eq!(all.rows().1, rows + 21 - 1);
    assert_eq!(all.texts("bar-text"), ["6 unchanged lines", "26 unchanged lines"]);
    // The first file's last range, after its last hunk, has no hunk below: the file's own text shows none is left (it ends
    // there), and the second file's, once opened, has nine lines after its hunk with only a down button.
    let mut f = Script::new();
    f.key("]").wait(0.8).tap(&button("f1.g0", "slot"));
    let opened = f.tree(REVIEW);
    let after = opened.texts("bar-text");
    assert_eq!(after.last().map(String::as_str), Some("9 unchanged lines"));
    assert!(opened.has_in("f1.g1", "down") && !opened.has_in("f1.g1", "up"), "after the last hunk: down only");
}

#[test]
fn z_k_and_z_j_open_a_chunk_of_the_bar_under_the_cursor_and_z_o_and_enter_all_of_it() {
    let rows = Script::new().tree(REVIEW).rows().1;
    // The cursor on the first bar (6 lines): z k opens them all (a chunk is never more than what is left).
    let up = Script::new().key("j").key("z").key("k").tree(REVIEW);
    assert_eq!(up.rows().1, rows + 6 - 1);
    // On the second bar (row 15): z j opens twenty of its 21; z k the last; the bar goes.
    let mut s = Script::new();
    s.type_text(&"j".repeat(15));
    assert_eq!(s.tree(REVIEW).cursor(), "f0.g1");
    s.key("z").key("j");
    let down = s.tree(REVIEW);
    assert_eq!(down.rows().1, rows + 20);
    assert_eq!(down.texts("bar-range")[1], "37");
    assert_eq!(down.cursor(), "f0.g1");
    s.key("z").key("k");
    assert_eq!(s.tree(REVIEW).rows().1, rows + 21 - 1);
    // z o and Enter open all of it.
    let mut o = Script::new();
    o.type_text(&"j".repeat(15));
    o.key("z").key("o");
    assert_eq!(o.tree(REVIEW).rows().1, rows + 21 - 1);
    let mut e = Script::new();
    e.type_text(&"j".repeat(15));
    e.key("Enter");
    assert_eq!(e.tree(REVIEW).rows().1, rows + 21 - 1);
    // Off a bar the keys do nothing.
    let none = Script::new().key("z").key("j").tree(REVIEW);
    assert_eq!((none.rows().1, none.cursor().as_str()), (rows, "f0"));
}

// ---- the pinned header, line selection, notes, the file jump, the repository search, the summary and the change styles ----

const NOTES: &str = "change-notes";

/// A dwell no test waits out (see `NO_DWELL`): nothing here is read but by `m`.
const QUIET: Run<'static> = NO_DWELL;

/// [`NO_DWELL`] in a window wide enough for the steps' rail (the card is 1004 pt there): under 900 pt of card the rail is a dropdown and has no rows.
const NO_DWELL_RAILED: Run<'static> = Run { size: Some("1280x800"), home: None, at: None, dwell_ms: Some("600000"), wpm: None, step_ms: None, env: &[] };
const QUIET_RAILED: Run<'static> = NO_DWELL_RAILED;

#[test]
fn the_pinned_file_header_is_opaque_comes_at_once_and_nothing_scrolling_under_it_shows_through() {
    // The m3 script: thirty-four `j` in a third of a second, then a look 0.1 s after the last (a fade in flight would show here).
    let mut s = Script::new();
    s.push(json!({ "t": 0.4, "type": "type", "text": "j".repeat(34), "every": 0.01 }));
    let tree = s.tree_run(REVIEW, &Run { at: Some(0.85), ..Run::default() });
    let sticky = tree.with_key("sticky-file");
    assert_eq!(sticky.len(), 1, "scrolled past its file's header: the header is held at the top");
    let (fill, view) = (sticky[0]["fill"].as_str().unwrap(), tree.with_key("chg-diff")[0]);
    assert_eq!(fill, view["fill"].as_str().unwrap(), "its own fill is the view's background, and has no transparency: {fill}");
    assert!(fill.ends_with("ff"));
    assert_eq!(sticky[0]["opacity"].as_f64(), Some(1.0), "it does not fade in over the rows: it is there whole");
    assert!(sticky[0].get("moving").is_none_or(|m| m != true));
    let (r, v) = (tree.rect("sticky-file"), tree.rect("chg-diff"));
    assert_eq!((r[0], r[1], r[2]), (v[0], v[1], v[2]), "at the top of the view, as wide as it");
    // The box of the file's header is the kit's: the check in it is there at no opacity until the file is ticked, which is not a fade.
    let inside = |e: &&Value| e["path"].as_str().is_some_and(|p| p.contains("/sticky-file/") && !p.contains("/tick/"));
    assert!(tree.elements().iter().filter(inside).all(|e| e["opacity"].as_f64() == Some(1.0)), "the header's own parts are whole too");
}

#[test]
fn pressing_a_line_number_selects_that_line_shift_extends_it_inside_the_hunk_and_escape_clears_it() {
    let line = |i: u32, side: &str| format!("f0.h0.l{i}/gutter/{side}");
    let one = Script::new().tap(&line(3, "no")).tree(REVIEW);
    assert_eq!(one.selected(), ["f0.h0.l3"], "the removed line's own number");
    let mut s = Script::new();
    s.tap(&line(3, "no")).shift_tap(&line(8, "nn"));
    let range = s.tree(REVIEW);
    assert_eq!(range.selected(), ["f0.h0.l3", "f0.h0.l4", "f0.h0.l5", "f0.h0.l6", "f0.h0.l7", "f0.h0.l8"], "the range is selected, whole rows");
    assert_eq!(range.cursor(), "f0.h0.l8", "the cursor is on the line that was pressed");
    assert!(range.text("change-hint").contains("c writes a note on it"), "and the footer says what the selection is for");
    // The wash is the same on every selected row but the cursor's, and the unselected rows have none of it.
    let tint = |t: &Tree, i: u32| t.fill_in(&format!("f0.h0.l{i}"), &format!("f0.h0.l{i}"));
    assert!((4..=7).all(|i| tint(&range, i) == tint(&range, 3)), "one tint across the range");
    assert!(tint(&range, 8) != tint(&range, 7) && tint(&range, 9) != tint(&range, 7), "the cursor's row is a shade stronger, the next row is not selected");
    // Shift into another hunk starts a selection there.
    let other = Script::new().tap(&line(3, "no")).shift_tap("f0.h1.l3/gutter/no").tree(REVIEW);
    assert_eq!(other.selected(), ["f0.h1.l3"]);
    // From the keyboard: V at the cursor's line, j and k stretch it, Escape clears it.
    let mut k = Script::new();
    k.type_text("jjjjj").shifted("V");
    assert_eq!(k.tree(REVIEW).selected(), ["f0.h0.l2"], "the cursor was on the third line");
    k.key("j").key("j");
    let down = k.tree(REVIEW);
    assert_eq!((down.selected(), down.cursor()), (vec!["f0.h0.l2".to_owned(), "f0.h0.l3".into(), "f0.h0.l4".into()], "f0.h0.l4".to_owned()));
    k.key("k").key("k").key("k");
    assert_eq!(k.tree(REVIEW).selected(), ["f0.h0.l1", "f0.h0.l2"], "k past where it began stretches the other way");
    k.key("Escape");
    let cleared = k.tree(REVIEW);
    assert!(cleared.selected().is_empty() && cleared.has("change"), "Escape clears it and does not close the view");
    // V on a header: nothing to select.
    assert!(Script::new().key("j").key("j").shifted("V").tree(REVIEW).selected().is_empty());
}

#[test]
fn c_opens_the_composer_under_the_last_selected_line_and_adding_saves_the_note_with_its_range() {
    let home = scratch();
    let run = |at: Option<f64>| Run { home: Some(&home), dwell_ms: Some("600000"), at, size: None, wpm: None, step_ms: None, env: &[] };
    let mut s = Script::new();
    s.tap("f0.h0.l7/gutter/no").shift_tap("f0.h0.l8/gutter/nn").key("c");
    s.type_text("Name the field after the section.");
    // The composer: a field and two buttons right under line 8, before line 9; the selection is still drawn.
    let open = s.tree_run(REVIEW, &run(None));
    let (l8, compose, l9) = (open.rect("f0.h0.l8"), open.rect("f0.h0.compose"), open.rect("f0.h0.l9"));
    assert!(compose[1] >= l8[1] + l8[3] - 0.5 && compose[1] + compose[3] <= l9[1] + 0.5, "under line 8 and above line 9: {l8:?} {compose:?} {l9:?}");
    assert_eq!(open.composer_text(), "Name the field after the section.");
    assert_eq!(open.selected(), ["f0.h0.l7", "f0.h0.l8"]);
    assert!(open.focused().is_some_and(|p| p.contains("/change-note-input/")), "typing goes to the field");
    assert_eq!((open.text_in("compose-add", "label"), open.text_in("compose-cancel", "label")), ("Add note".to_owned(), "Cancel".to_owned()));
    // Plain Enter is a newline and saves nothing.
    s.key("Enter").type_text("A second line.");
    let two = s.tree_run(REVIEW, &run(Some(s.t + 1.0)));
    assert_eq!(two.composer_text(), "Name the field after the section.\nA second line.");
    assert!(two.has("f0.h0.compose"), "still open");
    assert!(!session_in(&home).join("notes.json").exists(), "nothing is saved before Add note");
    // The add chord: Ctrl-Enter here, Command-Enter on a Mac.
    s.primary("Enter");
    let saved = s.tree_run(REVIEW, &run(None));
    assert!(!saved.has("f0.h0.compose"), "the composer is gone");
    let (note, l8, l9) = (saved.rect("f0.h0.n0"), saved.rect("f0.h0.l8"), saved.rect("f0.h0.l9"));
    assert!(note[1] >= l8[1] + l8[3] - 0.5 && note[1] + note[3] <= l9[1] + 0.5, "the note's row is under the last selected line");
    assert_eq!(saved.text_in("f0.h0.n0", "body"), "Name the field after the section.\nA second line.");
    assert_eq!(saved.text_in("f0.h0.n0", "place"), "parse.rs:13", "the card's head is where the note is, as the export says it");
    assert!(saved.selected().is_empty(), "the selection was what the note was for");
    assert_eq!(saved.with_key("note-mark").len(), 2, "both lines carry the note mark in the gutter column");
    assert_eq!(saved.text_in("f0", "notes-count"), "1", "and the file's row says how many notes it has");
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(session_in(&home).join("notes.json")).unwrap()).unwrap();
    let notes = stored["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!((&notes[0]["path"], &notes[0]["scope"], &notes[0]["lineIdx"], &notes[0]["lineEnd"]), (&json!("src/review/parse.rs"), &json!("line"), &json!(7), &json!(8)));
    assert_eq!(notes[0]["body"], "Name the field after the section.\nA second line.");
    // c on a line that has the note edits it (the field starts with its words, and its row is the composer's).
    let mut e = Script::new();
    e.tap("f0.h0.l8/gutter/nn").key("c");
    let again = e.tree_run(REVIEW, &run(None));
    assert_eq!(again.composer_text(), "Name the field after the section.\nA second line.");
    assert!(!again.has("f0.h0.n0"));
}

#[test]
fn must_pass_7_tab_moves_focus_between_the_note_and_its_two_buttons_and_the_view_does_not_take_it() {
    let mut s = Script::new();
    s.type_text("jjjj").key("c");
    let open = s.tree(REVIEW);
    assert_eq!(open.cursor(), "f0.h0.l1");
    assert!(open.focused().is_some_and(|p| p.contains("/change-note-input/")), "the field has the keyboard: {:?}", open.focused());
    let on = |t: &Tree, key: &str| t.focused().is_some_and(|p| p.ends_with(&format!("/{key}")));
    s.key("Tab");
    let one = s.tree(REVIEW);
    assert!(on(&one, "compose-add"), "Tab: the field, then Add note: {:?}", one.focused());
    s.key("Tab");
    let two = s.tree(REVIEW);
    assert!(on(&two, "compose-cancel"), "Tab again: Cancel: {:?}", two.focused());
    s.shifted("Tab");
    let back = s.tree(REVIEW);
    assert!(on(&back, "compose-add"), "Shift-Tab goes back: {:?}", back.focused());
    s.shifted("Tab");
    assert!(s.tree(REVIEW).focused().is_some_and(|p| p.contains("/change-note-input/")), "and back to the field");
    // Through all of it the view's own state did not move: the same cursor row and mode, the composer still open, nothing typed or saved.
    for t in [&open, &one, &two, &back] {
        assert_eq!(t.cursor(), "f0.h0.l1");
        assert!(t.has("f0.h0.compose") && t.has("rows") && !t.has("change-walkthrough"));
        assert_eq!(t.composer_text(), "");
        assert!(t.text("change-position").contains("line 8"), "{}", t.text("change-position"));
    }
    // Cancel from the keyboard: Tab Tab, then Space on the focused Cancel (Return is the window's default button's, not a button's)
    // closes the composer and saves nothing.
    s.key("Tab").key("Tab").key(" ");
    let cancelled = s.tree(REVIEW);
    assert!(!cancelled.has("f0.h0.compose") && !cancelled.has("f0.h0.n0"));
    // And Escape in the field cancels it too, and only it.
    let mut e = Script::new();
    e.type_text("jjjj").key("c").type_text("x").key("Escape");
    let escaped = e.tree(REVIEW);
    assert!(!escaped.has("f0.h0.compose") && !escaped.has("f0.h0.n0"));
    assert!(escaped.has("change"), "Escape peeled the composer, not the view");
}

#[test]
fn the_notes_list_jumps_to_a_note_edits_it_and_deletes_it_and_escape_closes_it() {
    // `space n`: both notes, by place, with the first the active row.
    let mut s = Script::new();
    s.key(" ").key("n");
    let list = s.tree(NOTES);
    assert_eq!(list.texts("anchor"), ["src/review/parse.rs:10", "src/review/parse.rs:41-42"]);
    assert_eq!(list.texts_in("notes-row-1", "body"), ["Why a tilde? Only the minus and the plus were in the patch format."]);
    assert_ne!(list.fill_in("notes-row-0", "notes-row-0"), list.fill_in("notes-row-1", "notes-row-1"), "the active row is drawn on a layer of its own");
    // j moves, Enter jumps to the note's line and closes the list.
    s.key("j").key("Enter");
    let jumped = s.tree(NOTES);
    assert_eq!(jumped.cursor(), "f0.h1.l3");
    assert!(!jumped.has("change-notes-dialog"));
    // Escape closes it without moving.
    let closed = Script::new().key(" ").key("n").key("Escape").tree(NOTES);
    assert!(!closed.has("change-notes-dialog") && closed.has("change"));
    assert_eq!(closed.cursor(), "f0.h0.l8", "where the scene had put it");
    // e edits the note the list is on: the composer opens under that note's last line, with its words.
    let editing = Script::new().key(" ").key("n").key("j").key("e").tree(NOTES);
    assert!(!editing.has("change-notes-dialog") && editing.has("f0.h1.compose"));
    assert_eq!(editing.composer_text(), "Why a tilde? Only the minus and the plus were in the patch format.");
    let (last, compose) = (editing.rect("f0.h1.l5"), editing.rect("f0.h1.compose"));
    assert!(compose[1] >= last[1] + last[3] - 0.5, "under line 5 of its hunk, the last of the three");
    // d d deletes the note the list is on, and the list keeps going with the other.
    let home = scratch();
    let deleted = Script::new().key(" ").key("n").key("j").key("d").key("d").tree_run(NOTES, &Run { home: Some(&home), ..QUIET });
    assert_eq!(deleted.texts("anchor"), ["src/review/parse.rs:10"]);
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(session_in(&home).join("notes.json")).unwrap()).unwrap();
    assert_eq!(stored["notes"].as_array().unwrap().len(), 1, "written a moment after");
}

#[test]
fn the_note_count_is_on_the_file_row_and_on_the_steps_of_the_rail_whose_lines_have_notes() {
    let tree = Script::new().tree_run(NOTES, &wide());
    assert_eq!(tree.text_in("f0", "notes-count"), "2", "parse.rs has both notes");
    assert!(!tree.with_key("notes-count").iter().any(|e| e["path"].as_str().is_some_and(|p| p.contains("/f1/"))), "fold.rs has none");
    let label = |n: usize| tree.with_key(&format!("step-{n}"))[0]["label"].as_str().unwrap().to_owned();
    assert_eq!(label(0), "Step 1: Keep the section git finds, parse.rs, done, 1 note", "the first step's lines hold the first note");
    assert_eq!(label(1), "Step 2: Carry it in the header, parse.rs, done", "the second step's lines hold none");
    assert_eq!(label(2), "Step 3: Read the surroundings, fold.rs, context only");
    assert!(tree.says("parse.rs \u{b7} 1 note"), "and the row says so");
}

#[test]
fn the_fuzzy_picker_orders_by_the_kit_s_scoring_marks_what_the_change_touches_and_opens_a_file_in_a_buffer() {
    let options = |t: &Tree| -> Vec<String> {
        let mut found: Vec<(f64, String)> = t.elements().iter().filter_map(|e| e["key"].as_str().and_then(|k| k.strip_prefix("change-files-picker-option-")).map(|k| (e["rect"][1].as_f64().unwrap(), k.to_owned()))).collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|(_, k)| k).collect()
    };
    let mut s = Script::new();
    s.key(" ").key("f");
    let all = s.tree(REVIEW);
    assert!(all.has("change-files-picker-content"));
    // Every file at the head (the deleted one is not there); the change's own first, each marked with what it did.
    assert_eq!(options(&all), ["src/review/parse.rs", "src/review/fold.rs", "Cargo.lock", "README.md", "src/main.rs", "src/model.rs", "src/review/mod.rs"].map(str::to_owned));
    assert!(all.elements().iter().any(|e| e["text"].as_str() == Some("+4 \u{2212}3")), "parse.rs: +4 \u{2212}3");
    // Typing orders by the kit's own scoring: a run that starts a word, in the shorter path, first.
    s.type_text("rev");
    assert_eq!(options(&s.tree(REVIEW)), ["src/review/mod.rs", "src/review/fold.rs", "src/review/parse.rs"].map(str::to_owned));
    let mut m = Script::new();
    m.key(" ").key("f").type_text("mod");
    assert_eq!(options(&m.tree(REVIEW)), ["src/model.rs", "src/review/mod.rs"].map(str::to_owned));
    // ctrl-p opens it too.
    assert!(Script::new().ctrl("p").tree(REVIEW).has("change-files-picker-content"));
    // Enter opens the first of what is listed as a whole-file buffer; q goes back to the same cursor and rows.
    let mut b = Script::new();
    b.type_text("jjjj");
    let before = b.tree(REVIEW);
    assert_eq!((before.cursor().as_str(), before.rows()), ("f0.h0.l1", (5, 41)));
    let mut f = Script::new();
    f.type_text("jjjj").key(" ").key("f").type_text("readme").key("Enter");
    let open = f.tree(REVIEW);
    assert!(!open.has("change-files-picker-content") && open.has("buffer-head"));
    assert_eq!(open.text_in("buffer-head", "name"), "README.md");
    assert_eq!(open.text("change-position"), "README.md \u{b7} line 1 of 5");
    assert!(open.has("code1") && open.has("code5") && !open.has("code6"), "the file's lines are the rows");
    f.key("j").key("j");
    assert_eq!(f.tree(REVIEW).text("change-position"), "README.md \u{b7} line 3 of 5", "the same motions");
    f.key("q");
    let back = f.tree(REVIEW);
    assert!(!back.has("buffer-head"));
    assert_eq!((back.cursor().as_str(), back.rows()), ("f0.h0.l1", (5, 41)), "the diff, the cursor where it was");
    // Escape closes the picker and nothing else.
    let esc = Script::new().key(" ").key("f").key("Escape").tree(REVIEW);
    assert!(!esc.has("change-files-picker-content") && !esc.has("buffer-head") && esc.has("change"));
}

#[test]
fn the_file_buffer_has_the_diff_s_grid_marks_the_lines_this_change_added_jumps_to_them_searches_and_counts_for_nothing() {
    let mut s = Script::new();
    s.key(" ").key("f").type_text("parse").key("Enter");
    let open = s.tree(REVIEW);
    assert_eq!(open.text_in("buffer-head", "name"), "parse.rs");
    // The same grid: the new line numbers in the diff's second number column, the text from the diff's column C.
    let diff = Script::new().tree(REVIEW);
    let (diff_text, diff_new) = (diff.rect_in("f0.h0.l0", "text"), diff.rect_in("f0.h0.l0", "nn"));
    let (buf_text, buf_new) = (open.rect_in("code7", "text"), open.rect_in("code7", "nn"));
    assert_eq!((buf_text[0], buf_new[0], buf_new[2]), (diff_text[0], diff_new[0], diff_new[2]), "text and numbers on the diff's columns");
    // Lines this diff added are marked in the gutter: 10 and 13 have a coloured bar, 9 and 12 have none.
    assert!(open.fill_in("code10", "bar") != open.fill_in("code9", "bar") && open.fill_in("code13", "bar") != open.fill_in("code12", "bar"));
    assert_eq!(open.fill_in("code9", "bar"), open.fill_in("code12", "bar"));
    // `/` searches the file with the diff's search: the first `section` is on line 10.
    let mut f = Script::new();
    f.key(" ").key("f").type_text("parse").key("Enter").key("/").type_text("section").key("Enter");
    let found = f.tree(REVIEW);
    assert!(found.text("change-position").starts_with("src/review/parse.rs \u{b7} line 10 of"), "{}", found.text("change-position"));
    // Enter on a line this change added jumps to it in the diff.
    let mut j = Script::new();
    j.key(" ").key("f").type_text("parse").key("Enter").type_text(&"j".repeat(12)).key("Enter");
    let jumped = j.tree(REVIEW);
    assert!(!jumped.has("buffer-head"));
    assert_eq!(jumped.cursor(), "f0.h0.l8", "line 13 of the new file is the diff's ninth line of the first hunk");
    // Reading the file counts for nothing: it sits in view for longer than the dwell and the figure does not move ...
    let mut w = Script::new();
    w.key(" ").key("f").type_text("parse").key("Enter").wait(2.0);
    assert_eq!(w.tree(REVIEW).figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed");
    // ... where the diff, the same wait, does move it.
    let mut d = Script::new();
    d.key("j").wait(2.0);
    assert_ne!(d.tree(REVIEW).figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed");
}

#[test]
fn the_repository_search_groups_results_by_file_moves_with_ctrl_n_and_opens_a_result_at_its_line() {
    let mut s = Script::new();
    s.key(" ").key("g");
    let empty = s.tree(REVIEW);
    assert!(empty.focused().is_some_and(|p| p.contains("change-grep-input")), "the input has the keyboard");
    s.type_text("Header").key("Enter");
    let found = s.tree(REVIEW);
    assert_eq!(found.text("grep-status-text"), "6 matches in 3 files");
    assert_eq!(found.texts_in("/grep-list/", "line"), ["5", "6", "10", "3", "6", "13"], "line numbers, grouped by file in path order");
    assert_eq!(found.texts_in("/grep-list/", "name"), ["model.rs", "mod.rs", "parse.rs"], "the file names are the group headers");
    // ctrl-n twice from the first result: the third, src/review/mod.rs line 10; Enter opens it there.
    s.ctrl("n").ctrl("n");
    let moved = s.tree(REVIEW);
    assert_ne!(moved.fill_in("grep-row-4", "grep-row-4"), moved.fill_in("grep-row-1", "grep-row-1"), "the highlight is on the third result (the fifth row: three files' headers are rows too), not the first");
    s.key("Enter");
    let opened = s.tree(REVIEW);
    assert!(!opened.has("change-grep-dialog") && opened.has("buffer-head"));
    assert_eq!(opened.text_in("buffer-head", "name"), "mod.rs");
    assert!(opened.text("change-position").starts_with("src/review/mod.rs \u{b7} line 10 of"), "{}", opened.text("change-position"));
    // The arrows move too.
    let mut a = Script::new();
    a.key(" ").key("g").type_text("Header").key("Enter").key("Down").key("Enter");
    assert!(a.tree(REVIEW).text("change-position").starts_with("src/review/mod.rs \u{b7} line 6 of"));
    // A regular expression is asked for with `re:` (a scene has none: it says so; with a repository git runs it).
    let regex = Script::new().key(" ").key("g").type_text("re:Hea+der").key("Enter").tree(REVIEW);
    assert!(regex.text("grep-status-text").contains("regular expressions"));
    // Escape closes it.
    let esc = Script::new().key(" ").key("g").key("Escape").tree(REVIEW);
    assert!(!esc.has("change-grep-dialog") && esc.has("change"));
}

#[test]
fn the_closing_summary_has_the_scene_s_figures_jumps_to_a_hunk_and_exports_the_golden_notes() {
    let home = scratch();
    let summary = Script::new().tree_run("change-summary", &Run { home: Some(&home), ..QUIET });
    assert_eq!((summary.text_in("reviewed", "n"), summary.text_in("scrolled", "n"), summary.text_in("pending", "n")), ("1".to_owned(), "1".into(), "1".into()));
    assert_eq!(
        (summary.text_in("reviewed", "what"), summary.text_in("scrolled", "what"), summary.text_in("pending", "what")),
        ("Hunk viewed".to_owned(), "Hunk seen, not viewed".into(), "Hunk not seen".into()),
        "one hunk in each tile: the words are singular"
    );
    assert_eq!(summary.text("summary-lines"), "0 of 2 files viewed \u{b7} 5 of 10 changed lines seen \u{b7} 2 notes");
    assert_eq!(
        summary.texts_in("/summary-list/", "title"),
        ["pub fn read_header(text: &str) -> Option<Header> {", "pub fn read_line(raw: &str) -> Option<Line> {", "pub fn label(file: &File, hidden: usize) -> String {"],
        "viewed, seen but not viewed, not seen"
    );
    assert_eq!(summary.with_key("export")[0]["label"], "Export notes");
    // `space e` gets there from the keys, and j j Enter jumps to the pending hunk.
    let mut s = Script::new();
    s.key(" ").key("e").key("j").key("j").key("Enter");
    let went = s.tree("change-steps-seen");
    assert!(!went.has("change-summary-dialog"));
    assert_eq!(went.cursor(), "f1.h0");
    // Export notes: notes.md in the session folder, equal to the golden, with its path in a toast.
    let mut e = Script::new();
    e.tap("export");
    let exported = e.tree_run("change-summary", &Run { home: Some(&home), ..QUIET });
    let written = std::fs::read_to_string(session_in(&home).join("notes.md")).unwrap();
    assert_eq!(written, include_str!("golden/notes-export.md"));
    assert!(exported.elements().iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains("notes.md"))), "the toast shows the path");
}

#[test]
fn the_footer_offers_the_summary_once_the_last_hunk_that_counts_is_read_and_its_button_opens_it() {
    let mut s = Script::new();
    s.key("j").key("j").key("m").quickly("]", "c").key("m").wait(0.7);
    let two = s.tree_run(REVIEW, &QUIET);
    assert!(!two.has("change-offer"), "two of three hunks: not yet");
    s.quickly("]", "c").key("m").wait(0.7);
    let all = s.tree_run(REVIEW, &QUIET);
    assert_eq!(all.text("change-offer-text"), "Every file is viewed.");
    assert_eq!(all.text_in("change-offer", "label"), "Summary");
    s.tap("change-offer");
    let opened = s.tree_run(REVIEW, &QUIET);
    assert!(opened.has("change-summary-dialog") && !opened.has("change-offer"), "the offer goes once it is taken");
    // Not for a change that was read before it was opened.
    let seen = Script::new().wait(1.0).tree("change-steps-seen");
    assert!(!seen.has("change-offer"));
}

#[test]
fn each_change_style_draws_its_rows_on_the_same_grid_with_a_wash_a_bar_or_a_sign() {
    let fill = Script::new().tree("change-fill");
    let bars = Script::new().tree("change-bars");
    let classic = Script::new().tree("change-classic");
    let background = |t: &Tree| t.fill_in("f0.h0.l9", "f0.h0.l9");
    // fill: the added line is washed across the row; bars and classic: the row is the view's background.
    assert_ne!(fill.fill_in("f0.h0.l4", "f0.h0.l4"), background(&fill), "fill: a background across the row");
    assert_eq!(bars.fill_in("f0.h0.l4", "f0.h0.l4"), background(&bars), "bars: no background");
    assert_eq!(classic.fill_in("f0.h0.l4", "f0.h0.l4"), background(&classic), "classic: no background");
    // fill and bars: the thin bar, coloured; classic: a sign in the same place, no bar fill.
    for t in [&fill, &bars] {
        assert_ne!(t.fill_in("f0.h0.l4", "bar"), "#00000000", "a coloured bar");
        assert_eq!(t.rect_in("f0.h0.l4", "bar")[2], 3.0);
        assert!(t.texts("sign").is_empty());
    }
    assert_eq!(classic.fill_in("f0.h0.l4", "bar"), "#00000000", "no bar in classic");
    let signs = classic.texts("sign");
    assert!(signs.contains(&"+".to_owned()) && signs.contains(&"-".to_owned()) && signs.iter().all(|s| s == "+" || s == "-"), "a + and a - sign: {signs:?}");
    assert_eq!(classic.rect_in("f0.h0.l4", "bar")[2], 12.0, "the sign column is where the bar was, wider");
    // The same grid whichever the style: a hunk's title and a line's code start in column C, the numbers end 12 points before it.
    for (name, t) in [("fill", &fill), ("bars", &bars), ("classic", &classic)] {
        let (title, code) = (t.rect_in("f0.h0", "title"), t.rect_in("f0.h0.l4", "text"));
        assert_eq!(title[0], code[0], "{name}: column C");
        let new = t.rect_in("f0.h0.l4", "nn");
        assert_eq!(new[0] + new[2] + 12.0, code[0], "{name}: the numbers end 12 points before the text");
        assert_eq!(t.rect_in("f0.h0.l4", "bar")[0], t.rect_in("f0.h0.l3", "bar")[0], "{name}: the first column is where it is on every row");
    }
    let moved = classic.rect_in("f0.h0.l4", "text")[0] - fill.rect_in("f0.h0.l4", "text")[0];
    assert_eq!(moved, 9.0, "classic's sign column is 9 points wider, and everything after it moves by that on every row");
}

// ---- the walkthrough player ---------------------------------------------------------------------------------------------

const WALK: &str = "change-walk";

impl Tree {
    /// The accessible label of the one element with `key`.
    fn label(&self, key: &str) -> String {
        let found = self.with_key(key);
        assert_eq!(found.len(), 1, "{key}: {} elements", found.len());
        found[0]["label"].as_str().unwrap_or_default().to_owned()
    }

    /// The lit word of the narration and how many words it has (`-1` before the first): what `walk-word-mark` says.
    fn word(&self) -> (i64, usize) {
        let said = self.label("walk-word-mark");
        let (at, of) = said.split_once('/').unwrap_or_else(|| panic!("a word mark: {said}"));
        (at.parse().unwrap(), of.parse().unwrap())
    }

    /// How far edge `n` of the walkthrough is drawn (0 to 1) and whether it is this step's, from its label.
    fn edge(&self, n: usize) -> Option<(f64, bool)> {
        let key = format!("edge-{n}");
        if !self.has(&key) {
            return None;
        }
        let said = self.label(&key);
        let drawn = said.rsplit_once("drawn ").map(|(_, d)| d.parse().unwrap()).unwrap_or_else(|| panic!("an edge: {said}"));
        Some((drawn, said.contains("this step")))
    }

    /// `lit`, `dim` or `None` (absent) for the node `id`.
    fn node(&self, id: &str) -> Option<String> {
        let key = format!("node-{id}");
        self.has(&key).then(|| self.label(&key).rsplit(", ").next().unwrap().to_owned())
    }

    /// Whether the step in the rail at `n` shows its check.
    fn checked(&self, n: usize) -> bool {
        let row = format!("/step-{n}/");
        self.with_key("done").iter().any(|e| e["path"].as_str().is_some_and(|p| p.contains(&row)))
    }
}

/// How the player reads a narration, written out again from the rules (a word of five letters lasts a beat of `60 / wpm`
/// seconds, shorter and longer words scale with their letters inside a floor and a ceiling, a sentence's end waits 0.8 of a beat
/// and a clause's 0.4): the start of each word and the total, in seconds.
fn spoken(text: &str, wpm: f64) -> (Vec<f64>, f64) {
    let beat = 60.0 / wpm;
    let (mut starts, mut t) = (Vec::new(), 0.0);
    for word in text.split_whitespace() {
        starts.push(t);
        let letters = word.chars().filter(|c| c.is_alphanumeric()).count().clamp(1, 12);
        t += beat * (0.5 + 0.1 * letters as f64);
        let core = word.trim_end_matches(['"', '\'', '\u{2019}', '\u{201d}', ')', ']']);
        t += beat * match core.chars().last() {
            Some('.' | '!' | '?') => 0.8,
            Some(',' | ';' | ':') => 0.4,
            _ => 0.0,
        };
    }
    (starts, t)
}

/// The word spoken `at` seconds in: -1 before the first, the word count once it is over.
fn word_at(starts: &[f64], total: f64, at: f64) -> i64 {
    if at >= total { starts.len() as i64 } else { starts.iter().filter(|s| **s <= at).count() as i64 - 1 }
}

const SLOW: Run = Run { size: None, home: None, at: None, dwell_ms: None, wpm: Some("60"), step_ms: None, env: &[] };

/// The first step's narration, read off the scene.
fn first_narration() -> String {
    Script::new().tree(WALK).text("narration")
}

#[test]
fn the_player_opens_on_the_first_step_paused_with_the_rail_the_strip_the_narration_the_diagram_and_the_code() {
    let tree = Script::new().tree_run(WALK, &wide());
    assert_eq!(tree.text("step-count"), "Step 1 of 3");
    assert_eq!(tree.text("step-title"), "Keep the section git finds");
    assert_eq!(tree.walk_position(), "Step 1 of 3 \u{b7} 1x \u{b7} paused");
    assert_eq!(tree.word(), (-1, 35), "at rest at the start nothing has been said");
    assert!(tree.text("narration").starts_with("The parser used to drop"));
    // The rail is Review's (the same rows, one per step), with the player's step selected.
    for n in 0..3 {
        assert!(tree.has(&format!("step-{n}")), "step {n} in the rail");
    }
    assert!(tree.with_key("step-0")[0]["itemSelected"] == true && tree.with_key("step-1")[0]["itemSelected"] != true);
    // At rest the step's edges are whole, the nodes it introduced are there, and the ones it has not are absent.
    assert_eq!(tree.edge(0), Some((1.0, true)));
    assert_eq!(tree.edge(1), Some((1.0, true)));
    assert_eq!([tree.edge(2), tree.edge(3), tree.edge(4)], [None, None, None], "edges of later steps are not drawn");
    assert_eq!([tree.node("patch"), tree.node("read_header")], [Some("lit".to_owned()), Some("lit".to_owned())]);
    assert_eq!(tree.node("parse"), Some("dim".to_owned()), "introduced by an edge, not in focus");
    assert_eq!([tree.node("header"), tree.node("label"), tree.node("viewer")], [None, None, None]);
    // The code of the step, on the lines it names, with Review's numbers.
    assert_eq!(tree.texts("signature"), [PARSE_FIRST]);
    assert!(tree.has("l3") && tree.has("l4") && !tree.has("l2") && !tree.has("l5"), "lines 3 and 4 of the hunk");
    // Every icon button has a tooltip with its key. Previous and next are the strip's (right after "Step n of m", where Read has them too); the transport has
    // play and pause, the scrubber and the speed, and "Open in Review" is the code panel's head, not a button of the transport.
    for (key, words) in [("walk-prev", "Previous step"), ("walk-play", "Play"), ("walk-next", "Next step")] {
        let help = tree.with_key(key)[0]["help"].as_str().unwrap_or_default().to_owned();
        assert!(help.contains(words), "{key}: {help:?}");
    }
    assert_eq!(tree.with_key("walk-play")[0]["help"], "Play P", "the key is in the tooltip with its label");
    assert!(inside(tree.rect("walk-prev"), tree.rect("step-strip")) && inside(tree.rect("walk-next"), tree.rect("step-strip")), "the step arrows are in the strip");
    assert!(!tree.has_in("walk-transport", "walk-prev") && !tree.has_in("walk-transport", "walk-next"), "and not in the transport");
    assert!(tree.has("walk-speed") && !tree.has("walk-open"), "no Open in Review button in the transport");
    assert_eq!(tree.with_key("walk-code-head")[0]["role"], "button", "the code panel's head is the press");
    assert!(tree.with_key("walk-code-head")[0]["help"].as_str().is_some_and(|h| h.contains("Open this step in Review")));
    assert_eq!(tree.text_in("walk-code-head", "walk-code-open"), "Open in Review");
    let hint = tree.text("change-hint");
    assert!(hint.starts_with("p plays or pauses \u{b7} l next step \u{b7} Enter opens it in Review \u{b7} ") && hint.ends_with("all keys"), "the footer names at most three keys and then all keys: {hint}");
    assert_eq!(hint.split(" \u{b7} ").count(), 4);
}

#[test]
fn the_lit_word_is_the_one_the_schedule_says_at_two_times_and_does_not_move_after_a_pause() {
    let text = first_narration();
    let (starts, total) = spoken(&text, 60.0);
    assert_eq!(starts.len(), 35);
    let mid = |i: usize| (starts[i] + starts.get(i + 1).copied().unwrap_or(total)) / 2.0 - 0.3;
    // Play at t = 0.7: the position is the time since, at 60 words a minute (a beat a second).
    let mut play = Script::new();
    let t0 = play.t;
    play.key("p");
    let mut seen_words = Vec::new();
    for word in [3, 12] {
        let at = mid(word);
        let tree = play.tree_run(WALK, &Run { at: Some(t0 + at), ..SLOW });
        let (lit, of) = tree.word();
        assert_eq!(of, 35);
        assert_eq!(lit, word_at(&starts, total, at), "{at:.2} s in: the schedule's word");
        assert_eq!(tree.walk_position(), "Step 1 of 3 \u{b7} 1x \u{b7} playing");
        seen_words.push(lit);
    }
    assert!(seen_words[1] > seen_words[0], "the lit word moved on: {seen_words:?}");
    // Paused at 12 s in: whatever time it is later, it is the same word.
    let pause = mid(12);
    let mut paused = Script::new();
    paused.key("p");
    paused.t = t0 + pause;
    paused.key("p");
    let held = word_at(&starts, total, pause);
    for later in [pause + 0.5, pause + 6.0] {
        let tree = paused.tree_run(WALK, &Run { at: Some(t0 + later), ..SLOW });
        assert_eq!(tree.word().0, held, "paused at {pause:.2} s, looked at {later:.2} s");
        assert_eq!(tree.walk_position(), "Step 1 of 3 \u{b7} 1x \u{b7} paused");
    }
}

#[test]
fn an_edge_draws_in_along_the_narration_and_a_node_is_absent_dim_or_lit_by_the_step() {
    let text = first_narration();
    let (_, total) = spoken(&text, 170.0);
    let mut play = Script::new();
    let t0 = play.t;
    play.key("p");
    // The first edge draws between 15% of the narration and 0.9 s after: half drawn is 0.875 of the line with the ease.
    let start = 0.15 * total;
    let mut next = Script::new();
    next.key("l");
    let mut third = Script::new();
    third.key("l").key("l");
    // Each run is its own process: they run together, so the test takes as long as its slowest, not all of them.
    let run_at = |at: f64| Run { at: Some(t0 + at), wpm: Some("170"), ..Run::default() };
    let (before, half, after, second, last) = std::thread::scope(|s| {
        let before = s.spawn(|| play.tree_run(WALK, &run_at(start - 0.5)));
        let half = s.spawn(|| play.tree_run(WALK, &run_at(start + 0.45)));
        let after = s.spawn(|| play.tree_run(WALK, &run_at(total * 0.9)));
        let second = s.spawn(|| next.tree(WALK));
        let last = s.spawn(|| third.tree(WALK));
        (before.join().unwrap(), half.join().unwrap(), after.join().unwrap(), second.join().unwrap(), last.join().unwrap())
    });
    assert_eq!(before.edge(0), Some((0.0, true)), "not started");
    assert_eq!(before.edge(1), Some((0.0, true)));
    let (drawn, active) = half.edge(0).unwrap();
    assert!(active && (drawn - 0.875).abs() < 0.07, "edge 0 half way along its window: {drawn}");
    assert_eq!(half.edge(1), Some((0.0, true)), "the second edge waits for the first");
    // Its label comes in over the second half.
    assert!(half.has("edge-label-0"));
    assert_eq!([after.edge(0), after.edge(1)], [Some((1.0, true)), Some((1.0, true))], "both drawn by 85% of the narration");
    // The nodes: this step's focus lit, the rest of what it introduced dim, later ones absent.
    assert_eq!([half.node("patch"), half.node("read_header"), half.node("parse")], [Some("lit".into()), Some("lit".into()), Some("dim".into())]);
    assert!(half.node("header").is_none() && half.node("viewer").is_none());
    // Step 2 by hand: the node it focuses comes in, the first step's go dim, and the first step's edges are hairlines.
    assert_eq!(second.node("header"), Some("lit".into()));
    assert_eq!([second.node("patch"), second.node("read_header"), second.node("parse")], [Some("dim".into()), Some("dim".into()), Some("dim".into())]);
    assert!(second.node("label").is_none());
    assert_eq!(second.edge(0), Some((1.0, false)), "an earlier step's edge stays, whole, not this step's");
    assert_eq!(second.edge(2), Some((1.0, true)), "read_header to header: this step's");
    // Step 3: earlier nodes dim, its own lit.
    assert_eq!([last.node("label"), last.node("viewer"), last.node("header"), last.node("patch")], [Some("lit".into()), Some("lit".into()), Some("dim".into()), Some("dim".into())]);
}

#[test]
fn a_step_arrived_at_by_hand_is_seen_after_the_dwell_and_checked_in_the_rail_and_playing_into_the_next_one_changes_nothing() {
    let dwell = Run { step_ms: Some("400"), dwell_ms: Some("600000"), size: Some("1280x800"), ..Default::default() };
    let mut by_hand = Script::new();
    by_hand.key("l");
    let t = by_hand.t;
    let early = by_hand.tree_run(WALK, &Run { at: Some(t - 0.3 + 0.2), ..dwell });
    assert_eq!(early.text("change-steps-done"), "0 of 3 steps done");
    assert!(!early.checked(1));
    let late = by_hand.tree_run(WALK, &Run { at: Some(t + 0.6), ..dwell });
    assert_eq!(late.text("change-steps-done"), "1 of 3 steps done", "the step is done: its two changed lines are seen (Review shows them below)");
    assert!(late.checked(1) && !late.checked(0) && !late.checked(2), "the rail's check, live, on that step only");
    // The same lines in Review: seen marks on the two lines.
    by_hand.wait(0.8).key("2");
    let review = by_hand.tree_run(WALK, &Run { at: Some(by_hand.t + 0.4), ..dwell });
    assert_eq!(review.with_key("seen").len(), 2);
    // Play on the first step; it is over (at 12000 words a minute) in about 0.8 s and the second step arrives by itself. Paused there
    // for four seconds, longer than the dwell: nothing counts, not the first step (left before the dwell) and not the second.
    let by_clock = Run { wpm: Some("12000"), step_ms: Some("1300"), size: Some("1280x800"), ..Default::default() };
    let mut auto = Script::new();
    let t0 = auto.t;
    auto.key("p");
    auto.t = t0 + 1.1;
    auto.key("p");
    let tree = auto.tree_run(WALK, &Run { at: Some(t0 + 5.0), ..by_clock });
    assert_eq!(tree.walk_position(), "Step 2 of 3 \u{b7} 1x \u{b7} paused", "it moved on by itself");
    assert_eq!(tree.text("change-steps-done"), "0 of 3 steps done", "playing along counts nothing");
    assert!(!tree.checked(0) && !tree.checked(1));
}

#[test]
fn the_player_plays_on_by_itself_and_stops_at_the_end_of_the_last_step() {
    let mut play = Script::new();
    let t0 = play.t;
    play.key("p");
    let end = play.tree_run(WALK, &Run { at: Some(t0 + 8.0), wpm: Some("12000"), ..Default::default() });
    assert_eq!(end.walk_position(), "Step 3 of 3 \u{b7} 1x \u{b7} paused", "stopped at the end of the last step");
    assert_eq!(end.word(), (end.word().1 as i64, end.word().1), "every word of it spoken");
    assert_eq!(end.text("change-steps-done"), "0 of 3 steps done", "playing counts nothing");
}

#[test]
fn enter_opens_the_step_in_review_on_its_first_line_and_w_comes_back_to_the_same_step() {
    let mut s = Script::new();
    s.key("l").key("Enter");
    let review = s.tree(WALK);
    assert_eq!(review.cursor(), "f0.h0.l7", "the first line of step 2's excerpt");
    assert_eq!(review.text("step-count"), "Step 2 of 3", "Review's strip is the player's step");
    assert!(review.has("rows") && !review.has("walk-stage"));
    // The way back is shown: the strip's end has "Back to step 2", the footer's first hint names `w`, and a press on the button is `w`.
    assert_eq!(review.text_in("step-back", "label"), "Back to step 2");
    assert!(review.text("change-hint").starts_with("w back to step 2 \u{b7} "), "{}", review.text("change-hint"));
    let pressed = Script::new().key("l").key("Enter").tap("step-back").tree(WALK);
    assert!(pressed.has("walk-stage") && !pressed.has("rows") && pressed.walk_position().starts_with("Step 2 of 3"), "the button goes back to the step it came from");
    s.key("w");
    let back = s.tree(WALK);
    assert_eq!(back.walk_position(), "Step 2 of 3 \u{b7} 1x \u{b7} paused");
    assert!(back.has("walk-stage") && !back.has("rows"));
    // `o` is the Overview's key (it opens the request): in the player it is nothing, and Enter does it from the first step too.
    assert!(Script::new().key("o").tree(WALK).has("walk-stage"), "o does nothing in the player");
    let mut o = Script::new();
    o.key("Enter");
    assert_eq!(o.tree(WALK).cursor(), "f0.h0.l3");
    // The cursor moved to the third step's hunk in Review: w goes to that step.
    o.quickly("]", "c").quickly("]", "c");
    o.key("w");
    let third = o.tree(WALK);
    assert!(third.walk_position().starts_with("Step 3 of 3"), "{}", third.walk_position());
}

#[test]
fn the_summary_scene_shows_the_summary_and_why_and_a_change_with_no_walkthrough_says_what_one_is() {
    let tree = Script::new().tree("change-walk-summary");
    assert!(tree.text("summary").starts_with("The change makes a hunk's header keep the signature"));
    let reasons = tree.texts("reasons-title");
    assert_eq!(reasons, ["Why there are no steps"]);
    assert!(tree.text("reason-0").starts_with("step s2:") && tree.text("reason-1").starts_with("step s3:"));
    assert!(!tree.has("walk-stage") && !tree.has("step-0"), "no player, no steps");
    // No walkthrough: Review's scene, in the Walkthrough mode.
    let mut none = Script::new();
    none.key("1");
    let tree = none.tree(REVIEW);
    assert_eq!(tree.text_in("change-walkthrough", "title"), "No walkthrough yet");
    assert!(tree.text("what").starts_with("A walkthrough is a guided tour"));
    assert!(!tree.has("walk-open") && !tree.has("generate-hint"), "the hint of the command line is gone: there is a button now");
    assert_eq!(tree.with_key("change-generate").len(), 1, "one Generate walkthrough button");
    assert!(tree.with_key("change-generate")[0]["label"].as_str().is_some_and(|l| l.contains("Generate walkthrough")));
    assert!(tree.with_key("walk-play").is_empty(), "no button that does nothing");
}

#[test]
fn the_players_code_is_on_reviews_column_grid() {
    let mut walk = Script::new();
    walk.key("l");
    let player = walk.tree(WALK);
    let mut review = Script::new();
    review.key("l").key("Enter");
    let diff = review.tree(WALK);
    for key in ["l7", "l8"] {
        let (p, r) = (player.rect_in(key, "text"), diff.rect_in(&format!("f0.h0.{key}"), "text"));
        let (pg, rg) = (player.rect_in(key, "gutter"), diff.rect_in(&format!("f0.h0.{key}"), "gutter"));
        assert_eq!(p[0] - pg[0], r[0] - rg[0], "{key}: the code starts the same distance from the gutter's edge");
        assert_eq!(pg[2], rg[2], "{key}: the same gutter");
    }
    // The signature row and the file row use the same columns: the path starts where Review's file row's path does.
    let head = player.rect("walk-code-head");
    assert_eq!(player.rect_in("walk-code-head", "kind")[2], diff.rect_in("f0", "kind")[2], "the file icon's column is Review's column B");
    assert!(head[2] > 300.0);
}

// ---- generating a walkthrough from the window ----------------------------------------------------------------------------------
//
// Scene `change-git` is the Change view of a real worktree (made here, in a temp folder) read by the real loader; the generator takes
// its `claude` from `RUNDR_TEST_CLAUDE_DIR`: a fake in a temp folder (`common::fake_claude`). Scenes `change-generating`,
// `change-replace-confirm` and `change-stale` are literal data.

use common::fake_claude::{Fake, Mode, good_answer};
use common::repo::worktree;

/// A real worktree, a fake `claude` and a `$RUNDR_HOME` for scene `change-git`, removed when it goes.
struct Git {
    root: common::tmp::Tmp,
    wt: PathBuf,
    home: PathBuf,
    fake: Fake,
}

impl Drop for Git {
    fn drop(&mut self) {
        self.reap();
    }
}

impl Git {
    /// `claude` false: the generator's PATH has no `claude` in it.
    fn new(name: &str, claude: bool) -> Git {
        let (root, wt) = worktree(name);
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let fake = Fake::new(&root, claude);
        Git { root, wt, home, fake }
    }

    /// Kills every process group the fake was started in: a safety net for a test that failed half way. A headless run that ends with a model
    /// still going takes its group with it (the library's exit hook), and the test that wants to see a model stopped by the app presses Cancel.
    fn reap(&self) {
        for pid in self.fake.pids() {
            // SAFETY: kill(2) on a process group of the fake's own; a group that is gone gives ESRCH, which is what is wanted.
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }

    fn change(&self) -> rundr_explain::model::ResolvedChange {
        rundr_explain::change::for_space(&self.wt).unwrap()
    }

    /// Where the walkthrough of the worktree's change is kept under this home.
    fn file(&self) -> PathBuf {
        rundr_explain::paths::session_dir_in(&self.home.join("explain"), &self.change()).unwrap().join("walkthrough.json")
    }

    /// An answer that passes the checks, titled `title`, for the worktree's diff.
    fn answer(&self, title: &str) {
        let change = self.change();
        let (_, index) = rundr_explain::diff::load(&self.wt, &change.base, &change.head).unwrap();
        self.fake.set(Mode::Answer(good_answer(&index, title).to_string()));
    }

    fn tree(&self, s: &Script, at: Option<f64>) -> Tree {
        let (repo, dir) = (self.wt.to_str().unwrap().to_owned(), self.fake.dir.to_str().unwrap().to_owned());
        s.tree_run("change-git", &Run { home: Some(&self.home), at, env: &[("RUNDR_CHANGE_REPO", &repo), ("RUNDR_TEST_CLAUDE_DIR", &dir)], ..Run::default() })
    }
}

#[test]
fn the_generate_button_makes_a_walkthrough_from_the_window_and_the_player_opens_on_its_first_step() {
    let g = Git::new("gen-button", true);
    g.answer("Made from the button");
    let mut s = Script::new();
    s.tap("change-generate").wait(3.0);
    let tree = g.tree(&s, None);
    assert_eq!(g.fake.calls(), 1, "the model was asked once");
    assert!(g.file().is_file(), "walkthrough.json was written");
    assert_eq!(tree.text("step-count"), "Step 1 of 3", "the player opens on step 1");
    assert!(!tree.has("generate-phase-0") && !tree.has("change-generate-cancel"), "the run is over");
    assert!(g.fake.left_in_tmp().is_empty(), "scratch folders left behind: {:?}", g.fake.left_in_tmp());
    // The header has the icon button now, and it asks before it replaces.
    assert!(tree.has("change-generate") && tree.with_key("change-generate")[0]["label"] == "Regenerate walkthrough");
}

/// Every element of a tree whose text is exactly `text`.
fn with_text<'a>(tree: &'a Tree, text: &str) -> Vec<&'a Value> {
    tree.elements().iter().filter(|e| e["text"] == text).collect()
}

/// Whether any element of the tree (a toast's title or body, say) says something that contains `words`.
fn says(tree: &Tree, words: &str) -> bool {
    tree.elements().iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains(words)))
}

#[test]
fn the_generate_button_with_a_walkthrough_opens_the_dialog_on_cancel_and_enter_does_not_replace_and_escape_closes() {
    let mut open = Script::new();
    open.tap("change-generate");
    let tree = open.tree(WALK);
    assert_eq!(with_text(&tree, "Regenerate walkthrough?").len(), 1, "the dialog is titled as the plan says");
    assert!(says(&tree, "replaced only if the new one passes its checks"));
    assert_eq!(with_text(&tree, "Regenerate").len(), 1, "one button named for the action");
    assert!(tree.has("confirm-ok") && tree.has("confirm-cancel"));
    assert!(tree.focused().is_some_and(|p| p.contains("confirm-cancel")), "focus starts on Cancel: {:?}", tree.focused());
    // Enter does not press the focused button (rune gives that to Space, and Return to a default button, which this dialog has none of):
    // the dialog stays and nothing runs. It is never the Danger button that Enter reaches.
    let entered = open.key("Enter").tree(WALK);
    assert!(entered.has("confirm-ok") && !entered.has("change-generating") && !says(&entered, "Could not generate"), "Enter does not replace");
    assert!(entered.focused().is_some_and(|p| p.contains("confirm-cancel")), "and the focus is still on Cancel");
    // Space presses the focused Cancel.
    let spaced = open.key(" ").tree(WALK);
    assert!(!spaced.has("confirm-ok") && !spaced.has("change-generating"));
    assert!(spaced.has("walk-stage"), "the player is still there");
    // Escape closes it too.
    let mut esc = Script::new();
    esc.tap("change-generate");
    let closed = esc.key("Escape").tree(WALK);
    assert!(!closed.has("confirm-ok") && !closed.has("change-generating"));
    // The dialog's own Cancel.
    let mut cancel = Script::new();
    cancel.tap("change-generate");
    assert!(!cancel.tap("confirm-cancel").tree(WALK).has("confirm-ok"));
}

#[test]
fn enter_keeps_the_file_the_danger_button_replaces_it_and_the_model_is_asked_only_then() {
    let g = Git::new("gen-danger", true);
    g.answer("First");
    let mut first = Script::new();
    first.tap("change-generate").wait(3.0);
    g.tree(&first, None);
    let written = g.file();
    assert_eq!(g.fake.calls(), 1);
    let before = common::repo::sha256(&written).expect("the first run wrote the file");
    // The button asks. Enter replaces nothing (rune gives a focused button to Space, and Return to a default button, of which the dialog has none), and
    // the model is not asked; Space on the focused Cancel closes the dialog, and the model is still not asked.
    g.answer("Second");
    let mut enter = Script::new();
    enter.tap("change-generate").key("Enter").wait(2.0);
    let tree = g.tree(&enter, None);
    assert!(tree.has("confirm-ok") && !tree.has("change-generating") && !says(&tree, "Could not generate"), "the dialog is still asking");
    assert_eq!((g.fake.calls(), common::repo::sha256(&written)), (1, Some(before.clone())), "Enter replaced nothing and the fake was not invoked");
    let mut space = Script::new();
    space.tap("change-generate").key(" ").wait(2.0);
    let tree = g.tree(&space, None);
    assert!(!tree.has("confirm-ok") && !tree.has("change-generating"), "Space pressed Cancel");
    assert_eq!((g.fake.calls(), common::repo::sha256(&written)), (1, Some(before.clone())), "and the file is as it was");
    // The Danger button replaces it: the model is asked, and the file is the new one.
    let mut replace = Script::new();
    replace.tap("change-generate").tap("confirm-ok").wait(3.0);
    let tree = g.tree(&replace, None);
    assert_eq!(g.fake.calls(), 2);
    let after = common::repo::sha256(&written);
    assert!(after.is_some() && after != Some(before), "the file is the new walkthrough");
    assert!(std::fs::read_to_string(&written).unwrap().contains("\"Second\""));
    assert_eq!(tree.text("step-count"), "Step 1 of 3");
}

#[test]
fn a_model_that_cannot_be_reached_is_a_toast_naming_the_cause_and_the_file_stays_byte_for_byte() {
    let g = Git::new("gen-fail", true);
    g.answer("Keep me");
    let mut first = Script::new();
    first.tap("change-generate").wait(3.0);
    g.tree(&first, None);
    let written = g.file();
    let before = common::repo::sha256(&written).expect("the first run wrote the file");
    let ask = || {
        let mut s = Script::new();
        s.tap("change-generate").tap("confirm-ok").wait(3.0);
        s
    };
    // No claude on the PATH.
    let empty = g.root.join("no-claude");
    std::fs::create_dir_all(&empty).unwrap();
    let (repo, dir) = (g.wt.to_str().unwrap().to_owned(), empty.to_str().unwrap().to_owned());
    let tree = ask().tree_run("change-git", &Run { home: Some(&g.home), env: &[("RUNDR_CHANGE_REPO", &repo), ("RUNDR_TEST_CLAUDE_DIR", &dir)], ..Run::default() });
    assert!(says(&tree, "Neither omp nor claude is on PATH"), "the toast names the cause");
    assert!(says(&tree, "Install oh-my-pi") && says(&tree, "install Claude Code"), "and what to do");
    assert_eq!(common::repo::sha256(&written), Some(before.clone()));
    assert_eq!(tree.text("step-count"), "Step 1 of 3", "the existing walkthrough is still shown");
    // The model fails: exit 1.
    g.fake.set(Mode::Exit1);
    let tree = g.tree(&ask(), None);
    assert_eq!(g.fake.calls(), 2, "the first run's call and this one");
    assert!(says(&tree, "claude stopped with an error") && says(&tree, "overloaded"));
    assert_eq!(common::repo::sha256(&written), Some(before.clone()));
    assert_eq!(tree.text("step-count"), "Step 1 of 3");
    // The answer fails the checks twice: the file is kept, and the view says why.
    g.fake.set(Mode::Answer(json!({ "title": "Nothing usable" }).to_string()));
    let tree = g.tree(&ask(), None);
    assert_eq!(g.fake.calls(), 4, "two more answers: the retry");
    assert!(says(&tree, "failed its checks"), "the state says so");
    assert!(tree.has("generate-notice"), "with the reasons, muted");
    assert_eq!(common::repo::sha256(&written), Some(before));
}

#[test]
fn cancelling_while_the_model_hangs_kills_it_and_nothing_is_written() {
    let g = Git::new("gen-hang", true);
    g.fake.set(Mode::Hang);
    let mut s = Script::new();
    s.tap("change-generate").wait(1.2);
    let running = g.tree(&s, None);
    // The run is shown while it hangs: the phases and Cancel.
    assert!(running.has("generate-phase-0") && running.has("change-generate-cancel"), "progress and a Cancel button");
    // The first process ended (its script was over) with the run still going on: it took the model's process group with it and left no scratch
    // folder in the temp root the run was given (`TMPDIR` is the fake's own `tmp`, so this is not about the shared /tmp).
    let pids = g.fake.pids();
    assert!(!pids.is_empty() && common::fake_claude::wait_for(5.0, || pids.iter().all(|p| !common::fake_claude::is_alive(*p))), "the model outlived the process that ran it: {pids:?}");
    assert!(g.fake.left_in_tmp().is_empty(), "scratch folders left behind by a process that ended mid-run: {:?}", g.fake.left_in_tmp());
    s.tap("change-generate-cancel").wait(1.5);
    let tree = g.tree(&s, None);
    assert!(says(&tree, "Generation cancelled"));
    assert!(!tree.has("generate-phase-0"), "the run is over");
    assert!(!g.file().exists(), "nothing was written");
    let pids = g.fake.pids();
    assert!(!pids.is_empty());
    assert!(pids.iter().all(|p| !common::fake_claude::is_alive(*p)), "the fake's process is gone: {pids:?}");
    assert!(g.fake.left_in_tmp().is_empty(), "scratch folders left behind after the cancel: {:?}", g.fake.left_in_tmp());
}

#[test]
fn the_generating_scene_shows_the_phases_and_cancel_ends_it() {
    let tree = Script::new().tree("change-generating");
    let labels: Vec<String> = (0..4).filter_map(|i| tree.with_key(&format!("generate-phase-{i}")).first().and_then(|e| e["label"].as_str().map(str::to_owned))).collect();
    assert_eq!(labels, ["Resolve the change, done", "Read the diff, done", "Ask claude, now", "Write the walkthrough, next"]);
    assert!(tree.has("change-generate-cancel") && !tree.has("change-generate"), "Cancel, and no Generate while it runs");
    let mut s = Script::new();
    let after = s.tap("change-generate-cancel").wait(0.5).tree("change-generating");
    assert!(says(&after, "Generation cancelled"), "a toast");
    assert!(after.has("change-generate") && !after.has("generate-phase-0"), "back to the button");
}

#[test]
fn the_stale_scene_says_newer_commits_are_available_in_a_chip_and_its_popover_offers_refresh() {
    let tree = Script::new().tree("change-stale");
    assert_eq!(tree.text("change-newer-text"), "Newer commits");
    assert!(inside(tree.rect("change-newer"), tree.rect("change-subbar")), "one chip in the sub-bar, no strip of 32 pt under it");
    assert!(!tree.has("change-newer-strip") && !tree.has("change-refresh") && !tree.has("change-notices-content"), "the button is in the popover, which is closed");
    // Nothing refreshes by itself: the view is still on the range it pinned (Review's sub-bar says 3 commits).
    assert_eq!(Script::new().key("2").tree("change-stale").text("change-commits"), "3 commits \u{b7} vs origin/main");
    let mut s = Script::new();
    s.tap("change-newer");
    let open = s.tree("change-stale");
    assert!(open.text_in("notice-change-newer", "detail-0").starts_with("The branch has 4 commits now"), "{}", open.text_in("notice-change-newer", "detail-0"));
    assert_eq!(open.with_key("change-refresh")[0]["label"], "Refresh");
    assert!(open.focused().is_some_and(|p| p.contains("change-notices-content")), "the popover is modal and holds the keys while it is open: {:?}", open.focused());
    assert!(Script::new().tap("change-newer").tap("change-newer").tree("change-stale").focused().is_none(), "the chip took no keyboard: a second press closed the popover and the view has the keys");
}

#[test]
fn the_chip_scene_has_an_empty_ring_and_a_part_filled_one_and_pressing_a_chip_opens_that_space_s_view() {
    let tree = Script::new().tree("change-chips");
    // The chip is a ring and no text: an empty one for the change not started, an arc for 12 of 40 lines; the numbers are the tooltip's.
    let inside = |id: &str, key: &str| tree.with_key(key).iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains(&format!("/change-chip-{id}/")))).count();
    assert_eq!((inside("sp1", "chip-ring"), inside("sp1", "chip-arc"), inside("sp1", "chip-done")), (1, 0, 0), "not started: an empty ring");
    assert_eq!((inside("sp2", "chip-ring"), inside("sp2", "chip-arc"), inside("sp2", "chip-done")), (1, 1, 0), "12 of 40: a ring with an arc");
    assert!(!tree.elements().iter().any(|e| e["path"].as_str().is_some_and(|p| p.contains("/change-chip-")) && e["text"].is_string()), "no text in a chip");
    assert_eq!(tree.chip_lines("sp2"), "12/40");
    assert_eq!(tree.with_key("change-chip-sp1")[0]["label"], "Open changes");
    assert!(!tree.changes_active() && !tree.has_changes_tab(), "no view is open");
    // sp1 is selected; pressing the chip of sp2 opens sp2's view and selects sp2.
    let mut s = Script::new();
    let pressed = s.tap("change-chip-sp2").tree("change-chips");
    assert!(pressed.changes_active() && pressed.changes_tab_selected(), "the Changes button is the active one, and sp2's strip has the Changes tab selected");
    assert!(pressed.with_key("space-sp2")[0]["itemSelected"] == true, "sp2 is the selected space");
    assert!(pressed.with_key("space-sp1")[0]["itemSelected"] != true);
}

#[test]
fn a_run_while_review_is_in_front_shows_in_a_strip_with_cancel_and_the_header_keeps_its_room() {
    let mut s = Script::new();
    let tree = s.key("2").tree("change-generating");
    assert!(tree.has("change-generating") && tree.has("change-generate-cancel"), "the strip, with Cancel");
    assert!(!tree.has("generate-phase-0"), "the phase list is the card's, and the card is not here");
    assert_eq!(tree.text("phase"), "Ask claude");
    // The strip is under the header's two rows, not in them, and the label is cut rather than drawn over the mode switch.
    let (sub, strip) = (tree.rect("change-subbar"), tree.rect("change-generating"));
    assert!(strip[1] >= sub[1] + sub[3], "under the header");
    let (title, mode) = (tree.rect("change-title"), tree.rect("change-mode"));
    assert!(title[0] + title[2] <= mode[0] + 0.5, "the title ends before the mode switch starts");
    check_header(&tree, "a run in the strip");
    // Cancel ends it: a toast, and the strip is gone.
    let after = s.tap("change-generate-cancel").wait(0.5).tree("change-generating");
    assert!(says(&after, "Generation cancelled") && !after.has("change-generating"));
}

// ---- the diagram's pan -----------------------------------------------------------------------------------------------------

/// A model's own walkthrough of nudge (11 nodes, 14 edges), played over the fixture change: its diagram is larger than the stage at 1280 x 800.
const BIG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../.desk/proof/m1/sessions/nudge-52acd495/62d9bc0e27c3..df23e6a449af/walkthrough.json");
const WALK_FILE: &str = "change-walk-file";

fn big(size: &'static str) -> Run<'static> {
    Run { size: Some(size), env: &[("RUNDR_WALK_FILE", BIG)], ..Run::default() }
}

/// How far the drawing is moved up and left in its stage, from where the two are drawn.
fn offset(t: &Tree) -> [f64; 2] {
    let (stage, drawing) = (t.rect("walk-stage"), t.rect("diagram"));
    [stage[0] - drawing[0], stage[1] - drawing[1]]
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.6
}

/// Whether the box `r` is whole inside `stage`.
fn inside(r: [f64; 4], stage: [f64; 4]) -> bool {
    r[0] >= stage[0] - 0.5 && r[1] >= stage[1] - 0.5 && r[0] + r[2] <= stage[0] + stage[2] + 0.5 && r[1] + r[3] <= stage[1] + stage[3] + 0.5
}

/// Presses `l` to the last of the six steps, and waits for the pan to the step's focus to land.
fn to_the_last_step(s: &mut Script) -> &mut Script {
    for _ in 0..5 {
        s.key("l");
    }
    s.wait(1.0)
}

#[test]
fn diagram2_on_the_real_11_node_file_the_first_node_is_out_of_the_stage_until_the_pan_keys_bring_it_in_and_zero_sends_the_view_back() {
    // A window where the drawing is larger than its stage both ways (a stage 344 x 430 over a drawing of 724 x 540): 620 wide leaves the card 344 and the
    // steps' rail folded, so the column is 342 wide as it was beside the rail in 900; 1237 tall is the 1200 it was and the 37 points the header's second
    // row and the strip's control take.
    let size = "620x1237";
    let mut s = Script::new();
    to_the_last_step(&mut s);
    let before = s.tree_run(WALK_FILE, &big(size));
    let (stage, first) = (before.rect("walk-stage"), before.rect("node-cli"));
    assert!(before.has("walk-pan"), "a diagram larger than its stage is in a scroll viewport");
    assert!(!inside(first, stage) && first[0] < stage[0], "the step's own view has the first node out of the stage, to its left: {first:?} in {stage:?}");
    assert!(!before.has("walk-recentre"), "and offers nothing while it is where the step put it");
    // Three presses of shift-h: 192 points to the left.
    s.shifted("H").shifted("H").shifted("H").wait(0.3);
    let panned = s.tree_run(WALK_FILE, &big(size));
    let (stage, first) = (panned.rect("walk-stage"), panned.rect("node-cli"));
    assert!(inside(first, stage), "after the keys the first node is in the stage: {first:?} in {stage:?}");
    assert!(near(offset(&panned)[0], offset(&before)[0] - 192.0), "{:?} from {:?}", offset(&panned), offset(&before));
    assert!(panned.has("walk-recentre"), "and the button is there, the step's focus being partly out of the stage");
    let help = panned.with_key("walk-recentre")[0]["help"].as_str().unwrap_or_default().to_owned();
    assert_eq!(help, "Recentre 0", "its tooltip says what it is and its key");
    // `0` goes to the step's focus (the last step's two nodes, whole in the stage), and the button goes.
    s.key("0").wait(1.0);
    let back = s.tree_run(WALK_FILE, &big(size));
    let stage = back.rect("walk-stage");
    assert!(inside(back.rect("node-undock"), stage) && inside(back.rect("node-record"), stage), "the step's focus is in the stage");
    assert_eq!(offset(&back), offset(&before), "and it is the step's own view");
    assert!(!back.has("walk-recentre") && !inside(back.rect("node-cli"), stage));
}

#[test]
fn diagram2_the_pan_keys_move_the_drawing_64_points_and_the_other_ones_do_the_same_the_other_way() {
    let mut s = Script::new();
    to_the_last_step(&mut s);
    let first = s.tree_run(WALK_FILE, &big("620x837"));
    let start = offset(&first);
    let end = [first.rect("diagram")[2] - first.rect("walk-stage")[2], first.rect("diagram")[3] - first.rect("walk-stage")[3]];
    assert!(start[0] > 64.0 && start[1] > 0.0 && end[0] > 64.0 && end[1] > 64.0, "a drawing larger than the stage both ways: {start:?} of {end:?}");
    let hold = |v: f64, to: f64, end: f64| (v + to).clamp(0.0, end);
    // shift-h shows what is to the left (the offset shrinks) and shift-l brings it back; shift-k and shift-j the same up and down.
    s.shifted("H").wait(0.3);
    let left = offset(&s.tree_run(WALK_FILE, &big("620x837")));
    assert!(near(left[0], hold(start[0], -64.0, end[0])) && near(left[1], start[1]), "{left:?} from {start:?}");
    s.shifted("L").wait(0.3);
    let right = offset(&s.tree_run(WALK_FILE, &big("620x837")));
    assert!(near(right[0], start[0]) && near(right[1], start[1]), "{right:?}");
    s.shifted("K").wait(0.3);
    let up = offset(&s.tree_run(WALK_FILE, &big("620x837")));
    assert!(near(up[1], hold(start[1], -64.0, end[1])) && near(up[0], start[0]), "{up:?}");
    s.shifted("J").shifted("J").shifted("J").wait(0.3);
    let down = offset(&s.tree_run(WALK_FILE, &big("620x837")));
    assert!(near(down[1], end[1]) && near(down[0], start[0]), "shift-j goes as far as the end and no further: {down:?}");
    s.shifted("L").shifted("L").shifted("L").shifted("L").wait(0.3);
    let right = offset(&s.tree_run(WALK_FILE, &big("620x837")));
    assert!(near(right[0], end[0]), "and shift-l: {right:?}");
}

#[test]
fn diagram2_dragging_the_background_and_the_wheel_move_the_drawing_both_ways_and_stop_at_its_ends() {
    let mut s = Script::new();
    to_the_last_step(&mut s);
    let first = s.tree_run(WALK_FILE, &big("620x837"));
    let start = offset(&first);
    // The drag starts in the middle of the stage (the drawing's own middle is out of it, to the left, over the rail).
    let stage = first.rect("walk-stage");
    let mid = [stage[0] + stage[2] / 2.0, stage[1] + stage[3] / 2.0];
    let t = s.t;
    // The drawing goes with the pointer: 60 to the right and 50 down shows what was above and to the left.
    s.push(json!({ "t": t, "type": "drag", "x": mid[0], "y": mid[1], "dx": 60, "dy": 50, "dur": 0.3 })).wait(0.5);
    let dragged = s.tree_run(WALK_FILE, &big("620x837"));
    let moved = offset(&dragged);
    assert!(near(moved[0], start[0] - 60.0) && near(moved[1], start[1] - 50.0), "{moved:?} from {start:?}");
    assert!(dragged.has("walk-recentre"), "and it is away from the step's focus");
    // The wheel moves it the same way (a positive delta shows what is above), on one axis and then the other (a trackpad moves the axis it starts on).
    let t = s.t;
    s.push(json!({ "t": t, "type": "wheel", "key": "walk-stage", "dx": 20, "dy": 0 })).wait(0.5);
    let wheeled = offset(&s.tree_run(WALK_FILE, &big("620x837")));
    assert!(near(wheeled[0], moved[0] - 20.0) && near(wheeled[1], moved[1]), "{wheeled:?} from {moved:?}");
    let t = s.t;
    s.push(json!({ "t": t, "type": "wheel", "key": "walk-stage", "dx": 0, "dy": 10 })).wait(0.5);
    let wheeled = offset(&s.tree_run(WALK_FILE, &big("620x837")));
    assert!(near(wheeled[0], moved[0] - 20.0) && near(wheeled[1], moved[1] - 10.0), "{wheeled:?} from {moved:?}");
    // A long drag stops where the drawing does.
    let t = s.t;
    s.push(json!({ "t": t, "type": "drag", "x": mid[0], "y": mid[1], "dx": 5000, "dy": 5000, "dur": 0.3 })).wait(0.5);
    let end = s.tree_run(WALK_FILE, &big("620x837"));
    assert!(near(offset(&end)[0], 0.0) && near(offset(&end)[1], 0.0), "held to the start: {:?}", offset(&end));
    let (stage, d) = (end.rect("walk-stage"), end.rect("diagram"));
    assert!(d[0] <= stage[0] + 0.5 && d[0] + d[2] >= stage[0] + 48.0 && d[1] + d[3] >= stage[1] + 48.0, "the drawing is not dragged out of view");
}

#[test]
fn diagram2_a_pan_by_hand_holds_while_the_step_does_and_a_step_whose_focus_is_not_whole_puts_the_view_back() {
    // A window where the drawing is larger than its stage both ways (a stage 344 x 430 over a drawing of 724 x 540; 620 x 1237 as above): the first step's
    // excerpt is short, so the stage takes the spare of the panel, up to 55 % of the column: about 430 points, in a window 937 tall.
    let size = "620x937";
    // The step's own view of the third step.
    let third = offset(&Script::new().key("l").key("l").wait(1.0).tree_run(WALK_FILE, &big(size)));
    // Panned down a press at the first step (the focus is the top nodes, so the view is away from it), left for a good while: it holds.
    // (The first step's own view, before any press: the stage is 5 pt shorter than it was since the excerpt's head grew to 40, so the view starts a little down.)
    let own = offset(&Script::new().wait(1.0).tree_run(WALK_FILE, &big(size)));
    let mut s = Script::new();
    s.shifted("J").wait(3.0);
    let held = s.tree_run(WALK_FILE, &big(size));
    assert!(near(offset(&held)[1], own[1] + 64.0), "{:?} from {own:?}", offset(&held));
    assert!(held.has("walk-recentre"), "away from the first step's focus");
    // The next step's focus is whole in the stage where the view is: it does not move, and nothing is offered.
    s.key("l").wait(1.0);
    let kept = s.tree_run(WALK_FILE, &big(size));
    assert!(near(offset(&kept)[1], own[1] + 64.0) && !kept.has("walk-recentre"), "{:?}", offset(&kept));
    // At the second step panned down to the end of the drawing (540 less the stage's 373, 5 less than it was with the excerpt's head at 35: its excerpt is longer than the first step's, so the stage has less of the panel's spare): its focus is no longer whole, the button shows.
    let mut s = Script::new();
    s.key("l").wait(1.0).shifted("J").shifted("J").wait(0.3);
    let away = s.tree_run(WALK_FILE, &big(size));
    assert!(near(offset(&away)[1], 166.6) && away.has("walk-recentre"), "{:?}", offset(&away));
    // A new step puts the view where that step has it, whatever was done by hand, and the button goes.
    s.key("l").wait(1.0);
    let arrived = s.tree_run(WALK_FILE, &big(size));
    assert_eq!(offset(&arrived), third, "the third step's own view");
    assert!(!arrived.has("walk-recentre"));
    // And `0` at the second step goes back to its focus: the view leaves where the hand put it and the button goes.
    let mut s = Script::new();
    s.key("l").wait(1.0).shifted("J").shifted("J").wait(0.3).key("0").wait(1.0);
    let zero = s.tree_run(WALK_FILE, &big(size));
    assert!(near(offset(&zero)[1], 73.0), "the second step's focus is centred: {:?}", offset(&zero));
    assert!(!zero.has("walk-recentre"));
}

#[test]
fn diagram2_a_diagram_that_fits_ignores_the_pan_keys_and_shows_no_viewport_no_offset_and_no_button() {
    let mut s = Script::new();
    s.shifted("H").shifted("J").shifted("K").shifted("L").key("0").wait(0.5);
    // A window wide enough for the fixture's drawing at its own size (at 1280 it is wider than its stage and scrolls).
    let fits = s.tree_run(WALK, &Run { size: Some("1600x900"), ..Run::default() });
    assert!(!fits.has("walk-pan") && !fits.has("walk-recentre"), "no viewport and no button");
    // It is laid out as the stage's size, and drawn framed on what the step shows (`diagram::framing`): `zoom` times that about its middle, moved to centre the nodes that came in.
    let (diagram, stage) = (fits.rect("diagram"), fits.rect("walk-stage"));
    let zoom = diagram[2] / stage[2];
    assert!((1.0 - 1e-3..=1.6 + 1e-3).contains(&zoom) && (diagram[3] / stage[3] - zoom).abs() < 1e-3, "and is the stage's size times one zoom: {diagram:?} in {stage:?}");
    let shown = bounds(&drawn_nodes(&fits));
    assert!(((shown[0] + shown[2] / 2.0) - (stage[0] + stage[2] / 2.0)).abs() <= 1.0 && ((shown[1] + shown[3] / 2.0) - (stage[1] + stage[3] / 2.0)).abs() <= 1.0, "with the nodes that came in centred in it: {shown:?} in {stage:?}");
    assert_eq!(fits.text("step-count"), "Step 1 of 3", "and the keys did nothing else");
}

#[test]
fn diagram2_the_keys_help_lists_the_pan_keys_and_the_recentre_key() {
    let mut h = Script::new();
    let t = h.t;
    h.push(json!({ "t": t, "type": "key", "name": "/", "cmd": true, "shift": true }));
    let help = h.tree(REVIEW);
    for command in ["Move the diagram's window left", "Move the diagram's window right", "Move the diagram's window up", "Move the diagram's window down", "Back to the step's focus in the diagram", "Make the code panel taller", "Make the code panel shorter", "Give the code panel its own height back"] {
        assert!(help.says(command), "{command} is in the keys help");
    }
}

#[test]
fn diagram2_wrapped_node_labels_sit_on_two_lines_in_a_taller_box_with_the_kind_and_the_glyph_on_the_first_row() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../.desk/proof/diagram2/wrapped.json");
    let run = Run { size: Some("1280x800"), env: &[("RUNDR_WALK_FILE", file)], ..Run::default() };
    let mut s = Script::new();
    to_the_last_step(&mut s);
    let tree = s.tree_run(WALK_FILE, &run);
    let has_label_2 = |id: &str| tree.elements().iter().any(|e| e["key"] == "label-2" && e["path"].as_str().is_some_and(|p| p.contains(&format!("/node-{id}/"))));
    let node = |id: &str| tree.rect(&format!("node-{id}"));
    // `crates/rundr-explain/src/gen/validate.rs` (40) and the other long labels have a second line; `dock.rs` has not.
    for id in ["window", "files", "layout-files", "herdr-app", "record"] {
        assert!(has_label_2(id), "{id} wraps");
    }
    assert!(!has_label_2("dock") && !has_label_2("edit") && !has_label_2("undock") && !has_label_2("layout"), "the short ones do not");
    let (one, two) = (node("dock"), node("window"));
    assert!(near(two[3] / one[3], 64.0 / 48.0), "a box of two lines is 64 high where one of one line is 48: {one:?} {two:?}");
    // The kind word and the glyph are on the first row of the box, over the label.
    for id in ["window", "dock"] {
        let (b, kind, glyph) = (node(id), tree.rect_in(&format!("node-{id}"), "kind"), tree.rect_in(&format!("node-{id}"), "glyph"));
        let label = tree.rect_in(&format!("node-{id}"), "label");
        assert!(kind[1] + kind[3] <= label[1] + 0.5 && glyph[1] + glyph[3] <= label[1] + 0.5 + 6.0, "{id}: kind {kind:?} glyph {glyph:?} over label {label:?}");
        assert!(kind[1] < b[1] + 14.0 && glyph[1] < b[1] + 14.0, "{id}: both are in the top row of {b:?}");
    }
    // Only a label that does not fit two lines is cut, and then the whole label is the tooltip; the others have none of their own.
    let tip = |id: &str| tree.with_key(&format!("node-{id}"))[0]["help"].as_str().map(str::to_owned);
    assert_eq!(tip("herdr-app").as_deref(), Some("herdr-app command line interface that does everything and then some more stuff"));
    assert!(tip("window").is_some_and(|t| t.starts_with("Remove deletes only untouched copies: ")), "a label that fits has its detail: {:?}", tip("window"));
    let ellipses: Vec<String> = tree.texts("label-2").into_iter().filter(|t| t.contains('\u{2026}')).collect();
    assert_eq!(ellipses.len(), 1, "one label is cut: {ellipses:?}");
}

// ---- the file tree beside the diff ---------------------------------------------------------------------------------------
//
// At 1000x640 (a test's usual window) the Change view is 724 points wide, under the 900 the tree needs, so it hides itself and every
// test above sees the diff alone; these run at 1280x800, where the view is about 1004 wide and the tree has its 280 (the side-panel width).

const WIDE: &str = "1280x800";
/// The tree's default width, which is the rail's and the notes column's (`layout::PANEL_W`).
const TREE_W: f64 = 280.0;

fn wide() -> Run<'static> {
    Run { size: Some(WIDE), ..Run::default() }
}

const T_PARSE: &str = "src/review/parse.rs";
const T_FOLD: &str = "src/review/fold.rs";
const T_LEGACY: &str = "src/review/legacy.rs";
const T_MOD: &str = "src/review/mod.rs";

impl Tree {
    /// The rows of the file tree that are drawn, top to bottom: each row's id (its path).
    fn tree_rows(&self) -> Vec<String> {
        let panel = self.rect("chg-tree");
        let mut rows: Vec<(f64, String)> = self
            .elements()
            .iter()
            .filter(|e| e["role"] == "treeitem" && e["path"].as_str().is_some_and(|p| p.contains("/change-tree/")))
            .filter(|e| e["rect"][1].as_f64().is_some_and(|y| y >= panel[1] - 0.5 && y < panel[1] + panel[3]))
            .map(|e| (e["rect"][1].as_f64().unwrap(), e["key"].as_str().unwrap_or_default().to_owned()))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|(_, k)| k).collect()
    }

    /// The rows of the tree that are the highlighted ones.
    fn tree_selected(&self) -> Vec<String> {
        self.elements().iter().filter(|e| e["role"] == "treeitem" && e["itemSelected"] == true && e["path"].as_str().is_some_and(|p| p.contains("/change-tree/"))).filter_map(|e| e["key"].as_str().map(str::to_owned)).collect()
    }

    /// Whether the tree has the keyboard.
    fn tree_has_keys(&self) -> bool {
        self.focused().is_some_and(|p| p.ends_with("/change-tree"))
    }

    /// The right edge of `key` inside the row `row` of the tree.
    fn right_in(&self, row: &str, key: &str) -> f64 {
        let r = self.rect_in(row, key);
        r[0] + r[2]
    }
}

#[test]
fn the_tree_lists_the_fixture_s_files_folders_first_with_their_status_letter_counts_and_the_folder_s_count() {
    let tree = Script::new().tree_run(REVIEW, &wide());
    // `src` holds only `review`, so the two are one row; the folder, then its files by name, then the file at the top level.
    assert_eq!(tree.tree_rows(), ["src/review", T_FOLD, T_LEGACY, T_PARSE, "Cargo.lock"]);
    assert_eq!(tree.text_in(T_PARSE, "tree-letter"), "M");
    assert_eq!(tree.text_in(T_FOLD, "tree-letter"), "R");
    assert_eq!(tree.text_in(T_LEGACY, "tree-letter"), "D");
    assert_eq!(tree.text_in("Cargo.lock", "tree-letter"), "M");
    // The counts are the diff's: `+4 −3` for the first file; the folder says how many changed files are beneath it.
    assert_eq!((tree.text_in(T_PARSE, "added"), tree.text_in(T_PARSE, "removed")), ("+4".to_owned(), "\u{2212}3".to_owned()));
    assert_eq!((tree.text_in(T_FOLD, "added"), tree.text_in(T_FOLD, "removed")), ("+2".to_owned(), "\u{2212}1".to_owned()));
    assert_eq!(tree.text_in("src/review", "badge"), "3");
    // A file outside the totals (deleted, a lock file) is dimmed: its name is fainter than a counted file's, and so are its counts.
    let ink = |row: &str| tree.with_key("label").into_iter().find(|e| e["path"].as_str().is_some_and(|p| common::within(p, row))).and_then(|e| e["color"].as_str().map(str::to_owned)).unwrap();
    assert_ne!(ink(T_LEGACY), ink(T_PARSE));
    assert_eq!(ink(T_LEGACY), ink("Cargo.lock"), "the same dimming for every file outside the totals");
    assert_eq!(tree.text_in("Cargo.lock", "tree-added"), "+1");
    // The rows are as tall as the diff's hunk rows and their icons the size the diff's file rows draw theirs.
    for row in tree.tree_rows() {
        assert_eq!(tree.rect(&row)[3], 28.0, "{row}");
    }
    let diff_icon = tree.rect_in("f0", "file-icon");
    assert_eq!(tree.rect_in(T_PARSE, "icon")[2..], diff_icon[2..], "the file-type icon is the diff's, at its size");
    // Status letters share one right edge, and so do the counts of the rows that have them, whatever the depth of the row.
    let letters: Vec<f64> = [T_PARSE, T_FOLD, T_LEGACY, "Cargo.lock"].iter().map(|r| tree.right_in(r, "tree-letter")).collect();
    assert!(letters.windows(2).all(|w| (w[0] - w[1]).abs() < 0.001), "{letters:?}");
    assert!((tree.right_in(T_PARSE, "changes") - tree.right_in(T_FOLD, "changes")).abs() < 0.001);
    // The tree sits right of the diff, one hairline apart, and starts below the same header.
    let (diff, panel) = (tree.rect("chg-diff"), tree.rect("chg-tree"));
    assert!((diff[0] + diff[2] - panel[0]).abs() < 0.001 && (panel[2] - TREE_W).abs() < 0.001, "{diff:?} {panel:?}");
    assert_eq!(tree.rect("chg-tree-body")[2], TREE_W - 1.0, "the hairline takes one of its 280");
    assert_eq!(diff[1], panel[1]);
}

#[test]
fn the_tree_follows_the_diff_the_cursor_moving_into_another_file_or_the_wheel_pinning_another_in_the_header() {
    let mut s = Script::new();
    assert_eq!(s.tree_run(REVIEW, &wide()).tree_selected(), [T_PARSE], "the cursor starts on the first file");
    assert_eq!(s.key("]").tree_run(REVIEW, &wide()).tree_selected(), [T_FOLD]);
    s.key("]");
    let lock = s.tree_run(REVIEW, &wide());
    assert_eq!((lock.cursor().as_str(), lock.tree_selected()), ("f2", vec!["Cargo.lock".to_owned()]));
    s.shifted("G");
    assert_eq!(s.tree_run(REVIEW, &wide()).tree_selected(), [T_LEGACY]);
    // The wheel moves the view and not the cursor: the file pinned in the sticky header is the one that is followed.
    let t = Script::new().t;
    let mut w = Script::new();
    w.push(json!({ "t": t, "type": "wheel", "key": "scroll", "dy": -900 })).wait(0.5);
    let wheeled = w.tree_run(REVIEW, &Run { size: Some("1280x420"), ..Run::default() });
    assert_eq!(wheeled.text("change-position"), "file 1 of 4", "the cursor stayed in the first file");
    assert_eq!(wheeled.texts_in("sticky-file", "name"), ["fold.rs"]);
    assert_eq!(wheeled.tree_selected(), [T_FOLD]);
}

#[test]
fn selecting_a_row_of_the_tree_moves_the_diff_s_cursor_to_that_file_s_header_unfolding_it_and_the_keys_move_the_row_only() {
    let mut s = Script::new();
    // Space then o: the tree has the keys, on the row it follows. j and k move its row and leave the diff where it was.
    s.key(" ").key("o");
    let inside = s.tree_run(REVIEW, &wide());
    assert!(inside.tree_has_keys());
    s.key("k");
    let moved = s.tree_run(REVIEW, &wide());
    assert_eq!((moved.cursor().as_str(), moved.tree_selected()), ("f0", vec![T_LEGACY.to_owned()]), "the row moved, the diff did not");
    s.key("k");
    assert_eq!(s.tree_run(REVIEW, &wide()).tree_selected(), [T_FOLD]);
    // Enter selects: the cursor is on the file's header, and the tree still has the keys.
    s.key("Enter");
    let jumped = s.tree_run(REVIEW, &wide());
    assert_eq!(jumped.cursor(), "f1");
    assert_eq!(jumped.text("change-position"), "file 2 of 4");
    assert!(jumped.tree_has_keys());
    // A folded file (the lock file) is unfolded by selecting it.
    assert_eq!(jumped.texts("folded"), ["collapsed", "collapsed"]);
    s.key("j").key("j").key("j").key("Enter");
    let lock = s.tree_run(REVIEW, &wide());
    assert_eq!((lock.cursor().as_str(), lock.tree_selected()), ("f2", vec!["Cargo.lock".to_owned()]));
    assert_eq!(lock.texts("folded"), ["collapsed"], "Cargo.lock is open now, legacy.rs is still collapsed");
    // Escape gives the keys back to the diff, where j is a move of the cursor again.
    s.key("Escape");
    assert!(!s.tree_run(REVIEW, &wide()).tree_has_keys());
    s.key("j");
    assert_eq!(s.tree_run(REVIEW, &wide()).cursor(), "f2.g0");
}

#[test]
fn h_and_l_close_and_open_a_folder_and_a_press_on_a_row_is_a_jump() {
    let mut s = Script::new();
    // h on a file goes to its folder, h again closes it: the folder's three files leave the tree; l opens it.
    s.key(" ").key("o").key("h").key("h");
    let closed = s.tree_run(REVIEW, &wide());
    assert_eq!(closed.tree_rows(), ["src/review", "Cargo.lock"]);
    assert_eq!(closed.cursor(), "f0", "closing a folder is not a jump");
    s.key("l");
    assert_eq!(s.tree_run(REVIEW, &wide()).tree_rows(), ["src/review", T_FOLD, T_LEGACY, T_PARSE, "Cargo.lock"]);
    // A press on a file selects it, as Enter does; the keys are the tree's now.
    let mut p = Script::new();
    p.tap(T_FOLD);
    let pressed = p.tree_run(REVIEW, &wide());
    assert_eq!(pressed.cursor(), "f1");
    assert!(pressed.tree_has_keys());
}

#[test]
fn space_t_hides_the_tree_and_shows_it_again_and_the_diff_takes_the_freed_width() {
    let shown = Script::new().tree_run(REVIEW, &wide());
    let mut s = Script::new();
    s.key(" ").key("t");
    let hidden = s.tree_run(REVIEW, &wide());
    assert!(!hidden.has("chg-tree") && !hidden.has("change-tree"));
    let freed = hidden.rect("chg-diff")[2] - shown.rect("chg-diff")[2];
    assert!((freed - shown.rect("chg-tree")[2]).abs() < 0.001, "the diff grew by the tree's {freed}");
    s.key(" ").key("t");
    let back = s.tree_run(REVIEW, &wide());
    assert_eq!(back.rect("chg-diff"), shown.rect("chg-diff"));
    assert_eq!(back.tree_rows(), shown.tree_rows());
    // The button in the header has a tooltip with the keys, and looks pressed while the tree is shown.
    let button = shown.with_key("change-tree-toggle");
    assert_eq!(button.len(), 1);
    assert!(button[0]["help"].as_str().is_some_and(|h| h.starts_with("File tree")), "{:?}", button[0]["help"]);
    assert_ne!(shown.fill_in("change-tree-toggle", "change-tree-toggle"), hidden.fill_in("change-tree-toggle", "change-tree-toggle"), "active while shown");
    // Pressing it does what the key does.
    let mut p = Script::new();
    p.tap("change-tree-toggle");
    assert!(!p.tree_run(REVIEW, &wide()).has("chg-tree"));
}

#[test]
fn space_o_moves_the_keys_into_the_tree_and_back_showing_a_hidden_tree_first() {
    let mut s = Script::new();
    s.key(" ").key("o");
    assert!(s.tree_run(REVIEW, &wide()).tree_has_keys());
    s.key(" ").key("o");
    assert!(!s.tree_run(REVIEW, &wide()).tree_has_keys(), "the same keys again give them back");
    // With the tree hidden it opens and takes the keys.
    let mut h = Script::new();
    h.key(" ").key("t").key(" ").key("o");
    let opened = h.tree_run(REVIEW, &wide());
    assert!(opened.has("chg-tree") && opened.tree_has_keys());
    // Tab is never taken by the tree: it moves the keyboard on.
    let mut t = Script::new();
    t.key(" ").key("o").key("Tab");
    assert!(!t.tree_run(REVIEW, &wide()).tree_has_keys());
    // And the diff's own keys still work from inside it: `]` goes to the next file.
    let mut d = Script::new();
    d.key(" ").key("o").key("]");
    let next = d.tree_run(REVIEW, &wide());
    assert_eq!((next.cursor().as_str(), next.tree_selected(), next.tree_has_keys()), ("f1", vec![T_FOLD.to_owned()], true));
}

#[test]
fn the_filter_narrows_the_tree_to_matching_paths_and_escape_clears_it() {
    let mut s = Script::new();
    s.key(" ").key("o").key("/").type_text("lock");
    let narrowed = s.tree_run(REVIEW, &wide());
    assert_eq!(narrowed.tree_rows(), ["Cargo.lock"]);
    assert_eq!(narrowed.text("change-tree-count"), "1 file");
    // Folders of the matches stay: a path in a folder keeps its folder.
    let mut f = Script::new();
    f.key(" ").key("o").key("/").type_text("fol");
    assert_eq!(f.tree_rows_after(), ["src/review", T_FOLD]);
    // Every word has to be in the path, case aside.
    let mut w = Script::new();
    w.key(" ").key("o").key("/").type_text("REVIEW pa");
    assert_eq!(w.tree_rows_after(), ["src/review", T_PARSE]);
    // Nothing matches: it says so.
    let mut n = Script::new();
    n.key(" ").key("o").key("/").type_text("zzz");
    let none = n.tree_run(REVIEW, &wide());
    assert!(none.tree_rows().is_empty() && none.says("No file matches") && none.text("change-tree-count") == "none");
    // Escape: the whole tree is back, the field is empty and the keys are the diff's.
    s.key("Escape");
    let cleared = s.tree_run(REVIEW, &wide());
    assert_eq!(cleared.tree_rows(), ["src/review", T_FOLD, T_LEGACY, T_PARSE, "Cargo.lock"]);
    assert_eq!(cleared.text("change-tree-count"), "");
    assert!(!cleared.tree_has_keys() && cleared.focused().is_none());
    // Enter in the field goes on to the matches: the tree has the keys, on its first row of them... and j then moves it.
    let mut e = Script::new();
    e.key(" ").key("o").key("/").type_text("rs").key("Enter");
    assert!(e.tree_run(REVIEW, &wide()).tree_has_keys());
}

impl Script {
    fn tree_rows_after(&self) -> Vec<String> {
        self.tree_run(REVIEW, &wide()).tree_rows()
    }
}

#[test]
fn the_all_scope_lists_every_file_at_the_head_keeps_the_marks_and_opens_a_file_the_change_does_not_touch() {
    let mut s = Script::new();
    s.tap("change-tree-scope/segment1");
    let all = s.tree_run(REVIEW, &wide());
    // The followed file's folders are open; the rest of the repository is in the tree around them.
    assert_eq!(all.tree_rows(), ["src", "src/review", T_FOLD, T_LEGACY, T_MOD, T_PARSE, "src/main.rs", "src/model.rs", "Cargo.lock", "README.md"]);
    assert_eq!(all.tree_selected(), [T_PARSE]);
    assert_eq!(all.text_in(T_PARSE, "tree-letter"), "M", "a changed file keeps its mark and counts");
    assert_eq!(all.text_in(T_PARSE, "added"), "+4");
    assert!(!all.with_key("tree-letter").iter().any(|e| e["path"].as_str().is_some_and(|p| common::within(p, T_MOD) || p.contains("/README.md/"))), "an unchanged file has none");
    let badges: Vec<(String, String)> = all.with_key("badge").iter().filter_map(|e| Some((e["path"].as_str()?.to_owned(), e["text"].as_str()?.to_owned()))).collect();
    assert!(badges.iter().any(|(p, t)| p.ends_with("/rows/src/badge") && t == "3") && badges.iter().any(|(p, t)| p.ends_with("/rows/#!src%2Freview/badge") && t == "3"), "folders count the changed files beneath them only: {badges:?}");
    // Selecting a file the change does not touch opens the whole file, as the file jump does.
    s.tap(T_MOD);
    let opened = s.tree_run(REVIEW, &wide());
    assert!(opened.text("change-position").starts_with(&format!("{T_MOD} \u{b7} line 1 of ")), "{}", opened.text("change-position"));
    assert_eq!(opened.tree_selected(), [T_MOD], "and the tree follows the open file");
    // A changed file leaves the buffer for its place in the diff.
    s.tap(T_FOLD);
    let back = s.tree_run(REVIEW, &wide());
    assert_eq!((back.cursor().as_str(), back.text("change-position")), ("f1", "file 2 of 4".to_owned()));
    // The switch goes back to the change's own files.
    s.tap("change-tree-scope/segment0");
    assert_eq!(s.tree_run(REVIEW, &wide()).tree_rows(), ["src/review", T_FOLD, T_LEGACY, T_PARSE, "Cargo.lock"]);
}

#[test]
fn a_file_gets_its_check_in_the_tree_only_when_it_is_viewed_never_from_the_dwell_or_from_the_tree_alone() {
    // Move in the diff to the second file: what lands in view is seen after the dwell (the thin mark in the diff), and the tree has no bar and no
    // check for it.
    let mut s = Script::new();
    let t = s.t;
    s.key("]").key("j").key("j");
    let in_fold = |tree: &Tree, key: &str| tree.with_key(key).iter().any(|e| e["path"].as_str().is_some_and(|p| common::within(p, T_FOLD)));
    let early = s.tree_run(REVIEW, &Run { size: Some(WIDE), at: Some(t + 0.5), ..Run::default() });
    assert!(!in_fold(&early, "tree-read") && !in_fold(&early, "tree-coverage"), "one measure per file in the tree: a check or nothing");
    let read = s.tree_run(REVIEW, &Run { size: Some(WIDE), at: Some(t + READ_BY + 0.7), ..Run::default() });
    assert!(!read.seen_rows().is_empty(), "the lines that landed in view are seen (a thin mark in the diff)");
    assert!(!in_fold(&read, "tree-read") && !in_fold(&read, "tree-coverage"), "seen is not viewed: no check, and no bar");
    // `M` views the file: now the check is there.
    let viewed = s.shifted("M").tree_run(REVIEW, &Run { size: Some(WIDE), at: Some(t + READ_BY + 1.5), ..Run::default() });
    assert!(in_fold(&viewed, "tree-read"), "the box, `M` or `m` on each hunk puts the check");
    // A press on the tree alone is a jump that the view does not count as movement: nothing is seen, however long it stays in view.
    let mut p = Script::new();
    p.tap(T_FOLD).wait(3.0);
    let pressed = p.tree_run(REVIEW, &wide());
    assert_eq!(pressed.cursor(), "f1");
    assert_eq!(pressed.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed");
    assert!(!pressed.has("tree-read"));
}

#[test]
fn a_file_with_notes_shows_their_count_in_the_tree() {
    let tree = Script::new().tree_run("change-notes", &Run { size: Some("1600x1000"), ..Run::default() });
    assert_eq!(tree.text_in(T_PARSE, "tree-notes-count"), "2");
    assert!(!tree.with_key("tree-notes-count").iter().any(|e| e["path"].as_str().is_some_and(|p| common::within(p, T_FOLD))));
}

#[test]
fn in_a_narrow_view_the_tree_hides_itself_and_the_diff_keeps_480_when_it_is_opened_by_hand() {
    // 1000 wide: the view is 724 wide, under 900.
    let narrow = Script::new().tree_run(REVIEW, &Run::default());
    assert!(!narrow.has("chg-tree"));
    assert!(narrow.rect("chg-diff")[2] >= 480.0, "{:?}", narrow.rect("chg-diff"));
    assert!(narrow.has("change-tree-toggle"), "the button is there to open it");
    // Opened by hand it takes what the diff can spare, which leaves the diff its 480.
    let mut s = Script::new();
    s.key(" ").key("t");
    let opened = s.tree_run(REVIEW, &Run::default());
    assert!(opened.has("chg-tree"));
    let (diff, panel) = (opened.rect("chg-diff"), opened.rect("chg-tree"));
    assert!((diff[2] - 480.0).abs() < 0.001 && panel[2] >= 200.0 && panel[2] <= TREE_W, "{diff:?} {panel:?}");
    // 1600 wide: the tree is back by itself, at its width.
    let big = Script::new().tree_run(REVIEW, &Run { size: Some("1600x1000"), ..Run::default() });
    assert_eq!(big.rect("chg-tree")[2], TREE_W);
    // The walkthrough player has no tree.
    let mut p = Script::new();
    p.key("1");
    assert!(!p.tree_run(STEPS, &wide()).has("chg-tree"));
}

#[test]
fn with_the_steps_rail_the_three_panels_share_the_view_and_the_code_keeps_720() {
    // 1600 x 1000: the card is 1324 wide, the window is over 1440, so the tree shows by itself beside the rail and the code keeps 720.
    let tree = Script::new().tree_run(STEPS, &Run { size: Some("1600x1000"), ..Run::default() });
    let (rail, diff, panel) = (tree.rect("rail"), tree.rect("chg-diff"), tree.rect("chg-tree"));
    assert!(rail[0] < diff[0] && diff[0] < panel[0], "rail, diff, tree from left to right: {rail:?} {diff:?} {panel:?}");
    assert!(diff[2] >= 720.0 - 0.001, "{diff:?}");
    assert!((200.0..=TREE_W).contains(&panel[2]), "the tree gave up width for the diff: {panel:?}");
    assert_eq!(tree.rect("chg-diff")[1], tree.rect("chg-tree")[1] + tree.rect("step-strip")[3], "the strip is above the diff only");
    // Both side panels end at the card's bottom edge.
    assert_eq!(rail[1] + rail[3], panel[1] + panel[3]);
}

#[test]
fn under_1440_pt_of_window_the_tree_starts_hidden_beside_the_rail_and_space_t_shows_it_with_the_rail_folded_and_the_choice_is_kept() {
    // 1280 x 800: nobody said anything and the window is under 1440: the rail has the room, the tree is a press away, and the code is wide.
    let auto = Script::new().tree_run(STEPS, &wide());
    assert!(auto.has("rail") && !auto.has("chg-tree") && !auto.has("step-rail-button"), "the rail, and no tree");
    assert!(auto.rect("chg-diff")[2] >= 720.0, "{:?}", auto.rect("chg-diff"));
    // `space t` shows it, and the rail folds into its dropdown instead of both squeezing the code: the diff column keeps its 720.
    let mut s = Script::new();
    s.key(" ").key("t");
    let shown = s.tree_run(STEPS, &wide());
    assert!(shown.has("chg-tree") && shown.has("step-rail-button") && !shown.has("rail"), "the tree, and the steps as the strip's dropdown");
    assert!(shown.rect("chg-diff")[2] >= 720.0, "{:?}", shown.rect("chg-diff"));
    // The choice is the person's: `space t` again hides it and the rail comes back.
    let hidden = s.key(" ").key("t").tree_run(STEPS, &wide());
    assert!(hidden.has("rail") && !hidden.has("chg-tree"));
    // A window of 1440 or more shows the tree by default, with the rail beside it where the code keeps 720 and as the dropdown where it would not.
    let large = Script::new().tree_run(STEPS, &Run { size: Some("1700x900"), ..Run::default() });
    assert!(large.has("rail") && large.has("chg-tree") && large.rect("chg-diff")[2] >= 720.0, "{:?}", large.rect("chg-diff"));
    let edge = Script::new().tree_run(STEPS, &Run { size: Some("1440x900"), ..Run::default() });
    assert!(edge.has("chg-tree") && edge.has("step-rail-button") && edge.rect("chg-diff")[2] >= 720.0, "at 1440 the tree is there and the rail is the dropdown");
    let under = Script::new().tree_run(STEPS, &Run { size: Some("1439x900"), ..Run::default() });
    assert!(under.has("rail") && !under.has("chg-tree"), "at 1439 it is not");
}

#[test]
fn dragging_the_hairline_resizes_the_tree_between_200_and_420() {
    let run = |dx: i32| {
        let mut s = Script::new();
        let t = s.t;
        s.push(json!({ "t": t, "type": "drag", "key": "chg-tree-resize", "dx": dx, "dy": 0, "dur": 0.3 })).wait(0.5);
        s.tree_run(REVIEW, &Run { size: Some("1600x1000"), ..Run::default() })
    };
    let wider = run(-60);
    assert!((wider.rect("chg-tree")[2] - (TREE_W + 60.0)).abs() < 1.0, "{:?}", wider.rect("chg-tree"));
    assert_eq!(run(-2000).rect("chg-tree")[2], 420.0, "no wider than 420");
    assert_eq!(run(2000).rect("chg-tree")[2], 200.0, "no narrower than 200");
}

#[test]
fn the_diff_keeps_its_one_grid_with_the_tree_beside_it() {
    let first = Script::new().tree_run(REVIEW, &wide());
    assert!(first.has("chg-tree"));
    assert_one_grid(&first, "f0", "f0.g0", "f0.h0", "f0.h0.l0", "f0.h0.l3");
}

#[test]
fn the_keys_help_lists_the_tree_s_keys() {
    let mut h = Script::new();
    let t = h.t;
    h.push(json!({ "t": t, "type": "key", "name": "/", "cmd": true, "shift": true }));
    let help = h.tree(REVIEW);
    assert!(help.says("Show or hide the file tree"), "space t");
    assert!(help.says("Move the keys into the file tree and back"), "space o");
    assert!(help.says("Escape gives the keys back"));
}

// ---- the model that makes walkthroughs: what the card says before a run, and why, whole, after a failure ----------------------------

/// The whole reason of a failure card with its Details open: the first line, then the rest.
fn whole_reason(t: &Tree) -> String {
    format!("{}\n{}", t.text("generate-failure-reason"), t.text("generate-failure-details"))
}

#[test]
fn the_failure_card_keeps_the_whole_reason_with_try_again_and_choose_model_and_the_plan_card_says_what_will_be_used() {
    let mut open = Script::new();
    open.tap("generate-failure-details-toggle");
    let failed = open.tree_run("change-auth-failed", &Run { size: Some("1280x800"), ..Run::default() });
    let reason = whole_reason(&failed);
    assert_eq!(failed.text("generate-failure-reason"), "Neither omp nor claude can be used.", "the card's first line is the reason; the rest is behind Details");
    assert!(!Script::new().tree_run("change-auth-failed", &Run { size: Some("1280x800"), ..Run::default() }).has("generate-failure-details"), "shut until it is pressed");
    for needle in [
        "Neither omp nor claude can be used.",
        "omp \u{b7} anthropic/claude-opus-5-5: omp has no OAuth login for provider anthropic in the agent directory",
        "claude \u{b7} Anthropic \u{b7} its default model: claude is logged in through \"api_key\"",
        "Run `omp login anthropic`",
        "or run `claude login`",
    ] {
        assert!(reason.contains(needle), "{needle:?} is missing from: {reason}");
    }
    assert!(failed.has("change-try-again") && failed.has("change-choose-model") && !failed.has("change-generate"), "two buttons, and not the first card's");
    // The card before any run says what will be used, from the same choice the run makes.
    let plan = Script::new().tree_run("change-plan", &Run { size: Some("1280x800"), ..Run::default() });
    assert_eq!(plan.text("walk-plan-label"), "Auto: omp \u{b7} anthropic/claude-sonnet-5-5");
    assert!(plan.has("change-generate") && !plan.has("generate-failure-reason") && !plan.has("change-try-again"));
}

#[test]
fn a_run_with_no_cli_leaves_the_card_with_the_whole_reason_and_two_buttons_that_press_and_keep_it_so() {
    // A real worktree; an empty folder is the generator's whole PATH and HOME: neither CLI is there, whatever this machine has.
    let g = Git::new("gen-card", false);
    let empty = g.root.join("no-cli");
    std::fs::create_dir_all(&empty).unwrap();
    let (repo, dir) = (g.wt.to_str().unwrap().to_owned(), empty.to_str().unwrap().to_owned());
    let run = |script: &Script| script.tree_run("change-git", &Run { home: Some(&g.home), size: Some("1280x800"), env: &[("RUNDR_CHANGE_REPO", &repo), ("RUNDR_TEST_CLAUDE_DIR", &dir)], ..Run::default() });
    let mut once = Script::new();
    once.tap("change-generate").wait(3.0).tap("generate-failure-details-toggle");
    let failed = run(&once);
    let reason = whole_reason(&failed);
    for needle in ["Neither omp nor claude can be used.", "omp \u{b7} your default model: `omp` is not on PATH", "claude \u{b7} Anthropic \u{b7} its default model: `claude` is not on PATH", "Install oh-my-pi so that `omp` is on PATH"] {
        assert!(reason.contains(needle), "{needle:?} is missing from: {reason}");
    }
    assert!(failed.has("change-try-again") && failed.has("change-choose-model") && !failed.has("change-generate"), "the two buttons of the failure card");
    assert!(says(&failed, "Neither omp nor claude is on PATH"), "and the toast, which is only a line of it");
    // Pressing "Try again" is the same command as the first press: it runs again, fails the same way, and leaves the same card (a press that did
    // nothing would leave it too, so the run itself is shown by `try_again_starts_the_run_again…` in the crate's own tests, over a CLI that works by then).
    let mut twice = Script::new();
    twice.tap("change-generate").wait(3.0).tap("change-try-again").wait(3.0).tap("generate-failure-details-toggle");
    let again = run(&twice);
    assert_eq!(whole_reason(&again), reason);
    assert!(again.has("change-try-again") && again.has("change-choose-model") && !again.has("change-generating-card"));
}

// ---- the walkthrough player's layout: the code first, and a boundary that follows the pointer ---------------------------------------

/// A code row, and a line of the caption.
const ROW: f64 = 20.0;
const CAPTION_LINE: f64 = 26.0;

/// The player's column from the tree, top to bottom: the strip, the stage, the caption band, the transport bar and the code panel.
struct Column {
    main: [f64; 4],
    strip: [f64; 4],
    stage: [f64; 4],
    band: [f64; 4],
    transport: [f64; 4],
    code: [f64; 4],
}

fn column(t: &Tree) -> Column {
    Column { main: t.rect("walk-main"), strip: t.rect("step-strip"), stage: t.rect("walk-stage"), band: t.rect("walk-narration"), transport: t.rect("walk-transport-bar"), code: t.rect("walk-code") }
}

/// The parts are one under the other and fill the column to the point, whatever the window, and none is under its least; the caption band is a rule, its
/// padding and whole lines (of which the text is shown whole when it has four or fewer and four of it when it has more), and in `auto`, where the layout is not
/// squeezed by a drag, it may grow by up to two lines' worth of room when the stage is full (the viewport stays whole lines, centred in it); what is still left
/// is shared above the stage (`walk-lead`) and under the panel (`walk-trail`), equally, so the content is centred under the strip.
fn assert_column_is_whole(t: &Tree, step: usize, what: &str, auto: bool) {
    let c = column(t);
    let bottom = |r: [f64; 4]| r[1] + r[3];
    let room = |key: &str| rect_of(t, key).map_or(0.0, |r| r[3]);
    let (lead, trail) = (room("walk-lead"), room("walk-trail"));
    assert_eq!(c.strip[1], c.main[1], "{what}: the strip is the column's first row");
    assert_eq!([bottom(c.strip) + lead, bottom(c.stage), bottom(c.band), bottom(c.transport)], [c.stage[1], c.band[1], c.transport[1], c.code[1]], "{what}: one under the other");
    assert_eq!(bottom(c.code) + trail, bottom(c.main), "{what}: the code panel ends the column, but for what is left under it");
    assert!(auto || (lead == 0.0 && trail == 0.0), "{what}: a drag is never centred: {lead} {trail}");
    assert!(lead == trail || (lead - trail).abs() <= 1.0, "{what}: what is left is shared equally above and under: {lead} {trail}");
    assert!(c.stage[3] >= 120.0 && c.code[3] >= 96.0, "{what}: the least of each: stage {} code {}", c.stage[3], c.code[3]);
    let (text, view) = (t.rect("narration"), t.rect(&format!("walk-words-{step}")));
    let lines = view[3] / CAPTION_LINE;
    assert!(lines.fract() == 0.0 && (1.0..=4.0).contains(&lines), "{what}: the viewport is whole lines, one to four: {} high", view[3]);
    let spare = c.band[3] - (lines * CAPTION_LINE + 25.0);
    assert!((0.0..=2.0 * CAPTION_LINE).contains(&spare) && (auto || spare == 0.0), "{what}: the band is its rule, padding and lines, and in auto up to two lines' worth more: {} high for {lines} lines", c.band[3]);
    assert!((text[3] / CAPTION_LINE).fract() == 0.0, "{what}: the text is whole lines: {}", text[3]);
    if auto {
        assert_eq!(text[3].min(4.0 * CAPTION_LINE), view[3], "{what}: the band shows what the narration needs, up to four lines");
    } else {
        assert!(view[3] <= text[3].min(4.0 * CAPTION_LINE), "{what}: never more than it needs");
    }
}

/// The player at 1280 wide, 837 tall: the 800 it was drawn at and the 37 points the header's second row (28) and the strip's Read | Play control (9) take, so
/// the column has the height every number below was worked out for.
fn at_1280(home: Option<&std::path::Path>) -> Run<'_> {
    Run { size: Some("1280x837"), home, ..Run::default() }
}

#[test]
fn walk_layout_at_1280_by_800_the_code_is_the_main_area_and_the_caption_has_every_line_whole() {
    let t = Script::new().tree_run(WALK, &at_1280(None));
    assert_column_is_whole(&t, 0, "change-walk", true);
    let c = column(&t);
    assert!(c.stage[3] <= (0.6 * c.main[3]).floor() && c.band[3] < c.stage[3], "the stage takes what the short excerpt leaves, up to 60 % of the column: {:?}", [c.stage[3], c.band[3], c.code[3]]);
    assert!(c.code[3] >= 36.0 + 2.0 * ROW, "and the panel still holds the excerpt whole (the head and its two rows): {}", c.code[3]);
    // The panel's rows: the viewport under its head holds the excerpt's two rows (the rest of it, if any, is the panel's own background).
    let rows = t.rect("walk-code-0")[3] / ROW;
    assert!(rows >= 2.0, "{rows} rows of room");
    assert_eq!(t.rect("walk-code-0")[1] + t.rect("walk-code-0")[3], c.code[1] + c.code[3], "the scroller reaches the panel's bottom edge, so the background under the last row is the panel's");
    // The stage is not left small under a hall of empty code panel: the excerpt is two lines, so the stage has the room.
    assert!(c.stage[3] > 150.0 && c.stage[3] > c.code[3], "the excerpt is two lines: the panel is not a hall under a small diagram, the stage has the room: {}", c.stage[3]);
}

#[test]
fn walk_layout_a_long_narration_shows_four_whole_lines_and_scrolls_the_rest_and_every_step_and_window_is_whole() {
    // The real walkthrough of nudge: the last step's narration is six lines at 1280 wide.
    let mut last = Script::new();
    to_the_last_step(&mut last);
    let long = last.tree_run(WALK_FILE, &big("1280x800"));
    assert_column_is_whole(&long, 5, "the real file at 1280x800", true);
    assert!(long.rect("narration")[3] > 4.0 * CAPTION_LINE, "the narration has more than four lines: {}", long.rect("narration")[3]);
    assert_eq!(column(&long).band[3], 4.0 * CAPTION_LINE + 25.0, "and the band keeps four");
    // The window sizes in between, and a step with another excerpt and another caption, every time.
    for size in ["800x600", "1000x640", "1280x800", "1280x1200"] {
        for steps in [0, 3, 5] {
            let mut s = Script::new();
            for _ in 0..steps {
                s.key("l");
            }
            s.wait(1.0);
            assert_column_is_whole(&s.tree_run(WALK_FILE, &big(size)), steps, &format!("the real file, step {steps}, {size}"), true);
            assert_column_is_whole(&s.tree_run(WALK, &Run { size: Some(size), ..Run::default() }), steps.min(2), &format!("the fixture, step {steps}, {size}"), true);
        }
    }
}

/// A pointer script: down at (`x`, `from`), then a move to each of `to` (y values) 0.3 s apart from `t0`; with an up after the last when `up`.
fn pointer(x: f64, from: f64, to: &[f64], t0: f64, up: bool) -> Vec<Value> {
    let mut ev = vec![json!({ "t": t0, "type": "down", "x": x, "y": from })];
    for (i, y) in to.iter().enumerate() {
        ev.push(json!({ "t": t0 + 0.3 * (i + 1) as f64, "type": "move", "x": x, "y": y }));
    }
    if up {
        ev.push(json!({ "t": t0 + 0.3 * (to.len() + 1) as f64, "type": "up", "x": x, "y": to.last().copied().unwrap_or(from) }));
    }
    ev
}

/// Where a press on the handle lands: its x, and the y of the boundary it is centred on.
fn handle_of(t: &Tree) -> (f64, f64) {
    let h = t.rect("walk-code-resize");
    (h[0] + h[2] / 2.0, h[1] + 3.5)
}

/// The scene after the script `prefix` and then `events`, at `at`.
fn after(prefix: &Script, events: &[Value], at: f64) -> Tree {
    let mut s = Script { events: prefix.events.clone(), t: prefix.t };
    s.events.extend(events.iter().cloned());
    s.tree_run(WALK, &Run { at: Some(at), ..at_1280(None) })
}

/// Five presses of `-` (three rows each): the panel is at its least, 96 points.
fn least_panel() -> Script {
    let mut s = Script::new();
    for _ in 0..5 {
        s.key("-");
    }
    s.wait(0.3);
    s
}

#[test]
fn walk_layout_dragging_the_handle_up_200_grows_the_code_200_and_the_pointer_stays_on_the_boundary() {
    let prefix = least_panel();
    let rest = prefix.tree_run(WALK, &at_1280(None));
    let c0 = column(&rest);
    assert_eq!(c0.code[3], 96.0, "at its least");
    let (x, y0) = handle_of(&rest);
    let h = rest.rect("walk-code-resize");
    assert_eq!((h[2], h[3]), (c0.main[2], 7.0), "a 7 point strip, the column's width");
    assert!(near(h[1] + 3.5, c0.code[1]), "centred on the boundary: {h:?} over {:?}", c0.code);
    // Its line shows while the pointer is over it and not otherwise.
    assert_eq!(rest.with_key("walk-code-line")[0]["opacity"].as_f64(), Some(0.0), "hidden at rest");
    let hovered = after(&prefix, &[json!({ "t": prefix.t + 0.2, "type": "move", "x": x, "y": y0 })], prefix.t + 0.6);
    assert_eq!(hovered.with_key("walk-code-line")[0]["opacity"].as_f64(), Some(1.0), "shown under the pointer");
    // The pointer presses it and goes up by 50, 120 and 200 points; the picture is read at each of the three.
    let t0 = prefix.t + 0.2;
    let events = pointer(x, y0, &[y0 - 50.0, y0 - 120.0, y0 - 200.0], t0, false);
    for (i, dy) in [-50.0, -120.0, -200.0].into_iter().enumerate() {
        let t = after(&prefix, &events, t0 + 0.3 * (i + 1) as f64 + 0.15);
        let (c, h) = (column(&t), t.rect("walk-code-resize"));
        assert!((c.code[3] - (c0.code[3] - dy)).abs() <= 1.0, "the panel grew by {}: {} from {}", -dy, c.code[3], c0.code[3]);
        assert!(((y0 + dy) - (h[1] + 3.5)).abs() <= 1.0, "the boundary is under the pointer: {} points off at {dy}", (y0 + dy) - (h[1] + 3.5));
        assert_column_is_whole(&t, 0, &format!("{dy} up"), true);
    }
    // The drag ends: the panel stays where it was left, and a later move of the pointer does not take it.
    let mut s = Script { events: prefix.events.clone(), t: prefix.t };
    s.events.extend(pointer(x, y0, &[y0 - 200.0], t0, true));
    s.events.push(json!({ "t": t0 + 1.0, "type": "move", "x": x, "y": y0 - 20.0 }));
    let t = s.tree_run(WALK, &Run { at: Some(t0 + 1.3), ..at_1280(None) });
    assert!((column(&t).code[3] - 296.0).abs() <= 1.0, "{}", column(&t).code[3]);
}

#[test]
fn walk_layout_dragging_far_past_either_limit_holds_it_and_coming_back_tracks_the_pointer_at_once() {
    let prefix = Script::new();
    let rest = prefix.tree_run(WALK, &at_1280(None));
    let (x, y0) = handle_of(&rest);
    let (c0, main) = (column(&rest), rest.rect("walk-main")[3]);
    assert_eq!(c0.code[3], 96.0, "auto: the excerpt is two lines, so the panel is its least and the stage and the caption took the rest");
    // Up 400 (past the most), down 300 (past the least), then up 60 from the press: three places the same pointer can be.
    let t0 = prefix.t + 0.2;
    let events = pointer(x, y0, &[y0 - 400.0, y0 + 300.0, y0 - 60.0], t0, false);
    let up = column(&after(&prefix, &events, t0 + 0.3 + 0.15));
    let most = main - 37.0 - 44.0 - 51.0 - 120.0;
    assert_eq!(up.code[3], most, "held where the stage keeps its 120 and the caption a line");
    assert_eq!(up.stage[3], 120.0);
    assert_eq!(up.band[3], 26.0 + 25.0, "the caption gave lines up, whole ones, before the stage gave points");
    let down = column(&after(&prefix, &events, t0 + 0.6 + 0.15));
    assert_eq!(down.code[3], 96.0, "and the least");
    let back = after(&prefix, &events, t0 + 0.9 + 0.15);
    assert!((column(&back).code[3] - (c0.code[3] + 60.0)).abs() <= 1.0, "up 60 from the press, whatever the pointer did on the way: {} from {}", column(&back).code[3], c0.code[3]);
    let h = back.rect("walk-code-resize");
    assert!(((y0 - 60.0) - (h[1] + 3.5)).abs() <= 1.0, "the boundary is under the pointer at once: {h:?}");
    assert_column_is_whole(&back, 0, "back from the limits", false);
}

#[test]
fn walk_layout_a_double_press_on_the_handle_gives_the_panel_back_to_auto() {
    let mut s = Script::new();
    s.key("=").key("=").wait(0.3);
    assert_eq!(column(&s.tree_run(WALK, &at_1280(None))).code[3], 216.0, "two presses of = made it a share");
    let t = s.t;
    s.push(json!({ "t": t, "type": "double-click", "key": "walk-code-resize" })).wait(0.6);
    assert_eq!(column(&s.tree_run(WALK, &at_1280(None))).code[3], 96.0, "auto again");
    // One press is not enough: it only starts a drag that goes nowhere.
    let mut one = Script::new();
    one.key("=").key("=").wait(0.3);
    let t = one.t;
    one.push(json!({ "t": t, "type": "tap", "key": "walk-code-resize" })).wait(0.6);
    assert_eq!(column(&one.tree_run(WALK, &at_1280(None))).code[3], 216.0, "a single press keeps the share");
}

#[test]
fn walk_layout_equals_and_minus_change_the_panel_by_three_rows_and_backslash_gives_it_back_to_auto() {
    let auto = column(&Script::new().tree_run(WALK, &at_1280(None)));
    assert_eq!(auto.code[3], 96.0);
    let mut s = Script::new();
    s.key("=").wait(0.3);
    assert_eq!(column(&s.tree_run(WALK, &at_1280(None))).code[3], 156.0, "three rows of 20 more");
    // Held at the most (the stage keeps its 120 and the caption a line): the second press has 12 points to go, and the third none.
    s.key("=").key("=").key("=").key("=").key("=").key("=").wait(0.3);
    let most = auto.main[3] - 37.0 - 44.0 - 51.0 - 120.0;
    assert_eq!(column(&s.tree_run(WALK, &at_1280(None))).code[3], most);
    s.key("-").key("-").wait(0.3);
    assert_eq!(column(&s.tree_run(WALK, &at_1280(None))).code[3], most - 120.0, "and three rows less each");
    // `\` is auto again.
    s.key("\\").wait(0.3);
    assert_eq!(column(&s.tree_run(WALK, &at_1280(None))).code[3], 96.0);
    // They are the player's keys: in Review they do nothing, and `\` has not changed what the player shows after them.
    let mut r = Script::new();
    r.key("2").key("=").key("=").key("1").wait(0.5);
    assert_eq!(column(&r.tree_run(WALK, &at_1280(None))).code[3], 96.0);
}

#[test]
fn walk_layout_a_manual_share_stays_a_share_across_steps_and_the_auto_layout_runs_again_for_each_step() {
    let mut s = Script::new();
    s.key("=").key("=").key("=").wait(0.3);
    let first = column(&s.tree_run(WALK, &at_1280(None)));
    assert_eq!(first.code[3], 276.0);
    for _ in 0..2 {
        s.key("l").wait(1.0);
        let c = column(&s.tree_run(WALK, &at_1280(None)));
        assert_eq!(c.code[3], 276.0, "the same panel at every step");
        assert_eq!(c.stage[3] + c.band[3], first.stage[3] + first.band[3], "and the stage and the caption share what it leaves");
    }
    // Auto: a step with another caption moves the parts by what its lines need and nothing else: the stage is the diagram's, the same at every
    // step, and the code panel takes what the caption leaves.
    let steps: Vec<Column> = (0..3)
        .map(|n| {
            let mut s = Script::new();
            for _ in 0..n {
                s.key("l");
            }
            column(&s.wait(1.0).tree_run(WALK, &at_1280(None)))
        })
        .collect();
    for c in &steps {
        assert_eq!(c.main[3], steps[0].main[3]);
        // A step with another caption (its lines) and another excerpt (its rows) moves the parts by what it needs: the panel is its rows, the band its lines,
        // and the stage takes the rest, so the column is the same height, filled to the point.
        assert!(c.stage[3] >= 120.0 && c.code[3] >= 96.0);
        assert!(c.code[3] + c.band[3] + c.stage[3] <= c.main[3] - 37.0 - 44.0 + 0.5, "{:?}", [c.stage[3], c.band[3], c.code[3]]);
    }
}

#[test]
fn walk_layout_the_stage_scrolls_over_a_diagram_that_no_longer_fits_when_the_code_is_made_large() {
    let run = Run { size: Some("1600x900"), ..Run::default() };
    // At 1600 x 900 the fixture's diagram fits its stage (see the pan tests): no viewport.
    let fits = Script::new().tree_run(WALK, &run);
    assert!(!fits.has("walk-pan"));
    // A panel made as large as it goes leaves the stage its 120 points, which is less than the drawing needs: a scroll viewport then, and the
    // keys never refuse.
    let mut s = Script::new();
    for _ in 0..12 {
        s.key("=");
    }
    s.wait(0.5);
    let squeezed = s.tree_run(WALK, &run);
    assert_eq!(column(&squeezed).stage[3], 120.0);
    assert!(squeezed.has("walk-pan"), "the stage scrolls");
    assert!(squeezed.rect("diagram")[3] > 120.0, "over a drawing taller than it: {:?}", squeezed.rect("diagram"));
    assert_column_is_whole(&squeezed, 0, "squeezed", false);
}

// ---- Review tab: diff options (hide whitespace changes, wrap lines), file ticks, changed since you viewed it -----------------------------
// The fixture is `app/src/change/fixture_ws.rs`: `src/render.rs` (a reindented block with a real change and a blank line, a hunk of whitespace
// only, one 300-character line), `src/layout.rs` (a reindentation only) and `src/table.rs` (one real hunk): 22 changed lines, 17 of them whitespace.

const SPACES: &str = "change-spaces";
const SPACES_HIDDEN: &str = "change-spaces-hidden";
const WRAP: &str = "change-wrap";
const TICKS: &str = "change-ticks";

/// A dwell no test waits out, in a 1280x800 window: only what a key marks counts.
fn no_dwell() -> Run<'static> {
    Run { size: Some(WIDE), dwell_ms: Some("600000"), ..Run::default() }
}


impl Tree {
    /// The label of the box on file `f`'s header (`Mark file as viewed`, or `Viewed. Press to read it again` once it is ticked), none for a file that
    /// has no box.
    fn tick(&self, f: usize) -> Option<String> {
        self.with_key("tick").into_iter().find(|e| e["path"].as_str().is_some_and(|p| p.contains(&format!("/f{f}/")))).and_then(|e| e["label"].as_str().map(str::to_owned))
    }

    fn ticked(&self, f: usize) -> bool {
        self.tick(f).is_some_and(|label| label.starts_with("Viewed"))
    }

    /// The header's count of the files that were viewed.
    fn viewed(&self) -> String {
        self.text("change-files-viewed")
    }

    /// The help text of the element `key` in row `row`.
    fn help_in(&self, row: &str, key: &str) -> String {
        let found: Vec<&Value> = self.with_key(key).into_iter().filter(|e| e["path"].as_str().is_some_and(|p| common::within(p, row))).collect();
        assert_eq!(found.len(), 1, "{row}/{key}: {} elements", found.len());
        found[0]["help"].as_str().unwrap_or_default().to_owned()
    }
}

#[test]
fn space_w_hides_whitespace_changes_a_pair_is_one_plain_row_a_whitespace_only_hunk_is_one_bar_and_the_header_says_what_is_not_counted() {
    let shown = Script::new().tree_run(SPACES, &no_dwell());
    assert_eq!(shown.figure(), "0 of 22 lines seen \u{b7} 0 of 5 hunks viewed");
    for row in ["f0.h0.l2", "f0.h0.l5", "f0.h0.l6", "f0.h1"] {
        assert!(shown.has(row), "{row}: every line is a row while whitespace changes are shown");
    }
    let mut s = Script::new();
    s.key(" ").key("w");
    let hidden = s.tree_run(SPACES, &no_dwell());
    assert_eq!(hidden.figure(), "0 of 5 lines seen \u{b7} 0 of 3 hunks viewed \u{b7} 17 whitespace-only not counted");
    // The four removed lines of the reindented block are drawn with their added twins, which are rows of their own as plain as an unchanged line.
    for gone in ["f0.h0.l2", "f0.h0.l3", "f0.h0.l4", "f0.h0.l5"] {
        assert!(!hidden.has(gone), "{gone} has no row");
    }
    for kept in ["f0.h0.l6", "f0.h0.l9", "f0.h0.l11", "f0.h0.l12", "f0.h0.l14"] {
        assert!(hidden.has(kept), "{kept}");
    }
    assert_eq!(hidden.fill_in("f0.h0.l6", "f0.h0.l6"), hidden.fill_in("f0.h0.l0", "f0.h0.l0"), "no tint: the row is filled as an unchanged line is");
    assert_ne!(hidden.fill_in("f0.h0.l12", "f0.h0.l12"), hidden.fill_in("f0.h0.l0", "f0.h0.l0"), "a real change keeps its tint");
    assert_eq!(hidden.fill_in("f0.h0.l6", "bar"), "#00000000", "and has no change bar");
    assert!(hidden.has_in("f0.h0.l6", "quiet-mark") && hidden.has_in("f0.h0.l14", "quiet-mark"), "a faint mark in column A: a pair's row and an added blank line");
    assert_eq!(hidden.help_in("f0.h0.l6", "mark"), "whitespace only");
    assert!(!hidden.has_in("f0.h0.l12", "quiet-mark"));
    // The pair's row has both numbers: the removed line's old one and the added line's new one.
    let number = |side: &str| -> Vec<String> {
        hidden.elements().iter().filter(|e| e["role"] == "text" && e["path"].as_str().is_some_and(|p| p.contains(&format!("/f0.h0.l6/gutter/{side}/")))).filter_map(|e| e["text"].as_str().map(str::to_owned)).collect()
    };
    assert_eq!((number("no"), number("nn")), (vec!["12".to_owned()], vec!["12".to_owned()]));
    // The hunk that is whitespace only from end to end is one bar, where its header and lines were; it is not a hunk to read.
    assert!(hidden.has("f0.h1.ws") && !hidden.has("f0.h1") && !hidden.has("f0.h1.l0"));
    assert_eq!(hidden.text_in("f0.h1.ws", "bar-text"), "whitespace only \u{b7} 4 lines");
    // The file's figures are the real ones, and its tooltip says that whitespace is hidden.
    assert_eq!((hidden.text_in("f0", "adds"), hidden.text_in("f0", "dels")), ("+10".to_owned(), "\u{2212}7".to_owned()));
    assert!(hidden.help_in("f0", "delta").contains("(whitespace hidden)"), "{}", hidden.help_in("f0", "delta"));
    // The bar opens like the bar of unmodified lines: a press, and the hunk is there with its header, its pairs still single rows.
    let mut o = Script::new();
    // The bar is as wide as the longest line of the change (the 300-character one): its words are what is pressed.
    o.key(" ").key("w").tap("f0.h1.ws/inner/cell/bar-text");
    let open = o.tree_run(SPACES, &no_dwell());
    assert!(open.has("f0.h1") && !open.has("f0.h1.ws") && open.has("f0.h1.l4") && !open.has("f0.h1.l2"));
    assert_eq!(open.cursor(), "f0.h1", "the cursor is on the header that took the bar's place");
    // Again: they are shown, and what was opened is not remembered.
    let mut back = Script::new();
    back.key(" ").key("w").tap("f0.h1.ws/inner/cell/bar-text").key(" ").key("w");
    let again = back.tree_run(SPACES, &no_dwell());
    assert_eq!(again.figure(), shown.figure());
    assert!(again.has("f0.h1.l2") && again.has("f0.h0.l3"));
}

#[test]
fn hiding_whitespace_changes_neither_changes_the_hunk_ids_nor_writes_coverage_and_the_hidden_lines_are_unseen_when_shown() {
    let home = scratch();
    let hidden = Run { size: Some(WIDE), home: Some(&home), ..Run::default() };
    // Whitespace hidden from the start; a key starts the reading, and what is in view is read: only the real changed lines, never the 17.
    let mut a = Script::new();
    a.key("j").wait(2.0);
    let read = a.tree_run(SPACES_HIDDEN, &hidden);
    assert_eq!(read.figure(), "4 of 5 lines seen \u{b7} 0 of 3 hunks viewed \u{b7} 17 whitespace-only not counted");
    let dir = session_in(&home);
    let before = std::fs::read(dir.join("coverage.json")).unwrap();
    let stored: Value = serde_json::from_slice(&before).unwrap();
    let mut seen: Vec<Vec<u64>> = stored["hunks"].as_object().unwrap().values().map(|h| h["seen"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap()).collect()).collect();
    seen.sort();
    assert_eq!(seen, [vec![1], vec![11, 12, 13]], "the three real lines of the first hunk and the 300-character one, by index in their hunks");
    assert!(stored["files"].as_object().is_none_or(|files| files.is_empty()), "every line that counts is seen, and no file is recorded as viewed for it: that is a tick the person puts");
    // The option off, with nothing read after it: the 17 are in the totals and nobody has seen them; the file stored is the same bytes.
    let mut b = Script::new();
    b.key(" ").key("w");
    let shown = b.tree_run(SPACES_HIDDEN, &Run { dwell_ms: Some("600000"), ..hidden_run(&home) });
    assert_eq!(shown.figure(), "4 of 22 lines seen \u{b7} 0 of 5 hunks viewed", "the first hunk's 9 whitespace lines are unseen");
    assert_eq!(shown.seen_rows(), ["f0.h0.l11", "f0.h0.l12", "f0.h0.l13", "f0.h2.l1"], "the hidden lines have no seen mark");
    assert_eq!(std::fs::read(dir.join("coverage.json")).unwrap(), before, "turning it off wrote nothing, and the ids in it are the same");
    // On and off again: still nothing written.
    let mut c = Script::new();
    c.key(" ").key("w").key(" ").key("w");
    let twice = c.tree_run(SPACES_HIDDEN, &Run { dwell_ms: Some("600000"), ..hidden_run(&home) });
    assert_eq!(twice.figure(), read.figure());
    assert_eq!(std::fs::read(dir.join("coverage.json")).unwrap(), before);
}

fn hidden_run(home: &std::path::Path) -> Run<'_> {
    Run { size: Some(WIDE), home: Some(home), ..Run::default() }
}

#[test]
fn the_diff_options_menu_sets_each_option_and_the_style_and_stays_open_for_the_next() {
    let run = no_dwell();
    let closed = Script::new().tree_run(SPACES, &run);
    let button = closed.with_key("change-options");
    assert_eq!(button.len(), 1);
    assert_eq!((button[0]["label"].as_str(), button[0]["help"].as_str()), (Some("Diff options"), Some("Diff options")));
    assert!(!closed.has("change-options-menu-menu"));
    let mut s = Script::new();
    s.tap("change-options");
    let open = s.tree_run(SPACES, &run);
    let item = |t: &Tree, n: usize| t.with_key(&format!("change-options-menu-item{n}")).first().and_then(|e| e["label"].as_str().map(str::to_owned));
    assert_eq!([0, 1, 2, 5, 6, 7].map(|n| item(&open, n)), ["Hide whitespace changes", "Hide test files", "Wrap lines", "Fill", "Bars", "Classic"].map(|s| Some(s.to_owned())));
    assert!(open.says("space w") && open.says("space l") && open.says("Diff style") && open.says("space y") && open.says("space v"), "each has its key, the groups' too, in the keys' own column");
    assert!(open.rect("rows")[2] > open.rect("scroll")[2], "not wrapped: the list is as wide as its longest line");
    // Hide whitespace changes: the rows and the figure change at once, and the menu is still there.
    s.tap("change-options-menu-item0");
    let one = s.tree_run(SPACES, &run);
    assert!(one.figure().ends_with("17 whitespace-only not counted") && one.has("f0.h1.ws") && one.has("change-options-menu-menu"));
    // Wrap lines: the list is the view's width, with no sideways to scroll.
    s.tap("change-options-menu-item2");
    let two = s.tree_run(SPACES, &run);
    assert_eq!(two.rect("rows")[2], two.rect("scroll")[2]);
    // The change style is the setting the Settings page has: Bars washes no row.
    s.tap("change-options-menu-item6");
    let bars = s.tree_run(SPACES, &run);
    assert_eq!(bars.fill_in("f0.h0.l12", "f0.h0.l12"), bars.fill_in("f0.h0.l0", "f0.h0.l0"), "bars: no wash across a changed line any more");
    // Toggled off again by the same items, and Fill picked.
    s.tap("change-options-menu-item0").tap("change-options-menu-item2").tap("change-options-menu-item5");
    let off = s.tree_run(SPACES, &run);
    assert!(!off.figure().contains("whitespace-only") && !off.has("f0.h1.ws"));
    assert!(off.rect("rows")[2] > off.rect("scroll")[2]);
    assert_ne!(off.fill_in("f0.h0.l12", "f0.h0.l12"), off.fill_in("f0.h0.l0", "f0.h0.l0"), "fill again");
    // Escape closes it.
    s.key("Escape");
    assert!(!s.tree_run(SPACES, &run).has("change-options-menu-menu"));
}

#[test]
fn space_l_wraps_space_y_cycles_the_style_the_palette_has_the_options_and_the_keys_help_lists_them() {
    let run = no_dwell();
    let mut s = Script::new();
    s.key(" ").key("l");
    let wrapped = s.tree_run(SPACES, &run);
    assert_eq!(wrapped.rect("rows")[2], wrapped.rect("scroll")[2]);
    // Fill, bars, classic, and round again.
    let fill = |t: &Tree| t.fill_in("f0.h0.l12", "f0.h0.l12") != t.fill_in("f0.h0.l0", "f0.h0.l0");
    assert!(fill(&wrapped) && !wrapped.has("sign"));
    s.key(" ").key("y");
    let bars = s.tree_run(SPACES, &run);
    assert!(!fill(&bars) && !bars.has("sign"));
    s.key(" ").key("y");
    let classic = s.tree_run(SPACES, &run);
    assert!(classic.has("sign"), "a + or - in the bar's place");
    s.key(" ").key("y");
    assert!(fill(&s.tree_run(SPACES, &run)));
    // The palette: each option is a command, found by its words.
    let mut p = Script::new();
    let t = p.t;
    p.push(json!({ "t": t, "type": "key", "name": "p", "cmd": true, "shift": true })).type_text("hide whitespace").key("Enter");
    let palette = p.tree_run(SPACES, &run);
    assert!(palette.figure().ends_with("17 whitespace-only not counted"), "{}", palette.figure());
    let mut w = Script::new();
    let t = w.t;
    w.push(json!({ "t": t, "type": "key", "name": "p", "cmd": true, "shift": true })).type_text("wrap lines").key("Enter");
    let wrap = w.tree_run(SPACES, &run);
    assert_eq!(wrap.rect("rows")[2], wrap.rect("scroll")[2]);
    let mut y = Script::new();
    let t = y.t;
    y.push(json!({ "t": t, "type": "key", "name": "p", "cmd": true, "shift": true })).type_text("diff style").key("Enter");
    assert!(!fill(&y.tree_run(SPACES, &run)), "Next diff style: bars");
    // And the keys help lists the three keys.
    let mut h = Script::new();
    let t = h.t;
    h.push(json!({ "t": t, "type": "key", "name": "/", "cmd": true, "shift": true }));
    let help = h.tree_run(SPACES, &no_dwell());
    assert!(help.says("Hide the changes that are only whitespace") && help.says("Wrap long lines in the text column") && help.says("Diff style: fill, bars, classic"));
}

#[test]
fn wrapped_lines_show_a_300_character_line_whole_in_the_text_column_on_the_same_grid_and_nothing_scrolls_sideways() {
    // The long line is the second line of the third hunk of render.rs: three hunk jumps and two lines down.
    let to_it = || {
        let mut s = Script::new();
        for _ in 0..3 {
            s.quickly("]", "c");
        }
        s.key("j").key("j").wait(1.0);
        s
    };
    let off = to_it().tree_run(SPACES, &wide());
    let on = to_it().tree_run(WRAP, &wide());
    assert_eq!(on.cursor(), "f0.h2.l1");
    let view = on.rect("scroll");
    // Unwrapped, the row is as wide as its text and the diff scrolls sideways to it; wrapped it is the view's width and as tall as its lines.
    assert!(off.rect("f0.h2.l1")[2] > view[2] * 2.0, "{:?} against the view's {view:?}", off.rect("f0.h2.l1"));
    let row = on.rect("f0.h2.l1");
    assert_eq!((row[0], row[2]), (view[0], view[2]), "as wide as the view");
    assert!(row[3] >= 3.0 * 20.0 && row[3] <= 6.0 * 20.0, "a 300-character line takes three to five lines of a 740 point column: {row:?}");
    assert_eq!(on.rect("rows")[2], view[2], "no sideways scroll: the rows are the view's width");
    // The text is whole, and inside the column: the same x as the lines above it, and its right edge inside the view.
    let text = on.rect_in("f0.h2.l1", "text");
    assert_eq!(on.text_in("f0.h2.l1", "text").chars().count(), 300);
    assert_eq!(text[0], on.rect_in("f0.h2.l0", "text")[0], "column C starts where it does on every other row");
    assert!(text[0] + text[2] <= view[0] + view[2] + 0.001, "{text:?} inside {view:?}");
    assert_eq!(text[3], row[3], "the text takes the row's height: it is wrapped, not cut");
    // The numbers are on the first visual line only, and one seen mark is too.
    let number = on.rect_in("f0.h2.l1", "nn");
    let digits: Vec<&Value> = on.elements().iter().filter(|e| e["text"] == "73" && e["path"].as_str().is_some_and(|p| p.contains("/f0.h2.l1/"))).collect();
    assert_eq!(digits.len(), 1);
    assert_eq!(digits[0]["rect"][1].as_f64(), Some(row[1]), "the line's number is on its first line: {number:?}");
    assert_eq!(digits[0]["rect"][3].as_f64(), Some(20.0));
    let marks = on.elements().iter().filter(|e| e["key"] == "seen" && e["path"].as_str().is_some_and(|p| p.contains("/f0.h2.l1/"))).count();
    assert_eq!(marks, 1, "one mark for a wrapped line");
    let seen = on.rect_in("f0.h2.l1", "seen");
    assert!(seen[1] >= row[1] && seen[1] + seen[3] <= row[1] + 20.0, "on its first visual line: {seen:?} in {row:?}");
    // The change bar and the cursor's wash run the whole height.
    assert_eq!(on.rect_in("f0.h2.l1", "bar")[3], row[3]);
    assert_eq!(on.rect_in("f0.h2.l1", "cursor")[3], row[3]);
    // The grid is the grid.
    let top = Script::new().tree_run(WRAP, &wide());
    assert_one_grid(&top, "f0", "f0.g0", "f0.h0", "f0.h0.l0", "f0.h0.l2");
    // `z l` does nothing: there is no sideways to go, and the cursor stays where it was.
    let mut z = Script::new();
    z.key("z").key("l").wait(0.5);
    let inert = z.tree_run(WRAP, &wide());
    assert_eq!((inert.cursor().as_str(), inert.text("change-pending").as_str()), ("f0", ""));
    assert_eq!(inert.rect("rows")[0], inert.rect("scroll")[0], "nothing scrolled");
}

#[test]
fn the_wrap_width_follows_the_diff_column_with_the_file_tree_open_or_closed_and_the_window() {
    let to_it = |keys: &[&str]| {
        let mut s = Script::new();
        for k in keys {
            s.key(k);
        }
        for _ in 0..3 {
            s.quickly("]", "c");
        }
        s.key("j").key("j").wait(0.6);
        s
    };
    let whole = |t: &Tree| {
        let (row, view, text) = (t.rect("f0.h2.l1"), t.rect("scroll"), t.rect_in("f0.h2.l1", "text"));
        assert_eq!(row[2], view[2], "the row is the view's width");
        assert!(text[0] + text[2] <= view[0] + view[2] + 0.001, "the text is inside the column");
        (view[2], row[3])
    };
    let with_tree = whole(&to_it(&[]).tree_run(WRAP, &wide()));
    let without = whole(&to_it(&[" ", "t"]).tree_run(WRAP, &wide()));
    assert!(without.0 > with_tree.0 + 200.0, "the diff took the tree's width: {with_tree:?} {without:?}");
    assert!(without.1 < with_tree.1, "so the long line needs fewer lines: {with_tree:?} {without:?}");
    let narrow = whole(&to_it(&[]).tree_run(WRAP, &Run { size: Some("800x800"), ..Run::default() }));
    assert!(narrow.0 < with_tree.0 && narrow.1 > with_tree.1, "a narrower window: a narrower column and more lines: {narrow:?} against {with_tree:?}");
}

#[test]
fn the_rows_of_a_row_that_wraps_are_one_row_for_the_cursor_and_the_cursor_stays_in_view_over_tall_rows() {
    // Down through the long line row by row: the cursor is always inside the diff's viewport (never scrolled away by the margin of tall rows),
    // and its footer position counts rows, not lines.
    let mut s = Script::new();
    for _ in 0..3 {
        s.quickly("]", "c");
    }
    s.key("j").key("j").key("j");
    let down = s.tree_run(WRAP, &Run { size: Some("1000x400"), ..Run::default() });
    let viewport = down.rect("scroll");
    let on = down.rect(&down.cursor());
    assert!(on[1] >= viewport[1] - 0.5 && on[1] + on[3] <= viewport[1] + viewport[3] + 0.5, "{on:?} in {viewport:?}");
    assert_eq!(down.rows().1, 51, "a row for each logical line, wrapped or not");
    let mut up = Script::new();
    up.shifted("G");
    for _ in 0..40 {
        up.key("k");
    }
    let top = up.tree_run(WRAP, &Run { size: Some("1000x400"), ..Run::default() });
    let (viewport, on) = (top.rect("scroll"), top.rect(&top.cursor()));
    assert!(on[1] >= viewport[1] - 0.5 && on[1] + on[3] <= viewport[1] + viewport[3] + 0.5, "{on:?} in {viewport:?}");
}

#[test]
fn a_ticked_file_is_folded_with_its_box_checked_the_header_counts_the_files_and_the_one_pushed_to_since_has_a_badge() {
    let t = Script::new().tree_run(TICKS, &wide());
    assert_eq!(t.viewed(), "2 of 3 files viewed \u{b7} 1 updated");
    assert_eq!((t.ticked(0), t.tick(1).as_deref(), t.ticked(2)), (true, Some("Mark file as viewed"), true));
    // render.rs and table.rs are folded to their headers; layout.rs, whose hunks are not the ones that were viewed, is open.
    assert!(!t.has("f0.g0") && !t.has("f0.h0") && !t.has("f2.h0") && t.has("f1.h0"));
    assert!(t.has_in("f0", "folded") && t.has_in("f2", "folded"));
    // The badge: on layout.rs only, with its reason as the tooltip.
    assert!(t.has_in("f1", "changed") && !t.has_in("f0", "changed") && !t.has_in("f2", "changed"));
    assert_eq!(t.help_in("f1", "changed"), "Pushed to since you viewed it");
    assert_eq!(t.with_key("changed").len(), 1, "one badge in the whole window");
    // The boxes are one column, on the grid before the figures, and the figures end where every other row's do.
    let boxes: Vec<f64> = (0..3).map(|f| t.rect_in(&format!("f{f}"), "tick")[0]).collect();
    assert!(boxes.iter().all(|x| (*x - boxes[0]).abs() < 0.001), "{boxes:?}");
    assert_eq!(t.right_in("f0", "delta"), t.right_in("f1", "delta"));
    // The tree shows the same: a check for each viewed file, the badge's letter for the one that changed.
    assert_eq!(t.with_key("tree-read").len(), 2);
    assert_eq!(t.with_key("tree-changed").len(), 1);
    assert_eq!(t.with_key("tree-changed")[0]["help"], "Updated: pushed to since you viewed it");
    assert_eq!((t.chip("sp1"), t.chip_lines("sp1")), ("2/3".to_owned(), "18/22".to_owned()), "two of the three files are viewed, and a viewed file's lines count as seen: the ring and its tooltip say so");
}

#[test]
fn pressing_a_box_ticks_and_folds_a_file_and_unticks_and_unfolds_it_and_ticking_the_changed_one_clears_its_badge() {
    let home = scratch();
    let run = Run { size: Some(WIDE), home: Some(&home), dwell_ms: Some("600000"), ..Run::default() };
    let box_of = |f: usize| format!("f{f}/pin/inner/cell/tick");
    // The changed file: ticked, it folds, the badge goes, and the count has it.
    let mut s = Script::new();
    s.tap(&box_of(1)).wait(0.4);
    let ticked = s.tree_run(TICKS, &run);
    assert_eq!(ticked.viewed(), "3 of 3 files viewed");
    assert!(ticked.ticked(1) && !ticked.has("f1.h0") && !ticked.has("changed") && !ticked.has("tree-changed"));
    assert_eq!(ticked.with_key("tree-read").len(), 3);
    // Written: the digest it is viewed with now is the file's, not the one it came with.
    let stored: Value = serde_json::from_slice(&std::fs::read(session_in(&home).join("coverage.json")).unwrap()).unwrap();
    assert_ne!(stored["files"]["src/layout.rs"]["digest"], "0123456789ab");
    assert_eq!(stored["files"].as_object().unwrap().len(), 3);
    // Unticking a ticked one: it opens again, with what was read in it taken back.
    // A second window over the same home: it starts from what the first wrote, and the box of the first file takes the tick off.
    let mut u = Script::new();
    u.tap(&box_of(0));
    let unticked = u.tree_run(TICKS, &run);
    assert_eq!(unticked.viewed(), "2 of 3 files viewed");
    assert!(!unticked.ticked(0) && unticked.has("f0.h0") && unticked.has("f0.g0"));
    assert_eq!(unticked.figure(), "5 of 22 lines seen \u{b7} 2 of 5 hunks viewed", "render.rs's 17 lines were seen only because its hunks were marked: the marks are off");
}

#[test]
fn m_ticks_and_folds_the_file_under_the_cursor_enter_unfolds_it_without_unticking_and_the_file_keys_land_on_folded_files() {
    let run = no_dwell();
    // On the first file's header (folded, ticked): `Enter` opens it and it stays ticked.
    let mut s = Script::new();
    s.key("Enter");
    let open = s.tree_run(TICKS, &run);
    assert!(open.has("f0.g0") && open.ticked(0) && open.viewed() == "2 of 3 files viewed \u{b7} 1 updated");
    // `z a` folds it again, still ticked.
    s.key("z").key("a");
    let folded = s.tree_run(TICKS, &run);
    assert!(!folded.has("f0.g0") && folded.ticked(0));
    // `M` on a ticked file unticks it (and opens it); on the file that is not ticked it ticks it and folds it.
    let mut m = Script::new();
    m.shifted("M");
    let off = m.tree_run(TICKS, &run);
    assert!(!off.ticked(0) && off.has("f0.g0"), "M on a ticked file takes the tick off");
    assert_eq!(off.viewed(), "1 of 3 files viewed \u{b7} 1 updated");
    m.shifted("M");
    let on = m.tree_run(TICKS, &run);
    assert!(on.ticked(0) && !on.has("f0.g0"));
    // `]` and `[` stop on a folded file as on any other: the next file's header, whether it is folded or not.
    let mut k = Script::new();
    k.key("]").key("]");
    assert_eq!(k.tree_run(TICKS, &run).cursor(), "f2", "table.rs is folded, and `]` lands on it");
    k.key("[");
    assert_eq!(k.tree_run(TICKS, &run).cursor(), "f1");
    k.key("[");
    assert_eq!(k.tree_run(TICKS, &run).cursor(), "f0");
    // A file that is not counted has no box, and `M` on it says why.
    let review = Script::new().tree_run(REVIEW, &no_dwell());
    assert!(review.tick(0).is_some() && review.tick(1).is_some());
    assert_eq!((review.tick(2), review.tick(3)), (None, None), "the lock file and the deleted file");
    assert_eq!(review.text_in("f2", "not-counted"), "not counted");
}

#[test]
fn a_file_read_through_by_dwell_alone_is_not_viewed_nor_folded_and_the_box_or_m_views_and_folds_it() {
    // A window tall enough for the whole change, and a short dwell: every changed line is seen after the one key that starts it.
    let tall = Run { size: Some("1280x1500"), dwell_ms: Some("100"), ..Run::default() };
    let mut s = Script::new();
    s.key("j").wait(1.2);
    let read = s.tree_run(SPACES, &tall);
    assert_eq!(read.figure(), "22 of 22 lines seen \u{b7} 0 of 5 hunks viewed");
    assert_eq!(read.viewed(), "0 of 3 files viewed", "every line seen, and not one file viewed");
    assert!((0..3).all(|f| !read.ticked(f)), "no file is ticked by looking");
    assert!(read.has("f0.h0.l0") && read.has("f1.h0.l0") && read.has("f2.h0.l0"), "and none of them folded: no surprise jump while reading");
    // The box views it (every hunk marked) and folds it.
    s.tap("f2/pin/inner/cell/tick");
    let boxed = s.tree_run(SPACES, &tall);
    assert!(boxed.ticked(2) && !boxed.has("f2.h0.l0") && boxed.has("f1.h0.l0"));
    assert_eq!(boxed.viewed(), "1 of 3 files viewed");
    // `M` does the same on the file under the cursor.
    s.key("[").shifted("M");
    let keyed = s.tree_run(SPACES, &tall);
    assert!(keyed.ticked(1) && !keyed.has("f1.h0.l0"));
    // Unticking takes the marks off and leaves the lines seen.
    s.tap("f2/pin/inner/cell/tick");
    let off = s.tree_run(SPACES, &tall);
    assert!(!off.ticked(2) && off.has("f2.h0.l0"));
    assert!(off.figure().starts_with("22 of 22 lines seen"), "the lines that were seen stay seen: {}", off.figure());
}

#[test]
fn the_ws_bar_the_quiet_rows_and_the_ticks_are_on_the_one_grid() {
    let mut s = Script::new();
    s.key(" ").key("w");
    let hidden = s.tree_run(SPACES, &no_dwell());
    let at = |row: &str, key: &str| hidden.rect_in(row, key);
    assert_eq!(at("f0.h1.ws", "lead-icon")[0], at("f0.g0", "lead-icon")[0], "the bar's button is where the other bar's is");
    assert_eq!(at("f0.h1.ws", "bar-text")[0], at("f0.g0", "bar-text")[0], "and its words start column C");
    assert_eq!(at("f0.h0.l6", "text")[0], at("f0.h0.l0", "text")[0]);
    assert_eq!(at("f0.h0.l6", "mark")[0], at("f0.h0.l0", "mark")[0]);
    assert_eq!(at("f0.h0.l6", "nn")[0], at("f0.h0.l0", "nn")[0]);
    assert_eq!(hidden.text_in("f1", "not-counted"), "whitespace only", "layout.rs has nothing left to count");
    assert!(!hidden.has_in("f1", "tick"), "and no box");
    assert_eq!(hidden.viewed(), "0 of 2 files viewed");
    assert_one_grid(&hidden, "f0", "f0.g0", "f0.h0", "f0.h0.l0", "f0.h0.l11");
}

// ---- the split layout ----------------------------------------------------------------------------------------------------
//
// Scene `change-split` (`fixture_split`: `src/diff/pair.rs` with two hunks, and an added file) in a window wide enough for two halves beside
// the file tree. Row keys are the unified ones, by the line a row is named by: the added line of a changed pair (`f0.h0.l4` is the pair
// of lines 3 and 4 of the first hunk), the one line of any other row.

const SPLIT: &str = "change-split";
/// Wide enough for two halves of 420 points each with the file tree beside them.
const SPLIT_WIDE: &str = "1600x1000";

fn split_run() -> Run<'static> {
    Run { size: Some(SPLIT_WIDE), dwell_ms: Some("600000"), ..Run::default() }
}

/// The first hunk of `pair.rs`: the lines the tests name, by the row that holds them.
const PAIR_ROW: &str = "f0.h0.l4"; // `for line in hunk.lines.drain(..) {` beside `drain(1..)`
const JOIN_ROW: &str = "f0.h0.l9"; // `let joined = cells.join(" | ");` beside `join(&sep)`: words marked on both halves
const PUSH_ROW: &str = "f0.h0.l10"; // `out.push(joined);` beside `out.push(joined.trim().to_owned());`
const GONE_ROW: &str = "f0.h0.l8"; // `out.push(String::new());` with nothing beside it
const ADDED_ROW: &str = "f0.h0.l12"; // `out.dedup();` with nothing beside it
const REMOVED_ROW: &str = "f0.h0.l14"; // `out.sort();` with nothing beside it
const CONTEXT_ROW: &str = "f0.h0.l1"; // `let width = column_width(rows);`
const FOR_OLD: &str = "for line in hunk.lines.drain(..) {";
const FOR_NEW: &str = "for line in hunk.lines.drain(1..) {";

#[test]
fn a_split_row_puts_both_gutters_and_both_text_columns_on_the_grid_every_other_kind_of_row_uses() {
    let t = Script::new().tree_run(SPLIT, &split_run());
    assert_eq!(t.cursor(), "f0");
    let at = |row: &str, key: &str| t.rect_in(row, key);
    let right = |r: [f64; 4]| r[0] + r[2];
    let eps = 0.001;
    let same = |what: &str, got: &[f64]| assert!(got.iter().all(|v| (v - got[0]).abs() < eps), "{what}: {got:?}");
    let rows = [CONTEXT_ROW, PAIR_ROW, JOIN_ROW, PUSH_ROW, GONE_ROW, ADDED_ROW, REMOVED_ROW];

    // The old half: the bar, A's mark and the old number cell are one column on every kind of row (a pair, an unchanged line, a pure addition
    // and a pure removal), and the text cell follows the number, to the divider.
    same("old gutter x", &rows.map(|r| at(r, "gutter")[0]));
    same("old number x", &rows.map(|r| at(r, "no")[0]));
    same("old number width", &rows.map(|r| at(r, "no")[2]));
    assert_eq!(at(PAIR_ROW, "no")[2], 40.0, "three digits in the code's font and 8 points each side");
    same("old text cell x", &rows.map(|r| at(r, "code")[0]));
    assert!((at(PAIR_ROW, "code")[0] - right(at(PAIR_ROW, "no"))).abs() < eps, "the old text starts where the old number ends");
    same("old text cell width", &rows.map(|r| at(r, "code")[2]));

    // The divider is a hairline at one x; the new half follows it: its bar, its number cell and its text cell.
    same("divider x", &rows.map(|r| at(r, "divider")[0]));
    same("divider width", &rows.map(|r| at(r, "divider")[2]));
    assert_eq!(at(PAIR_ROW, "divider")[2], 1.0);
    assert!((right(at(PAIR_ROW, "code")) - at(PAIR_ROW, "divider")[0]).abs() < eps, "the old text cell ends at the divider");
    for row in rows {
        assert!((at(row, "bar-new")[0] - (at(row, "divider")[0] + 1.0)).abs() < eps, "{row}: the new half starts after the divider");
        assert!((at(row, "nn")[0] - (at(row, "bar-new")[0] + 3.0)).abs() < eps, "{row}: its number cell after its 3 point bar");
        assert!((at(row, "code-new")[0] - right(at(row, "nn"))).abs() < eps, "{row}: its text after its number");
    }
    same("new number x", &rows.map(|r| at(r, "nn")[0]));
    same("new text cell x", &rows.map(|r| at(r, "code-new")[0]));
    // The two text columns are as wide as each other (a point apart at most when the row's width is odd) on every row, and on whole points.
    for row in rows {
        assert!((at(row, "code")[2] - at(row, "code-new")[2]).abs() <= 1.0, "{row}: {:?} {:?}", at(row, "code"), at(row, "code-new"));
    }
    assert!(at(PAIR_ROW, "divider")[0].fract() == 0.0 && at(PAIR_ROW, "code-new")[0].fract() == 0.0, "the divider and the new half are on whole points");
    // Text sits 12 points into its column on both halves.
    for row in [CONTEXT_ROW, PAIR_ROW, JOIN_ROW, PUSH_ROW] {
        assert!((at(row, "text")[0] - (at(row, "code")[0] + 12.0)).abs() < eps && (at(row, "text-new")[0] - (at(row, "code-new")[0] + 12.0)).abs() < eps, "{row}");
    }

    // Rows that span both sides keep B at one number cell and start their text where the old half's does.
    let column_c = at(PAIR_ROW, "text")[0];
    for row in ["f0", "f0.g0", "f0.h0", "f1", "f1.h0"] {
        let kind = at(row, "kind");
        assert!((kind[0] - at(PAIR_ROW, "no")[0]).abs() < eps && (kind[2] - 40.0).abs() < eps, "{row}: B is one number cell: {kind:?}");
    }
    same("column C", &[column_c, at("f0", "path")[0], at("f0.g0", "bar-text")[0], at("f0.h0", "title")[0], at("f1", "path")[0], at("f1.h0", "title")[0], at("f1.h0.l0", "text")[0]]);
    same("leading icons", &[at("f0", "lead-icon")[0], at("f0.g0", "lead-icon")[0], at("f0.h0", "lead-icon")[0], at(PAIR_ROW, "mark")[0] + 4.0]);
    // The added file is drawn unified even here: one number cell (the side it has), no divider.
    assert!(!t.has_in("f1.h0.l0", "divider") && !t.has_in("f1.h0.l0", "no") && t.has_in("f1.h0.l0", "nn"));
    assert!((at("f1.h0.l0", "nn")[0] - at(PAIR_ROW, "no")[0]).abs() < eps, "in B, where the old number is on the other rows");
    // Every icon and every line of text is centred on its row.
    for (row, items) in [("f0", vec!["lead-icon", "path", "delta"]), ("f0.g0", vec!["lead-icon", "bar-text"]), ("f0.h0", vec!["lead-icon", "title", "delta"])] {
        let middle = at(row, "lead")[1] + at(row, "lead")[3] / 2.0;
        for key in items {
            assert!((at(row, key)[1] + at(row, key)[3] / 2.0 - middle).abs() < eps, "{row}/{key}");
        }
    }
}

#[test]
fn a_changed_pair_has_the_removed_text_left_and_the_added_text_right_and_the_empty_half_is_the_surface() {
    let t = Script::new().tree_run(SPLIT, &split_run());
    let (old, new) = (|row: &str| t.text_in(row, "text"), |row: &str| t.text_in(row, "text-new"));
    assert_eq!((old(PAIR_ROW).trim(), new(PAIR_ROW).trim()), (FOR_OLD, FOR_NEW));
    assert_eq!((old(JOIN_ROW).trim(), new(JOIN_ROW).trim()), ("let joined = cells.join(\" | \");", "let joined = cells.join(&sep);"));
    assert_eq!((old(PUSH_ROW).trim(), new(PUSH_ROW).trim()), ("out.push(joined);", "out.push(joined.trim().to_owned());"));
    assert_eq!(old(CONTEXT_ROW), new(CONTEXT_ROW), "an unchanged line is the same text on both halves");
    // Their numbers: the removed line's old number left, the added line's new number right.
    let number = |row: &str, side: &str| -> Vec<String> { t.elements().iter().filter(|e| e["role"] == "text" && e["path"].as_str().is_some_and(|p| common::within(p, row) && common::within(p, side))).filter_map(|e| e["text"].as_str().map(str::to_owned)).collect() };
    assert_eq!((number(PAIR_ROW, "no"), number(PAIR_ROW, "nn")), (vec!["12".to_owned()], vec!["12".to_owned()]));
    assert_eq!((number(JOIN_ROW, "no"), number(JOIN_ROW, "nn")), (vec!["14".to_owned()], vec!["14".to_owned()]));
    // Once more lines were taken out than put in, the old numbers run ahead of the new ones.
    let (after_old, after_new): (u32, u32) = (number("f0.h0.l15", "no")[0].parse().unwrap(), number("f0.h0.l15", "nn")[0].parse().unwrap());
    assert_eq!(after_old, after_new + 1);
    // A pure removal has nothing on the right, a pure addition nothing on the left.
    for (row, left, right) in [(GONE_ROW, true, false), (REMOVED_ROW, true, false), (ADDED_ROW, false, true)] {
        assert_eq!((t.has_in(row, "text"), t.has_in(row, "text-new")), (left, right), "{row}");
    }
    assert_eq!(number(ADDED_ROW, "no"), Vec::<String>::new(), "no old number on an addition");
    assert_eq!(number(REMOVED_ROW, "nn"), Vec::<String>::new(), "no new number on a removal");
    // The empty half is the card surface (the kit's layer_01), not the page and not a tint; a half with a line is washed in its kind's.
    let page = t.fill_in(CONTEXT_ROW, "code");
    let surface = t.fill_in(ADDED_ROW, "code");
    assert_ne!(surface, page, "{surface} against the page's {page}");
    assert_eq!((t.fill_in(ADDED_ROW, "gutter"), t.fill_in(REMOVED_ROW, "gutter-new")), (surface.clone(), surface.clone()));
    assert_ne!(t.fill_in(PAIR_ROW, "code"), t.fill_in(PAIR_ROW, "code-new"), "removed is washed in red and added in green");
    assert_ne!(t.fill_in(PAIR_ROW, "bar"), "#00000000", "a bar on each half");
    assert_ne!(t.fill_in(PAIR_ROW, "bar-new"), "#00000000");
    assert_eq!((t.fill_in(CONTEXT_ROW, "bar"), t.fill_in(CONTEXT_ROW, "bar-new")), ("#00000000".to_owned(), "#00000000".to_owned()));
    // The file's header, its hunk and the bar span both sides: nothing of them is split.
    for row in ["f0", "f0.g0", "f0.h0"] {
        assert!(!t.has_in(row, "divider") && !t.has_in(row, "code-new"), "{row}");
    }
    // The footer counts the rows, not the lines.
    assert_eq!(t.rows().1, 38, "38 rows where the unified layout has 44: six pairs share a row");
}

#[test]
fn space_v_the_diff_options_menu_and_the_palette_switch_the_layout_and_the_rows_follow() {
    let run = split_run();
    let split = Script::new().tree_run(SPLIT, &run);
    let in_split = |t: &Tree| t.has_in(PAIR_ROW, "divider") && !t.has("f0.h0.l3");
    assert!(in_split(&split));
    let split_rows = split.rows().1;
    // The key.
    let mut s = Script::new();
    s.key(" ").key("v");
    let unified = s.tree_run(SPLIT, &run);
    assert!(!in_split(&unified) && unified.has("f0.h0.l3") && unified.has(PAIR_ROW), "every line is a row in the unified layout");
    assert!(!unified.has_in(PAIR_ROW, "divider") && unified.has_in(PAIR_ROW, "no") && unified.has_in(PAIR_ROW, "nn"));
    assert_eq!(unified.rows().1, split_rows + 6, "the six pairs (three in each hunk) have a row each again");
    s.key(" ").key("v");
    assert!(in_split(&s.tree_run(SPLIT, &run)), "the same key puts it back");
    // The menu: its items are the layout group's (Unified, Split), the one in force checked, and the menu stays open after a pick.
    let mut m = Script::new();
    m.tap("change-options");
    let open = m.tree_run(SPLIT, &run);
    let item = |t: &Tree, n: usize| t.with_key(&format!("change-options-menu-item{n}")).first().and_then(|e| e["label"].as_str().map(str::to_owned));
    assert_eq!([10, 11].map(|n| item(&open, n)), ["Unified", "Split"].map(|s| Some(s.to_owned())));
    assert!(open.says("Layout") && open.says("space v"), "the group says its key");
    assert!(!open.says("Split needs a wider view"), "there is room: nothing to say");
    assert!(in_split(&open));
    m.tap("change-options-menu-item10");
    let picked = m.tree_run(SPLIT, &run);
    assert!(!in_split(&picked) && picked.has("change-options-menu-menu"), "Unified, and the menu is still open");
    m.tap("change-options-menu-item11");
    assert!(in_split(&m.tree_run(SPLIT, &run)), "Split");
    // The palette's command.
    let mut p = Script::new();
    let t = p.t;
    p.push(json!({ "t": t, "type": "key", "name": "p", "cmd": true, "shift": true })).type_text("split view").key("Enter");
    assert!(!in_split(&p.tree_run(SPLIT, &run)), "Toggle split view");
    // And the keys help lists the key and the two that move the code sideways.
    let mut h = Script::new();
    let t = h.t;
    h.push(json!({ "t": t, "type": "key", "name": "/", "cmd": true, "shift": true }));
    let help = h.tree_run(SPLIT, &run);
    assert!(help.says("Layout: unified, or split") && help.says("Scroll the code sideways to the right"));
}

#[test]
fn where_the_diff_column_is_narrower_than_two_halves_it_is_drawn_unified_and_the_menu_says_so_and_split_returns_with_room() {
    let narrow = Run { size: Some(WIDE), dwell_ms: Some("600000"), ..Run::default() };
    // 1280 wide with the file tree open: the diff column has less than 2 x 420 points.
    let tree_open = Script::new().tree_run(SPLIT, &narrow);
    assert!(tree_open.has("change-tree"), "the tree is open at this width");
    let width = tree_open.rect("scroll")[2];
    assert!(width < 840.0, "{width}");
    assert!(tree_open.has("f0.h0.l3") && !tree_open.has_in(PAIR_ROW, "divider"), "unified: every line is a row");
    // The menu says why Split is not what is drawn, and keeps the choice.
    let mut s = Script::new();
    s.tap("change-options");
    let menu = s.tree_run(SPLIT, &narrow);
    assert!(menu.says("Split needs a wider view"), "said under Split");
    assert!(menu.has("f0.h0.l3"), "still unified");
    // The tree closed: the diff has the room, and the choice that was kept comes back with no press (and the menu has nothing to say).
    let mut t = Script::new();
    t.key(" ").key("t");
    let closed = t.tree_run(SPLIT, &narrow);
    assert!(!closed.has("change-tree"), "the tree is closed");
    assert!(closed.rect("scroll")[2] >= 840.0, "{}", closed.rect("scroll")[2]);
    assert!(closed.has_in(PAIR_ROW, "divider") && !closed.has("f0.h0.l3"), "split again");
    t.tap("change-options");
    assert!(!t.tree_run(SPLIT, &narrow).says("Split needs a wider view"), "there is room: nothing to say");
    // The tree open again: back to unified (the choice is the same all the while).
    let mut again = Script::new();
    again.key(" ").key("t").key(" ").key("t");
    assert!(again.tree_run(SPLIT, &narrow).has("f0.h0.l3"), "closed and opened again: unified");
    // The scene's choice at a width that has room for both: split with the tree open.
    assert!(Script::new().tree_run(SPLIT, &split_run()).has_in(PAIR_ROW, "divider"));
}

#[test]
fn j_and_k_move_by_visual_row_a_pair_is_one_stop_and_the_hunk_and_file_motions_land_where_they_did() {
    let run = split_run();
    let after = |js: usize| {
        let mut s = Script::new();
        for _ in 0..js {
            s.key("j");
        }
        s.tree_run(SPLIT, &run).cursor()
    };
    // From the file's header: the bar, the hunk's header, then lines 0, 1, 2 and the pair (lines 3 and 4 are one stop), 5, and the next pair.
    assert_eq!([2, 3, 5, 6, 7, 8].map(after), ["f0.h0", "f0.h0.l0", "f0.h0.l2", "f0.h0.l4", "f0.h0.l5", JOIN_ROW]);
    assert_eq!([9, 10, 11].map(after), [PUSH_ROW, GONE_ROW, "f0.h0.l11"], "the removed line with nothing beside it is a stop of its own, after the pairs");
    // k comes back the same way.
    let mut k = Script::new();
    k.key("G").key("k").key("k");
    assert_ne!(k.tree_run(SPLIT, &run).cursor(), "f1.h0.l5");
    let mut back = Script::new();
    for _ in 0..7 {
        back.key("j");
    }
    back.key("k");
    assert_eq!(back.tree_run(SPLIT, &run).cursor(), "f0.h0.l4", "seven rows down is the unchanged line under the pair, and k is the pair");
    // ] c and [ c: the hunks' headers; ] and [: the files'.
    let mut h = Script::new();
    h.quickly("]", "c");
    assert_eq!(h.tree_run(SPLIT, &run).cursor(), "f0.h0");
    h.quickly("]", "c");
    assert_eq!(h.tree_run(SPLIT, &run).cursor(), "f0.h1");
    h.quickly("[", "c");
    assert_eq!(h.tree_run(SPLIT, &run).cursor(), "f0.h0");
    h.key("]");
    assert_eq!(h.tree_run(SPLIT, &run).cursor(), "f1");
    h.key("[");
    assert_eq!(h.tree_run(SPLIT, &run).cursor(), "f0");
}

#[test]
fn search_finds_matches_on_either_half_and_the_footer_says_which_side_the_match_is_on() {
    let run = split_run();
    let position = |t: &Tree| t.text("change-position");
    // `drain(..)` is only on the old half of the pair, `drain(1..)` only on the new one.
    let mut old = Script::new();
    old.key("/").type_text("drain(..)").key("Enter");
    let t = old.tree_run(SPLIT, &run);
    assert_eq!(t.cursor(), PAIR_ROW);
    assert!(position(&t).ends_with("match on the old side"), "{}", position(&t));
    let mut new = Script::new();
    new.key("/").type_text("drain(1").key("Enter");
    let t = new.tree_run(SPLIT, &run);
    assert_eq!(t.cursor(), PAIR_ROW);
    assert!(position(&t).ends_with("match on the new side"), "{}", position(&t));
    // `joined` is on both halves of two pairs: n goes old, new, old, new, and N comes back.
    let mut s = Script::new();
    s.key("/").type_text("joined").key("Enter");
    let first = s.tree_run(SPLIT, &run);
    assert_eq!((first.cursor(), position(&first).ends_with("match on the old side")), (JOIN_ROW.to_owned(), true));
    s.key("n");
    let second = s.tree_run(SPLIT, &run);
    assert_eq!((second.cursor(), position(&second).ends_with("match on the new side")), (JOIN_ROW.to_owned(), true), "the same row, its other half");
    s.key("n");
    let third = s.tree_run(SPLIT, &run);
    assert_eq!((third.cursor(), position(&third).ends_with("match on the old side")), (PUSH_ROW.to_owned(), true));
    s.shifted("N");
    let back = s.tree_run(SPLIT, &run);
    assert_eq!((back.cursor(), position(&back).ends_with("match on the new side")), (JOIN_ROW.to_owned(), true));
    // A match on a line with one half has no side to name.
    let mut one = Script::new();
    one.key("/").type_text("out.sort").key("Enter");
    let t = one.tree_run(SPLIT, &run);
    assert_eq!(t.cursor(), REMOVED_ROW);
    assert!(!position(&t).contains("match on"), "{}", position(&t));
}

#[test]
fn a_press_on_the_old_number_selects_the_old_line_c_writes_a_note_on_it_and_the_composer_and_the_note_sit_under_the_pair_full_width() {
    let home = scratch();
    let run = |at: Option<f64>| Run { home: Some(&home), dwell_ms: Some("600000"), at, size: Some(SPLIT_WIDE), ..Run::default() };
    let mut s = Script::new();
    s.tap(&format!("{JOIN_ROW}/gutter/no"));
    let selected = s.tree_run(SPLIT, &run(None));
    assert_eq!(selected.selected(), [JOIN_ROW], "one row");
    assert!(selected.has_in(JOIN_ROW, "selected-old") && !selected.has_in(JOIN_ROW, "selected-new"), "the old half's line is the one selected");
    assert_ne!(selected.fill_in(JOIN_ROW, "code"), selected.fill_in(JOIN_ROW, "code-new"), "only the old half is washed in the selection's hue");
    s.key("c").type_text("Why the separator?");
    let open = s.tree_run(SPLIT, &run(None));
    let (row, compose, next) = (open.rect(JOIN_ROW), open.rect("f0.h0.compose"), open.rect(PUSH_ROW));
    assert!(compose[1] >= row[1] + row[3] - 0.5 && compose[1] + compose[3] <= next[1] + 0.5, "under the pair's row and above the next one: {row:?} {compose:?} {next:?}");
    // The card starts on the text edge (column C and its padding) and is as wide as the measure lets it be, inside the new half's right edge.
    let card = open.rect_in("f0.h0.compose", "composer");
    let (old_cell, new_cell) = (open.rect_in(JOIN_ROW, "code"), open.rect_in(JOIN_ROW, "code-new"));
    assert!((card[0] - old_cell[0] - 12.0).abs() < 0.5, "{card:?} {old_cell:?}");
    assert!(card[2] <= 640.0 && card[0] + card[2] <= new_cell[0] + new_cell[2] + 0.5, "at most the measure, inside the new half's right edge: {card:?} {new_cell:?}");
    s.primary("Enter");
    let saved = s.tree_run(SPLIT, &run(None));
    let (row, note) = (saved.rect(JOIN_ROW), saved.rect("f0.h0.n0"));
    assert!(note[1] >= row[1] + row[3] - 0.5, "the saved note is under the pair's row");
    let card = saved.rect_in("f0.h0.n0", "note");
    assert!((card[0] - saved.rect_in(JOIN_ROW, "text")[0]).abs() < 0.5 && card[0] + card[2] > saved.rect_in(JOIN_ROW, "text-new")[0], "the card spans both halves: {card:?}");
    assert_eq!(saved.text_in("f0.h0.n0", "body"), "Why the separator?");
    assert_eq!(saved.with_key("note-mark").len(), 1, "one mark in column A, on the pair's row");
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(session_in(&home).join("notes.json")).unwrap()).unwrap();
    let note = &stored["notes"][0];
    assert_eq!((&note["scope"], &note["lineIdx"], note.get("lineEnd")), (&json!("line"), &json!(6), None), "anchored to the removed line, index 6 of the hunk");
    // A press on the new number, and c: the added line (index 10 is the added `push` line of the next pair).
    let mut n = Script::new();
    n.tap(&format!("{PUSH_ROW}/gutter-new/nn")).key("c").type_text("The trim.").primary("Enter");
    let two = n.tree_run(SPLIT, &run(None));
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(session_in(&home).join("notes.json")).unwrap()).unwrap();
    let lines: Vec<u64> = stored["notes"].as_array().unwrap().iter().map(|n| n["lineIdx"].as_u64().unwrap()).collect();
    assert_eq!(lines, [6, 10], "the second note is on the added line, the first stays on the removed one");
    assert!(two.has("f0.h0.n1"));
    // With no selection, c on a pair writes on the new line.
    let mut plain = Script::new();
    for _ in 0..6 {
        plain.key("j");
    }
    plain.key("c").type_text("Why drain(1..)?").primary("Enter");
    let third = plain.tree_run(SPLIT, &run(None));
    assert_eq!(third.cursor(), PAIR_ROW);
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(session_in(&home).join("notes.json")).unwrap()).unwrap();
    let mut lines: Vec<u64> = stored["notes"].as_array().unwrap().iter().map(|n| n["lineIdx"].as_u64().unwrap()).collect();
    lines.sort_unstable();
    assert_eq!(lines, [4, 6, 10], "the new line of the pair (index 4), not the removed line before it");
}

#[test]
fn v_then_j_stretches_the_selection_a_row_at_a_time_in_the_split_layout() {
    let run = split_run();
    let mut s = Script::new();
    for _ in 0..6 {
        s.key("j");
    }
    s.shifted("V");
    assert_eq!(s.tree_run(SPLIT, &run).selected(), [PAIR_ROW]);
    s.key("j");
    let one = s.tree_run(SPLIT, &run);
    assert_eq!((one.selected(), one.cursor()), ([PAIR_ROW, "f0.h0.l5"].map(str::to_owned).to_vec(), "f0.h0.l5".to_owned()), "the pair and the line under it");
    // Another row down is the next pair: the selection is the lines of the hunk between its ends, so the rows between that hold any of them are in it.
    s.key("j");
    let two = s.tree_run(SPLIT, &run);
    assert_eq!(two.cursor(), JOIN_ROW);
    assert_eq!(two.selected(), [PAIR_ROW, "f0.h0.l5", JOIN_ROW, PUSH_ROW, GONE_ROW].map(str::to_owned).to_vec());
    assert!(two.has_in(PUSH_ROW, "selected-old") && !two.has_in(PUSH_ROW, "selected-new"), "the next pair's old line is between the ends, its new line is not");
    assert!(two.has_in(JOIN_ROW, "selected-old") && two.has_in(JOIN_ROW, "selected-new"));
}

#[test]
fn a_pair_is_read_with_both_its_lines_after_the_dwell_and_the_figure_counts_both() {
    // A window that shows the first two pairs and nothing of the third (the dwell is the real 600 ms): 28 pt taller than it was, for the header's second row.
    let run = Run { size: Some("1600x358"), ..Run::default() };
    let mut s = Script::new();
    let t = s.t;
    s.key("j");
    let read = s.tree_run(SPLIT, &Run { at: Some(t + READ_BY + 0.2), ..run });
    assert_eq!(read.seen_rows(), [PAIR_ROW, JOIN_ROW], "one mark for each pair's row");
    assert_eq!(read.figure(), "4 of 21 lines seen \u{b7} 0 of 3 hunks viewed", "the removed line and the added line of each are seen");
    // Nothing before the dwell is over.
    let early = s.tree_run(SPLIT, &Run { at: Some(t + 0.5), size: Some("1600x358"), ..Run::default() });
    assert!(early.seen_rows().is_empty() && early.figure().starts_with("0 of 21"));
}

#[test]
fn hide_whitespace_makes_a_whitespace_only_pair_one_untinted_row_in_the_split_layout_and_the_figures_agree_with_unified() {
    let run = split_run();
    // The reindented pair (`f0.h1.l5`, the tab against eight spaces): tinted, with its words marked, while shown.
    let shown = Script::new().tree_run(SPLIT, &run);
    assert_ne!(shown.fill_in("f0.h1.l5", "code"), shown.fill_in("f0.h1.l0", "code"));
    assert_eq!(shown.figure(), "0 of 21 lines seen \u{b7} 0 of 3 hunks viewed");
    let mut s = Script::new();
    s.key(" ").key("w");
    let hidden = s.tree_run(SPLIT, &run);
    assert_eq!(hidden.figure(), "0 of 16 lines seen \u{b7} 0 of 3 hunks viewed \u{b7} 5 whitespace-only not counted");
    assert!(hidden.has("f0.h1.l5") && hidden.has("f0.h1.l6"), "the pairs stay rows");
    for half in ["code", "code-new"] {
        assert_eq!(hidden.fill_in("f0.h1.l5", half), hidden.fill_in("f0.h1.l0", half), "{half}: untinted, as an unchanged line is");
    }
    assert_eq!((hidden.fill_in("f0.h1.l5", "bar"), hidden.fill_in("f0.h1.l5", "bar-new")), ("#00000000".to_owned(), "#00000000".to_owned()));
    assert!(hidden.has_in("f0.h1.l5", "quiet-mark"), "the faint mark in column A");
    assert_eq!((hidden.text_in("f0.h1.l5", "text").trim(), hidden.text_in("f0.h1.l5", "text-new").trim()), ("let a = 1;", "let a = 1;"), "the old text on the left and the new on the right");
    // A real change keeps its tint.
    assert_ne!(hidden.fill_in(PAIR_ROW, "code"), hidden.fill_in(CONTEXT_ROW, "code"));
    // The same figures as in the unified layout.
    let mut u = Script::new();
    u.key(" ").key("v").key(" ").key("w");
    assert_eq!(u.tree_run(SPLIT, &run).figure(), hidden.figure());
}

#[test]
fn wrapped_lines_in_the_split_layout_wrap_each_half_in_its_own_column_and_the_row_is_as_tall_as_the_taller_half() {
    let run = split_run();
    let mut s = Script::new();
    s.key(" ").key("l");
    let t = s.tree_run(SPLIT, &run);
    let long = "f0.h1.l9";
    let row = t.rect(long);
    assert!(row[3] >= 3.0 * 20.0, "170 characters in a column of about 440 points take four lines: {row:?}");
    // Both halves, their gutters and their washes are the row's whole height, and nothing scrolls sideways.
    for key in ["gutter", "code", "divider", "gutter-new", "code-new"] {
        let r = t.rect_in(long, key);
        assert!((r[3] - row[3]).abs() < 0.5, "{key}: {r:?} in a row {row:?}");
    }
    assert_eq!(t.rect("rows")[2], t.rect("scroll")[2]);
    // Each half's text is in its own column: the old text in the old, the new in the new.
    let (old, new) = (t.rect_in(long, "text"), t.rect_in(long, "text-new"));
    assert!(old[0] + old[2] <= t.rect_in(long, "divider")[0] + 0.5 && new[0] >= t.rect_in(long, "divider")[0], "{old:?} {new:?}");
    assert!(old[3] >= 3.0 * 20.0 && new[3] >= 3.0 * 20.0);
    // The number and the mark sit on the first line of the row, as unified rows do.
    assert!(t.rect_in(long, "nn")[3] >= 20.0 && (t.rect_in(long, "no")[1] - row[1]).abs() < 0.5);
    // A short row is a line high.
    assert_eq!(t.rect(CONTEXT_ROW)[3], 20.0);
}

#[test]
fn z_l_and_z_h_scroll_both_halves_together_by_one_offset_and_the_gutters_stay() {
    let run = split_run();
    let before = Script::new().tree_run(SPLIT, &run);
    let mut s = Script::new();
    s.key("z").key("l");
    let one = s.tree_run(SPLIT, &run);
    let shift = |t: &Tree, row: &str, key: &str| t.rect_in(row, key)[0] - before.rect_in(row, key)[0];
    for row in [CONTEXT_ROW, PAIR_ROW, JOIN_ROW] {
        assert!((shift(&one, row, "text") + 62.4).abs() < 0.01, "{row}: the old half's text moved eight columns left");
        assert!((shift(&one, row, "text-new") + 62.4).abs() < 0.01, "{row}: and so did the new half's");
        for fixed in ["gutter", "no", "nn", "code", "code-new", "divider"] {
            assert!(shift(&one, row, fixed).abs() < 0.01, "{row}/{fixed} stays");
        }
    }
    s.key("z").key("l").key("z").key("h");
    let again = s.tree_run(SPLIT, &run);
    assert!((shift(&again, PAIR_ROW, "text") + 62.4).abs() < 0.01 && (shift(&again, PAIR_ROW, "text-new") + 62.4).abs() < 0.01, "right, right, left: one step");
    s.key("z").key("h");
    assert!(shift(&s.tree_run(SPLIT, &run), PAIR_ROW, "text").abs() < 0.01, "and back at the start");
}

#[test]
fn the_cursor_a_note_and_the_step_rail_are_the_same_in_the_split_layout_and_an_added_file_is_unified() {
    // The split rows of the added file are its unified ones.
    let t = Script::new().tree_run(SPLIT, &split_run());
    for i in 0..6 {
        assert!(t.has(&format!("f1.h0.l{i}")), "line {i} of the added file is a row");
        assert!(!t.has_in(&format!("f1.h0.l{i}"), "divider"));
    }
    // Pressing a row moves the cursor to it, a pair too.
    let mut s = Script::new();
    s.tap(&format!("{JOIN_ROW}/code-new"));
    assert_eq!(s.tree_run(SPLIT, &split_run()).cursor(), JOIN_ROW);
    let mut o = Script::new();
    o.tap(&format!("{JOIN_ROW}/code"));
    assert_eq!(o.tree_run(SPLIT, &split_run()).cursor(), JOIN_ROW);
}

// ---- the keyboard after something floating over the view closes ---------------------------------------------------------------

/// The Diff options menu's trigger. It is the only way the menu opens: it has no key and no palette command (its options have both).
const OPTIONS: &str = "change-options";
const OPTIONS_MENU: &str = "change-options-menu-menu";

/// After the steps `leave` scripts, the view has the keyboard: `j` moves the cursor one row down with nothing focused, nothing floating and the
/// footer saying the view's own hint for that row (the one a plain `j` from the start shows), and `Space` starts a sequence instead of pressing
/// a button (the footer's pending keys say `space`). The steps must leave the cursor where the scene starts it.
fn the_view_has_the_keys_after(scene: &str, run: &Run, leave: impl Fn(&mut Script)) {
    the_view_has_the_keys_after_from(scene, run, &[], leave);
}

/// [`the_view_has_the_keys_after`], the plain run being the keys `start` and then `j` (a scene that does not start in Review).
fn the_view_has_the_keys_after_from(scene: &str, run: &Run, start: &[&str], leave: impl Fn(&mut Script)) {
    let script = || {
        let mut s = Script::new();
        leave(&mut s);
        s
    };
    let mut j = script();
    j.key("j");
    let moved = j.tree_run(scene, run);
    let mut plain = Script::new();
    for key in start {
        plain.key(key);
    }
    plain.key("j");
    let expected = plain.tree_run(scene, run);
    assert_eq!(moved.rows(), expected.rows(), "{scene}: j moved the cursor one row");
    assert_eq!(moved.cursor(), expected.cursor());
    assert_eq!(moved.focused(), None, "{scene}: nothing holds the keyboard");
    assert!(!moved.has(OPTIONS_MENU) && !moved.has("confirm-ok") && !moved.has("change-files-picker-content"), "{scene}: nothing floats over the view");
    assert_eq!(moved.text("change-hint"), expected.text("change-hint"), "{scene}: the footer has the view's hint");
    let mut space = script();
    space.key(" ");
    let leader = space.tree_run(scene, run);
    assert_eq!(leader.text("change-pending"), "space", "{scene}: Space starts a sequence");
    assert_eq!(leader.focused(), None, "{scene}: and pressed nothing");
}

/// After the steps `leave` scripts over the player (where the Regenerate button is: Review's sub-bar has none), it has the keyboard: nothing floats,
/// nothing holds the keys, the player is where a plain run leaves it, and `Space` is the player's play and not a press of a button.
fn the_player_has_the_keys_after(leave: impl Fn(&mut Script)) {
    let expected = Script::new().tree(WALK);
    let mut s = Script::new();
    leave(&mut s);
    let after = s.tree(WALK);
    assert_eq!(after.focused(), None, "nothing holds the keyboard");
    assert!(!after.has("confirm-ok") && !after.has("confirm-cancel"), "nothing floats over the player");
    assert_eq!(observed(&after), observed(&expected), "the player is where it was");
    let mut spaced = Script::new();
    leave(&mut spaced);
    spaced.key("p");
    let played = spaced.tree(WALK);
    assert_eq!(played.focused(), None);
    assert_eq!(played.walk_position(), "Step 1 of 3 \u{b7} 1x \u{b7} playing", "p is the player's play");
}

#[test]
fn menu_focus_escape_closes_the_menu_opened_by_its_button_and_the_view_has_the_keys() {
    let mut s = Script::new();
    s.tap(OPTIONS);
    let open = s.tree(REVIEW);
    assert!(open.has(OPTIONS_MENU) && open.focused().is_some_and(|p| p.contains("change-options-menu-item")), "the menu has the keyboard while open");
    s.key("Escape");
    let closed = s.tree(REVIEW);
    assert!(!closed.has(OPTIONS_MENU));
    assert_eq!(closed.focused(), None, "not handed back to the button");
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap(OPTIONS).key("Escape");
    });
}

#[test]
fn menu_focus_a_press_outside_closes_the_menu_and_the_view_has_the_keys() {
    // The press lands on the header's figures, under the menu's scrim: it closes the menu and does nothing else.
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap(OPTIONS).tap("change-files-viewed");
    });
}

#[test]
fn menu_focus_choosing_an_item_by_press_keeps_the_menu_open_and_the_next_key_of_the_view_closes_it_and_is_the_view_s() {
    let mut s = Script::new();
    s.tap(OPTIONS).tap("change-options-menu-item2");
    let picked = s.tree(REVIEW);
    assert!(picked.has(OPTIONS_MENU), "a pick keeps the menu open");
    assert_eq!(picked.rect("rows")[2], picked.rect("scroll")[2], "Wrap lines is on");
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap(OPTIONS).tap("change-options-menu-item2");
    });
    // Escape after the pick closes it the same way.
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap(OPTIONS).tap("change-options-menu-item2").key("Escape");
    });
}

#[test]
fn menu_focus_choosing_an_item_by_enter_keeps_the_menu_open_and_the_next_key_of_the_view_closes_it_and_is_the_view_s() {
    // Opened on its checked item (Fill); the first arrow shows the highlight there, the second goes up to Wrap lines.
    let mut s = Script::new();
    s.tap(OPTIONS).key("Up").key("Up").key("Enter");
    let picked = s.tree(REVIEW);
    assert!(picked.has(OPTIONS_MENU), "a pick keeps the menu open");
    assert_eq!(picked.rect("rows")[2], picked.rect("scroll")[2], "Enter picked Wrap lines");
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap(OPTIONS).key("Up").key("Up").key("Enter");
    });
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap(OPTIONS).key("Up").key("Up").key("Enter").key("Escape");
    });
}

#[test]
fn menu_focus_an_option_s_space_key_while_the_menu_is_open_sets_that_option_closes_the_menu_and_the_view_has_the_keys() {
    let run = no_dwell();
    let mut s = Script::new();
    s.tap(OPTIONS).key(" ").key("w");
    let hidden = s.tree_run(SPACES, &run);
    assert!(hidden.figure().ends_with("17 whitespace-only not counted") && hidden.has("f0.h1.ws"), "space w hid the whitespace changes: {}", hidden.figure());
    assert!(!hidden.has(OPTIONS_MENU), "and closed the menu");
    assert!(hidden.rect("rows")[2] > hidden.rect("scroll")[2], "Wrap lines, where `w` would have moved the menu's highlight, is still off");
    the_view_has_the_keys_after_from(SPACES, &run, &[" ", "w"], |s| {
        s.tap(OPTIONS).key(" ").key("w");
    });
}

#[test]
fn menu_focus_escape_closes_only_the_menu_and_not_the_selection_under_it() {
    let start = Script::new().tree(NOTES);
    let selected = start.selected();
    assert!(!selected.is_empty(), "the scene has a selection");
    let mut s = Script::new();
    s.tap(OPTIONS).key("Escape");
    let closed = s.tree(NOTES);
    assert!(!closed.has(OPTIONS_MENU));
    assert_eq!(closed.selected(), selected, "the selection is still there");
    assert!(closed.has_changes_tab() && closed.changes_tab_selected(), "and the view is open in front");
    s.key("Escape");
    assert!(s.tree(NOTES).selected().is_empty(), "the next Escape is the view's: it clears the selection");
}

#[test]
fn closing_the_file_jump_by_escape_leaves_the_keys_with_the_view_whether_its_button_or_its_key_opened_it() {
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap("change-files").key("Escape");
    });
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.key(" ").key("f").key("Escape");
    });
}

#[test]
fn closing_the_replace_walkthrough_dialog_leaves_the_keys_with_the_view() {
    // Regenerate is a tool of Walkthrough mode only: Review's sub-bar has no button that spends a model run.
    assert!(!Script::new().tree(STEPS).has("change-generate"), "Review has no Regenerate");
    let mut s = Script::new();
    s.tap("change-generate");
    assert!(s.tree(WALK).has("confirm-ok"), "the sub-bar's button asks first");
    the_player_has_the_keys_after(|s| {
        s.tap("change-generate").key("Escape");
    });
    the_player_has_the_keys_after(|s| {
        s.tap("change-generate").tap("confirm-cancel");
    });
}

#[test]
fn pressing_outside_the_file_jump_closes_it_and_only_that_and_the_view_has_the_keys() {
    // The popover's scrim takes the press: the cursor stays where it was (the press does not reach the diff row under it) and the keys are the view's.
    let mut open = Script::new();
    open.tap("change-files");
    assert!(open.tree(REVIEW).has("change-files-picker-content"), "the jump is open before the press");
    let mut s = Script::new();
    s.tap("change-files").tap("f0.h0.l10");
    let closed = s.tree(REVIEW);
    assert!(!closed.has("change-files-picker-content"), "a press on the diff closes it");
    assert_eq!(closed.cursor(), "f0", "and is not also a press on the row");
    assert_eq!(closed.focused(), None);
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap("change-files").tap("f0.h0.l10");
    });
    // The same where the jump was opened by its key, and with the press on the header.
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.key(" ").key("f").tap("f0.h0.l10");
    });
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap("change-files").tap("change-files-viewed");
    });
}

#[test]
fn pressing_the_scrim_of_the_replace_walkthrough_dialog_closes_it_and_the_view_has_the_keys() {
    // The dialog closes on a press outside it, as the kit's dialogs do (the Escape and Cancel tests are above): nothing is replaced, the press
    // does not reach what is under the scrim, and the keys are the view's.
    let mut open = Script::new();
    open.tap("change-generate");
    assert!(open.tree(WALK).has("confirm-ok"), "the dialog is open before the press");
    let mut s = Script::new();
    s.tap("change-generate").tap("walk-play");
    let closed = s.tree(WALK);
    assert!(!closed.has("confirm-ok") && !closed.has("confirm-cancel"), "a press on the scrim closes it");
    assert!(closed.walk_position().ends_with("paused"), "and is not also a press on the play button under it");
    the_player_has_the_keys_after(|s| {
        s.tap("change-generate").tap("walk-play");
    });
    the_player_has_the_keys_after(|s| {
        s.tap("change-generate").tap("change-steps-done");
    });
}

#[test]
fn closing_the_notes_list_the_summary_and_the_repository_search_leaves_the_keys_with_the_view() {
    the_view_has_the_keys_after(NOTES, &Run::default(), |s| {
        s.key(" ").key("n").key("Escape");
    });
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.key(" ").key("e").key("Escape");
    });
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.key(" ").key("g").key("Escape");
    });
}

#[test]
fn leaving_the_file_tree_s_filter_leaves_the_keys_with_the_view() {
    let run = wide();
    let mut s = Script::new();
    s.tap("change-tree-filter").type_text("pa");
    assert!(s.tree_run("change-tree", &run).focused().is_some_and(|p| p.contains("change-tree-filter")), "the filter has the keyboard");
    the_view_has_the_keys_after("change-tree", &run, |s| {
        s.tap("change-tree-filter").type_text("pa").key("Escape");
    });
}

#[test]
fn pressing_the_request_link_leaves_the_keys_with_the_view() {
    // The link runs the platform's opener: a stand-in on PATH records the address instead.
    let bin = scratch();
    let opened = bin.join("opened.txt");
    for name in ["xdg-open", "open"] {
        let path = bin.join(name);
        std::fs::write(&path, format!("#!/bin/sh\necho \"$@\" >> '{}'\n", opened.display())).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let env = [("PATH", path.as_str())];
    let run = Run { env: &env, ..Run::default() };
    the_view_has_the_keys_after("change-request", &run, |s| {
        s.tap("change-request");
    });
    let said = std::fs::read_to_string(&opened).unwrap_or_default();
    assert!(said.lines().count() >= 2 && said.lines().all(|l| l == "https://gitlab.com/acme/rundr/-/merge_requests/565"), "the press opened the request: {said:?}");
}

#[test]
fn choose_model_then_review_leaves_the_keys_with_the_view() {
    // "Choose model…" opens the Settings page at the walkthrough model (it replaces the panes under the tab strip); Escape is the way back to the Changes view,
    // and then the view has the keys again.
    the_view_has_the_keys_after_from("change-auth-failed", &Run::default(), &["2"], |s| {
        s.tap("change-choose-model").key("Escape").key("2");
    });
}

// ---- the walkthrough's own buttons: a press leaves the keys with the view -----------------------------------------------------
//
// A focused button takes Space (and with it the start of every sequence, and the player's play and pause) before the window's keys do. So after
// a press on one of the transport's buttons or a card's the next Space must be the view's, and the button must not have been pressed twice.

/// What the run must agree on between a press on a button and the key that does the same: who has the keyboard, and where the player is
/// (the step, the speed, playing or paused) or, in Review, the cursor and the keys pending.
fn observed(t: &Tree) -> Vec<String> {
    let mut o = vec![format!("focused={:?}", t.focused())];
    if t.has("walk-transport") {
        o.push(t.walk_position());
        o.push(t.text("step-count"));
    } else {
        o.push(format!("{} {:?}", t.cursor(), t.rows()));
        o.extend(t.texts("change-pending"));
    }
    o
}

/// Pressing `button` and then each of Space, `l` and `j` leaves the view where its key `same` and then that key do, with nothing focused.
/// `before` are keys pressed first; `wait` is how long a press takes to settle.
fn a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(scene: &str, run: &Run, before: &[&str], button: &str, same: &[&str], wait: f64) {
    for follow in [" ", "l", "j"] {
        let script = |first: &dyn Fn(&mut Script)| {
            let mut s = Script::new();
            for key in before {
                s.key(key);
            }
            first(&mut s);
            s.wait(wait).key(follow);
            s
        };
        let pressed = script(&|s| {
            s.tap(button);
        })
        .tree_run(scene, run);
        let keyed = script(&|s| {
            for key in same {
                s.key(key);
            }
        })
        .tree_run(scene, run);
        assert_eq!(pressed.focused(), None, "{button} then {follow:?}: the button does not hold the keyboard");
        assert_eq!(observed(&pressed), observed(&keyed), "{button} then {follow:?}: the same as {same:?} then {follow:?}");
    }
}

#[test]
fn previous_leaves_the_keys_with_the_player() {
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &["l"], "walk-prev", &["h"], 0.0);
}

#[test]
fn next_leaves_the_keys_with_the_player_and_is_pressed_once() {
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &[], "walk-next", &["l"], 0.0);
    // `p` after the press is the player's play, once: the step stays where the press put it.
    let mut s = Script::new();
    s.tap("walk-next").key("p");
    assert_eq!(s.tree(WALK).walk_position(), "Step 2 of 3 \u{b7} 1x \u{b7} playing", "next was pressed once");
}

#[test]
fn play_leaves_the_keys_with_the_player() {
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &[], "walk-play", &["p"], 0.2);
}

#[test]
fn the_speed_button_leaves_the_keys_with_the_player_and_is_pressed_once() {
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &[], "walk-speed", &[">"], 0.0);
    let mut s = Script::new();
    s.tap("walk-speed").key("p");
    assert_eq!(s.tree(WALK).walk_position(), "Step 1 of 3 \u{b7} 1.25x \u{b7} playing", "the speed was pressed once");
}

#[test]
fn a_segment_of_the_scrubber_leaves_the_keys_with_the_player() {
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &[], "scrub-1", &["l"], 0.0);
}

#[test]
fn open_in_review_leaves_the_keys_with_review() {
    // "Open in Review" is the code panel's head row now (it was a button of the transport): the press and `Enter` are the same.
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &[], "walk-code-head", &["Enter"], 0.5);
    the_view_has_the_keys_after_from(WALK, &Run::default(), &["Enter"], |s| {
        s.tap("walk-code-head");
    });
}

#[test]
fn open_in_review_for_a_step_that_is_not_in_the_diff_leaves_the_keys_with_the_player() {
    // The model's own walkthrough has no hunk in the fixture's diff: the press is refused with a toast and the player stays, so the button
    // must not be where Space goes next (it would be refused again instead of playing).
    let run = big("1000x640");
    let mut s = Script::new();
    s.tap("walk-code-head").wait(0.3);
    let refused = s.tree_run(WALK_FILE, &run);
    assert!(refused.has("walk-stage") && says(&refused, "is not in this diff"), "the press was refused and the player is still there");
    assert_eq!(refused.focused(), None);
    s.key("p");
    let spaced = s.tree_run(WALK_FILE, &run);
    assert_eq!(spaced.focused(), None);
    assert_eq!(spaced.walk_position(), "Step 1 of 6 \u{b7} 1x \u{b7} playing", "p is the player's play");
}

#[test]
fn recentre_leaves_the_keys_with_the_player() {
    // A window where the drawing is larger than its stage: panned by hand, the button shows (see the diagram's pan tests).
    let run = big("620x1237");
    let mut s = Script::new();
    s.shifted("H").wait(0.3).tap("walk-recentre").wait(1.0).key("p");
    let pressed = s.tree_run(WALK_FILE, &run);
    let mut k = Script::new();
    k.shifted("H").wait(0.3).key("0").wait(1.0).key("p");
    let keyed = k.tree_run(WALK_FILE, &run);
    assert!(!pressed.has("walk-recentre"), "the press went back to the step's focus");
    assert_eq!(pressed.focused(), None);
    assert_eq!(observed(&pressed), observed(&keyed), "p after the press is the player's: it plays");
    assert_eq!(pressed.walk_position(), "Step 1 of 6 \u{b7} 1x \u{b7} playing");
}

#[test]
fn the_mute_button_leaves_the_keys_with_the_player_where_there_is_one() {
    // The narration is spoken on macOS only: elsewhere the button is not drawn (so it is unproven on this machine: it is the same `leaves_keys` line).
    let drawn = Script::new().tree(WALK).has("walk-mute");
    assert_eq!(drawn, cfg!(target_os = "macos"), "the mute button is on a Mac and nowhere else");
    if !drawn {
        return;
    }
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &[], "walk-mute", &[" ", "u"], 0.0);
}

#[test]
fn the_empty_card_s_generate_button_leaves_the_keys_with_the_view_and_space_does_not_press_it_again() {
    let g = Git::new("gen-leaves", true);
    g.fake.set(Mode::Hang);
    // The run goes on until Cancel, the card's other button, ends it: the card has its button again, and Space after it starts nothing.
    let mut s = Script::new();
    s.tap("change-generate").wait(1.2).tap("change-generate-cancel").wait(1.5);
    let before = g.fake.calls();
    let back = g.tree(&s, None);
    assert!(back.has("change-generate"), "the card has its button again");
    assert_eq!(back.focused(), None, "and it is not focused");
    assert_eq!(g.fake.calls() - before, 1, "the model was asked once, for the press");
    s.key(" ").wait(1.5);
    let before = g.fake.calls();
    let spaced = g.tree(&s, None);
    assert!(spaced.has("change-generate") && !spaced.has("change-generate-cancel"), "Space started nothing");
    assert_eq!(g.fake.calls() - before, 1, "the model was asked for the press and not again for Space");
    assert_eq!(spaced.focused(), None);
}

#[test]
fn try_again_leaves_the_keys_with_the_view_and_space_does_not_press_it_again() {
    let g = Git::new("gen-try", true);
    g.fake.set(Mode::Exit1);
    let mut s = Script::new();
    s.tap("change-generate").wait(3.0);
    let failed = g.tree(&s, None);
    assert!(failed.has("change-try-again") && failed.has("change-choose-model"), "the failure card");
    assert_eq!(g.fake.calls(), 1);
    // Try again runs once, and Space, `l` and `j` after it run nothing.
    for follow in [" ", "l", "j"] {
        let mut s = Script::new();
        s.tap("change-generate").wait(3.0).tap("change-try-again").wait(3.0).key(follow).wait(3.0);
        let calls = g.fake.calls();
        let tree = g.tree(&s, None);
        assert_eq!(tree.focused(), None, "after Try again and {follow:?}");
        assert_eq!(g.fake.calls() - calls, 2, "{follow:?}: the script's two runs, the generate and Try again, and nothing more");
        assert!(tree.has("change-try-again"), "the card after the second failure");
    }
}

#[test]
fn choose_model_leaves_the_keys_with_the_view_and_space_does_not_press_it_again() {
    // It opens the Settings page (a headless run ignores that): nothing holds the keyboard after it.
    let g = Git::new("gen-choose", true);
    g.fake.set(Mode::Exit1);
    for follow in [" ", "l", "j"] {
        let mut s = Script::new();
        s.tap("change-generate").wait(3.0).tap("change-choose-model").key(follow);
        assert_eq!(g.tree(&s, None).focused(), None, "after Choose model… and {follow:?}");
    }
    for follow in [" ", "l", "j"] {
        let mut s = Script::new();
        s.tap("change-choose-model").key(follow);
        assert_eq!(s.tree("change-auth-failed").focused(), None, "the scene's card, after Choose model… and {follow:?}");
    }
}

#[test]
fn the_replace_dialog_s_own_buttons_stay_focusable_and_tab_reaches_them() {
    let mut s = Script::new();
    s.tap("change-generate");
    let open = s.tree(WALK);
    assert!(open.focused().is_some_and(|p| p.contains("confirm-cancel")), "the dialog opens on Cancel: {:?}", open.focused());
    // Tab goes on to the Danger button and round; both are Tab stops.
    s.key("Tab");
    let second = s.tree(WALK);
    assert!(second.focused().is_some_and(|p| p.contains("confirm-ok")), "Tab reaches Regenerate: {:?}", second.focused());
    s.key("Tab");
    assert!(s.tree(WALK).focused().is_some_and(|p| !p.contains("confirm-ok")), "and goes on");
    // The press on a dialog button is a press that takes the keyboard like any button's: Cancel closes it, and the view has the keys.
    the_player_has_the_keys_after(|s| {
        s.tap("change-generate").tap("confirm-cancel");
    });
}

// ---- jumps while whitespace changes are hidden --------------------------------------------------------------------------------
//
// `change-spaces-steps` is the whitespace fixture with "hide whitespace changes" on and a walkthrough of four steps: step 1 starts on the removed
// half of a whitespace-only pair (drawn with its added twin, line 6), step 2 on an added half, step 3 in a hunk that is one bar (`f0.h1.ws`) and
// step 4 in a file that is one (`f1.h0.ws`). A jump to a line goes to the row that stands for it and opens a bar; it never lands on a row that is not there.

const HIDDEN_STEPS: &str = "change-spaces-steps";

/// Whether each of `rows` carries the wash of a step's excerpt: its fill is `reference`'s (a row that is in the excerpt, whatever its kind: the wash
/// takes the place of the tint of a changed line and of the cursor's colour), which is not the plain context line's (`f0.h0.l0`).
fn washed(t: &Tree, reference: &str, rows: &[&str]) -> Vec<bool> {
    let (plain, wash) = (t.fill_in("f0.h0.l0", "f0.h0.l0"), t.fill_in(reference, reference));
    assert_ne!(wash, plain, "{reference} is washed");
    rows.iter().map(|r| t.fill_in(r, r) == wash).collect()
}

/// A window tall enough for every row of the fixture's first file, so a row opened under the pointer is built and can be pressed.
fn tall() -> Run<'static> {
    Run { size: Some("1280x1700"), ..Run::default() }
}

#[test]
fn the_rail_puts_the_cursor_on_the_row_drawn_for_a_whitespace_line_and_opens_a_bar() {
    let start = Script::new().tree_run(HIDDEN_STEPS, &wide());
    assert!(start.has("f0.h1.ws") && start.has("f1.h0.ws") && !start.has("f0.h1"), "the two whitespace-only hunks are bars");
    // Step 1 starts on removed line 2, which has no row: its twin, line 6, is where the cursor goes.
    let mut s = Script::new();
    s.tap("step-0");
    let first = s.tree_run(HIDDEN_STEPS, &wide());
    assert_eq!(first.cursor(), "f0.h0.l6");
    assert!(first.has("f0.h1.ws"), "and nothing else was opened");
    // Step 2 starts on an added half: its own row.
    assert_eq!(Script::new().tap("step-1").tree_run(HIDDEN_STEPS, &wide()).cursor(), "f0.h0.l6");
    // Step 3 is in a bar: the bar opens, and the cursor is on the line that stands for the excerpt's first.
    let third = Script::new().tap("step-2").tree_run(HIDDEN_STEPS, &wide());
    assert_eq!(third.cursor(), "f0.h1.l4");
    assert!(!third.has("f0.h1.ws") && third.has("f0.h1") && third.has("f0.h1.l5") && third.has("f1.h0.ws"), "that bar is open, the other is still one");
    // Step 4 is in a file that is one bar.
    let fourth = Script::new().tap("step-3").tree_run(HIDDEN_STEPS, &wide());
    assert_eq!(fourth.cursor(), "f1.h0.l4");
    assert!(!fourth.has("f1.h0.ws"));
    // Enter on the rail's row does the same as a press.
    let mut e = Script::new();
    e.key(" ").key("s").key("j").key("j").key("Enter");
    assert_eq!(e.tree_run(HIDDEN_STEPS, &wide()).cursor(), "f0.h1.l4");
    // With the changes shown, every line is its own row: the excerpt starts where it says.
    let mut shown = Script::new();
    shown.key(" ").key("w").tap("step-0");
    assert_eq!(shown.tree_run(HIDDEN_STEPS, &wide()).cursor(), "f0.h0.l2");
    let mut shown = Script::new();
    shown.key(" ").key("w").tap("step-2");
    assert_eq!(shown.tree_run(HIDDEN_STEPS, &wide()).cursor(), "f0.h1.l2");
}

#[test]
fn open_in_review_from_the_player_goes_to_the_same_rows_and_washes_the_rows_that_stand_for_the_excerpt() {
    // Step 1: removed halves 2..=5, drawn as the rows of 6..=9: those are washed, and the cursor is on the first.
    let mut s = Script::new();
    s.key("1").key("Enter");
    let first = s.tree_run(HIDDEN_STEPS, &tall());
    assert!(!first.has("walk-stage"), "Review is in front");
    assert_eq!(first.cursor(), "f0.h0.l6");
    assert_eq!(washed(&first, "f0.h0.l7", &["f0.h0.l6", "f0.h0.l7", "f0.h0.l8", "f0.h0.l9", "f0.h0.l10", "f0.h0.l11", "f0.h0.l1"]), [true, true, true, true, false, false, false]);
    // The wash goes after its moment.
    let mut later = Script::new();
    later.key("1").key("Enter").wait(1.5);
    let gone = later.tree_run(HIDDEN_STEPS, &tall());
    assert_eq!(gone.fill_in("f0.h0.l7", "f0.h0.l7"), gone.fill_in("f0.h0.l0", "f0.h0.l0"), "the pair's row is plain again");
    // Step 2 (the next step, Enter again): 6..=13, the twins and the real changes.
    let mut s = Script::new();
    s.key("1").key("l").key("Enter");
    let second = s.tree_run(HIDDEN_STEPS, &tall());
    assert_eq!(second.cursor(), "f0.h0.l6");
    assert_eq!(washed(&second, "f0.h0.l7", &["f0.h0.l6", "f0.h0.l9", "f0.h0.l11", "f0.h0.l12", "f0.h0.l13", "f0.h0.l14", "f0.h0.l1"]), [true, true, true, true, true, false, false]);
    // Step 3: the bar opens and both rows that stand for the excerpt are washed.
    let mut s = Script::new();
    s.key("1").key("l").key("l").key("Enter");
    let third = s.tree_run(HIDDEN_STEPS, &tall());
    assert_eq!(third.cursor(), "f0.h1.l4");
    assert!(!third.has("f0.h1.ws") && third.has("f1.h0.ws"));
    assert_eq!(washed(&third, "f0.h1.l4", &["f0.h1.l4", "f0.h1.l5", "f0.h1.l0", "f0.h1.l6"]), [true, true, false, false]);
    // Step 4, and the button does the same as the key.
    let mut s = Script::new();
    s.key("1").key("l").key("l").key("l").tap("walk-code-head");
    let fourth = s.tree_run(HIDDEN_STEPS, &tall());
    assert_eq!(fourth.cursor(), "f1.h0.l4");
    assert!(!fourth.has("f1.h0.ws"));
}

#[test]
fn w_goes_back_to_the_step_from_a_bar_and_from_a_pair_s_row() {
    // On the bar of the whitespace-only hunk (]c twice from the top: the first hunk, then that bar): step 3.
    let mut s = Script::new();
    s.quickly("]", "c").quickly("]", "c");
    assert_eq!(s.tree_run(HIDDEN_STEPS, &tall()).cursor(), "f0.h1.ws");
    s.key("w");
    let player = s.tree_run(HIDDEN_STEPS, &tall());
    assert!(player.has("walk-stage"));
    assert_eq!(player.text("step-count"), "Step 3 of 4");
    // On a row that stands for a pair: line 8 is drawn for removed line 4, which step 1 holds, and is in step 2 (6..=13) itself. Both hold it, so
    // the step the player is on wins (the player opens on step 1)...
    let mut p = Script::new();
    p.tap("f0.h0.l8/gutter/nn").key("w");
    assert_eq!(p.tree_run(HIDDEN_STEPS, &tall()).text("step-count"), "Step 1 of 4");
    // ...and on step 2 it is step 2.
    let mut q = Script::new();
    q.key("1").key("l").key("2").tap("f0.h0.l8/gutter/nn").key("w");
    assert_eq!(q.tree_run(HIDDEN_STEPS, &tall()).text("step-count"), "Step 2 of 4");
    // Open in Review and `w` come back to the same step.
    let mut r = Script::new();
    r.key("1").key("l").key("l").key("Enter").key("w");
    assert_eq!(r.tree_run(HIDDEN_STEPS, &tall()).text("step-count"), "Step 3 of 4");
}

#[test]
fn the_tree_s_jump_to_a_file_of_whitespace_changes_lands_on_its_header_and_nothing_opens() {
    let run = Run { size: Some("1600x800"), ..Run::default() };
    let mut s = Script::new();
    s.tap("src/layout.rs");
    let layout = s.tree_run(HIDDEN_STEPS, &run);
    assert_eq!(layout.cursor(), "f1", "the file's header");
    assert!(layout.has("f1.h0.ws"), "its bar is still a bar: a jump to a file is not a jump to a line");
    s.tap("src/table.rs");
    assert_eq!(s.tree_run(HIDDEN_STEPS, &run).cursor(), "f2");
    s.tap("src/render.rs");
    assert_eq!(s.tree_run(HIDDEN_STEPS, &run).cursor(), "f0");
}

#[test]
fn a_jump_from_the_notes_list_to_a_note_on_a_whitespace_line_lands_on_the_row_drawn_for_it() {
    // A note on a line the person can see while the changes are hidden: the added twin of a pair in the bar's hunk, which the note keeps open.
    let mut s = Script::new();
    s.tap("f0.h1.ws/inner/cell/bar-text").tap("f0.h1.l5/gutter/nn").key("c").type_text("Why here?").primary("Enter").key("g").key("g");
    assert_eq!(s.tree_run(HIDDEN_STEPS, &tall()).cursor(), "f0");
    s.key(" ").key("n").key("Enter");
    let jumped = s.tree_run(HIDDEN_STEPS, &tall());
    assert!(!jumped.has("change-notes"), "the list closed");
    assert_eq!(jumped.cursor(), "f0.h1.l5");
    // A note written while the changes were shown, on a removed half: with them hidden the jump is on its twin's row (the line has none).
    let mut r = Script::new();
    r.key(" ").key("w").tap("f0.h0.l3/gutter/no").key("c").type_text("A tab or eight spaces?").primary("Enter").key(" ").key("w").key("g").key("g");
    let hidden = r.tree_run(HIDDEN_STEPS, &tall());
    assert_eq!(hidden.cursor(), "f0");
    assert!(!hidden.has("f0.h0.l3"), "the removed half has no row while hidden");
    r.key(" ").key("n").key("Enter");
    let jumped = r.tree_run(HIDDEN_STEPS, &tall());
    assert_eq!(jumped.cursor(), "f0.h0.l7", "line 3's twin");
}

#[test]
fn search_does_not_look_inside_a_collapsed_bar_a_collapsed_file_or_the_unchanged_lines_and_finds_a_bar_by_its_own_words() {
    // `unwrap_or` is only in the lines of the whitespace-only hunk, which is one bar: no match, and the cursor stays.
    let mut s = Script::new();
    s.key("/").type_text("unwrap_or").key("Enter");
    let none = s.tree_run(HIDDEN_STEPS, &tall());
    assert!(none.says("No match"), "nothing is found inside a bar");
    assert_eq!(none.cursor(), "f0");
    s.key("n");
    assert_eq!(s.tree_run(HIDDEN_STEPS, &tall()).cursor(), "f0", "`n` neither");
    // The bar's own words are found, the way "unmodified" finds the bar of unmodified lines.
    let mut b = Script::new();
    b.key("/").type_text("whitespace only").key("Enter");
    assert_eq!(b.tree_run(HIDDEN_STEPS, &tall()).cursor(), "f0.h1.ws");
    // Open it and `n` goes on to the next bar: the match that was at the folded row is not a stale index.
    b.key("Enter").key("n");
    let next = b.tree_run(HIDDEN_STEPS, &tall());
    assert!(next.has("f0.h1.l5") && !next.has("f0.h1.ws"), "the first bar is open");
    assert_eq!(next.cursor(), "f1.h0.ws");
    let mut u = Script::new();
    u.key("/").type_text("unchanged").key("Enter");
    assert!(u.tree_run(HIDDEN_STEPS, &tall()).cursor().contains(".g"), "the bar of unchanged lines is found by its words");
    // Once opened the hunk's lines are rows and are found.
    let mut o = Script::new();
    o.tap("f0.h1.ws/inner/cell/bar-text").key("g").key("g").key("/").type_text("unwrap_or").key("Enter");
    assert_eq!(o.tree_run(HIDDEN_STEPS, &tall()).cursor(), "f0.h1.l5");
    // A collapsed file is searched by its path only (`z a` folds the file under the cursor).
    let mut c = Script::new();
    c.key("z").key("a").key("/").type_text("unwrap_or").key("Enter");
    let folded = c.tree_run(HIDDEN_STEPS, &tall());
    assert!(folded.says("No match") && !folded.has("f0.h1.ws") && !folded.has("f0.h0.l0"), "the file is folded and its lines are not searched");
}

// ---- the steps that ask for a close look, and the rest ----------------------------------------------------------------------

const REST: &str = "change-rest";
const WALK_LOOK: &str = "change-walk-look";
const SUMMARY_LOOK: &str = "change-summary-look";
const REASON_2: &str = "Every caller that builds a Header by hand must now give a section.";
const REASON_3: &str = "The bar's words changed with no test over them: check the wording.";

impl Tree {
    /// The elements keyed `key` inside the element keyed `inside`.
    fn within(&self, inside: &str, key: &str) -> Vec<&Value> {
        self.with_key(key).into_iter().filter(|e| e["path"].as_str().is_some_and(|p| common::within(p, inside))).collect()
    }

    /// The help text (the tooltip) of the one element keyed `key` inside `inside`.
    fn tip_in(&self, inside: &str, key: &str) -> String {
        let found = self.within(inside, key);
        assert_eq!(found.len(), 1, "{inside}/{key}: {} elements", found.len());
        found[0]["help"].as_str().unwrap_or_default().to_owned()
    }
}

#[test]
fn the_rail_marks_the_steps_that_ask_for_a_close_look_with_a_badge_whose_tooltip_is_the_reason() {
    let tree = Script::new().tree_run(REST, &QUIET_RAILED);
    assert!(tree.within("step-0", "look").is_empty(), "the first step has no mark");
    assert_eq!(tree.tip_in("step-1", "look"), REASON_2);
    assert_eq!(tree.tip_in("step-2", "look"), REASON_3);
    assert_eq!(tree.text_in("step-1", "look-words"), "Look closely");
    assert!(tree.with_key("step-1")[0]["label"].as_str().unwrap().ends_with(&format!(", look closely: {REASON_2}")), "{:?}", tree.with_key("step-1")[0]["label"]);
    // The badge sits under the title, beside the file, inside the row and clear of the box at its right edge.
    let (row, badge, status) = (tree.rect("step-1"), tree.rect_in("step-1", "look"), tree.rect_in("step-1", "status"));
    assert!(badge[0] > row[0] && badge[0] + badge[2] <= status[0] && (badge[3] - 16.0).abs() < 0.01, "{row:?} {badge:?} {status:?}");
    // The strip over the diff is blank until the cursor is on a step that asks for a look.
    assert!(!tree.has("step-look"));
    let mut on = Script::new();
    on.quickly("]", "l");
    let strip = on.tree_run(REST, &QUIET_RAILED);
    assert_eq!(strip.text("step-count"), "Step 2 of 3");
    assert_eq!(strip.text("step-look-reason"), REASON_2);
    assert_eq!(strip.tip_in("step-strip", "step-look"), REASON_2, "the full words are the tooltip");
    assert_eq!(strip.within("step-look", "look-words").len(), 1);
}

#[test]
fn the_rail_lists_the_rest_under_the_steps_a_group_opens_to_its_files_with_the_tree_s_marks_and_a_press_on_a_file_goes_to_it() {
    let tree = Script::new().tree_run(REST, &QUIET_RAILED);
    // Inside the rail's own `rest` (the kit's tab titles have a part keyed `rest` too).
    assert_eq!(tree.texts_in("/step-scroll/rest/", "label"), ["Lockfile and removal", "Renamed file"], "a row per group, under the steps");
    assert_eq!(tree.texts_in("/step-scroll/rest/", "subtitle"), ["2 files", "1 file"]);
    assert!(tree.rect("rest-0")[1] > tree.rect("step-2")[1], "after the last step");
    assert_eq!(tree.with_key("rest-0")[0]["help"].as_str().unwrap(), "Cargo.lock is regenerated and legacy.rs is only deleted, so neither needs a close reading.");
    // The first group is open (the scene's choice): its files have the file tree's marks.
    assert!(tree.has("rest-0-0") && tree.has("rest-0-1") && !tree.has("rest-1-0"));
    assert_eq!((tree.text_in("rest-0-0", "status-letter"), tree.text_in("rest-0-1", "status-letter")), ("M".to_owned(), "D".to_owned()));
    assert_eq!((tree.text_in("rest-0-0", "adds"), tree.text_in("rest-0-0", "dels")), ("+1".to_owned(), "\u{2212}1".to_owned()));
    assert_eq!(tree.text_in("rest-0-1", "dels"), "\u{2212}3");
    assert!(!tree.has_in("rest-0-1", "adds"), "no added lines, no `+0`");
    // A press on the second group opens it; on its file, the file's header in Review.
    let mut s = Script::new();
    s.tap("rest-1");
    let open = s.tree_run(REST, &QUIET_RAILED);
    assert!(open.has("rest-1-0"), "the group opened");
    assert_eq!(open.text_in("rest-1-0", "status-letter"), "R");
    s.tap("rest-1-0");
    let went = s.tree_run(REST, &QUIET_RAILED);
    assert_eq!(went.cursor(), "f1", "fold.rs's header");
    // The same with the keys: `space s` gives the rail the keys, j moves over the steps and the groups, l opens, Enter on a file jumps.
    let mut k = Script::new();
    k.key(" ").key("s").key("j").key("j").key("j").key("j").key("j");
    let on_file = k.tree_run(REST, &QUIET_RAILED);
    assert!(on_file.has_in("rest-0-1", "rail-cursor"), "the cursor is on the second file of the open group");
    k.key("Enter");
    assert_eq!(k.tree_run(REST, &QUIET_RAILED).cursor(), "f3", "legacy.rs's header (the diff's fourth file)");
}

#[test]
fn the_player_s_strip_says_look_closely_and_why_and_the_scrubber_has_a_dot_over_each_such_step() {
    let tree = Script::new().tree_run(WALK_LOOK, &QUIET);
    assert_eq!(tree.text("step-count"), "Step 2 of 3");
    assert_eq!(tree.text("step-look-reason"), REASON_2);
    assert_eq!(tree.tip_in("step-strip", "step-look"), REASON_2);
    assert_eq!(tree.text_in("step-strip", "look-words"), "Look closely");
    assert!(!tree.has("scrub-look-0") && tree.has("scrub-look-1") && tree.has("scrub-look-2"), "a dot over the steps that ask for a look, and over no other");
    assert_eq!(tree.with_key("scrub-1")[0]["help"].as_str().unwrap(), format!("Step 2: Carry it in the header. Look closely: {REASON_2}"));
    // The step's own name is on screen whole where the look has a long reason: the reason gives way first, the title keeps at least half of what the strip has.
    let (title, look, strip) = (tree.rect("step-title"), tree.rect("step-look"), tree.rect("step-line"));
    assert!(title[2] >= 120.0 && title[2] >= look[2] / 2.0, "the title is not squeezed out by the look: title {title:?} look {look:?} in {strip:?}");
    assert_eq!(tree.text("step-title"), "Carry it in the header");
    assert_eq!(tree.with_key("scrub-0")[0]["help"].as_str().unwrap(), "Step 1: Keep the section git finds");
    // The dot is over its own segment, above the track.
    let (segment, dot) = (tree.rect("scrub-1"), tree.rect("scrub-look-1"));
    assert!(dot[0] >= segment[0] && dot[0] + dot[2] <= segment[0] + segment[2] && dot[1] + dot[3] <= tree.rect_in("scrub-1", "track")[1], "{segment:?} {dot:?}");
    // The strip of the first step (no look) has none of it.
    let first = Script::new().key("h").tree_run(WALK_LOOK, &QUIET);
    assert_eq!(first.text("step-count"), "Step 1 of 3");
    assert!(!first.has("step-look"));
}

#[test]
fn next_after_the_last_step_lands_on_the_closing_card_that_lists_the_rest_and_a_file_of_it_opens_in_review() {
    let mut s = Script::new();
    s.key("l").key("l");
    let card = s.tree_run(WALK_LOOK, &QUIET);
    assert!(card.has("walk-rest") && !card.has("walk-stage") && !card.has("walk-narration") && !card.has("walk-code"), "a card, with no diagram, narration or code");
    assert_eq!(card.text("step-title"), "The rest");
    assert_eq!(card.texts_in("rest-card-group-0/", "title"), ["Lockfile and removal"]);
    assert_eq!(card.text_in("rest-card-group-0", "note"), "Cargo.lock is regenerated and legacy.rs is only deleted, so neither needs a close reading.");
    assert_eq!(card.text_in("rest-card-0", "count"), "2 files");
    assert!(card.has("rest-card-file-0-0") && card.has("rest-card-file-0-1") && card.has("rest-card-file-1-0"));
    assert!(card.has("walk-prev") && card.has("walk-next") && card.has("walk-play"), "the transport is there");
    assert!(card.with_key("fill").len() >= 3, "and every segment of its scrubber is full");
    assert!(card.says("3 files in 2 groups need no close reading"));
    // Previous: the last step again.
    s.key("h");
    assert!(s.tree_run(WALK_LOOK, &QUIET).has("walk-stage"));
    // Pressing a file of the card: Review on its header.
    let mut p = Script::new();
    p.key("l").key("l").tap("rest-card-file-1-0");
    let review = p.tree_run(WALK_LOOK, &QUIET);
    assert!(review.has("chg-diff") && !review.has("walk-rest"));
    assert_eq!(review.cursor(), "f1");
    // Open in Review from the card: the first file of the rest (Cargo.lock, which the diff has third).
    let mut o = Script::new();
    o.key("l").key("l").key("Enter");
    assert_eq!(o.tree_run(WALK_LOOK, &QUIET).cursor(), "f2");
}

#[test]
fn a_walkthrough_with_no_rest_ends_at_its_last_step() {
    let mut s = Script::new();
    s.key("l").key("l").key("l").key("l");
    let end = s.tree_run(WALK, &QUIET);
    assert!(end.has("walk-stage") && !end.has("walk-rest"));
    assert_eq!(end.text("step-count"), "Step 3 of 3");
}

#[test]
fn bracket_l_and_bracket_l_jump_between_the_steps_that_ask_for_a_close_look() {
    let mut s = Script::new();
    s.quickly("]", "l");
    assert_eq!(s.tree_run(REST, &QUIET).cursor(), "f0.h0.l7", "the second step's first line");
    s.quickly("]", "l");
    assert_eq!(s.tree_run(REST, &QUIET).cursor(), "f1.h0.l0", "the third step's");
    s.quickly("]", "l");
    assert_eq!(s.tree_run(REST, &QUIET).cursor(), "f1.h0.l0", "no step further down: the cursor stays");
    s.quickly("[", "l");
    assert_eq!(s.tree_run(REST, &QUIET).cursor(), "f0.h0.l7");
    // The strip over the diff names the step it landed on, and says why.
    assert_eq!(s.tree_run(REST, &QUIET).text("step-look-reason"), REASON_2);
    // `] c` and a bare `]` are what they were.
    let mut c = Script::new();
    c.quickly("]", "c");
    assert_eq!(c.tree_run(REST, &QUIET).cursor(), "f0.h0", "the next hunk");
}

#[test]
fn the_closing_summary_lists_the_look_steps_pending_first_with_how_many_were_read_and_a_press_goes_to_the_step() {
    let tree = Script::new().tree_run(SUMMARY_LOOK, &QUIET);
    assert_eq!(tree.text("look-title"), "Look closely");
    assert_eq!(tree.text("look-count"), "1 of 2 look-closely steps done");
    assert!(tree.rect("look-row-2")[1] < tree.rect("look-row-1")[1], "the one still to read comes first");
    assert_eq!(tree.text_in("look-row-2", "title"), "Read the surroundings");
    assert_eq!(tree.text_in("look-row-2", "reason"), REASON_3);
    assert_eq!(tree.text_in("look-row-2", "place"), "src/review/fold.rs:27-29");
    assert_eq!(tree.with_key("look-row-2")[0]["help"].as_str().unwrap(), REASON_3);
    assert!(tree.with_key("look-row-2")[0]["label"].as_str().unwrap().contains("not done yet") && tree.with_key("look-row-1")[0]["label"].as_str().unwrap().contains(", done:"));
    assert!(tree.has_in("look-row-1", "done") && tree.has_in("look-row-2", "open"), "a check for the one read, an empty box for the other");
    assert_eq!((tree.text_in("reviewed", "n"), tree.text_in("scrolled", "n"), tree.text_in("pending", "n")), ("1".to_owned(), "1".to_owned(), "1".to_owned()), "the hunk figures are what they were");
    // A press goes to the step's first line in Review, and the panel goes.
    let mut s = Script::new();
    s.tap("look-row-2");
    let went = s.tree_run(SUMMARY_LOOK, &QUIET);
    assert!(!went.has("change-summary-dialog"));
    assert_eq!(went.cursor(), "f1.h0.l0");
    // The summary of a walkthrough with no marks has no such section.
    assert!(!Script::new().tree_run("change-summary", &QUIET).has("summary-look"));
}

// ---- one commit at a time -------------------------------------------------------------------------------------------------------

/// The scene of three commits (`change::fixture_commits`): a1 "Add the header reader", b2 "Trim the name and add is_empty", and c3, a merge
/// "Merge branch 'docs' into header". The range is three new files of 27 added lines, each written by one of them.
const COMMITS: &str = "change-commits";
const A1: &str = "a1a1a1a";
const B2: &str = "b2b2b2b";
const C3: &str = "c3c3c3c";
/// What the header says while All changes is shown (the count is the sub-bar's: "3 commits · vs origin/main"), and while each commit is.
const ALL_WORDS: &str = "All changes";
const A1_WORDS: &str = "1 of 3 \u{b7} Add the header reader";
const B2_WORDS: &str = "2 of 3 \u{b7} Trim the name and add is_empty";
const C3_WORDS: &str = "3 of 3 \u{b7} Merge branch 'docs' into header";
/// A dwell short enough to wait out.
const SHORT_DWELL: Run<'static> = Run { size: None, home: None, at: None, dwell_ms: Some("100"), wpm: None, step_ms: None, env: &[] };

impl Tree {
    /// What the header's control says is shown.
    fn source(&self) -> String {
        self.text("source-text")
    }

    /// The rows of the picker, top to bottom, by the id each is keyed with (`all`, or the commit's first seven characters).
    fn picker(&self) -> Vec<String> {
        let mut rows: Vec<(f64, String)> = self
            .elements()
            .iter()
            .filter(|e| e["role"] == "option")
            .filter_map(|e| Some((e["rect"][1].as_f64()?, e["key"].as_str()?.strip_prefix("change-commits-option-")?.to_owned())))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|r| r.1).collect()
    }

    /// The picker is open.
    fn picking(&self) -> bool {
        self.has("change-commits-popover")
    }

    /// The header's figure, `this commit N of M · all changes N of M` in a commit's view.
    fn figures(&self) -> String {
        self.text("change-coverage")
    }
}

/// Moves with `] g` (`next`) or `[ g` from where the script is.
fn step_commit(s: &mut Script, next: bool) {
    s.quickly(if next { "]" } else { "[" }, "g");
}

#[test]
fn the_picker_opens_with_space_c_lists_all_changes_and_the_commits_newest_first_and_holds_the_keys_until_it_closes() {
    let closed = Script::new().tree(COMMITS);
    assert!(!closed.picking());
    assert_eq!(closed.source(), ALL_WORDS, "the control is at the left of the header and says what is shown");
    assert_eq!(closed.text("change-commits"), "3 commits \u{b7} vs origin/main", "the header's words about the change are what they were");
    let r = closed.rect("change-commits-button");
    let icon = rects_in(&closed, "icon", "change-commits-button")[0];
    assert!((icon[0] - closed.rect("change-files-viewed")[0]).abs() < 1.0, "the control's glyph and the figures start on the same 14 pt line (its box is 6 pt left of it): {r:?} {icon:?}");
    let mut s = Script::new();
    s.key(" ").key("c");
    let open = s.tree(COMMITS);
    assert_eq!(open.picker(), ["all", C3, B2, A1]);
    assert_eq!(open.text("footer-text"), "Removed lines count in All changes only");
    assert!(open.focused().is_some_and(|p| p.contains("change-commits")), "the filter has the keys: {:?}", open.focused());
    // Each commit's row says its short id, its subject, how long ago, and `+N −M`; the merge is labelled.
    assert_eq!(open.text_in(&format!("change-commits-option-{B2}"), "sha"), B2);
    assert_eq!(open.text_in(&format!("change-commits-option-{B2}"), "subject"), "Trim the name and add is_empty");
    assert_eq!(open.text_in(&format!("change-commits-option-{B2}"), "age"), "1d ago");
    assert_eq!((open.text_in(&format!("change-commits-option-{B2}"), "adds"), open.text_in(&format!("change-commits-option-{B2}"), "dels")), ("+10".to_owned(), "\u{2212}1".to_owned()));
    assert_eq!(open.text_in(&format!("change-commits-option-{C3}"), "merge"), "merge");
    assert!(!open.has_in(&format!("change-commits-option-{B2}"), "merge"));
    assert_eq!(open.text_in("change-commits-option-all", "detail"), "3 commits \u{b7} 0 of 27 lines seen");
    // Escape closes it, and the keys are the view's at once: `j` moves the cursor, nothing holds the keyboard.
    s.key("Escape");
    let closed = s.tree(COMMITS);
    assert!(!closed.picking() && closed.focused().is_none(), "{:?}", closed.focused());
    assert_eq!(closed.cursor(), "f0");
    let moved = s.key("j").tree(COMMITS);
    assert_eq!(moved.cursor(), "f0.h0", "j is the view's again");
}

#[test]
fn a_press_on_a_row_shows_that_commit_against_its_first_parent_with_its_own_rows_and_figures() {
    let mut s = Script::new();
    s.key(" ").key("c").tap(&format!("change-commits-option-{B2}"));
    let tree = s.tree(COMMITS);
    assert!(!tree.picking());
    // The keys are the view's at once, whichever way the list closed (here a press on a row): nothing has the keyboard, and `j` moves.
    assert!(tree.focused().is_none(), "{:?}", tree.focused());
    assert_eq!(tree.cursor(), "f0");
    assert_eq!(s.key("j").tree(COMMITS).cursor(), "f0.g0");
    assert_eq!(tree.source(), B2_WORDS);
    // The commit's own figure and All changes' after it; the commit's files are its own (head.rs modified, util.rs new).
    assert_eq!(tree.figures(), "this commit 0 of 11 \u{b7} all changes 0 of 27");
    assert_eq!(tree.text_in("f0", "name"), "head.rs");
    assert_eq!(tree.text_in("f1", "name"), "util.rs");
    assert!(!tree.has("f2"), "two files in this commit");
    assert_eq!(tree.text("change-position"), "file 1 of 2");
    // Its hunk is the one b2 made: the replaced line and the lines added at the end, with a bar over the lines above them.
    assert!(tree.has("f0.g0") && tree.has("f0.h0.l3") && tree.has("f0.h0.l4"));
    assert!(!tree.has("change-label"), "the change's own name is All changes'");
    // The file tree beside the diff is scoped to the commit's files.
    assert!(tree.has("chg-tree") || tree.says("head.rs"));
    assert!(!tree.says("README.md"), "c3's file is not in b2");
    // Through the keys: Enter on the highlighted row (the second: the first row after All changes is the newest).
    let mut k = Script::new();
    k.key(" ").key("c").key("Down").key("Down").key("Enter");
    assert_eq!(k.tree(COMMITS).source(), B2_WORDS);
    // A merge is read against its first parent and says so.
    let mut m = Script::new();
    m.key(" ").key("c").key("Down").key("Enter");
    let merge = m.tree(COMMITS);
    assert_eq!(merge.source(), C3_WORDS);
    assert_eq!(merge.text("change-merge"), "merge");
    assert_eq!(merge.text_in("f0", "name"), "util.rs");
}

#[test]
fn the_filter_keeps_the_rows_whose_subject_or_id_it_matches_and_enter_shows_the_first() {
    let mut s = Script::new();
    s.key(" ").key("c").type_text("trim");
    assert_eq!(s.tree(COMMITS).picker(), [B2]);
    s.key("Enter");
    assert_eq!(s.tree(COMMITS).source(), B2_WORDS);
    // By id.
    let mut t = Script::new();
    t.key(" ").key("c").type_text("a1a1");
    assert_eq!(t.tree(COMMITS).picker(), [A1]);
    // Nothing matches: the list says so, and Enter shows nothing.
    let mut n = Script::new();
    n.key(" ").key("c").type_text("zzz").key("Enter");
    assert_eq!(n.tree(COMMITS).source(), ALL_WORDS);
}

#[test]
fn bracket_g_goes_from_the_oldest_commit_to_the_newest_and_round_through_all_changes_and_bracket_bracket_g_the_other_way() {
    let mut s = Script::new();
    let mut said = Vec::new();
    for _ in 0..4 {
        step_commit(&mut s, true);
        said.push(s.tree(COMMITS).source());
    }
    assert_eq!(said, [A1_WORDS, B2_WORDS, C3_WORDS, ALL_WORDS]);
    let mut back = Script::new();
    let mut said = Vec::new();
    for _ in 0..4 {
        step_commit(&mut back, false);
        said.push(back.tree(COMMITS).source());
    }
    assert_eq!(said, [C3_WORDS, B2_WORDS, A1_WORDS, ALL_WORDS]);
    // A lone `]` is still the next file, and `] c` the next hunk: `g` only decides when it follows.
    let mut file = Script::new();
    assert_eq!(file.key("]").tree(COMMITS).cursor(), "f1");
    assert_eq!(file.tree(COMMITS).source(), ALL_WORDS);
}

#[test]
fn reading_in_a_commit_raises_the_commit_s_figure_and_all_changes_with_it_and_the_picker_ticks_the_commit_whose_files_are_viewed() {
    // a1 is all on one screen: after the dwell its 14 lines are seen, 13 of which are lines of the range (b2 rewrote the other).
    let mut s = Script::new();
    step_commit(&mut s, true);
    s.key("j").wait(1.2);
    let read = s.tree_run(COMMITS, &SHORT_DWELL);
    assert_eq!(read.source(), A1_WORDS);
    assert_eq!(read.figures(), "this commit 14 of 14 \u{b7} all changes 13 of 27");
    // The sidebar's chip is about All changes: its ring counts viewed files, and the lines seen are its tooltip's.
    assert_eq!(read.chip_lines("sp1"), "13/27");
    assert!(read.chip("sp1").starts_with("0/"), "no file is viewed by looking: {}", read.chip("sp1"));
    // Open the picker: every line of a1 was seen and no row is ticked (viewing is a tick of files); All changes' row says how much is seen.
    s.key(" ").key("c");
    let open = s.tree_run(COMMITS, &SHORT_DWELL);
    assert_eq!(open.with_key("tick").iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("/change-commits-option-"))).count(), 0, "seen lines are not a tick");
    assert_eq!(open.text_in("change-commits-option-all", "detail"), "3 commits \u{b7} 13 of 27 lines seen");
    // Back in All changes through the picker (stepping with `] g` would move on to b2 and c3), those 13 lines are seen:
    // head.rs's lines but line 8, which b2 wrote.
    s.tap("change-commits-option-all");
    let all = s.tree_run(COMMITS, &SHORT_DWELL);
    assert_eq!(all.source(), ALL_WORDS);
    assert_eq!(all.figure(), "13 of 27 lines seen \u{b7} 0 of 3 hunks viewed");
    assert_eq!(all.seen_rows().len(), 13, "the credited lines carry the seen mark: {:?}", all.seen_rows());
    assert!(!all.seen_rows().contains(&"f0.h0.l7".to_owned()), "line 8 of head.rs is b2's, so reading a1 does not credit it");
    assert!(all.seen_rows().contains(&"f0.h0.l6".to_owned()));
    // The row is ticked once every file of the commit's own view is viewed: `M` on its one file (head.rs).
    let mut v = Script::new();
    step_commit(&mut v, true);
    v.shifted("M").key(" ").key("c");
    let ticked = v.tree_run(COMMITS, &QUIET);
    assert!(ticked.has_in(&format!("change-commits-option-{A1}"), "tick"), "a1 is viewed through");
    assert_eq!(ticked.with_key("tick").iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("/change-commits-option-"))).count(), 1, "and no other row is");
}

#[test]
fn what_is_read_in_all_changes_shows_in_the_commit_that_wrote_it() {
    // Mark head.rs's one hunk in All changes (`m` on its header), then look at a1: its 13 lines the range has are seen there.
    let mut s = Script::new();
    s.key("j").key("m");
    step_commit(&mut s, true);
    let a1 = s.tree_run(COMMITS, &QUIET);
    assert_eq!(a1.figures(), "this commit 13 of 14 \u{b7} all changes 18 of 27");
    // b2's view has its own lines of head.rs seen, and not util.rs's.
    step_commit(&mut s, true);
    assert_eq!(s.tree_run(COMMITS, &QUIET).figures(), "this commit 5 of 11 \u{b7} all changes 18 of 27");
}

#[test]
fn walkthrough_mode_in_a_commit_is_a_card_that_says_the_walkthrough_covers_all_changes_with_links_to_the_steps_in_its_files() {
    let mut s = Script::new();
    step_commit(&mut s, true);
    s.key("1");
    let card = s.tree(COMMITS);
    assert_eq!(card.source(), A1_WORDS);
    assert_eq!(card.text_in("commit-walkthrough", "title"), "The walkthrough covers all changes");
    assert!(card.has("commit-card-all"));
    // a1's file is head.rs, where step 1 is; step 2 is on util.rs.
    assert!(card.has("commit-step-0") && !card.has("commit-step-1"));
    assert!(!card.has("walk-play"), "the player is All changes'");
    // The button goes back to All changes.
    let mut back = Script::new();
    step_commit(&mut back, true);
    back.key("1").tap("commit-card-all");
    let all = back.tree(COMMITS);
    assert_eq!(all.source(), ALL_WORDS);
    assert!(all.has("walk-play"), "the player is in front in All changes");
    // A step in the card is the step in All changes' player.
    let mut link = Script::new();
    step_commit(&mut link, true);
    link.key("1").tap("commit-step-0");
    let step = link.tree(COMMITS);
    assert_eq!(step.source(), ALL_WORDS);
    assert!(step.has("walk-play"));
}

#[test]
fn a_note_made_in_a_commit_is_in_all_changes_on_its_line_and_listed_there_under_its_commit() {
    // In b2, on the line it added (head.rs line 8): next hunk, then five rows down is the added line.
    let mut s = Script::new();
    step_commit(&mut s, true);
    step_commit(&mut s, true);
    s.quickly("]", "c");
    for _ in 0..5 {
        s.key("j");
    }
    assert_eq!(s.tree(COMMITS).cursor(), "f0.h0.l4");
    s.key("c").type_text("why trim here?").primary("Enter");
    let noted = s.tree(COMMITS);
    assert_eq!(noted.text_in("f0.h0.n0", "body"), "why trim here?");
    // Back in All changes (c3, then All): the note is a row under head.rs's line 8, with the commit it was written in.
    step_commit(&mut s, true);
    step_commit(&mut s, true);
    let all = s.tree(COMMITS);
    assert_eq!(all.source(), ALL_WORDS);
    assert_eq!(all.text_in("f0.h0.n0", "body"), "why trim here?");
    assert_eq!(all.text_in("f0.h0.n0", "commit"), "commit b2b2b2b");
    // The notes list has it too, under its commit, and it is not written to All changes' own session.
    s.key(" ").key("n");
    let list = s.tree(COMMITS);
    assert_eq!(list.texts_in("notes-row-0", "commit"), ["commit b2b2b2b"]);
    assert_eq!(list.texts_in("notes-row-0", "anchor"), ["src/head.rs:8"]);
}

#[test]
fn the_rows_of_a_commit_sit_on_the_same_grid_columns_as_the_ranges() {
    let mut s = Script::new();
    step_commit(&mut s, true);
    step_commit(&mut s, true);
    let b2 = s.tree(COMMITS);
    assert_eq!(b2.source(), B2_WORDS);
    assert_one_grid(&b2, "f0", "f0.g0", "f0.h0", "f0.h0.l0", "f0.h0.l3");
}

// ---- the Overview: the request, its checks and the commits on one page ------------------------------------------------------------------
//
// `change-overview` is the three-commit change in Overview mode with a request (a GitLab merge request aimed at `develop`, checks of four stages
// and every status, a description in Markdown) and `change-overview-none` is the same page for a branch with no request. A scene calls no forge.

const OVERVIEW: &str = "change-overview";
const OVERVIEW_NONE: &str = "change-overview-none";
const UNIT_URL: &str = "https://gitlab.com/acme/rundr/-/jobs/4";
const JOB_5_URL: &str = "https://gitlab.com/acme/rundr/-/jobs/5";
const EXTERNAL_URL: &str = "https://example.com/hooks/pages";
const REQUEST_URL: &str = "https://gitlab.com/acme/rundr/-/merge_requests/565";

/// A window short enough that a section of the page can be scrolled to the top of it (in 1280x800 the checks and the commits are less than a
/// screen, and a page cannot scroll past its end).
fn short() -> Run<'static> {
    Run { size: Some("1280x520"), ..Run::default() }
}

impl Tree {
    /// How far the Overview's page is scrolled: where its viewport starts less where its content does.
    fn page_offset(&self) -> f64 {
        (self.rect("overview-scroll")[1] - self.rect("overview")[1]).round()
    }

    /// How far the top of `section` (`overview-checks`, `overview-commits`, `overview-description`) is below the top of the page's viewport.
    fn below_top(&self, section: &str) -> f64 {
        self.rect(section)[1] - self.rect("overview-scroll")[1]
    }

    /// The key of the row inside which the cursor's mark is.
    fn row_with_cursor(&self) -> Option<String> {
        let marks = self.with_key("cursor");
        assert!(marks.len() <= 1, "one cursor at most: {:?}", marks.iter().map(|m| &m["path"]).collect::<Vec<_>>());
        marks.first().map(|m| m["path"].as_str().unwrap().rsplit('/').nth(1).unwrap().to_owned())
    }
}

/// A run in a 1280x800 window with `xdg-open` and `open` replaced by a program that writes what it was asked to open to a file: what a press on a
/// link or a row opens is read back from it, and nothing is opened on the machine. The file's lines are the addresses, in order.
fn with_opener(body: impl FnOnce(&Run, &dyn Fn() -> Vec<String>)) {
    let bin = scratch();
    let opened = bin.join("opened.txt");
    for name in ["xdg-open", "open"] {
        let path = bin.join(name);
        std::fs::write(&path, format!("#!/bin/sh\necho \"$@\" >> '{}'\n", opened.display())).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let env = [("PATH", path.as_str())];
    let run = Run { env: &env, size: Some(WIDE), ..Run::default() };
    body(&run, &|| std::fs::read_to_string(&opened).unwrap_or_default().lines().map(str::to_owned).collect());
}

/// The head's "⋯" button and its menu (`overview-more-menu`: the risk as a label, then "Tell the agent", "Press Enter after it", a separator, "Walkthrough
/// instructions…").
const MORE: &str = "overview-more";
const MORE_MENU: &str = "overview-more-menu-menu";
const MORE_TELL: &str = "overview-more-menu-item1";
const MORE_ENTER: &str = "overview-more-menu-item2";

#[test]
fn the_overview_page_has_no_switches_and_its_head_has_a_more_menu_with_tell_the_agent_and_press_enter_and_the_risk_in_their_own_words() {
    let run = wide();
    let tree = Script::new().tree_run(OVERVIEW, &run);
    for key in ["overview-tell", "overview-tell-on", "overview-tell-enter", "overview-tell-on-switch", "overview-tell-enter-switch", "overview-instructions"] {
        assert!(!tree.has(key), "{key} left the page");
    }
    assert!(tree.elements().iter().all(|e| e["role"] != "switch"), "no switch on the page");
    let more = tree.with_key(MORE)[0];
    assert_eq!((more["role"].as_str(), more["label"].as_str(), more["help"].as_str(), more["focusable"].as_bool()), (Some("button"), Some("More"), Some("Tell the agent and walkthrough instructions"), Some(false)));
    assert!(!tree.has(MORE_MENU), "closed until pressed");
    let (refresh, button) = (tree.rect("overview-refresh"), tree.rect(MORE));
    assert!(button[0] >= refresh[0] + refresh[2] && (button[1] - refresh[1]).abs() < 1.0, "beside Refresh, after it");
    let open = Script::new().tap(MORE).tree_run(OVERVIEW, &run);
    for (key, label) in [(MORE_TELL, "Tell the agent"), (MORE_ENTER, "Press Enter after it")] {
        let item = open.with_key(key);
        assert_eq!((item.len(), item[0]["role"].as_str(), item[0]["label"].as_str()), (1, Some("menuitemcheckbox"), Some(label)));
    }
    let words = open.elements().iter().filter_map(|e| e["text"].as_str()).collect::<Vec<_>>().join("\n");
    assert!(words.contains("Text typed into an agent is an instruction to it."), "the risk is said over the two items");
    assert!(words.contains("Presses Enter after the line: the agent acts without you"));
    assert!(words.contains("Walkthrough instructions\u{2026}"));
    let (menu, page) = (open.rect(MORE_MENU), open.rect("overview"));
    assert!(menu[0] >= page[0] && menu[0] + menu[2] <= page[0] + page[2] + 24.0, "the menu is inside the window, under the button: {menu:?}");
}

#[test]
fn the_more_menu_keeps_the_keys_that_move_it_and_closes_for_any_other_which_is_the_view_s_and_a_press_outside_closes_it_too() {
    let run = wide();
    let at = |s: &Script| s.tree_run(OVERVIEW, &run);
    // Open: it has the keyboard; its own keys (Down, Tab) leave it open.
    let mut s = Script::new();
    s.tap(MORE);
    let open = at(&s);
    assert!(open.has(MORE_MENU) && open.focused().is_some_and(|p| p.contains("overview-more-menu-item")), "the menu has the keyboard while open: {:?}", open.focused());
    s.key("Down");
    assert!(at(&s).has(MORE_MENU), "Down moves its highlight");
    s.key("Tab");
    assert!(at(&s).has(MORE_MENU), "Tab is the menu's");
    // Escape closes it and hands nothing to the button: the page has the keys (`j` scrolls it).
    s.key("Escape");
    let closed = at(&s);
    assert!(!closed.has(MORE_MENU) && closed.focused().is_none(), "closed, the keyboard not given to the button");
    assert_eq!(at(s.key("j")).page_offset(), 48.0, "and `j` is the page's");
    // Any other key closes the menu and is the view's.
    let mut s = Script::new();
    s.tap(MORE).key("j");
    let after = at(&s);
    assert!(!after.has(MORE_MENU) && after.focused().is_none(), "`j` closed it");
    assert_eq!(after.page_offset(), 48.0, "and scrolled the page");
    // A press outside (on the state line, under the scrim) closes it and does nothing else.
    let mut s = Script::new();
    s.tap(MORE).tap("state");
    let outside = at(&s);
    assert!(!outside.has(MORE_MENU) && outside.focused().is_none());
    assert_eq!(at(s.key("j")).page_offset(), 48.0, "the keys are the page's after it");
}

#[test]
fn picking_a_switch_of_the_more_menu_keeps_it_open_and_turns_that_setting_and_the_next_key_of_the_view_closes_it() {
    let run = wide();
    let at = |s: &Script| s.tree_run(OVERVIEW, &run);
    let mut s = Script::new();
    s.tap(MORE);
    // "Press Enter after it" only works with "Tell the agent" on: it cannot be picked (it takes no focus) until the first is.
    assert_eq!(at(&s).with_key(MORE_ENTER)[0]["focusable"].as_bool(), Some(false));
    s.tap(MORE_TELL);
    let picked = at(&s);
    assert!(picked.has(MORE_MENU), "a pick keeps the menu open");
    assert_eq!(picked.with_key(MORE_ENTER)[0]["focusable"].as_bool(), Some(true), "Tell the agent is on, so the second can be picked");
    s.tap(MORE_ENTER);
    assert!(at(&s).has(MORE_MENU), "and so does a pick of the second");
    s.key("j");
    let after = at(&s);
    assert!(!after.has(MORE_MENU) && after.focused().is_none());
    assert_eq!(after.page_offset(), 48.0, "and `j` was the page's");
}

#[test]
fn the_overview_lists_its_head_checks_discussion_description_commits_and_kinds_down_the_page_with_failing_or_passing_checks() {
    // `change-discussion-overview` has threads and failing checks, `change-overview` failing checks only, `change-overview-passing` every check passed.
    for (scene, discussion) in [("change-discussion-overview", true), ("change-overview", false), ("change-overview-passing", false)] {
        let tree = Script::new().tree_run(scene, &wide());
        let mut order = vec!["overview-head", "overview-checks"];
        if discussion {
            order.push("overview-discussion");
        }
        order.extend(["overview-description", "overview-commits", "overview-kinds"]);
        let ys: Vec<f64> = order.iter().map(|key| tree.rect(key)[1]).collect();
        assert!(ys.windows(2).all(|w| w[0] < w[1]), "{scene}: {order:?} in this order down the page: {ys:?}");
    }
    let passing = Script::new().tree_run("change-overview-passing", &wide());
    let failing = Script::new().tree_run(OVERVIEW, &wide());
    assert!(failing.has("overview-check-0") && !passing.has("overview-check-0"), "the checks are the list while one failed and one line while all passed");
    assert!(passing.rect("overview-checks")[3] < 60.0, "one heading line: {:?}", passing.rect("overview-checks"));
    assert!(passing.rect("overview-description")[1] < failing.rect("overview-description")[1], "so the description is higher on the page");
}

#[test]
fn a_press_on_the_collapsed_checks_heading_opens_the_list_and_the_cursor_skips_them_while_they_are_collapsed() {
    let run = wide();
    let at = |s: &Script| s.tree_run("change-overview-passing", &run);
    let mut s = Script::new();
    s.quickly("]", "c");
    assert_eq!(at(&s).row_with_cursor(), None, "the checks have no row while collapsed");
    s.quickly("]", "c").quickly("]", "c");
    assert_eq!(at(&s).row_with_cursor().as_deref(), Some("overview-commit-c3c3c3c"), "checks, description, commits");
    let mut s = Script::new();
    s.tap("overview-checks-head");
    let open = at(&s);
    assert!(open.has("overview-check-7") && open.focused().is_none(), "the list is open and the press took no keyboard");
    s.quickly("]", "c");
    assert_eq!(at(&s).row_with_cursor().as_deref(), Some("overview-check-0"));
}

#[test]
fn the_overview_has_the_three_modes_with_the_page_selected_and_the_figures_of_reading_are_not_there() {
    let tree = Script::new().tree_run(OVERVIEW, &wide());
    assert_eq!(tree.texts("label").iter().filter(|t| ["Overview", "Walkthrough", "Review"].contains(&t.as_str())).count(), 3);
    let mode = tree.with_key("change-mode")[0];
    assert_eq!(mode["help"], "Mode: 1 Walkthrough, 2 Review, 3 Overview");
    assert!(tree.has("overview") && tree.has("change-footer") && !tree.has("change-pending"), "the page is the body: the footer band is drawn, with no keys typed");
    assert!(!tree.has("change-coverage") && !tree.has("change-files-viewed"));
    assert_eq!(tree.page_offset(), 0.0);
    // The tab, the request link and its failing count are in the header and the sidebar's chip is unchanged.
    let chip = tree.with_key("change-request-failing")[0];
    assert_eq!((chip["label"].as_str(), chip["role"].as_str()), (Some("1 check failing: show the checks"), Some("button")));
    assert_eq!(tree.strip(), ["tab1", "tab2", CHANGES_TAB]);
}

#[test]
fn j_and_k_scroll_the_page_by_a_line_and_gg_g_and_the_control_keys_go_further() {
    let run = wide();
    let at = |s: &Script| s.tree_run(OVERVIEW, &run);
    let mut s = Script::new();
    assert_eq!(at(s.key("j")).page_offset(), 48.0);
    assert_eq!(at(s.key("j")).page_offset(), 96.0);
    assert_eq!(at(s.key("k")).page_offset(), 48.0);
    assert_eq!(at(s.key("k")).page_offset(), 0.0);
    assert_eq!(at(s.key("k")).page_offset(), 0.0, "held at the top");
    let end = at(s.shifted("G"));
    let viewport = end.rect("overview-scroll");
    let last = end.rect("overview-kinds-grid-total");
    assert!(end.page_offset() > 400.0, "the page is longer than the window: {}", end.page_offset());
    assert!(last[1] + last[3] <= viewport[1] + viewport[3] + 1.0 && last[1] + last[3] >= viewport[1] + viewport[3] - 40.0, "G puts the end of the page at the bottom: {last:?} in {viewport:?}");
    let more = end.page_offset();
    assert_eq!(at(s.key("j")).page_offset(), more, "held at the bottom");
    assert_eq!(at(s.quickly("g", "g")).page_offset(), 0.0);
    let half = at(s.ctrl("d")).page_offset();
    assert!((half - viewport[3] / 2.0).abs() <= 1.0, "half a viewport: {half} of {}", viewport[3]);
    assert_eq!(at(s.ctrl("u")).page_offset(), 0.0);
}

#[test]
fn bracket_c_and_bracket_c_jump_between_the_checks_the_description_and_the_commits_with_the_cursor_on_the_first_row() {
    let run = short();
    let at = |s: &Script| s.tree_run(OVERVIEW, &run);
    let mut s = Script::new();
    let checks = at(s.quickly("]", "c"));
    assert!(checks.below_top("overview-checks").abs() <= 1.0, "the checks start at the top of the page: {}", checks.below_top("overview-checks"));
    assert_eq!(checks.row_with_cursor().as_deref(), Some("overview-check-0"), "the first check, the failing one");
    assert!(checks.with_key("overview-check-0")[0]["fill"].as_str().unwrap() != "#00000000", "and it is washed");
    let description = at(s.quickly("]", "c"));
    assert!(description.below_top("overview-description").abs() <= 1.0, "the description starts at the top of the page");
    assert_eq!(description.row_with_cursor(), None, "and has no row to act on");
    let commits = at(s.quickly("]", "c"));
    assert_eq!(commits.row_with_cursor().as_deref(), Some("overview-commit-c3c3c3c"), "the newest commit");
    let viewport = commits.rect("overview-scroll");
    let head = commits.rect("overview-commits");
    assert!(head[1] >= viewport[1] && head[1] + head[3] <= viewport[1] + viewport[3], "the commits are in view");
    assert_eq!(at(s.quickly("]", "c")).row_with_cursor().as_deref(), Some("overview-commit-c3c3c3c"), "there is no section after the last");
    let back = at(s.quickly("[", "c"));
    assert!(back.below_top("overview-description").abs() <= 1.0 && back.row_with_cursor().is_none(), "back to the description");
    assert_eq!(at(s.quickly("[", "c")).row_with_cursor().as_deref(), Some("overview-check-0"));
    assert_eq!(at(s.quickly("[", "c")).row_with_cursor().as_deref(), Some("overview-check-0"), "nothing before the first");
    // `gg` goes to the very top, which is above the checks' heading, and lets go of any row.
    let page_top = at(s.quickly("g", "g"));
    assert_eq!((page_top.page_offset(), page_top.row_with_cursor()), (0.0, None));
    // From the top `]c` goes to the first section again (once the glide to the top has settled).
    s.wait(0.8);
    assert_eq!(at(s.quickly("]", "c")).row_with_cursor().as_deref(), Some("overview-check-0"));
}

#[test]
fn after_a_section_jump_j_and_k_move_the_cursor_row_by_row_across_the_checks_into_the_commits_and_escape_lets_go() {
    let run = wide();
    let at = |s: &Script| s.tree_run(OVERVIEW, &run);
    let mut s = Script::new();
    s.quickly("]", "c");
    let rows: Vec<String> = ["j", "j", "j"].iter().map(|k| at(s.key(k)).row_with_cursor().unwrap()).collect();
    assert_eq!(rows, ["overview-check-1", "overview-check-2", "overview-check-3"]);
    for _ in 0..4 {
        s.key("j");
    }
    assert_eq!(at(&s).row_with_cursor().as_deref(), Some("overview-check-7"), "the last check");
    let next = at(s.key("j"));
    assert_eq!(next.row_with_cursor().as_deref(), Some("overview-commit-c3c3c3c"), "then the commits");
    let viewport = next.rect("overview-scroll");
    let row = next.rect("overview-commit-c3c3c3c");
    assert!(row[1] >= viewport[1] && row[1] + row[3] <= viewport[1] + viewport[3], "the row is brought into view");
    assert_eq!(at(s.key("k")).row_with_cursor().as_deref(), Some("overview-check-7"));
    let letting_go = at(s.key("Escape"));
    assert_eq!(letting_go.row_with_cursor(), None);
    assert!(letting_go.has("change"), "and Escape closes nothing");
    let before = letting_go.page_offset();
    assert_eq!(at(s.key("k")).page_offset(), before - 48.0, "k scrolls the page again");
}

#[test]
fn enter_on_the_row_with_the_cursor_opens_a_check_s_page_or_shows_a_commit_in_review() {
    with_opener(|run, opened| {
        let at = |s: &Script| s.tree_run(OVERVIEW, run);
        let mut s = Script::new();
        s.quickly("]", "c").key("j").key("Enter");
        let tree = at(&s);
        assert_eq!(opened(), [JOB_5_URL], "the second check, `integration`: its address, once");
        assert!(tree.has("overview"), "opening a page leaves the Overview where it is");
        assert_eq!(tree.focused(), None);
        // Enter on the first row of the commits is that commit's view in Review.
        let mut s = Script::new();
        s.quickly("]", "c").quickly("]", "c").quickly("]", "c").key("Enter");
        let tree = at(&s);
        assert_eq!(opened().len(), 1, "no page was opened for a commit");
        assert!(tree.has("change-footer") && !tree.has("overview"), "Review");
        assert_eq!(tree.source(), "3 of 3 \u{b7} Merge branch 'docs' into header");
        // Enter with no row under the cursor does nothing.
        let nothing = at(Script::new().key("Enter"));
        assert!(nothing.has("overview") && nothing.row_with_cursor().is_none());
        assert_eq!(opened().len(), 1);
    });
}

#[test]
fn a_press_on_a_check_opens_exactly_its_address_and_the_keys_stay_with_the_view() {
    with_opener(|run, opened| {
        let at = |s: &Script| s.tree_run(OVERVIEW, run);
        let mut s = Script::new();
        s.tap("overview-check-0");
        let tree = at(&s);
        assert_eq!(opened(), [UNIT_URL], "the failing check's page");
        assert_eq!(tree.focused(), None, "a press leaves the keyboard where it was");
        // The next keys are the view's: `j` moves the cursor the press put on the check to the next one (a focused button would have taken the key).
        s.key("j");
        assert_eq!(at(&s).row_with_cursor().as_deref(), Some("overview-check-1"));
        // An address on another host opens too, and a check with none has no press.
        let mut other = Script::new();
        other.tap("overview-check-7").tap("overview-check-2");
        at(&other);
        assert_eq!(opened(), [UNIT_URL, UNIT_URL, EXTERNAL_URL], "every run starts over: the two earlier runs' pages, then the external page of this one and nothing for e2e");
    });
}

#[test]
fn a_press_on_a_commit_shows_it_in_review_and_a_press_on_refresh_leaves_the_keys_with_the_view() {
    let run = wide();
    let mut s = Script::new();
    s.shifted("G").tap("overview-commit-b2b2b2b");
    let tree = s.tree_run(OVERVIEW, &run);
    assert_eq!(tree.source(), "2 of 3 \u{b7} Trim the name and add is_empty");
    assert!(tree.has("change-footer") && !tree.has("overview"));
    assert!(tree.text("change-coverage").starts_with("this commit"), "that commit's own reading figures");
    assert_eq!(tree.focused(), None);
    // Refresh runs `requests.refresh` (a scene calls no forge, so nothing is read) and takes no keyboard: `]c` is the view's next.
    let mut s = Script::new();
    s.tap("overview-refresh");
    let tree = s.tree_run(OVERVIEW, &run);
    assert_eq!(tree.focused(), None);
    assert!(tree.has("overview"), "the page stays");
    s.quickly("]", "c");
    assert_eq!(s.tree_run(OVERVIEW, &run).row_with_cursor().as_deref(), Some("overview-check-0"));
    let refresh = tree.with_key("overview-refresh")[0];
    assert_eq!((refresh["role"].as_str(), refresh["label"].as_str(), refresh["focusable"].as_bool()), (Some("button"), Some("Refresh request"), Some(false)));
    assert_eq!(refresh["help"], "Refresh");
}

#[test]
fn o_opens_the_request_and_one_two_and_three_are_the_modes() {
    with_opener(|run, opened| {
        Script::new().key("o").tree_run(OVERVIEW, run);
        assert_eq!(opened(), [REQUEST_URL]);
        let at = |s: &Script| s.tree_run(OVERVIEW, run);
        let mut s = Script::new();
        let review = at(s.key("2"));
        assert!(review.has("change-footer") && !review.has("overview"), "2 is Review");
        assert!(review.has("change-files-viewed"));
        let player = at(s.key("1"));
        assert!(player.has("walk-main") && !player.has("overview"), "1 is the walkthrough");
        let page = at(s.key("3"));
        assert!(page.has("overview") && !page.has("change-files-viewed"), "3 is the Overview again");
    });
}

#[test]
fn the_failing_count_in_the_header_opens_the_overview_at_the_checks_from_any_mode() {
    let run = short();
    let mut s = Script::new();
    s.key("2");
    assert!(s.tree_run(OVERVIEW, &run).has("change-footer"));
    s.tap("change-request-failing");
    let tree = s.tree_run(OVERVIEW, &run);
    assert!(tree.has("overview"), "the page is shown");
    assert!(tree.below_top("overview-checks").abs() <= 1.0, "scrolled to the checks: {}", tree.below_top("overview-checks"));
    assert_eq!(tree.row_with_cursor().as_deref(), Some("overview-check-0"));
    assert_eq!(tree.focused(), None, "the press took no keyboard");
    // In the Overview itself the count is the same shortcut.
    let mut s = Script::new();
    s.tap("change-request-failing");
    assert!(s.tree_run(OVERVIEW, &run).below_top("overview-checks").abs() <= 1.0);
}

#[test]
fn a_branch_with_no_request_has_two_sections_and_a_section_jump_skips_the_checks_it_has_not() {
    let run = wide();
    let tree = Script::new().tree_run(OVERVIEW_NONE, &run);
    assert_eq!(tree.text("overview-none"), "No open request for this branch");
    assert!(!tree.has("overview-checks") && !tree.has("change-request"));
    assert!(tree.has("overview-commits") && tree.has("overview-description"));
    let mut jump = Script::new();
    assert_eq!(jump.quickly("]", "c").tree_run(OVERVIEW_NONE, &run).row_with_cursor(), None, "the first section is the description, which has no row");
    let jumped = jump.quickly("]", "c").tree_run(OVERVIEW_NONE, &run);
    assert_eq!(jumped.row_with_cursor().as_deref(), Some("overview-commit-c3c3c3c"), "and the next is the commits: the checks it has not are skipped");
    // The checks command has nowhere to go, and is not an error that blocks the page.
    let mut s = Script::new();
    s.key("o");
    assert!(s.tree_run(OVERVIEW_NONE, &run).has("overview"), "o has no request to open: the page stays");
}

#[test]
fn tab_is_not_taken_by_the_overview_and_no_key_there_starts_a_generation() {
    let run = wide();
    let mut s = Script::new();
    s.key("Tab");
    let tabbed = s.tree_run(OVERVIEW, &run);
    assert!(tabbed.focused().is_some(), "Tab moved the focus on, as it does anywhere in the window");
    let mut keys = Script::new();
    for key in ["g", "d", "z", "x", "c", "e", "m", "r", "p", "n", "w", "q"] {
        keys.key(key);
    }
    let tree = keys.tree_run(OVERVIEW, &run);
    assert!(!tree.has("confirm-ok") && !tree.has("change-generate-cancel") && !tree.has("generate-phase-0"), "no dialog, no run");
}

#[test]
fn the_overview_is_built_from_the_header_down_without_a_row_off_the_page_s_column() {
    let tree = Script::new().tree_run(OVERVIEW, &wide());
    // The page is one column: the head, the description, the checks and the commits, each starting at the column's left edge.
    let left = tree.rect("overview")[0];
    for key in ["overview-head", "overview-description", "overview-checks", "overview-commits"] {
        assert_eq!(tree.rect(key)[0], left + 24.0, "{key}");
    }
    // Every row that presses is 28 points high.
    for i in 0..8 {
        assert_eq!(tree.rect(&format!("overview-check-{i}"))[3], 28.0, "check {i}");
    }
    for sha in ["c3c3c3c", "b2b2b2b", "a1a1a1a"] {
        assert_eq!(tree.rect(&format!("overview-commit-{sha}"))[3], 28.0, "commit {sha}");
    }
}

// ---- steps with several excerpts ---------------------------------------------------------------------------------------------

const WALK_RICH: &str = "change-walk-rich";

#[test]
fn the_player_stacks_the_excerpts_of_a_step_each_under_its_own_header_and_caption_with_the_notes_under_their_lines() {
    let tree = Script::new().tree_run(WALK_RICH, &tall());
    assert_eq!(tree.text("step-count"), "Step 4 of 4");
    // The first excerpt's header is the panel's fixed head, the second's a row of the scroll under the first one's notes.
    assert_eq!(tree.text_in("walk-code-head", "name"), "parse.rs");
    assert_eq!(tree.text_in("walk-code-head", "signature"), "pub fn read_line(raw: &str) -> Option<Line> {");
    assert_eq!(tree.text_in("walk-code-head-1", "name"), "fold.rs");
    assert_eq!(tree.text_in("walk-code-head-1", "signature"), "pub fn label(file: &File, hidden: usize) -> String {");
    assert_eq!((tree.text_in("walk-code-head", "adds"), tree.text_in("walk-code-head-1", "adds")), ("+1".to_owned(), "+2".to_owned()), "each header counts its own excerpt");
    assert_eq!(tree.text_in("caption-0", "caption-words"), "The reader takes a tilde as a removed line");
    assert_eq!(tree.text_in("caption-1", "caption-words"), "The count and the name are pushed apart");
    let top = |key: &str| tree.rect(key)[1];
    let order = ["walk-code-head", "caption-0", "l3", "l4", "note-A", "walk-code-head-1", "caption-1", "e1l3", "e1l4", "e1l5", "note-B", "note-C"];
    for pair in order.windows(2) {
        assert!(top(pair[0]) < top(pair[1]), "{} is above {}", pair[0], pair[1]);
    }
    // The letters run A, B, C across the step: on the line each note is on, and again before its words.
    assert_eq!((tree.text_in("l4", "letter"), tree.text_in("e1l4", "letter"), tree.text_in("e1l5", "letter")), ("A".to_owned(), "B".to_owned(), "C".to_owned()));
    assert!(!tree.has_in("l3", "note-letter") && !tree.has_in("e1l3", "note-letter"), "a line with no note has no letter");
    let mut letters = tree.texts("letter");
    letters.sort();
    assert_eq!(letters, ["A", "A", "B", "B", "C", "C"]);
    for (note, letter, title, line) in [("note-A", "A", "Why a tilde?", "line 41"), ("note-B", "B", "The count alone", "line 30"), ("note-C", "C", "The name", "line 31")] {
        assert_eq!((tree.text_in(note, "letter"), tree.text_in(note, "note-title"), tree.text_in(note, "note-line")), (letter.to_owned(), title.to_owned(), line.to_owned()));
    }
    assert_eq!(tree.text_in("note-A", "note-body"), "Only the minus and the plus were in the patch format.");
    // Everything is on the grid of the lines: a letter in column A, the words of a caption and of a note where the code starts.
    assert_eq!(tree.rect_in("note-A", "note-letter")[0], tree.rect_in("l4", "note-letter")[0], "column A");
    assert_eq!(tree.rect_in("note-C", "note-letter")[0], tree.rect_in("e1l5", "note-letter")[0], "column A");
    for words in [tree.rect_in("note-A", "note-title")[0], tree.rect_in("caption-0", "caption-words")[0], tree.rect_in("caption-1", "caption-words")[0], tree.rect_in("note-C", "note-title")[0]] {
        assert_eq!(words, tree.rect_in("l3", "text")[0], "column C");
    }
    let chip = tree.rect_in("l4", "note-letter");
    assert_eq!((chip[2], chip[3]), (16.0, 16.0));
}

#[test]
fn the_rail_lists_the_files_of_a_step_s_excerpts_and_the_strip_says_the_kind_of_its_look() {
    let tree = Script::new().tree_run(WALK_RICH, &tall());
    assert_eq!(tree.text_in("step-3", "subtitle"), "parse.rs +1", "the first file, and how many more");
    assert_eq!(tree.text_in("step-0", "subtitle"), "parse.rs");
    assert_eq!(tree.text_in("step-2", "subtitle"), "fold.rs");
    assert_eq!(tree.text("step-look-kind"), "A contract to check");
    assert_eq!(tree.text("step-look-reason"), "The markers the reader accepts are a contract with whatever prints the patch.");
    assert_eq!(tree.text_in("step-strip", "look-words"), "Look closely");
    // A look that states no kind is the plain one it was: no kind in the strip.
    assert!(!Script::new().tree_run(WALK_LOOK, &QUIET).has("step-look-kind"));
}

#[test]
fn a_step_with_one_excerpt_and_no_notes_is_the_panel_it_always_was() {
    let tree = Script::new().tree_run(WALK_LOOK, &QUIET);
    assert!(tree.has("walk-code-head") && !tree.has("walk-code-head-1") && !tree.has("caption-0") && !tree.has("note-letter") && !tree.has("note-A"));
    assert_eq!(tree.text_in("walk-code-head", "name"), "parse.rs");
}

#[test]
fn open_in_review_from_a_step_with_two_excerpts_goes_to_the_first_one() {
    let mut s = Script::new();
    s.key("Enter");
    let tree = s.tree_run(WALK_RICH, &tall());
    assert_eq!(tree.cursor(), "f0.h1.l3", "the first line of the first excerpt, in parse.rs's second hunk");
}

#[test]
fn the_closing_summary_lists_a_step_with_two_excerpts_with_its_first_place_and_how_many_more() {
    let tree = Script::new().tree_run("change-summary-rich", &tall());
    assert_eq!(tree.text_in("look-row-3", "place"), "src/review/parse.rs:41 +1");
    assert_eq!(tree.text_in("look-row-3", "title"), "Two small follow-ups");
    let label = tree.with_key("look-row-3")[0]["label"].as_str().unwrap().to_owned();
    assert!(label.starts_with("Two small follow-ups, src/review/parse.rs:41, src/review/fold.rs:30-31, not done yet:"), "{label}");
    // A step with one excerpt has no count.
    assert_eq!(tree.text_in("look-row-2", "place"), "src/review/fold.rs:27-29");
}

// ---- the closing summary's keys over its look-closely rows, the credit mark and the picker's half mark (addendum) ------------------------

impl Tree {
    /// The rows of the closing summary's lists that hold its cursor (a fill), top to bottom: look rows, then hunk rows.
    fn summary_cursor(&self) -> Vec<String> {
        let mut rows: Vec<(f64, String)> = self
            .elements()
            .iter()
            .filter_map(|e| {
                let key = e["key"].as_str()?;
                let listed = key.starts_with("look-row-") || key.starts_with("summary-hunk-");
                (listed && e["fill"].as_str().is_some_and(|f| !f.ends_with("00") || f.len() < 9)).then(|| (e["rect"][1].as_f64().unwrap_or(0.0), key.to_owned()))
            })
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|r| r.1).collect()
    }
}

#[test]
fn in_the_closing_summary_j_and_k_move_one_cursor_over_the_look_rows_and_then_the_hunks_and_enter_goes_to_the_row() {
    let open = |keys: &[&str]| {
        let mut s = Script::new();
        // The scene starts with the summary open: Escape takes it off, and `space e` brings it back with the cursor at the top.
        s.key("Escape").key(" ").key("e");
        for k in keys {
            s.key(k);
        }
        s
    };
    // The cursor starts on the first look row (the one still to read), which is drawn the way the hunk list's cursor row is.
    assert_eq!(open(&[]).tree_run(SUMMARY_LOOK, &QUIET).summary_cursor(), ["look-row-2"]);
    assert_eq!(open(&["j"]).tree_run(SUMMARY_LOOK, &QUIET).summary_cursor(), ["look-row-1"]);
    // Past the last look row it goes to the first hunk, and back.
    assert_eq!(open(&["j", "j"]).tree_run(SUMMARY_LOOK, &QUIET).summary_cursor(), ["summary-hunk-0"]);
    assert_eq!(open(&["j", "j", "j"]).tree_run(SUMMARY_LOOK, &QUIET).summary_cursor(), ["summary-hunk-1"]);
    assert_eq!(open(&["j", "j", "k"]).tree_run(SUMMARY_LOOK, &QUIET).summary_cursor(), ["look-row-1"]);
    assert_eq!(open(&["j", "j", "k", "k"]).tree_run(SUMMARY_LOOK, &QUIET).summary_cursor(), ["look-row-2"]);
    assert_eq!(open(&["k"]).tree_run(SUMMARY_LOOK, &QUIET).summary_cursor(), ["look-row-2"], "k stops at the top");
    // Enter on a look row goes to the step's first excerpt line in Review, as a press on it does.
    let went = open(&["Enter"]).tree_run(SUMMARY_LOOK, &QUIET);
    assert!(!went.has("change-summary-dialog"));
    assert_eq!(went.cursor(), "f1.h0.l0");
    assert_eq!(open(&["j", "Enter"]).tree_run(SUMMARY_LOOK, &QUIET).cursor(), open(&[]).tap_then("look-row-1").tree_run(SUMMARY_LOOK, &QUIET).cursor());
    // Enter on a hunk row goes to the hunk, as before.
    let hunk = open(&["j", "j", "Enter"]).tree_run(SUMMARY_LOOK, &QUIET);
    assert!(!hunk.has("change-summary-dialog"));
    // The dialog is Large (at most 600 high) and the hunk list is under the figures and the look rows: the body is scrolled to it, as a person does, before the press.
    let mut press = open(&[]);
    let at = press.t;
    press.push(json!({ "t": at, "type": "wheel", "key": "dialog-body", "dy": -400.0 })).wait(0.6).tap("summary-hunk-0");
    let pressed = press.tree_run(SUMMARY_LOOK, &QUIET);
    assert_eq!(hunk.cursor(), pressed.cursor());
    // A summary with no look rows has the hunk list's cursor on its first hunk, as it was.
    let mut plain = Script::new();
    plain.key("Escape").key(" ").key("e");
    assert_eq!(plain.tree_run("change-summary", &QUIET).summary_cursor(), ["summary-hunk-0"]);
}

impl Script {
    /// A press on `key` after what is scripted so far.
    fn tap_then(mut self, key: &str) -> Script {
        self.tap(key);
        self
    }
}

#[test]
fn lines_read_through_a_commit_have_the_seen_mark_with_the_commit_in_its_tooltip_and_lines_read_here_have_none() {
    // b2 is read by dwell in its own view (its lines are on one screen), and then All changes is shown again through the picker.
    let mut s = Script::new();
    step_commit(&mut s, true);
    step_commit(&mut s, true);
    s.key("j").wait(1.2);
    let in_b2 = s.tree_run(COMMITS, &SHORT_DWELL);
    assert_eq!(in_b2.source(), B2_WORDS);
    assert!(in_b2.seen_rows().iter().all(|r| in_b2.within(r, "mark").iter().all(|m| m["help"].as_str().unwrap_or_default().is_empty())), "no tooltip inside a commit's own view");
    s.key(" ").key("c");
    s.tap("change-commits-option-all");
    let all = s.tree_run(COMMITS, &SHORT_DWELL);
    assert_eq!(all.source(), ALL_WORDS);
    let credited: Vec<String> = all.seen_rows().into_iter().filter(|r| all.within(r, "mark").iter().any(|m| m["help"].as_str() == Some("Seen in commit b2b2b2b"))).collect();
    assert!(!credited.is_empty(), "lines of b2 show the mark with the tooltip: {:?}", all.seen_rows());
    // Head.rs line 8 is b2's (a1's 13 other lines were not read here), and its mark is the same 2 pt bar every seen line has.
    assert!(credited.contains(&"f0.h0.l7".to_owned()), "{credited:?}");
    assert!(all.has_in("f0.h0.l7", "seen"));
    assert_eq!(all.rect_in("f0.h0.l7", "seen")[2], 2.0);
    // A line read in All changes itself has the mark and no tooltip.
    let mut own = Script::new();
    own.key("j").key("m");
    let marked = own.tree_run(COMMITS, &QUIET);
    assert!(!marked.seen_rows().is_empty());
    assert!(marked.seen_rows().iter().all(|r| marked.within(r, "mark").iter().all(|m| m["help"].as_str().unwrap_or_default().is_empty())), "read here: no tooltip");
}

#[test]
fn the_picker_ticks_a_commit_whose_lines_are_all_seen_in_all_changes_and_halves_one_that_removed_lines() {
    // `m` on head.rs's hunk in All changes reads all 13 lines of the range that a1 wrote (a1 removed nothing) and 5 of b2's 9.
    let mut s = Script::new();
    s.key("j").key("m").key(" ").key("c");
    let one = s.tree_run(COMMITS, &QUIET);
    let row = |id: &str| format!("change-commits-option-{id}");
    assert!(one.has_in(&row(A1), "tick") && !one.has_in(&row(A1), "tick-half"));
    assert!(!one.has_in(&row(B2), "tick") && !one.has_in(&row(B2), "tick-half") && !one.has_in(&row(C3), "tick") && !one.has_in(&row(C3), "tick-half"));
    // Every file marked: b2 and c3 removed a line each, and all their added lines are seen, so they show the half mark.
    let mut all = Script::new();
    all.key("j").key("m").key("]").key("j").key("m").key("]").key("j").key("m").key(" ").key("c");
    let t = all.tree_run(COMMITS, &QUIET);
    assert!(t.has_in(&row(A1), "tick"));
    for id in [B2, C3] {
        assert!(t.has_in(&row(id), "tick-half") && !t.has_in(&row(id), "tick"), "{id}");
        assert_eq!(t.tip_in(&row(id), "tick-half"), "Removed lines count in All changes only");
        let (slot, mark) = (t.rect_in(&row(id), "tick-slot"), t.rect_in(&row(id), "tick-half"));
        assert!(mark[0] >= slot[0] && mark[0] + mark[2] <= slot[0] + slot[2] + 0.5, "the half mark sits in the tick's slot");
    }
}

// ==== The Change header (two rows on one grid) and the caveat marks ===============================================================================
// Task F, slice "header": `change-header` (44 pt: the source picker, the request, the name, the mode switch, close), `change-subbar` (28 pt: the
// figures of the mode at the left in `change-subbar-figures`, its tools at the right in `change-subbar-tools`) and one `caveat-<site>` mark for
// every figure that is partial (the element keyed so, role `img`, labelled `Caveat: <what>`, the tooltip in `help`).

/// A window of each width the header is held to: the card is about 276 pt narrower than the window.
const HEADER_SIZES: [&str; 3] = ["1000x640", "1280x800", "1600x1000"];
const CAVEATS: &str = "change-caveats";
const CAVEATS_REVIEW: &str = "change-caveats-review";
const CAVEATS_OVERVIEW: &str = "change-caveats-overview";

fn rect_of(t: &Tree, key: &str) -> Option<[f64; 4]> {
    let e = t.with_key(key).into_iter().next()?;
    let r = e["rect"].as_array()?;
    Some([r[0].as_f64()?, r[1].as_f64()?, r[2].as_f64()?, r[3].as_f64()?])
}

/// Whether two rects share any area (a pixel's worth of slack for rounding).
fn overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[0] + b[2] - 0.6 && b[0] < a[0] + a[2] - 0.6 && a[1] < b[1] + b[3] - 0.6 && b[1] < a[1] + a[3] - 0.6
}

/// What a header of any scene holds at any width: two rows, one under the other; every item of a row inside it and inside the card, none over
/// another; a text that is cut still has room for more than a bare ellipsis; the figures stay out of the tools' way.
fn check_header(t: &Tree, what: &str) {
    let (card, head, sub) = (t.rect("change-card"), t.rect("change-header"), t.rect("change-subbar"));
    assert_eq!((head[3], sub[3]), (44.0, 28.0), "{what}: the two rows are 44 and 28 pt high");
    assert!(sub[1] >= head[1] + head[3] - 0.6 && inside(head, card) && inside(sub, card), "{what}: the sub-bar is under the header, both in the card: {head:?} {sub:?} {card:?}");
    assert!(t.rect("change-rule")[1] >= sub[1] + sub[3] - 0.6, "{what}: the card's rule is under the sub-bar");
    // Row 1: the picker, the request, the name group, the mode switch and the close button.
    let first: Vec<(&str, [f64; 4])> = ["change-commits-trigger", "change-request-group", "change-request", "change-name", "change-mode", "change-close"].into_iter().filter_map(|k| Some((k, rect_of(t, k)?))).collect();
    for (key, r) in &first {
        assert!(inside(*r, head), "{what}: {key} is in the header: {r:?} {head:?}");
    }
    for (i, (a, ra)) in first.iter().enumerate() {
        for (b, rb) in &first[i + 1..] {
            let nested = (*a == "change-request-group" && *b == "change-request") || (*a == "change-request" && *b == "change-request-group");
            assert!(nested || !overlap(*ra, *rb), "{what}: {a} and {b} overlap: {ra:?} {rb:?}");
        }
    }
    assert!(first.iter().any(|(k, _)| *k == "change-mode") && first.iter().any(|(k, _)| *k == "change-close"), "{what}: the switch and close are there");
    let name = rect_of(t, "change-name").expect("the name group");
    for key in ["change-label", "change-title"] {
        if let Some(r) = rect_of(t, key) {
            assert!(inside(r, name) && r[2] >= 48.0, "{what}: {key} is in the name group and has room for more than an ellipsis: {r:?} {name:?}");
        }
    }
    // Row 2: the figures and the tools, side by side; the figures are cut, the tools never are.
    let (figures, tools) = (t.rect("change-subbar-figures"), t.rect("change-subbar-tools"));
    assert!(inside(figures, sub) && inside(tools, sub) && !overlap(figures, tools), "{what}: figures and tools share the bar without touching: {figures:?} {tools:?}");
    for key in ["change-commits", "change-coverage", "change-files-viewed", "change-steps-done", "change-request-state"] {
        if let Some(r) = rect_of(t, key) {
            assert!(inside(r, figures) && r[2] >= 48.0, "{what}: {key} is in the figures and has room for more than an ellipsis: {r:?} {figures:?}");
        }
    }
    for e in t.elements().iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("caveat-"))) {
        let r = e["rect"].as_array().map(|r| [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]).unwrap();
        if overlap(r, sub) {
            assert!(inside(r, figures), "{what}: {} is among the figures: {r:?} {figures:?}", e["key"]);
        }
    }
    let tool_rects: Vec<(&str, [f64; 4])> = ["change-files", "change-tree-toggle", "change-options", "change-generate"].into_iter().filter_map(|k| Some((k, rect_of(t, k)?))).collect();
    for (key, r) in &tool_rects {
        assert!(inside(*r, tools) && r[2] >= 20.0, "{what}: {key} is whole in the tools: {r:?} {tools:?}");
    }
    for (i, (a, ra)) in tool_rects.iter().enumerate() {
        for (b, rb) in &tool_rects[i + 1..] {
            assert!(!overlap(*ra, *rb), "{what}: {a} and {b} overlap");
        }
    }
}

#[test]
fn the_header_is_two_rows_and_every_control_fits_the_card_at_three_window_widths_in_review_walkthrough_and_a_commit() {
    for size in HEADER_SIZES {
        let run = Run { size: Some(size), ..Run::default() };
        for scene in [REVIEW, STEPS, WALK, COMMITS, CAVEATS, CAVEATS_REVIEW] {
            let tree = Script::new().tree_run(scene, &run);
            check_header(&tree, &format!("{scene} at {size}"));
        }
        // A commit's view, with its merge tag and `this commit … all changes …`.
        let mut s = Script::new();
        s.key(" ").key("c").tap(&format!("change-commits-option-{C3}"));
        let merge = s.tree_run(COMMITS, &run);
        check_header(&merge, &format!("a merge commit at {size}"));
        assert!(merge.has("change-merge") && merge.text("change-coverage").starts_with("this commit"), "{size}: the merge tag and the commit's figure are in the sub-bar");
        // The Overview has the bar too (the layout does not jump) with the commits' figure and none of the reading figures.
        let mut o = Script::new();
        o.key("3");
        let overview = o.tree_run(COMMITS, &run);
        check_header(&overview, &format!("the overview at {size}"));
        assert!(overview.has("change-commits") && !overview.has("change-coverage") && !overview.has("change-files-viewed"), "{size}");
        // The Overview of a request with failing checks, whose chip is the widest the first row's request gets.
        let request = Script::new().tree_run("change-overview", &run);
        check_header(&request, &format!("change-overview at {size}"));
    }
}

#[test]
fn row_one_holds_the_names_and_the_switch_and_row_two_the_figures_and_the_tools_of_the_mode() {
    let wide = Run { size: Some(WIDE), ..Run::default() };
    let review = Script::new().tree_run(REVIEW, &wide);
    let (head, sub) = (review.rect("change-header"), review.rect("change-subbar"));
    // Row 1: the picker, the name (label and title), the switch and close; no figure and no tool.
    for key in ["change-commits-button", "change-name", "change-label", "change-title", "change-mode", "change-close"] {
        let r = review.rect(key);
        assert!(r[1] >= head[1] && r[1] + r[3] <= head[1] + head[3] + 0.5, "{key} is in row 1");
    }
    for key in ["change-commits", "change-files-viewed", "change-files", "change-tree-toggle", "change-options"] {
        let r = review.rect(key);
        assert!(r[1] >= sub[1] && r[1] + r[3] <= sub[1] + sub[3] + 0.5, "{key} is in row 2");
    }
    assert!(!review.has("change-generate"), "Review of a change with no walkthrough has no Regenerate");
    assert_eq!(review.text("change-label"), "feature/hunk-signatures");
    assert_eq!(review.text("change-title"), "Name each hunk by the signature above it");
    assert_eq!(review.text("change-commits"), "3 commits \u{b7} vs origin/main");
    assert_eq!(review.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks viewed", "the lines and the hunks are the files figure's tooltip");
    assert_eq!(review.text("change-files-viewed"), "0 of 2 files viewed");
    assert!(!review.has("change-coverage"), "the range's sub-bar has the one measure");
    // The tools are the right end of the sub-bar, the figures the left: the file jump, the tree and Diff options, in that order.
    let tools = review.rect("change-subbar-tools");
    assert!((tools[0] + tools[2] - (sub[0] + sub[2] - 10.0)).abs() < 1.5, "the tools' box ends 10 pt from the card's edge, so the last glyph is on the 14 pt line: {tools:?} {sub:?}");
    assert!(review.rect("change-files")[0] < review.rect("change-tree-toggle")[0] && review.rect("change-tree-toggle")[0] < review.rect("change-options")[0]);
    assert!(review.rect("change-files-viewed")[0] < review.rect("change-commits")[0], "the files viewed come first, then what the change is compared with");
    // Every control keeps its tooltip, and the sub-bar has the footer's quiet fill.
    for key in ["change-files", "change-tree-toggle", "change-options", "change-mode", "change-close"] {
        assert!(review.with_key(key)[0]["help"].as_str().is_some_and(|h| !h.is_empty()), "{key} has a tooltip");
    }
    assert_eq!(review.fill_in("change-subbar", "change-subbar"), review.fill_in("change-footer", "change-footer"), "the sub-bar is on the footer's layer");
    // A walkthrough in the session: Regenerate is a tool of the sub-bar, after Diff options; the Walkthrough mode has it and none of Review's.
    let steps = Script::new().tree_run(STEPS, &wide);
    assert!(!steps.has("change-generate"), "Review's tools are the ones for reading code: no Regenerate, with or without a walkthrough");
    let walk = Script::new().tree_run(WALK, &wide);
    let (sub, regenerate) = (walk.rect("change-subbar"), walk.rect("change-generate"));
    assert!(inside(regenerate, sub) && !walk.has("change-options") && !walk.has("change-tree-toggle") && !walk.has("change-files"), "Walkthrough: Regenerate and nothing of Review's");
    assert!(walk.has("change-steps-done") && !walk.has("change-coverage") && !walk.has("change-commits") && !walk.has("change-files-viewed"), "Walkthrough's one measure is the steps; nothing of Review's repeats");
}

#[test]
fn the_label_leaves_the_header_first_then_the_picker_gives_way_and_neither_text_is_ever_a_bare_ellipsis() {
    let at = |size: &str| Script::new().tree_run(REVIEW, &Run { size: Some(size), ..Run::default() });
    // The picker says only "All changes" (the count is the sub-bar's), and the title says what the change is: where there is not room for both the
    // label (the branch, which the sidebar names too) goes and the title stays with at least 112 points (16 characters and an ellipsis): at 1000 pt too.
    let narrow = at("1000x640");
    assert!(narrow.has("change-title") && narrow.rect("change-title")[2] >= 112.0, "the title stays at 1000 pt: {:?}", narrow.rect("change-title"));
    assert!(!narrow.has("change-label"), "no room for the label beside it");
    assert!(narrow.with_key("change-title")[0]["help"].as_str().is_some_and(|h| h.contains("feature/hunk-signatures")), "the title's tooltip has the branch the label would have said");
    for size in ["1280x800", "1600x1000"] {
        let wide = at(size);
        assert!(wide.has("change-title") && wide.rect("change-title")[2] >= 120.0 && wide.rect("change-label")[2] >= 72.0, "{size}: both are there");
    }
    // The picker and the request never vanish, nor does the switch, even with the request's failing checks next to them.
    let overview = Script::new().tree_run("change-overview", &Run { size: Some("1000x640"), ..Run::default() });
    for key in ["change-commits-button", "change-request", "change-request-failing", "change-mode", "change-close"] {
        assert!(overview.has(key), "{key} at 1000 pt");
    }
}

#[test]
fn the_sub_bar_has_one_measure_per_mode_and_none_of_them_repeats_in_another() {
    let figures = |t: &Tree| -> Vec<&'static str> {
        ["change-steps-done", "change-files-viewed", "change-commits", "change-request-state", "change-coverage"].into_iter().filter(|k| t.has(k)).collect()
    };
    // Walkthrough: the steps done and, while any asks for a close look, how many of those are left; nothing of Review's.
    let walk = Script::new().tree_run(WALK, &wide());
    assert_eq!(walk.text("change-steps-done"), "0 of 3 steps done");
    assert_eq!(figures(&walk), ["change-steps-done"]);
    let look = Script::new().tree_run(WALK_LOOK, &wide());
    assert_eq!(look.text("change-steps-done"), "0 of 3 steps done \u{b7} 2 look-closely steps left");
    // Review: the files viewed first (the lines and the hunks are its tooltip), then what the change is compared with.
    let review = Script::new().tree_run(REVIEW, &wide());
    assert_eq!(review.text("change-files-viewed"), "0 of 2 files viewed");
    assert_eq!(review.text("change-commits"), "3 commits \u{b7} vs origin/main");
    assert_eq!(figures(&review), ["change-files-viewed", "change-commits"]);
    // The Overview: the request's state words as the page says them; with no request the commits, and neither says what Review measures.
    let page = Script::new().tree_run(OVERVIEW, &wide());
    assert_eq!(page.text("change-request-state"), "checks failing");
    assert_eq!(figures(&page), ["change-request-state"]);
    let none = Script::new().tree_run(OVERVIEW_NONE, &wide());
    assert_eq!(figures(&none), ["change-commits"]);
    assert_eq!(none.text("change-commits"), "3 commits \u{b7} vs origin/main");
}

#[test]
fn a_caveat_mark_is_a_labelled_picture_with_the_tooltip_that_says_what_was_left_out() {
    // Hidden whitespace: the figure keeps its words and gains a mark; shown, there is neither.
    let hidden = Script::new().tree_run(CAVEATS_REVIEW, &Run { size: Some(WIDE), ..Run::default() });
    let marks = hidden.with_key("caveat-whitespace");
    assert_eq!(marks.len(), 1, "one mark");
    let figure = hidden.figure();
    assert!(figure.ends_with("whitespace-only not counted"), "{figure}");
    let n = figure.rsplit(" \u{b7} ").next().unwrap().split(' ').next().unwrap().to_owned();
    let said = format!("{n} whitespace-only lines are not counted while whitespace changes are hidden");
    assert_eq!((marks[0]["help"].as_str(), marks[0]["role"].as_str(), marks[0]["label"].as_str()), (Some(said.as_str()), Some("img"), Some(format!("Caveat: {said}").as_str())));
    assert_eq!((marks[0]["rect"][2].as_f64(), marks[0]["rect"][3].as_f64()), (Some(14.0), Some(14.0)), "14 pt");
    assert!(inside(rect_of(&hidden, "caveat-whitespace").unwrap(), hidden.rect("change-subbar")), "in the sub-bar, by the files figure");
    let (viewed, mark) = (hidden.rect("change-files-viewed"), rect_of(&hidden, "caveat-whitespace").unwrap());
    assert!(mark[0] >= viewed[0] + viewed[2] - 0.6, "after the figure");
    for scene in [REVIEW, SPACES, STEPS, WALK, COMMITS] {
        let t = Script::new().tree(scene);
        assert!(!t.has("caveat-whitespace"), "{scene}: nothing is left out of its figure");
    }
}

#[test]
fn lines_read_in_the_range_before_a_refresh_are_marked_by_the_figure_they_are_in() {
    let mut review_of = Script::new();
    review_of.key("2");
    let t = review_of.tree_run(CAVEATS, &Run { size: Some(WIDE), ..Run::default() });
    let mark = t.with_key("caveat-carried");
    assert_eq!(mark.len(), 1);
    assert_eq!(mark[0]["help"], "Includes 4 lines read in the previous range of this change");
    assert_eq!(t.figure(), "5 of 10 lines seen \u{b7} 0 of 3 hunks viewed");
    assert!(!Script::new().tree_run(CAVEATS, &Run { size: Some(WIDE), ..Run::default() }).has("caveat-carried"), "the Walkthrough's sub-bar has the steps and no figure of lines to qualify");
    // Never in a change that was not refreshed, and never more lines than the figure holds: the other scene carried 6.
    for scene in [REVIEW, STEPS_SEEN, COMMITS] {
        assert!(!Script::new().tree(scene).has("caveat-carried"), "{scene}");
    }
    let review = Script::new().tree_run(CAVEATS_REVIEW, &Run { size: Some(WIDE), ..Run::default() });
    let help = review.with_key("caveat-carried")[0]["help"].as_str().unwrap().to_owned();
    assert!(help.starts_with("Includes ") && help.ends_with(" lines read in the previous range of this change"), "{help}");
}

#[test]
fn the_walkthrough_says_which_hunks_the_model_did_not_see_whole_and_only_in_walkthrough_mode() {
    let t = Script::new().tree_run(CAVEATS, &Run { size: Some(WIDE), ..Run::default() });
    let omitted = t.with_key("caveat-omitted");
    let cut = t.with_key("caveat-cut");
    assert_eq!((omitted.len(), cut.len()), (1, 1));
    assert_eq!(omitted[0]["help"], "The model did not see 2 hunks: src/review/parse.rs, src/review/fold.rs");
    assert_eq!(cut[0]["help"], "The model saw only the start of 1 hunk: src/review/parse.rs");
    assert_eq!(omitted[0]["label"], "Caveat: The model did not see 2 hunks: src/review/parse.rs, src/review/fold.rs");
    let sub = t.rect("change-subbar-figures");
    assert!(inside(rect_of(&t, "caveat-omitted").unwrap(), sub) && inside(rect_of(&t, "caveat-cut").unwrap(), sub), "both are among the sub-bar's figures");
    // Elsewhere: a walkthrough that left nothing out, and the same session in Review (the marks belong to the walkthrough's own header).
    for scene in [WALK, WALK_LOOK, REST] {
        let t = Script::new().tree(scene);
        assert!(!t.has("caveat-omitted") && !t.has("caveat-cut"), "{scene}");
    }
    let review = Script::new().key("2").tree_run(CAVEATS, &Run { size: Some(WIDE), ..Run::default() });
    assert!(!review.has("caveat-omitted") && !review.has("caveat-cut"), "Review's sub-bar has the figures only");
}

#[test]
fn the_group_the_generator_filled_carries_its_mark_in_the_rail_and_the_closing_card_and_no_other_group_does() {
    // The closing card after the last step: both groups are drawn and the rail lists them; the mark is on the second of each.
    let mut s = Script::new();
    s.key("l").key("l").key("l");
    let card = s.tree_run(CAVEATS, &Run { size: Some(WIDE), ..Run::default() });
    assert!(card.has("rest-card"), "the closing card");
    let marks = card.with_key("caveat-appended");
    assert_eq!(marks.len(), 2, "the rail's row and the card's");
    assert!(marks.iter().all(|m| m["help"] == "The generator added this file: the model did not place it." && m["label"] == "Caveat: The generator added this file: the model did not place it."));
    assert!(card.has_in("rest-1", "caveat-appended") && card.has_in("rest-card-1", "caveat-appended"), "on the group the generator filled");
    assert!(!card.has_in("rest-0", "caveat-appended") && !card.has_in("rest-card-0", "caveat-appended"), "and not on the lockfile's");
    for scene in [REST, WALK_LOOK, WALK] {
        assert!(!Script::new().tree(scene).has("caveat-appended"), "{scene}: nothing was appended");
    }
}

#[test]
fn a_search_that_stopped_at_its_limit_and_a_buffer_cut_at_the_cap_say_so_by_a_mark() {
    let found = |query: &str| {
        let mut s = Script::new();
        s.key(" ").key("g").type_text(query).key("Enter");
        s.tree_run(CAVEATS_REVIEW, &Run { size: Some(WIDE), ..Run::default() })
    };
    // Four lines match `needle`; the scene's search gives three and says there were more.
    let cut = found("needle");
    assert_eq!(cut.text("grep-status-text"), "The first 3 matches, in 1 file: the search stopped there. Narrow the query.");
    let mark = cut.with_key("caveat-grep");
    assert_eq!(mark.len(), 1);
    assert_eq!(mark[0]["help"], "Showing the first 3 matches; more were found");
    assert!(cut.has_in("grep-status", "caveat-grep"), "by the count");
    // A search that found them all has no mark.
    let whole = found("needle one");
    assert_eq!(whole.text("grep-status-text"), "1 match in 1 file");
    assert!(!whole.has("caveat-grep"));
    // The buffer of a file git read only the start of says so in its head; one it read whole has no mark.
    let mut s = Script::new();
    s.key(" ").key("f").type_text("log").key("Enter");
    let long = s.tree_run(CAVEATS_REVIEW, &Run { size: Some(WIDE), ..Run::default() });
    assert_eq!(long.text_in("buffer-head", "name"), "log.txt");
    let mark = long.with_key("caveat-buffer");
    assert_eq!(mark.len(), 1);
    assert_eq!(mark[0]["help"], "Only the first 2 MB of this file are shown");
    assert!(long.has_in("buffer-head", "caveat-buffer"));
    let mut r = Script::new();
    r.key(" ").key("f").type_text("readme").key("Enter");
    let whole = r.tree(REVIEW);
    assert!(whole.has("buffer-head") && !whole.has("caveat-buffer"), "a file read whole has none");
}

#[test]
fn a_commit_that_removed_lines_says_its_figure_leaves_them_to_all_changes_and_all_changes_has_no_such_mark() {
    let shown = |id: &str| {
        let mut s = Script::new();
        s.key(" ").key("c").tap(&format!("change-commits-option-{id}"));
        s.tree(COMMITS)
    };
    // `b2` and `c3` removed a line each (the picker's half mark); `a1` removed none.
    for id in [B2, C3] {
        let t = shown(id);
        let mark = t.with_key("caveat-removed");
        assert_eq!(mark.len(), 1, "{id}");
        assert_eq!(mark[0]["help"], "Removed lines count in All changes only: this commit's figure leaves out its 1 removed line", "{id}");
        assert!(t.figures().starts_with("this commit"), "{id}");
        let (figure, at) = (t.rect("change-coverage"), rect_of(&t, "caveat-removed").unwrap());
        assert!(at[0] >= figure[0] + figure[2] - 0.6, "{id}: after the figure");
    }
    assert!(!shown(A1).has("caveat-removed"), "a1 removed nothing");
    assert!(!Script::new().tree(COMMITS).has("caveat-removed"), "All changes");
}

#[test]
fn a_list_of_checks_the_forge_cut_has_its_mark_on_the_checks_heading_and_a_whole_list_has_none() {
    let cut = Script::new().tree_run(CAVEATS_OVERVIEW, &Run { size: Some(WIDE), ..Run::default() });
    let mark = cut.with_key("caveat-checks");
    assert_eq!(mark.len(), 1);
    assert_eq!(mark[0]["help"], "Only the first 8 checks were read; the request has more");
    assert!(cut.has_in("overview-checks-head", "caveat-checks"), "on the Checks heading");
    assert!(cut.has("overview-checks-more"), "and the line under the list says it too");
    let whole = Script::new().tree_run("change-overview", &Run { size: Some(WIDE), ..Run::default() });
    assert!(!whole.has("caveat-checks") && !whole.has("overview-checks-more"));
}

// ---- the Read layout of Walkthrough mode, the step rail's dropdown (task F) -------------------------------------------------------------

const READ: &str = "change-read";
const READ_NARROW: &str = "change-read-narrow";
const READ_REST: &str = "change-read-rest";
const READ_AGENT: &str = "change-read-agent";
const READ_WIDE: &str = "1600x1000";
/// A window as wide as `READ_WIDE` and too short for the whole of the page (the viewport is about 510 pt): the page scrolls.
const READ_SHORT: &str = "1600x700";

fn read_at(size: &'static str) -> Run<'static> {
    Run { size: Some(size), ..Run::default() }
}

impl Tree {
    /// How far the page of the Read layout is scrolled down, in points.
    fn read_offset(&self) -> f64 {
        let key = self.elements().iter().find_map(|e| e["key"].as_str().filter(|k| k.starts_with("read-scroll-"))).expect("the page's scroll viewport").to_owned();
        self.rect("read-page")[1] - self.rect(&key)[1]
    }

    /// The segment of the control `walk-layout` that is the selected one (the kit marks it `itemSelected`).
    fn layout_selected(&self) -> Option<String> {
        ["segment0", "segment1"].into_iter().find(|s| self.with_key(s).iter().any(|e| e["path"].as_str().is_some_and(|p| p.contains("/walk-layout/")) && e["itemSelected"] == true)).map(|s| self.text_in_label("walk-layout", s))
    }

    /// The label of the element `key` inside the element `inside`.
    fn text_in_label(&self, inside: &str, key: &str) -> String {
        let found: Vec<&Value> = self.with_key(key).into_iter().filter(|e| e["path"].as_str().is_some_and(|p| common::within(p, inside))).collect();
        assert_eq!(found.len(), 1, "{inside}/{key}: {} elements", found.len());
        found[0]["label"].as_str().unwrap_or_default().to_owned()
    }

    /// The fill of the one element with `key`.
    fn fill_of(&self, key: &str) -> String {
        let found = self.with_key(key);
        assert_eq!(found.len(), 1, "{key}: {} elements", found.len());
        found[0]["fill"].as_str().unwrap_or_default().to_owned()
    }
}

#[test]
fn walkthrough_mode_opens_in_the_read_layout_with_the_title_the_prose_the_callout_the_excerpts_and_their_letters_on_the_right_lines() {
    let t = Script::new().tree_run(READ, &read_at(READ_WIDE));
    assert_eq!(t.layout_selected().as_deref(), Some("Read"), "Read | Play: Read is the layout");
    assert!(!t.has("walk-transport-bar") && !t.has("walk-stage") && !t.has("walk-code"), "no player under the page");
    assert_eq!(t.text("read-title"), "Two small follow-ups");
    assert!(t.text("read-prose").starts_with("Two smaller edits go with the header change."), "the narration as prose");
    // The prose is set at a comfortable measure: about 72 characters of body type, not the width of the page.
    let (prose, page) = (t.rect("read-prose"), t.rect("read-page"));
    assert!(prose[2] > 380.0 && prose[2] <= 480.0 && prose[2] < page[2] / 2.0, "{prose:?} in {page:?}");
    assert_eq!(t.text("step-count"), "Step 4 of 4");
    assert!(t.has("read-prev") && t.has("read-next-step"), "previous and next");
    assert!(!t.has("read-prev-key") && !t.has("read-next-key"), "and no inline keycaps beside them: the keys are in their tooltips");
    for (button, name) in [("read-prev", "Previous step"), ("read-next-step", "Next step")] {
        let help = t.with_key(button)[0]["help"].as_str().unwrap_or_default().to_owned();
        assert!(help.starts_with(name) && help.len() > name.len(), "{button}: the tooltip carries the key: {help:?}");
    }
    // The look-closely callout: the kind's label and the reason.
    assert_eq!(t.text("read-look-kind"), "A contract to check");
    assert_eq!(t.text("read-look-reason"), "The markers the reader accepts are a contract with whatever prints the patch.");
    // Two excerpts in order, each a block with the same header a file row has, its caption above the code and its lines on Review's grid.
    let (a, b) = (t.rect("read-excerpt-0"), t.rect("read-excerpt-1"));
    assert!(a[1] < b[1] && (a[0] - b[0]).abs() < 0.5 && (a[2] - b[2]).abs() < 0.5, "one under the other: {a:?} {b:?}");
    assert_eq!((t.text_in("read-head-0", "name"), t.text_in("read-head-1", "name")), ("parse.rs".to_owned(), "fold.rs".to_owned()));
    assert_eq!(t.text_in("read-head-0", "signature"), "pub fn read_line(raw: &str) -> Option<Line> {");
    assert_eq!((t.text_in("read-head-0", "adds"), t.text_in("read-head-0", "dels")), ("+1".to_owned(), "\u{2212}1".to_owned()));
    assert!(t.has_in("read-head-0", "file-icon") && t.has_in("read-head-1", "file-icon"), "the file-type icon, as a file row has");
    assert_eq!(t.texts("caption-words"), ["The reader takes a tilde as a removed line", "The count and the name are pushed apart"], "the caption, above the code");
    assert!(t.rect("caption-0")[1] < t.rect("l3")[1] && t.rect("read-head-0")[1] < t.rect("caption-0")[1]);
    // The letters stand in column A of the lines the notes are about: one sequence for the step.
    assert_eq!(t.text_in("l4", "letter"), "A");
    assert_eq!((t.text_in("e1l4", "letter"), t.text_in("e1l5", "letter")), ("B".to_owned(), "C".to_owned()));
    assert!(!t.has_in("l3", "letter") && !t.has_in("e1l3", "letter"), "the lines with no note have none");
    // "Also in this step" and the questions.
    assert_eq!(t.text("read-also-head"), "Also in this step");
    assert_eq!(t.text_in("read-also-0", "name"), "legacy.rs");
    assert_eq!(t.text("also-note"), "Its show() was the only other reader of the old format.");
    assert_eq!(t.text("read-questions-head"), "Questions to consider");
    assert_eq!(t.texts("question"), ["Does anything else print a tilde in a patch?", "Why are the two pushes not one?"]);
    assert!(t.has("read-ask"));
    // The footer: one primary button, and the last step's says where it goes.
    assert_eq!(t.label("read-next"), "Next: the rest");
    assert!(t.has("read-previous") && !t.has("read-finish"));
    // The page sits on the Review column grid: every code row's number cells and text start at the same x, whatever row they are on.
    for row in ["l3", "l4", "e1l3", "e1l4", "e1l5"] {
        let (code, no, nn) = (t.rect_in(row, "code"), t.rect_in(row, "no"), t.rect_in(row, "nn"));
        assert!((code[0] - t.rect("l3")[0] - (t.rect_in("l3", "code")[0] - t.rect("l3")[0])).abs() < 0.5, "{row}");
        assert!(no[0] < nn[0] && nn[0] + nn[2] <= code[0] + 0.5, "{row}: the two numbers, then the text");
    }
    let (head_c, cap_c, line_c) = (t.rect_in("read-head-0", "cell")[0], t.rect_in("caption-0", "cell")[0], t.rect_in("l3", "code")[0]);
    assert!((head_c - line_c).abs() < 0.5 && (cap_c - line_c).abs() < 0.5, "path, caption and code share column C: {head_c} {cap_c} {line_c}");
}

#[test]
fn the_notes_stand_to_the_right_of_their_excerpt_on_a_wide_card_and_under_it_on_a_narrow_one() {
    let wide = Script::new().tree_run(READ, &read_at(READ_WIDE));
    let (block, note) = (wide.rect("read-excerpt-0"), wide.rect("note-A"));
    assert!(note[0] >= block[0] + block[2], "to the right of the excerpt: {block:?} {note:?}");
    assert!((note[1] - block[1]).abs() < 0.5, "from the top of the excerpt");
    assert!(wide.rect("read-notes-1")[1] >= wide.rect("read-excerpt-1")[1] - 0.5 && wide.has("note-B") && wide.has("note-C"), "the second excerpt's two notes in its own column");
    assert!((wide.rect("note-C")[1] - (wide.rect("note-B")[1] + wide.rect("note-B")[3] + 8.0)).abs() < 1.0, "listed in order, 8 pt apart");
    // At 1280 the card is 1004 pt: under the 1100 the notes are listed under the excerpt, on the grid's columns A and C.
    let narrow = Script::new().tree_run(READ, &read_at("1280x800"));
    let (block, note, last) = (narrow.rect("read-excerpt-0"), narrow.rect("note-A"), narrow.rect("l4"));
    assert!(note[1] >= last[1] + last[3] - 0.5, "under the excerpt's last line: {last:?} {note:?}");
    assert!(note[0] >= block[0] && note[0] + note[2] <= block[0] + block[2] + 0.5 && note[1] + note[3] <= block[1] + block[3] + 0.5, "inside its block: {block:?} {note:?}");
    assert!((narrow.rect_in("note-A", "cell")[0] - narrow.rect_in("l3", "code")[0]).abs() < 0.5, "the note's words start where the code does");
    assert!(narrow.has_in("note-A", "note-letter"), "with its letter in column A");
    // The threshold is the card's: 1100 pt of it. 1400 wide is a 1124 pt card.
    let wide_enough = Script::new().tree_run(READ, &read_at("1400x900"));
    assert!(wide_enough.rect("note-A")[0] >= wide_enough.rect("read-excerpt-0")[0] + wide_enough.rect("read-excerpt-0")[2], "a card of 1124 pt: to the right");
}

#[test]
fn hovering_a_note_or_its_line_lights_both_and_the_cursor_on_a_lettered_line_lights_its_note() {
    let rest = Script::new().tree_run(READ, &read_at(READ_WIDE));
    let (note, line) = (rest.rect("note-A"), rest.rect("l4"));
    let (note_fill, line_fill, other_fill) = (rest.fill_of("note-A"), rest.fill_in("l4", "l4"), rest.fill_of("note-B"));
    let on = |x: f64, y: f64| {
        let mut s = Script::new();
        let t = s.t;
        s.push(json!({ "t": t, "type": "move", "x": x, "y": y }));
        s.tree_run(READ, &read_at(READ_WIDE))
    };
    let over_note = on(note[0] + note[2] / 2.0, note[1] + note[3] / 2.0);
    assert_ne!(over_note.fill_of("note-A"), note_fill, "the note under the pointer is lit");
    assert_ne!(over_note.fill_in("l4", "l4"), line_fill, "and so is its line");
    assert_eq!(over_note.fill_of("note-B"), other_fill, "no other note");
    let over_line = on(line[0] + 300.0, line[1] + 10.0);
    assert_ne!(over_line.fill_of("note-A"), note_fill, "the pointer on the line lights its note");
    // The cursor on a line that has a note lights it too (]c to the excerpt, then the arrows down its lines).
    let mut s = Script::new();
    s.quickly("]", "c").key("Down").key("Down");
    let focused = s.tree_run(READ, &read_at(READ_WIDE));
    assert!(focused.has_in("l4", "cursor"), "the cursor is on line 4 of the excerpt");
    assert_ne!(focused.fill_of("note-A"), note_fill, "its note is lit");
    let mut s = Script::new();
    s.quickly("]", "c").key("Down");
    assert_eq!(s.tree_run(READ, &read_at(READ_WIDE)).fill_of("note-A"), note_fill, "a line with no note lights none");
}

#[test]
fn space_p_and_the_read_play_control_switch_the_layout_at_the_same_step_and_the_keys_stay_with_the_view() {
    let play = Script::new().key(" ").key("p").tree_run(READ, &read_at(READ_WIDE));
    assert_eq!(play.layout_selected().as_deref(), Some("Play"));
    assert!(play.has("walk-transport-bar") && play.has("walk-stage") && !play.has("read-page"), "the player");
    assert_eq!(play.walk_position(), "Step 4 of 4 \u{b7} 1x \u{b7} paused", "at the same step");
    let back = Script::new().key(" ").key("p").key(" ").key("p").tree_run(READ, &read_at(READ_WIDE));
    assert_eq!(back.layout_selected().as_deref(), Some("Read"));
    assert!(back.has("read-page") && back.text("step-count") == "Step 4 of 4", "and back, on the same step");
    // The control: a press on a segment, then the layout's key still works (nothing took the keyboard).
    for (press, want, then) in [("walk-layout/segment1", "Play", "Read"), ("walk-layout/segment0", "Read", "Play")] {
        let mut s = Script::new();
        if want == "Read" {
            s.key(" ").key("p");
        }
        s.tap(press);
        let pressed = s.tree_run(READ, &read_at(READ_WIDE));
        assert_eq!(pressed.layout_selected().as_deref(), Some(want), "{press}");
        assert_eq!(pressed.focused(), None, "the control left the keyboard with the view");
        s.key(" ").key("p");
        assert_eq!(s.tree_run(READ, &read_at(READ_WIDE)).layout_selected().as_deref(), Some(then), "{press}: space p after the press");
    }
    // The player has the control in its strip too, and it is the same one.
    assert!(play.has_in("step-strip", "walk-layout"));
    // `space p` is the layout's key in Walkthrough mode only; in Review it does nothing.
    let review = Script::new().key("2").key(" ").key("p").tree_run(READ, &read_at(READ_WIDE));
    assert!(!review.has("read-page") && !review.has("walk-stage"), "still Review");
}

#[test]
fn pages_turn_by_key_and_by_the_footers_button_the_last_step_goes_to_the_rest_and_finish_review_opens_the_summary() {
    let at = |keys: &[&str]| {
        let mut s = Script::new();
        for k in keys {
            s.key(k);
        }
        s.tree_run(READ, &read_at(READ_WIDE))
    };
    assert_eq!(at(&["h"]).text("read-title"), "Read the surroundings");
    assert_eq!(at(&["Left"]).text("read-title"), "Read the surroundings");
    assert_eq!(at(&["h", "h"]).text("read-title"), "Carry it in the header");
    assert_eq!(at(&["h", "l"]).text("read-title"), "Two small follow-ups");
    assert_eq!(at(&["h", "Right"]).text("read-title"), "Two small follow-ups");
    assert_eq!(at(&["h", "n"]).text("read-title"), "Read the surroundings", "n is not the next page");
    assert_eq!(at(&["h", "h", "h"]).text("step-count"), "Step 1 of 4", "no page before the first");
    // The footer: Next names the next step; a longer title may take more than a line.
    let second = at(&["h"]);
    assert_eq!(second.label("read-next"), "Next: Two small follow-ups");
    assert!(second.has("read-previous") && !at(&["h", "h", "h"]).has("read-previous"), "Previous is on every page but the first");
    let mut s = Script::new();
    s.key("h").tap("read-next");
    assert_eq!(s.tree_run(READ, &read_at(READ_WIDE)).text("read-title"), "Two small follow-ups", "the button turns the page");
    // (On the last page the footer is below the fold of a 1000 pt window: scroll to it first.)
    let mut s = Script::new();
    s.shifted("G").tap("read-previous");
    assert_eq!(s.tree_run(READ, &read_at(READ_WIDE)).text("read-title"), "Read the surroundings");
    // The last step's button goes to the page of the rest, which lists the groups; there the button is "Finish review".
    let mut s = Script::new();
    s.shifted("G").tap("read-next");
    let rest = s.tree_run(READ, &read_at(READ_WIDE));
    assert_eq!(rest.text("read-title"), "The rest");
    assert_eq!(rest.text("step-count"), "After step 4");
    assert_eq!(rest.texts_in("rest-card-group-0", "title"), ["Lockfile and removal"]);
    assert!(rest.has("rest-card-file-0-0") && rest.has("rest-card-file-0-1") && rest.has("rest-card-file-1-0"), "every file of every group");
    assert_eq!(rest.label("read-finish"), "Finish walkthrough");
    assert!(!rest.has("read-next"), "one primary button on a page");
    assert_eq!(Script::new().tree_run(READ_REST, &read_at("1280x800")).text("read-title"), "The rest", "the scene of that page");
    // Finish review: Review with the closing summary over it.
    s.tap("read-finish");
    let done = s.tree_run(READ, &read_at(READ_WIDE));
    assert!(done.has("export") && !done.has("read-page"), "the closing summary's Export notes");
    // `l` on the last page does nothing: the dialog is the button's.
    let stay = at(&["l", "l"]);
    assert!(stay.has("read-finish") && stay.has("read-title"));
    // A file of the rest opens in Review.
    let mut s = Script::new();
    s.shifted("G").tap("read-next").tap("rest-card-file-1-0");
    let opened = s.tree_run(READ, &read_at(READ_WIDE));
    assert!(opened.has("rows") && !opened.has("read-page"), "Review");
}

#[test]
fn j_k_ctrl_d_ctrl_u_gg_and_capital_g_scroll_the_page() {
    let at = |f: &dyn Fn(&mut Script)| {
        let mut s = Script::new();
        f(&mut s);
        s.tree_run(READ, &read_at(READ_SHORT))
    };
    let top = at(&|_| {});
    assert_eq!(top.read_offset(), 0.0, "a page starts at its top");
    let view = top.rect("read-scroll-3")[3];
    let max = top.rect("read-page")[3] - view;
    assert!(max > 300.0, "the short window scrolls: {max}");
    assert!((at(&|s| { s.key("j"); }).read_offset() + 48.0).abs() < 0.5, "j is 48 pt");
    assert!((at(&|s| { s.key("j").key("j").key("k"); }).read_offset() + 48.0).abs() < 0.5);
    assert!((at(&|s| { s.ctrl("d"); }).read_offset() + (view / 2.0)).abs() < 1.0, "ctrl-d is half the viewport");
    assert!(at(&|s| { s.ctrl("d").ctrl("u"); }).read_offset().abs() < 0.5, "ctrl-u is half the viewport back");
    assert!((at(&|s| { s.ctrl("d").ctrl("d"); }).read_offset() + view.min(max)).abs() < 1.0, "and the page's end holds it");
    assert!((at(&|s| { s.shifted("G"); }).read_offset() + max).abs() < 1.0, "G is the end");
    assert_eq!(at(&|s| { s.shifted("G").quickly("g", "g"); }).read_offset(), 0.0, "gg is the top");
    assert!((at(&|s| { s.key("j").key("j").key("j").key("j").key("j"); }).read_offset() + 240.0).abs() < 0.5, "five presses, 240 pt");
    // Another page starts at its top.
    assert_eq!(at(&|s| { s.shifted("G").key("h"); }).read_offset(), 0.0);
}

#[test]
fn the_bracket_keys_move_between_blocks_the_arrows_inside_them_and_enter_opens_in_review() {
    let cursor = |keys: &dyn Fn(&mut Script)| {
        let mut s = Script::new();
        keys(&mut s);
        s.tree_run(READ, &read_at(READ_WIDE))
    };
    // ]c: the first excerpt, the second, the also-files, the questions; [c goes back.
    for (presses, key) in [(1, "read-head-0"), (2, "read-head-1"), (3, "read-also-0"), (4, "read-question-0")] {
        let t = cursor(&|s| { for _ in 0..presses { s.quickly("]", "c"); } });
        assert!(t.has_in(key, "cursor"), "after {presses} x ]c the cursor is on {key}");
    }
    assert!(cursor(&|s| { s.quickly("]", "c").quickly("]", "c").quickly("]", "c").quickly("[", "c"); }).has_in("read-head-1", "cursor"), "[c goes back");
    // The arrows: down the lines of an excerpt, then back up to its header, and down the questions.
    assert!(cursor(&|s| { s.quickly("]", "c").key("Down"); }).has_in("l3", "cursor"));
    assert!(cursor(&|s| { s.quickly("]", "c").key("Down").key("Down").key("Down"); }).has_in("l4", "cursor"), "the last line stays");
    assert!(cursor(&|s| { s.quickly("]", "c").key("Down").key("Up"); }).has_in("read-head-0", "cursor"));
    assert!(cursor(&|s| { for _ in 0..4 { s.quickly("]", "c"); } s.key("Down"); }).has_in("read-question-1", "cursor"));
    // Enter on an excerpt (or a line of it): that excerpt in Review, the cursor on its first line.
    for keys in [&["Enter"][..]] {
        let mut s = Script::new();
        s.quickly("]", "c").quickly("]", "c");
        for k in keys {
            s.key(k);
        }
        let review = s.tree_run(READ, &read_at(READ_WIDE));
        assert_eq!(review.cursor(), "f1.h0.l3", "the second excerpt's first line: {keys:?}");
    }
    // Pressing a header does it too.
    let mut s = Script::new();
    s.tap("read-head-0");
    assert_eq!(s.tree_run(READ, &read_at(READ_WIDE)).cursor(), "f0.h1.l3");
    // Enter with nothing focused is the step's first excerpt, as "Open in Review" is in the player (`o` is the Overview's key).
    let mut s = Script::new();
    s.key("Enter");
    assert_eq!(s.tree_run(READ, &read_at(READ_WIDE)).cursor(), "f0.h1.l3");
}

#[test]
fn an_also_file_unfolds_in_place_with_its_diff_and_enter_toggles_it() {
    let folded = Script::new().tree_run(READ, &read_at(READ_WIDE));
    assert!(!folded.has("f3.h0") && folded.label("read-also-0").ends_with("legacy.rs"));
    let mut s = Script::new();
    s.tap("read-also-0");
    let open = s.tree_run(READ, &read_at(READ_WIDE));
    assert!(open.has("f3.h0") && open.has("f3.h0.l0"), "the file's own hunk and lines, under its row");
    assert!(open.label("read-also-0").ends_with(", expanded") && open.has("read-page"), "in place: still the page");
    let (row, hunk) = (open.rect("read-also-0"), open.rect("f3.h0"));
    assert!(hunk[1] >= row[1] + row[3], "under its row: {row:?} {hunk:?}");
    assert!(open.rect("f3.h0.l0")[0] - open.rect("read-also-item-0")[0] >= 0.0, "inside the list's border");
    s.tap("read-also-0");
    assert!(!s.tree_run(READ, &read_at(READ_WIDE)).has("f3.h0"), "a second press folds it");
    // From the keyboard: ]c three times, Enter toggles; `o` is the Overview's key and does nothing here.
    let mut k = Script::new();
    for _ in 0..3 {
        k.quickly("]", "c");
    }
    k.key("Enter");
    assert!(k.tree_run(READ, &read_at(READ_WIDE)).has("f3.h0.l0"), "Enter unfolds the focused row");
    k.key("Enter");
    assert!(!k.tree_run(READ, &read_at(READ_WIDE)).has("f3.h0"), "and folds it");
    let mut o = Script::new();
    for _ in 0..3 {
        o.quickly("]", "c");
    }
    o.key("o");
    assert!(o.tree_run(READ, &read_at(READ_WIDE)).has("read-also-0"), "o is not a key of the page: it stays, and Enter is what unfolds the row");
}

#[test]
fn a_question_is_copied_with_a_toast_where_the_space_has_no_agent_and_typed_where_it_has_one_whatever_tell_the_agent_says() {
    let mut s = Script::new();
    s.shifted("G").tap("read-question-0");
    let copied = s.tree_run(READ, &read_at(READ_WIDE));
    assert!(copied.says("No agent in this space \u{b7} question copied"), "the toast");
    assert!(!copied.says("Asked the agent") && !copied.says("Typed into"));
    let mut s = Script::new();
    s.shifted("G").tap("read-ask");
    assert!(s.tree_run(READ, &read_at(READ_WIDE)).says("No agent in this space"), "the button asks nothing and does the same");
    // From the keyboard: Enter on a question that has the cursor.
    let mut k = Script::new();
    for _ in 0..4 {
        k.quickly("]", "c");
    }
    k.key("Enter");
    assert!(k.tree_run(READ, &read_at(READ_WIDE)).says("No agent in this space"));
    // A space with an agent terminal, whose "Tell the agent" is off (the scene never turns it on): typed into it (the scene's terminal is a recorder:
    // nothing reaches a core), with a button that shows the terminal.
    let mut s = Script::new();
    s.shifted("G").tap("read-question-1");
    let typed = s.tree_run(READ_AGENT, &read_at(READ_WIDE));
    assert!(typed.says("Typed into Claude Code") && typed.says("Show terminal") && !typed.says("Question copied"), "typed, not copied");
    // No minute between two: the second is typed as well.
    s.tap("read-question-0");
    let second = s.tree_run(READ_AGENT, &read_at(READ_WIDE));
    assert!(second.says("Typed into Claude Code") && !second.says("Question copied") && !second.says("less than a minute ago"), "a person's own press is not rate limited");
    // Asking never makes a walkthrough: no progress strip, no generating card.
    assert!(!second.has("change-generate-cancel") && !second.has("change-generating-card"));
}

#[test]
fn c_on_a_focused_line_writes_a_note_in_the_same_store_and_review_shows_it() {
    let home = scratch();
    let run = |at: Option<f64>| Run { home: Some(&home), at, size: Some(READ_WIDE), ..Run::default() };
    let mut s = Script::new();
    s.quickly("]", "c").key("Down").key("c").type_text("Is the tilde only for removals?");
    let open = s.tree_run(READ, &run(None));
    assert!(open.has("read-compose") && open.composer_text() == "Is the tilde only for removals?", "the composer opens under the line, in the page");
    let (line, compose) = (open.rect("l3"), open.rect("read-compose"));
    assert!(compose[1] >= line[1] + line[3] - 0.5, "under the first line of the excerpt: {line:?} {compose:?}");
    s.primary("Enter");
    let saved = s.tree_run(READ, &run(None));
    assert!(!saved.has("read-compose") && saved.has_in("l3", "note-mark"), "the line carries the note mark");
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(session_in(&home).join("notes.json")).unwrap()).unwrap();
    let notes = stored["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!((&notes[0]["path"], &notes[0]["lineIdx"], &notes[0]["body"]), (&json!("src/review/parse.rs"), &json!(3), &json!("Is the tilde only for removals?")));
    // Shown in Review too: the same store.
    s.key("2").key(" ").key("n");
    let review = s.tree_run(READ, &run(None));
    assert!(review.says("Is the tilde only for removals?"), "the note is in the list of the Review's notes");
    // With no line focused `c` says why and opens nothing.
    let mut none = Script::new();
    none.key("c");
    let said = none.tree_run(READ, &read_at(READ_WIDE));
    assert!(!said.has("read-compose") && said.says("Move to a line of an excerpt"));
}

#[test]
fn the_map_is_a_folded_row_that_space_m_opens_with_the_diagram_at_the_steps_state_and_whole_edges() {
    let folded = Script::new().tree_run(READ, &read_at(READ_WIDE));
    assert_eq!(folded.text("read-map-words"), "Map \u{b7} 6 nodes");
    assert!(folded.label("read-map-head").ends_with("collapsed") && !folded.has("read-map-stage") && !folded.has("node-parse"));
    let open = Script::new().key(" ").key("m").tree_run(READ, &read_at(READ_WIDE));
    assert!(open.has("read-map-stage") && open.label("read-map-head").ends_with("open"));
    // The step's focus is lit, the rest of what was introduced is dim, and the step's edges are drawn complete (no timed drawing in Read).
    assert_eq!(open.node("parse").as_deref(), Some("lit"));
    assert_eq!(open.node("label").as_deref(), Some("lit"));
    let edges: Vec<(f64, bool)> = (0..5).filter_map(|n| open.edge(n)).collect();
    assert!(!edges.is_empty() && edges.iter().all(|(drawn, _)| *drawn == 1.0), "every edge whole: {edges:?}");
    assert!(edges.iter().any(|(_, this)| *this), "one of them is the step's");
    let mut shut = Script::new();
    shut.key(" ").key("m").key(" ").key("m");
    assert!(!shut.tree_run(READ, &read_at(READ_WIDE)).has("read-map-stage"), "space m again folds it");
    let mut press = Script::new();
    press.tap("read-map-head");
    assert!(press.tree_run(READ, &read_at(READ_WIDE)).has("read-map-stage"), "a press opens it too");
}

#[test]
fn space_speaks_only_where_the_system_can_and_otherwise_the_footer_says_so_and_nothing_plays() {
    let t = Script::new().key(" ").tree_run(READ, &read_at(READ_WIDE));
    assert_eq!(t.has("read-speak"), cfg!(target_os = "macos"), "the speaker button is where the voice is");
    if cfg!(target_os = "macos") {
        return;
    }
    assert_eq!(t.text("step-count"), "Step 4 of 4", "nothing is playing");
    assert!(!t.text("change-hint").contains("space") && !t.text("change-hint").contains("speak"), "no hint for a key that does nothing here: {}", t.text("change-hint"));
    assert!(!t.has("walk-word-mark") && !t.has("walk-word"), "the prose does not light word by word at rest");
}

#[test]
fn the_steps_rail_is_a_dropdown_of_step_n_of_m_under_900_points_of_card_in_read_play_and_review() {
    // Read at 1000x700 (a 724 pt card): no rail beside the page; the strip's "Step n of m" is the button, shown open by the scene.
    let read = Script::new().tree_run(READ_NARROW, &read_at("1000x700"));
    assert!(!read.has("rail") && read.has("step-rail-button") && read.has("step-rail-popover"));
    assert_eq!(read.text_in("step-rail-button", "step-count"), "Step 4 of 4");
    assert_eq!(read.text("steps-read"), "0 of 4 steps done", "x of y steps done");
    assert_eq!(read.texts_in("step-rail-list", "label"), ["Keep the section git finds", "Carry it in the header", "Read the surroundings", "Two small follow-ups", "Lockfile and removal", "Renamed file"], "the steps, then the rest's groups");
    assert_eq!(read.text_in("step-0", "number"), "1", "numbered bullets");
    assert!(read.has_in("step-1", "look") && read.has_in("step-3", "look"), "the Look closely badge");
    assert_eq!(read.text_in("step-3", "step-look-kind"), "A contract to check", "with its kind");
    assert!(!read.has_in("step-0", "look"));
    // It is a popover: it overlays the page, and the rail's width is not taken from it.
    let (button, pop) = (read.rect("step-rail-button"), read.rect("step-rail-popover"));
    assert!(pop[1] >= button[1] + button[3] && (pop[0] - button[0]).abs() < 12.0, "under the button: {button:?} {pop:?}");
    assert!(read.rect("read-page")[0] < pop[0] + pop[2], "over the page");
    // Closed by Escape (the keys are the view's), opened by `space s` and by a press on the button; a press on a step goes there and closes it.
    let mut s = Script::new();
    s.key("Escape");
    let closed = s.tree_run(READ_NARROW, &read_at("1000x700"));
    assert!(!closed.has("step-rail-popover") && closed.has("step-rail-button") && closed.has("read-page"));
    s.key(" ").key("s");
    assert!(s.tree_run(READ_NARROW, &read_at("1000x700")).has("step-rail-popover"), "space s opens it");
    s.key("j").key("Enter");
    let moved = s.tree_run(READ_NARROW, &read_at("1000x700"));
    assert!(!moved.has("step-rail-popover"), "a pick closes it");
    assert_eq!(moved.text("step-count"), "After step 4", "j moved its cursor to the rest's group, Enter went to its page");
    let mut p = Script::new();
    p.tap("step-1");
    let picked = p.tree_run(READ_NARROW, &read_at("1000x700"));
    assert!(!picked.has("step-rail-popover") && picked.text("read-title") == "Carry it in the header" && picked.text("step-count") == "Step 2 of 4");
    assert_eq!(picked.focused(), None, "a press leaves the keys with the view");
    let mut r = Script::new();
    r.key("Escape").tap("step-rail-button");
    assert!(r.tree_run(READ_NARROW, &read_at("1000x700")).has("step-rail-popover"), "a press on the button opens it");
    // The rest has a row too: a press goes to its page.
    let mut g = Script::new();
    g.tap("rest-0");
    assert_eq!(g.tree_run(READ_NARROW, &read_at("1000x700")).text("read-title"), "The rest");
    // Play, at the same width: the same dropdown in the player's strip, `space s` opens it.
    let mut play = Script::new();
    play.key(" ").key("p").key("Escape");
    let player = play.tree_run(READ_NARROW, &read_at("1000x700"));
    assert!(!player.has("rail") && player.has("step-rail-button") && !player.has("step-rail-popover") && player.has("walk-transport-bar"));
    play.key(" ").key("s");
    assert!(play.tree_run(READ_NARROW, &read_at("1000x700")).has("step-rail-popover"));
    // Review: the strip over the diff has it, `space s` opens it, and a wide card has the rail and no button.
    let mut review = Script::new();
    // The first hunk is marked (`j j m`: its header is where the cursor lands): the first two steps are on it, and done.
    review.key("j").key("j").key("m").key(" ").key("s");
    let narrow = review.tree_run("change-steps", &Run::default());
    assert!(narrow.has("step-rail-button") && !narrow.has("rail") && narrow.has("step-rail-popover"), "Review at 1000x640");
    assert_eq!(narrow.text("steps-read"), "2 of 3 steps done", "this scene has its first hunk viewed: the first two steps");
    assert_eq!(narrow.texts_in("step-rail-list", "label"), ["Keep the section git finds", "Carry it in the header", "Read the surroundings"]);
    assert!(narrow.checked(0) && narrow.checked(1) && !narrow.checked(2), "the steps that are read have checks for bullets, the others their numbers");
    assert_eq!(narrow.text_in("step-2", "number"), "3");
    let wide = Script::new().tree_run("change-steps", &wide());
    assert!(wide.has("rail") && !wide.has("step-rail-button") && !wide.has("step-rail-popover"), "Review at 1280x800");
    assert!(wide.rect("rail")[2] > 270.0);
}

#[test]
fn an_excerpt_counts_only_after_it_stayed_in_view_for_the_dwell_after_a_manual_arrival_and_scrolling_past_marks_nothing() {
    // 1600x700: the page scrolls, and when it is reached the second excerpt is below the fold.
    let run = |ms: &'static str| Run { size: Some(READ_SHORT), step_ms: Some(ms), ..Run::default() };
    // The lines seen, by the chip's tooltip: the Walkthrough's sub-bar counts steps, not lines.
    let figure = |t: &Tree| t.chip_lines("sp1").replace('/', " of ");
    // The step the view opened on (an initial arrival) counts nothing however long it is shown.
    let mut initial = Script::new();
    initial.wait(3.0);
    assert_eq!(figure(&initial.tree_run(READ, &run("600"))), "0 of 10");
    // Reached by hand (h, then l): the first excerpt is in view and counts after the dwell; the second, below the fold, does not.
    let mut s = Script::new();
    s.key("h").key("l").wait(1.5);
    let first = s.tree_run(READ, &run("600"));
    assert_eq!(figure(&first), "2 of 10", "the first excerpt's two changed lines");
    assert!(!first.checked(3), "the rail's check waits for every excerpt");
    // Scrolled to, the second is read after the dwell, and the step is checked.
    s.shifted("G").wait(1.5);
    let both = s.tree_run(READ, &run("600"));
    assert_eq!(figure(&both), "5 of 10");
    assert!(both.checked(3), "every excerpt covered: the rail's check");
    // Scrolling past faster than the dwell marks nothing: G and back to the top within 0.4 s each, with a 1.5 s dwell.
    let mut past = Script::new();
    past.key("h").key("l").shifted("G").quickly("g", "g").wait(0.2);
    let skimmed = past.tree_run(READ, &run("1500"));
    assert_eq!(figure(&skimmed), "0 of 10", "nothing was in view for 1.5 s");
    assert!(!skimmed.checked(3));
}

#[test]
fn the_steps_in_the_rail_keep_their_checks_in_the_read_layout_and_the_keys_help_lists_the_new_keys() {
    let t = Script::new().tree_run(READ, &read_at(READ_WIDE));
    assert!(t.has("rail") && t.has("step-3") && !t.checked(3), "the rail stays on the left");
    let keys = crate_keys_listing();
    for want in ["change.walk:play", "change.walk:next", "change.walk:previous", "change.walk:up", "change.walk:down", "app.help"] {
        assert!(keys.iter().any(|k| k == want), "{want} is in keys.json");
    }
    // The layout, the Map, the steps and the mute are `space` keys (the sequencer's), not single keys.
    for gone in ["change.walk:layout", "change.walk:map", "change.walk:steps", "change.walk:mute"] {
        assert!(!keys.iter().any(|k| k == gone), "{gone} is not a single key");
    }
}

/// The change section's actions in the shipped `keys.json`.
fn crate_keys_listing() -> Vec<String> {
    let keys: Value = serde_json::from_str(include_str!("../assets/keys.json")).unwrap();
    keys["change"].as_object().unwrap().values().filter_map(|v| v.as_str().map(str::to_owned)).collect()
}

#[test]
fn every_button_of_the_read_page_leaves_the_keyboard_with_the_view_and_j_still_scrolls_after_it() {
    // (key of what is pressed, keys pressed first, the scene, the size)
    let presses: [(&str, &[&str], &str, &'static str); 7] = [
        ("read-prev", &[], READ, READ_WIDE),
        ("read-next-step", &["h"], READ, READ_WIDE),
        ("read-map-head", &[], READ, READ_WIDE),
        ("read-also-0", &[], READ, READ_WIDE),
        ("read-ask", &["G"], READ, READ_WIDE),
        ("read-question-0", &["G"], READ, READ_WIDE),
        ("step-rail-button", &["Escape"], READ_NARROW, "1000x700"),
    ];
    for (key, before, scene, size) in presses {
        let mut s = Script::new();
        for k in before {
            if *k == "G" {
                s.shifted("G");
            } else {
                s.key(k);
            }
        }
        s.tap(key);
        let pressed = s.tree_run(scene, &read_at(size));
        assert_eq!(pressed.focused(), None, "{key}: the press left the keyboard with the view");
        // The view's keys work at once: `space` is not a press on a focused button, and j scrolls (or, with the dropdown open, moves its cursor).
        let before = pressed.read_offset_or_zero();
        s.key("j");
        let after = s.tree_run(scene, &read_at(size));
        assert_eq!(after.focused(), None, "{key}");
        if scene == READ && key != "read-prev" && key != "read-next-step" {
            assert!(after.read_offset_or_zero() <= before, "{key}: j scrolled the page (or it was already at its end)");
        }
    }
}

impl Tree {
    fn read_offset_or_zero(&self) -> f64 {
        if self.elements().iter().any(|e| e["key"].as_str().is_some_and(|k| k.starts_with("read-scroll-"))) { self.read_offset() } else { 0.0 }
    }
}

// ---- the uncommitted changes, and the kinds of file -------------------------------------------------------------------------------

/// The scene whose front view is the uncommitted changes of the commits scene's worktree (a fixed loader: no git), the same with files of every kind in
/// Overview, and the same in Review with the test files hidden.
const UNCOMMITTED: &str = "change-uncommitted";
const KINDS: &str = "change-kinds";
const TESTS_HIDDEN: &str = "change-tests-hidden";

#[test]
fn the_uncommitted_changes_are_the_third_source_in_the_picker_the_header_and_the_ring_and_carry_the_caveat() {
    let front = Script::new().tree_run(UNCOMMITTED, &tall());
    assert_eq!(front.source(), "Uncommitted changes \u{b7} 6 files");
    assert!(front.has("change-worktree-head") && front.has("caveat-uncommitted"), "against HEAD, and coverage here does not carry into commits");
    assert!(front.text("change-worktree-head").starts_with("against HEAD "));
    assert!(!front.has("change-worktree-stale"), "nothing waits");
    // The picker: after All changes and before the commits; its row says the files and the lines.
    let mut s = Script::new();
    s.key(" ").key("c");
    let open = s.tree_run(UNCOMMITTED, &tall());
    assert!(open.picking());
    assert_eq!(open.picker(), ["all", "worktree", C3, B2, A1]);
    let row = "change-commits-option-worktree";
    assert_eq!(open.text_in(row, "subject"), "Uncommitted changes");
    assert_eq!(open.text_in(row, "detail"), "6 files");
    assert!(open.text_in(row, "adds").starts_with('+') && open.text_in(row, "dels").starts_with('\u{2212}'));
    // The ring: `] g` from it is All changes, `[ g` the newest commit, and `[ g` from All changes is it again.
    let mut next = Script::new();
    step_commit(&mut next, true);
    assert!(next.tree_run(UNCOMMITTED, &tall()).source().starts_with("All changes"));
    let mut back = Script::new();
    step_commit(&mut back, false);
    assert_eq!(back.tree_run(UNCOMMITTED, &tall()).source(), C3_WORDS);
    step_commit(&mut back, true);
    let round = back.tree_run(UNCOMMITTED, &tall());
    assert_eq!(round.source(), "Uncommitted changes \u{b7} 6 files", "c3 forward is the uncommitted changes: they are after the newest commit");
}

#[test]
fn the_uncommitted_changes_say_what_is_not_shown_and_walkthrough_mode_says_walkthroughs_cover_committed_changes() {
    let mut end = Script::new();
    end.shifted("G").key("Enter").key("k").key("Enter");
    let front = end.tree_run(UNCOMMITTED, &tall());
    // A file that is not shown says why when it is unfolded: the nested repository, and the image above it.
    assert!(front.says("A nested repository: listed, not entered"), "{:?}", front.texts("note"));
    let mut s = Script::new();
    s.key("1");
    let walk = s.tree_run(UNCOMMITTED, &tall());
    assert!(walk.says("Walkthroughs cover committed changes"));
    assert!(walk.has("commit-card-all"), "the way back to All changes");
}

#[test]
fn the_breakdown_by_kind_is_a_grid_in_the_overview_with_a_total_that_is_the_figure() {
    let tree = Script::new().tree_run(KINDS, &tall());
    assert!(tree.has("overview-kinds-grid"));
    let cell = |row: &str, col: &str| {
        let found: Vec<&Value> = tree.elements().iter().filter(|e| e["text"].is_string() && e["path"].as_str().is_some_and(|p| p.contains(&format!("overview-kinds-grid-{row}")) && p.contains(&format!("/{col}/")))).collect();
        found.first().and_then(|e| e["text"].as_str()).unwrap_or_default().to_owned()
    };
    assert_eq!(["files", "adds", "dels", "seen"].map(|c| cell("source", c)), ["2", "+6", "\u{2212}2", "6 of 8"]);
    assert_eq!(["files", "adds", "dels", "seen"].map(|c| cell("tests", c)), ["2", "+17", "\u{2212}0", "6 of 17"]);
    assert_eq!(["files", "adds", "dels", "seen"].map(|c| cell("generated", c)), ["2", "+3", "\u{2212}1", "2 of 2"]);
    assert_eq!(["files", "adds", "dels", "seen"].map(|c| cell("docs", c)), ["1", "+3", "\u{2212}0", "0 of 3"]);
    assert_eq!(["files", "adds", "dels", "seen"].map(|c| cell("config", c)), ["2", "+9", "\u{2212}1", "0 of 10"]);
    assert_eq!(["files", "adds", "dels", "seen"].map(|c| cell("total", c)), ["9", "+38", "\u{2212}4", "14 of 40"]);
}

#[test]
fn hide_test_files_leaves_the_diff_and_the_tree_says_so_in_a_bar_and_a_mark_and_space_h_turns_it_off() {
    let hidden = Script::new().tree_run(TESTS_HIDDEN, &tall());
    assert!(hidden.has("caveat-hidden-tests"), "the figure says they are still counted");
    assert!(!hidden.has("f3") || !hidden.says("head_test.rs"), "no row of a test file");
    let mut end = Script::new();
    end.shifted("G");
    let bottom = end.tree_run(TESTS_HIDDEN, &tall());
    assert!(bottom.texts("hidden-tests").iter().any(|t| t == "2 test files hidden \u{b7} show") || bottom.says("2 test files hidden"), "the bar at the end of the diff");
    // Enter on the bar, then the figure's mark is gone and the files are back.
    end.key("Enter");
    let shown = end.tree_run(TESTS_HIDDEN, &tall());
    assert!(!shown.has("caveat-hidden-tests") && !shown.says("test files hidden"));
    // And the key from the top does the same, both ways.
    let mut s = Script::new();
    s.key(" ").key("h");
    let off = s.tree_run(TESTS_HIDDEN, &tall());
    assert!(!off.has("caveat-hidden-tests"));
    s.key(" ").key("h");
    assert!(s.tree_run(TESTS_HIDDEN, &tall()).has("caveat-hidden-tests"));
}

// ---- the request's discussion ---------------------------------------------------------------------------------------------------------

const DISCUSSION: &str = "change-discussion";
const DISCUSSION_SPLIT: &str = "change-discussion-split";
const DISCUSSION_OVERVIEW: &str = "change-discussion-overview";
/// All the rows of the scene are in the window: nothing scrolls out of the list.
const DISCUSSION_TALL: &str = "1280x1700";

#[test]
fn a_thread_row_a_folded_one_and_the_mark_in_column_a_sit_on_the_same_grid_as_every_other_row() {
    let tree = Script::new().tree_run(DISCUSSION, &Run { size: Some(DISCUSSION_TALL), ..Run::default() });
    let at = |row: &str, key: &str| tree.rect_in(row, key);
    let eps = 0.001;
    let file_icon = at("f0", "lead-icon");
    // A: the bubble of a folded thread is the size of every leading icon and at its x; the mark on the line a thread is under is too. A thread's
    // card has no bubble of its own: one thread, one mark.
    for row in ["f0.h0.t0", "f0.h0.t1", "f1.h0.t3"] {
        assert!(tree.with_key("lead-icon").iter().all(|e| !e["path"].as_str().is_some_and(|p| common::within(p, row))), "{row}: the card row has no bubble");
    }
    let icon = at("f0.h1.t2", "lead-icon");
    assert!((icon[0] - file_icon[0]).abs() < eps && (icon[2] - file_icon[2]).abs() < eps && (icon[3] - file_icon[3]).abs() < eps, "f0.h1.t2: leading icon {icon:?} against {file_icon:?}");
    assert!(icon[0].fract() == 0.0 && icon[1].fract() == 0.0, "f0.h1.t2: on whole points");
    for line in ["f0.h0.l4", "f0.h0.l7", "f0.h1.l4"] {
        let mark = at(line, "thread-mark");
        assert!((mark[0] - file_icon[0]).abs() < eps && (mark[2] - file_icon[2]).abs() < eps, "{line}: the mark is in column A: {mark:?}");
    }
    // B: the same room as every row's. C: the card and the folded line's words start where a file's path, a bar's words and the code do.
    let kind = at("f0", "kind");
    for row in ["f0.h0.t0", "f0.h1.t2"] {
        let b = at(row, "kind");
        assert!((b[0] - kind[0]).abs() < eps && (b[2] - kind[2]).abs() < eps, "{row}: B is the gutter's width: {b:?} against {kind:?}");
    }
    let column_c = at("f0", "path")[0];
    assert!((at("f0.h0.t0", "thread")[0] - column_c).abs() < eps, "the card starts in column C");
    assert!((at("f0.h1.t2", "folded")[0] - column_c).abs() < eps, "and so do the folded line's words");
    assert!((at("f0.h0.l0", "text")[0] - column_c).abs() < eps);
    // The bubble is centred on the folded line.
    let (lead, row) = (at("f0.h1.t2", "lead-icon"), at("f0.h1.t2", "lead"));
    assert!(((lead[1] + lead[3] / 2.0) - (row[1] + row[3] / 2.0)).abs() < eps, "centred on the 28 pt line");
}

#[test]
fn in_the_split_layout_a_thread_spans_both_halves_and_starts_in_column_c() {
    let tree = Script::new().tree_run(DISCUSSION_SPLIT, &Run { size: Some("1600x1700"), ..Run::default() });
    let column_c = tree.rect_in("f0", "path")[0];
    assert!((tree.rect_in("f0.h0.t0", "thread")[0] - column_c).abs() < 0.001);
    let (card, divider) = (tree.rect_in("f0.h0.t0", "thread"), tree.rect_in("f0.h0.l4", "divider"));
    assert!(card[0] + card[2] > divider[0] + divider[2], "the card runs past the divider: it spans both halves");
    assert!(tree.has("thread-mark"));
}

#[test]
fn the_keys_walk_the_threads_unfold_them_and_leave_the_keyboard_with_the_view() {
    let mut s = Script::new();
    s.quickly("]", "d");
    let first = s.tree_run(DISCUSSION, &Run { size: Some(DISCUSSION_TALL), ..Run::default() });
    assert_eq!(first.cursor(), "f0.h0.t0");
    assert_eq!(first.text("change-position"), "file 1 of 4 \u{b7} hunk 1 of 5 (3 counted) \u{b7} thread");
    s.quickly("]", "d").quickly("]", "d");
    let third = s.tree_run(DISCUSSION, &Run { size: Some(DISCUSSION_TALL), ..Run::default() });
    assert_eq!(third.cursor(), "f0.h1.t2", "the resolved, folded one");
    // Enter unfolds it; the next Enter shows its replies; `[ d` goes back a thread.
    s.key("Enter");
    assert!(s.tree_run(DISCUSSION, &Run { size: Some(DISCUSSION_TALL), ..Run::default() }).says("a marker git prints"), "unfolded");
    s.quickly("[", "d");
    assert_eq!(s.tree_run(DISCUSSION, &Run { size: Some(DISCUSSION_TALL), ..Run::default() }).cursor(), "f0.h0.t1");
    // The "N replies" button of a thread is a press that takes nothing from the view: `j` still moves the cursor, and no element has the keyboard.
    let mut pressed = Script::new();
    pressed.tap("replies").key("j");
    let after = pressed.tree_run(DISCUSSION, &Run { size: Some(DISCUSSION_TALL), ..Run::default() });
    assert!(after.says("Hide replies") && after.says("weskor"), "the replies are shown");
    assert_eq!(after.focused(), None, "the press did not take the keyboard");
    assert_ne!(after.cursor(), "f0", "and `j` moved the cursor");
}

#[test]
fn space_d_hides_the_discussion_and_the_menu_item_is_there_for_a_space_with_a_request() {
    let mut s = Script::new();
    s.key(" ").key("d");
    let off = s.tree_run(DISCUSSION, &Run { size: Some(DISCUSSION_TALL), ..Run::default() });
    assert!(!off.has("thread-mark") && !off.says("shadows") && off.says("5 unresolved"), "no thread, no mark, and the figure stays");
    s.key(" ").key("d");
    assert!(s.tree_run(DISCUSSION, &Run { size: Some(DISCUSSION_TALL), ..Run::default() }).says("shadows"));
    // The item is in the Diff options menu, after Wrap lines, with its key; a space with no request has no such item.
    let mut menu = Script::new();
    menu.tap("change-options");
    let open = menu.tree_run(DISCUSSION, &Run::default());
    assert!(open.with_key("change-options-menu-item3").len() == 1 && open.says("Show discussion") && open.says("space d"));
    let mut none = Script::new();
    none.tap("change-options");
    assert!(!none.tree_run(REVIEW, &Run::default()).says("Show discussion"));
}

#[test]
fn the_overview_list_presses_and_the_unresolved_figure_go_to_the_thread_in_review() {
    // A press on the first row of the Discussion section shows that thread in Review with the cursor on it.
    let mut s = Script::new();
    s.tap("overview-thread-0");
    let review = s.tree_run(DISCUSSION_OVERVIEW, &Run { size: Some(DISCUSSION_TALL), ..Run::default() });
    assert_eq!(review.cursor(), "f0.h0.t0");
    // The header's figure in the Overview takes the page to the section.
    let mut jump = Script::new();
    jump.tap("change-discussion-unresolved");
    let page = jump.tree_run(DISCUSSION_OVERVIEW, &Run { size: Some("1280x800"), at: Some(3.0), ..Run::default() });
    assert!(page.has("overview-thread-0"), "the Discussion section is on screen");
    // `]d` walks the threads of the page; the cursor is the pressed fill with the focus bar, as a check's or a commit's.
    let mut keys = Script::new();
    keys.quickly("]", "d");
    let walked = keys.tree_run(DISCUSSION_OVERVIEW, &Run { size: Some(DISCUSSION_TALL), ..Run::default() });
    assert!(walked.has_in("overview-thread-0", "cursor"));
}

// ---- sending a review ------------------------------------------------------------------------------------------------------------------------

const SEND: &str = "change-send-review";
const SEND_SIZE: &str = "1280x800";

/// `change-send-review` after `script`, in a window of its own size, with the send's outcome the scene's fake poster is told to give (`RUNDR_SEND_OUTCOME`).
fn send_run(script: &Script, outcome: &str) -> Tree {
    script.tree_run(SEND, &Run { size: Some(SEND_SIZE), at: Some(script.t + 1.0), env: &[("RUNDR_SEND_OUTCOME", outcome)], ..Run::default() })
}

#[test]
fn the_send_review_scene_opens_on_the_preview_with_cancel_focused_and_enter_sends_nothing() {
    let opened = send_run(&Script::new(), "sent");
    assert!(opened.says("Send 5 notes as comments to !565?") && opened.says("As weskor on gitlab.com") && opened.says("Not sent (2)"));
    assert!(opened.says("Send 5 comments") && opened.says("Cancel"));
    assert!(opened.focused().is_some_and(|p| p.contains("send-cancel")), "Cancel has the keyboard: {:?}", opened.focused());
    // Enter does not press the focused button: the preview is still there, nothing was sent, no toast.
    let mut enter = Script::new();
    enter.key("Enter");
    let after = send_run(&enter, "sent");
    assert!(after.says("Send 5 notes as comments to !565?") && !after.says("Review sent to !565"));
}

#[test]
fn the_named_button_sends_the_toast_says_so_and_each_note_that_went_shows_a_sent_mark() {
    let mut s = Script::new();
    s.tap("send-confirm");
    let sent = send_run(&s, "sent");
    assert!(!sent.has("send-review-dialog") && !sent.has("send-review-progress-dialog") && !sent.has("send-review-failed-dialog"), "the dialog is gone");
    assert!(sent.says("Review sent to !565") && sent.says("5 comments as weskor") && sent.says("Open request"), "the toast, with its button");
    let marks = sent.texts("sent");
    assert!(marks.iter().any(|t| t.starts_with("Sent ")), "a note that went says so with when: {marks:?}");
    assert!(marks.iter().any(|t| t.starts_with("Sent 2h") && t.ends_with("edited since")), "and the one that was edited since says that too: {marks:?}");
}

#[test]
fn a_send_that_fails_is_a_dialog_with_the_outcome_and_what_to_do_and_a_toast_is_not_all_there_is() {
    let mut s = Script::new();
    s.tap("send-confirm");
    let failed = send_run(&s, "fail3");
    assert!(failed.has("send-review-failed-dialog") && failed.says("Nothing was sent"));
    assert!(failed.texts("send-failure")[0].contains("Making comment 3 of 5 failed") && failed.texts("send-failure")[0].contains("2 drafts made so far were removed again"));
    assert!(!failed.has("send-open"), "nothing is left on GitLab, so there is no button to go and clean up");
    assert!(failed.focused().is_some_and(|p| p.contains("send-cancel")), "the dialog opens on Close: {:?}", failed.focused());
    let stuck = send_run(&s, "stuck");
    assert!(stuck.says("1 draft left on GitLab") && stuck.has("send-open"));
    let publish = send_run(&s, "publish");
    assert!(publish.says("5 drafts left on GitLab, not published") && publish.texts("send-failure")[0].contains("Nothing was retried"));
    // Nothing was marked as sent by any of the three: the notes in the view show only the two sent before.
    assert!(failed.texts("sent").iter().all(|t| t.starts_with("Sent 2h")), "{:?}", failed.texts("sent"));
}

#[test]
fn a_send_going_on_says_how_far_it_is_and_cancel_takes_back_what_was_made() {
    let mut s = Script::new();
    s.tap("send-confirm");
    let going = send_run(&s, "forever");
    assert!(going.has("send-progress") && going.says("Creating comment 3 of 5\u{2026}") && going.has("send-cancel"), "{:?}", going.texts("send-progress-text"));
    s.tap("send-cancel");
    let cancelled = send_run(&s, "forever");
    assert!(cancelled.says("Cancelled, nothing was sent") || cancelled.says("Stopping, and taking away what was made\u{2026}"), "{:?}", cancelled.texts("send-failure"));
}

#[test]
fn the_summary_has_the_send_button_only_with_the_setting_on() {
    // `change-summary` has no request, so with the setting off (as every scene but this one has it) the summary has no button and no reason.
    let tree = Script::new().tree_run("change-summary", &Run::default());
    assert!(tree.has("export") && !tree.has("send-review-button") && !tree.has("caveat-send"));
}

// ---- UI/UX round 1: the audit's quick wins, each read back from the screen ---------------------------------------------------------------------

#[test]
fn the_split_choice_that_is_drawn_unified_says_so_in_the_sub_bar_and_the_notes_list_and_the_summary_have_the_notes_and_an_export() {
    // U38: the choice is Split, the diff has no room for two halves: a muted "Unified (narrow)" with the reason in its tooltip.
    let split = Script::new().tree_run("change-split", &Run { size: Some("1280x800"), ..Run::default() });
    assert_eq!(split.text("change-layout-narrow"), "Unified (narrow)");
    assert!(split.with_key("change-layout-narrow")[0]["help"].as_str().is_some_and(|h| h.contains("Split needs 840 pt of diff")));
    // U20: the notes list has the Export action; the summary lists the notes under its figures, each as its anchor and its first line.
    let mut list = Script::new();
    list.key(" ").key("n");
    assert!(list.tree("change-notes").has("export"), "an Export notes button in the notes list");
    let mut summary = Script::new();
    summary.key(" ").key("e");
    let tree = summary.tree("change-notes");
    assert!(tree.has("summary-notes") && tree.has("summary-note-0"), "the notes are listed in the summary");
    assert!(tree.text_in("summary-note-0", "anchor").contains(".rs:"), "each by where it is: {}", tree.text_in("summary-note-0", "anchor"));
}

#[test]
fn a_request_aimed_elsewhere_is_a_neutral_chip_in_the_sub_bar_with_its_sentence_in_a_popover_and_a_state_with_nothing_to_read_has_a_way_out() {
    // U12, D7: "merges into develop" is one neutral chip of the sub-bar (no warning mark, no strip); its popover says what is compared with what.
    let request = Script::new().tree("change-request");
    assert!(!request.has("change-target-strip") && !request.has("caveat-target"));
    assert!(request.text("change-target-text").starts_with("merges into "), "{}", request.text("change-target-text"));
    assert!(inside(request.rect("change-target"), request.rect("change-subbar")), "in the sub-bar");
    assert!(!request.has("change-notices-content"), "the popover is closed until the chip is pressed");
    let mut s = Script::new();
    s.tap("change-target");
    let open = s.tree("change-request");
    let said = open.text_in("notice-change-target", "detail-0");
    assert!(said.starts_with("The request merges into ") && said.contains("this view compares with origin/main"), "{said}");
    assert!(!open.has("change-refresh") && !open.has("change-rewrite"), "it is said, not acted on: no button");
    // U23: the loading state is not a dead end.
    assert!(Script::new().tree("change-loading").has("change-state-close"), "a Close button on a state with nothing to read");
}

// ==== The layout scale, read back from the tree =====================================================================================================
// `change/layout.rs` names the spacing steps, the heights of controls, bands and rows and the type roles; the review in `.desk/layout/` measured the
// Changes view against them. These tests read the result back from `--tree` in the main scenes at three window sizes: the shared edges of the card's
// bands, the height of every button of a kind, the dialogs' distance from the window, the one size of a heading role and the header's first row.

const SCALE_SIZES: [&str; 3] = ["1000x700", "1280x800", "1600x1000"];
/// The card's glyph line: the left and right inset the header, the sub-bar, the footer and the rail's heading share (`space::INSET`).
const GLYPH_LINE: f64 = 14.0;
/// The scenes the layout is held to: Review, Review with a rail, split, Read, Play, the Overview, a thread, notes, a composer, a state, and the dialogs.
const SCALE_SCENES: [&str; 13] = ["change-review", "change-steps", "change-split", "change-read", "change-walk", "change-overview", "change-discussion", "change-notes", "change-compose", "change-generating", "change-summary", "change-send-review", "change-replace-confirm"];

/// The heights of the kit's three control sizes (`layout::control`), and the keys of the controls that are each: a button is the height of its group.
const CONTROL_SMALL: f64 = 20.0;
const CONTROL_REGULAR: f64 = 24.0;
const CONTROL_LARGE: f64 = 28.0;
const SMALL_CONTROLS: [&str; 9] = ["compose-add", "compose-cancel", "compose-ask", "read-ask", "change-newer", "change-stale", "change-target", "generate-failure-details-toggle", "stale-toggle-1"];
// The confirmation (`confirm-cancel`, `confirm-ok`) is OpenCode's `DialogSize::Normal` dialog, whose buttons are its own 28 pt ones; it is not a kit control.
const REGULAR_CONTROLS: [&str; 13] = [
    "change-files", "change-tree-toggle", "change-options", "change-generate", "change-choose-model", "change-try-again", "change-state-close", "change-generate-cancel", "overview-refresh", "overview-more", "step-back",
    "change-refresh", "change-reload",
];
// The buttons of the dialogs that are OpenCode's presets (the send review, the walkthrough instructions, the notes list, the summary and "Which agent?", like the confirmation) are its own 28 pt ones.
const PRESET_CONTROLS: [&str; 9] = ["send-cancel", "send-confirm", "instructions-clear", "instructions-cancel", "instructions-save", "export", "notes-close", "summary-close", "change-ask-agents-cancel"];
const LARGE_CONTROLS: [&str; 14] = [
    "change-close", "change-commits-button", "change-mode", "walk-layout", "read-prev", "read-next-step", "read-previous", "read-next", "read-finish", "walk-prev", "walk-play", "walk-next", "walk-speed", "step-rail-trigger",
];

fn rect_array(e: &Value) -> [f64; 4] {
    let r = e["rect"].as_array().expect("a rect");
    [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
}

/// The rects of the elements with `key` whose path runs through the element keyed `inside`.
fn rects_in(t: &Tree, key: &str, inside: &str) -> Vec<[f64; 4]> {
    t.with_key(key).into_iter().filter(|e| e["path"].as_str().is_some_and(|p| common::within(p, inside))).map(rect_array).collect()
}

fn scale_tree(scene: &str, size: &str) -> Tree {
    Script::new().tree_run(scene, &Run { size: Some(size), ..Run::default() })
}

/// The left and right edges the card's bands share: the picker's glyph, the sub-bar's figures, the footer's hint and the rail's heading on the left, the
/// close button's glyph, the last tool's glyph and the footer's position on the right, each a glyph line (14 pt) inside the card.
fn check_glyph_line(t: &Tree, what: &str) {
    let card = t.rect("change-card");
    let (left, right) = (card[0] + GLYPH_LINE, card[0] + card[2] - GLYPH_LINE);
    let mut lefts: Vec<(&str, f64)> = Vec::new();
    let mut rights: Vec<(&str, f64)> = Vec::new();
    if let Some(r) = rects_in(t, "icon", "change-commits-button").first() {
        lefts.push(("the picker's glyph", r[0]));
    }
    if t.has("change-subbar-figures") && t.rect("change-subbar-figures")[2] > 0.0 {
        lefts.push(("the sub-bar's figures", t.rect("change-subbar-figures")[0]));
    }
    if t.has("change-hint") {
        lefts.push(("the footer's hint", t.rect("change-hint")[0]));
    }
    let rail = t.elements().iter().find(|e| e["role"] == "text" && e["text"] == "Steps" && e["path"].as_str().is_some_and(|p| p.contains("/rail/")));
    if let Some(e) = rail {
        lefts.push(("the rail's heading", rect_array(e)[0]));
    }
    if let Some(r) = rects_in(t, "icon", "change-close").first() {
        rights.push(("the close button's glyph", r[0] + r[2]));
    }
    if let Some(end) = rects_in(t, "icon", "change-subbar-tools").iter().map(|r| r[0] + r[2]).reduce(f64::max) {
        // Regenerate sits one slot left of the last (P11: never where Review has Diff options), so Walkthrough's tools end a slot and its gap before the
        // line the other modes' end on.
        let slot = if t.has("change-subbar-slot") { 28.0 } else { 0.0 };
        rights.push(("the last tool's glyph", end + slot));
    }
    if t.has("change-position") {
        let r = t.rect("change-position");
        rights.push(("the footer's position", r[0] + r[2]));
    }
    for (name, x) in &lefts {
        assert!((x - left).abs() <= 0.5, "{what}: {name} is at {x}, the left glyph line is {left}");
    }
    for (name, x) in &rights {
        assert!((x - right).abs() <= 0.5, "{what}: {name} ends at {x}, the right glyph line is {right}");
    }
}

/// Every button of a kind has that kind's height, wherever it is drawn.
fn check_control_heights(t: &Tree, what: &str) {
    for (kind, height, keys) in [("Small", CONTROL_SMALL, &SMALL_CONTROLS[..]), ("Regular", CONTROL_REGULAR, &REGULAR_CONTROLS[..]), ("Large", CONTROL_LARGE, &LARGE_CONTROLS[..]), ("preset", CONTROL_LARGE, &PRESET_CONTROLS[..])] {
        for key in keys {
            for e in t.with_key(key) {
                assert_eq!(rect_array(e)[3], height, "{what}: {key} is a {kind} control, {height} pt high");
            }
        }
    }
}

/// The bands keep their heights in every scene: header row 1, the sub-bar, and the footer wherever it is drawn.
fn check_bands(t: &Tree, what: &str) {
    if t.has("change-header") {
        assert_eq!(t.rect("change-header")[3], 44.0, "{what}: header row 1");
        assert_eq!(t.rect("change-subbar")[3], 28.0, "{what}: the sub-bar");
    }
    if t.has("change-footer") {
        assert_eq!(t.rect("change-footer")[3], 28.0, "{what}: the footer");
    }
    if t.has("step-strip") {
        assert_eq!(t.rect("step-strip")[3], 37.0, "{what}: the step strip is 36 and its rule in every mode");
    }
}

/// A dialog is at least 16 pt inside the window on every side (the kit puts its panel 16 from the edge; a tall one is held to the window less 64).
fn check_dialogs(t: &Tree, what: &str) {
    let viewport = t.0["viewport"].as_array().expect("a viewport");
    let (w, h) = (viewport[0].as_f64().unwrap(), viewport[1].as_f64().unwrap());
    for e in t.elements().iter().filter(|e| e["role"] == "dialog") {
        let r = rect_array(e);
        let margin = r[0].min(r[1]).min(w - r[0] - r[2]).min(h - r[1] - r[3]);
        assert!(margin >= 16.0 - 0.01, "{what}: the dialog {:?} is {margin} pt from the window's edge ({w}x{h})", e["key"]);
    }
}

/// The line heights of the text elements `pick` chooses, in role `role`: one size per heading role (a page title 24, a section heading 21, a group label 12;
/// a title that wraps is a whole number of those lines).
fn check_text_role(t: &Tree, what: &str, role: &str, line: f64, pick: impl Fn(&Value) -> bool) {
    for e in t.elements().iter().filter(|e| e["role"] == "text" && pick(e)) {
        let h = rect_array(e)[3];
        assert!(h > 0.0 && (h / line).fract() == 0.0, "{what}: {} \"{}\" is a {role}, a whole number of {line} pt lines, and is {h} high", e["key"], e["text"].as_str().unwrap_or(""));
    }
}

/// The text of a heading by its words (a section heading of Read is told by its words, a page title and a group label by where they are).
fn said_any(words: &'static [&'static str]) -> impl Fn(&Value) -> bool {
    move |e| e["text"].as_str().is_some_and(|s| words.contains(&s))
}

/// A section heading of a page: Read's two, and each of the Overview's (the row `overview-<section>-head` holds the words, with no key of their own).
fn is_section_heading(e: &Value) -> bool {
    let path = e["path"].as_str().unwrap_or("");
    said_any(&["Also in this step", "Questions to consider"])(e) || (path.contains("/overview-") && path.ends_with("-head/#0"))
}

/// A group label in a panel, a list or a dialog: the summary's and the send preview's, and the Overview's check groups.
fn is_group_label(e: &Value) -> bool {
    matches!(e["key"].as_str(), Some("summary-notes-head" | "summary-kinds-head")) || (e["key"] == "name" && e["path"].as_str().is_some_and(|p| p.contains("/overview-group-")))
}

/// A page title: a Read step's or the rest page's in Read (`read-title`), the rest page's in Review, and the Overview's request.
fn is_page_title(e: &Value) -> bool {
    let path = e["path"].as_str().unwrap_or("");
    e["key"] == "read-title" || (e["key"] == "title" && (path.contains("/overview-head/") || (path.contains("/walk-rest/") && e["text"] == "The rest")))
}

#[test]
fn the_layout_holds_the_scale_in_every_main_scene_at_three_sizes() {
    for size in SCALE_SIZES {
        for scene in SCALE_SCENES {
            let t = scale_tree(scene, size);
            let what = format!("{scene} at {size}");
            check_glyph_line(&t, &what);
            check_control_heights(&t, &what);
            check_bands(&t, &what);
            check_dialogs(&t, &what);
            // The heading roles: a page title, a section heading and a group label are each one size wherever they are.
            check_text_role(&t, &what, "page title", 24.0, is_page_title);
            check_text_role(&t, &what, "section heading", 21.0, is_section_heading);
            check_text_role(&t, &what, "group label", 12.0, is_group_label);
        }
    }
}

#[test]
fn the_dialogs_that_a_key_or_a_menu_opens_keep_16_pt_from_the_window_and_their_buttons_their_heights_at_three_sizes() {
    for size in SCALE_SIZES {
        let mut notes = Script::new();
        notes.key(" ").key("n");
        let mut instructions = Script::new();
        instructions.push(json!({ "t": 0.4, "type": "secondary-click", "key": "space-sp1" })).push(json!({ "t": 1.0, "type": "tap", "key": "popup-item-instructions" }));
        for (name, scene, script) in [("the notes list", NOTES, &notes), ("the instructions dialog", "change-instructions", &instructions)] {
            let t = script.tree_run(scene, &Run { size: Some(size), ..Run::default() });
            let what = format!("{name} at {size}");
            assert!(t.elements().iter().any(|e| e["role"] == "dialog"), "{what}: a dialog is open");
            check_dialogs(&t, &what);
            check_control_heights(&t, &what);
        }
    }
}

#[test]
fn the_header_s_first_row_is_the_same_in_walkthrough_review_and_overview_and_the_strip_does_not_change_height_between_the_first_two() {
    for size in SCALE_SIZES {
        let mut rows: Vec<Vec<(&str, [f64; 4])>> = Vec::new();
        let mut strips: Vec<Option<f64>> = Vec::new();
        for mode in ["1", "2", "3"] {
            let mut s = Script::new();
            s.key(mode);
            let t = s.tree_run(STEPS, &Run { size: Some(size), ..Run::default() });
            rows.push(["change-commits-button", "change-name", "change-mode", "change-close"].into_iter().filter_map(|k| Some((k, rect_of(&t, k)?))).collect());
            strips.push(t.has("step-strip").then(|| t.rect("step-strip")[3]));
        }
        for key in ["change-commits-button", "change-mode", "change-close"] {
            let found: Vec<[f64; 4]> = rows.iter().filter_map(|r| r.iter().find(|(k, _)| *k == key).map(|(_, r)| *r)).collect();
            assert_eq!(found.len(), 3, "{size}: {key} is in the header in every mode");
            assert!(found.iter().all(|r| *r == found[0]), "{size}: {key} is where it is in every mode: {found:?}");
        }
        // The name group gives way to the request link and nothing else: its left edge is the same in every mode.
        let names: Vec<f64> = rows.iter().filter_map(|r| r.iter().find(|(k, _)| *k == "change-name").map(|(_, r)| r[0])).collect();
        assert!(names.iter().all(|x| *x == names[0]), "{size}: the name starts at the same x in every mode: {names:?}");
        assert_eq!(strips[0], Some(37.0), "{size}: Walkthrough's strip is 36 and its rule");
        if strips[1].is_some() {
            assert_eq!(strips[1], Some(37.0), "{size}: Review's strip is as tall: a mode switch moves nothing below it");
        }
    }
}

// ==== Layout round 2: where the controls sit =======================================================================================================
// The placement changes of `.desk/layout/FINDINGS.md` (P1 to P13), read back from `--tree` at three window sizes: the step arrows, the bands and the body's
// edges, the state cards' one form, the viewed box, the dialog footers, the composer's and the send preview's rows, the measures, Regenerate's slot and the
// strip that is never blank.

fn right(r: [f64; 4]) -> f64 {
    r[0] + r[2]
}

fn bottom(r: [f64; 4]) -> f64 {
    r[1] + r[3]
}

/// The fills the two kinds of `Contrast` control have in the dark theme: a `Button` and an `IconButton` (the player's play disc).
const PRIMARY_FILLS: [&str; 2] = ["#5c5c5cff", "#dbdbdbff"];

/// The keys of the buttons on screen that are `Contrast`: the primaries.
fn primaries(t: &Tree) -> Vec<String> {
    t.elements().iter().filter(|e| e["role"] == "button" && e["fill"].as_str().is_some_and(|f| PRIMARY_FILLS.contains(&f))).map(|e| e["key"].as_str().unwrap_or_default().to_owned()).collect()
}

/// The elements that are direct children of the element keyed `container` (a row's `cell`), by path.
fn children_of<'a>(t: &'a Tree, container: &str) -> Vec<&'a Value> {
    let marker = format!("/{container}/");
    t.elements().iter().filter(|e| e["path"].as_str().is_some_and(|p| p.rsplit_once(&marker).is_some_and(|(_, rest)| !rest.contains('/')))).collect()
}

#[test]
fn p1_the_step_arrows_are_one_rect_in_read_and_in_play_and_the_transport_has_play_the_scrubber_and_the_speed_only() {
    for size in SCALE_SIZES {
        let run = Run { size: Some(size), ..Run::default() };
        let read = Script::new().tree_run(READ, &run);
        let mut to_play = Script::new();
        to_play.key(" ").key("p");
        let play = to_play.tree_run(READ, &run);
        assert!(play.has("walk-stage") && !play.has("read-title"), "{size}: the layout is Play now");
        for (r, w) in [("read-prev", "walk-prev"), ("read-next-step", "walk-next")] {
            let (a, b) = (read.rect(r), play.rect(w));
            assert_eq!(a, b, "{size}: {r} in Read and {w} in Play are the same rect");
            assert_eq!((a[2], a[3]), (28.0, 28.0), "{size}: {r} is a Large icon button");
            assert!(inside(a, read.rect("step-strip")) && inside(b, play.rect("step-strip")), "{size}: in the strip");
        }
        assert_eq!(read.rect("step-count")[0], play.rect("step-count")[0], "{size}: \"Step n of m\" is where it is in both");
        // Where the rail folds, "Step n of m" is the dropdown's button and the arrows follow it.
        let count = if play.has("step-rail-trigger") { play.rect("step-rail-trigger") } else { play.rect("step-count") };
        let (prev, next) = (play.rect("walk-prev"), play.rect("walk-next"));
        assert!(prev[0] >= right(count) && prev[0] - right(count) <= 8.0 + 1.0, "{size}: the arrows follow the count: {count:?} {prev:?}");
        assert!((next[0] - right(prev) - 8.0).abs() <= 0.5, "{size}: 8 pt between them");
        // The transport: play and pause lead (14 pt in), then the scrubber, then the speed; no skip buttons and no Open in Review.
        let bar = play.rect("walk-transport");
        assert_eq!(play.rect("walk-play")[0], bar[0] + 14.0, "{size}: the play disc starts the transport");
        assert!(!play.has("walk-open") && !play.has_in("walk-transport", "walk-prev") && !play.has_in("walk-transport", "walk-next"), "{size}: nothing else in the transport");
        assert!(right(play.rect("walk-play")) <= play.rect("walk-scrub")[0] && right(play.rect("walk-scrub")) <= play.rect("walk-speed")[0], "{size}: play, scrubber, speed");
    }
}

#[test]
fn p7_the_code_panel_s_head_is_the_press_that_opens_review_with_its_own_words_and_a_hover_and_enter_does_the_same() {
    for size in SCALE_SIZES {
        let t = scale_tree(WALK, size);
        let head = t.with_key("walk-code-head")[0];
        assert_eq!(head["role"], "button", "{size}");
        assert!(head["label"].as_str().is_some_and(|l| l.starts_with("Open in Review")), "{size}: its accessible name: {:?}", head["label"]);
        let (open, counts, panel) = (t.rect_in("walk-code-head", "walk-code-open"), t.rect_in("walk-code-head", "delta"), t.rect("walk-code-head"));
        assert_eq!(t.text_in("walk-code-head", "walk-code-open"), "Open in Review");
        assert!(right(open) <= counts[0], "{size}: the words are before the +/\u{2212} counts");
        assert!((right(counts) - (right(panel) - 34.0)).abs() <= 0.5, "{size}: the counts stay on column D, 34 from the edge");
        assert_eq!(panel[3], 40.0, "{size}: the head is a file row");
    }
    // Pressed, and with Enter, it is the same.
    let mut pressed = Script::new();
    pressed.tap("walk-code-head");
    let mut entered = Script::new();
    entered.key("Enter");
    assert_eq!(observed(&pressed.tree(WALK)), observed(&entered.tree(WALK)), "a press on the head is Enter");
    assert_eq!(pressed.tree(WALK).cursor(), "f0.h0.l3", "Review, on the first line of step 1's excerpt");
}

#[test]
fn p10_the_read_pager_ends_at_the_prose_column_s_right_edge_and_previous_stays_at_its_left() {
    for (scene, size) in [(READ, "1000x700"), (READ, "1280x800"), (READ, "1600x1000"), (READ_NARROW, "1280x800")] {
        let mut s = Script::new();
        s.key("G");
        let t = s.tree_run(scene, &Run { size: Some(size), ..Run::default() });
        let prose = t.rect("read-prose");
        let next = t.with_key("read-next").first().or(t.with_key("read-finish").first()).map(|e| rect_array(e)).expect("the page's one primary");
        assert!((right(next) - right(prose)).abs() <= 0.5, "{scene} at {size}: the primary ends at the prose's right edge ({}), not the page's: {next:?}", right(prose));
        if let Some(e) = t.with_key("read-previous").first() {
            assert_eq!(rect_array(e)[0], prose[0], "{scene} at {size}: Previous is at the column's left edge");
        }
    }
}

#[test]
fn p8_the_viewed_box_is_the_last_item_of_a_file_row_in_the_trailing_margin_and_the_counts_stay_on_column_d() {
    for (scene, size) in [(REVIEW, "1000x700"), (REVIEW, "1280x800"), (REVIEW, "1600x1000"), (SPLIT, "1600x1000"), (TICKS, "1280x800")] {
        let t = scale_tree(scene, size);
        let mut files = 0;
        for f in 0..8 {
            let row = format!("f{f}");
            if !t.has(&row) || !t.has_in(&row, "cell") {
                continue;
            }
            let cell = format!("{row}/pin/inner/cell");
            let kids = children_of(&t, &cell);
            let Some(last) = kids.iter().max_by(|a, b| rect_array(a)[0].total_cmp(&rect_array(b)[0])) else { continue };
            let what = format!("{scene} at {size}, {row}");
            // The box (or, for a file that is not counted, the room it would have) is the last child, 24 wide: its hit area ends the cell, less the margin that puts the 16-pt box
            // 14 pt (the card's inset) from the edge.
            assert!(last["key"] == "tick" || last["key"] == "tick-space", "{what}: the last item of the row is the box: {:?}", last["key"]);
            let (cell_r, last_r) = (t.rect_in(&row, "cell"), rect_array(last));
            assert_eq!((last_r[2], right(last_r)), (24.0, right(cell_r) - 10.0), "{what}: the box's hit area ends 10 short of the edge");
            // `+N \u{2212}M` ends where the margin starts, which is where the hunk rows' figures end.
            if t.has_in(&row, "delta") {
                assert_eq!(t.right_in(&row, "delta"), last_r[0], "{what}: the counts end before the box");
                if let Some(h) = (0..4).map(|h| format!("{row}.h{h}")).find(|h| t.has(h) && t.has_in(h, "delta")) {
                    assert_eq!(t.right_in(&row, "delta"), t.right_in(&h, "delta"), "{what}: the counts line up with {h}'s");
                }
            }
            if last["key"] == "tick" {
                let tick = t.rect_in(&row, "control");
                assert_eq!((tick[2], tick[3], tick[0] - last_r[0]), (16.0, 16.0, 4.0), "{what}: a 16 pt box, 4 pt into its hit area");
            }
            files += 1;
        }
        assert!(files >= 2, "{scene} at {size}: file rows were checked");
    }
}

#[test]
fn p4_p5_p9_the_dialogs_and_the_composer_have_the_spec_s_footers_and_rows() {
    for size in SCALE_SIZES {
        let run = Run { size: Some(size), ..Run::default() };
        let mut notes = Script::new();
        notes.key(" ").key("n");
        let mut instructions = Script::new();
        instructions.push(json!({ "t": 0.4, "type": "secondary-click", "key": "space-sp1" })).push(json!({ "t": 1.0, "type": "tap", "key": "popup-item-instructions" }));
        // (what, scene, script, the dialog's last button): every one is OpenCode's preset, whose footer is 16 under the buttons and 16 from the right edge.
        let cases: [(&str, &str, &Script, &str); 5] = [
            ("the notes list", NOTES, &notes, "export"),
            ("the summary", "change-summary", &Script::new(), "export"),
            ("the send preview", "change-send-review", &Script::new(), "send-confirm"),
            ("the replace confirmation", "change-replace-confirm", &Script::new(), "confirm-ok"),
            ("the instructions", "change-instructions", &instructions, "instructions-save"),
        ];
        for (name, scene, script, primary) in cases {
            let t = script.tree_run(scene, &run);
            let what = format!("{name} at {size}");
            let dialog = rect_array(t.elements().iter().find(|e| e["role"] == "dialog").unwrap_or_else(|| panic!("{what}: a dialog")));
            let last = t.rect(primary);
            assert!((right(dialog) - right(last) - 16.0).abs() <= 0.5, "{what}: the primary is rightmost, 16 from the dialog's edge: {dialog:?} {last:?}");
            // The confirmation's button is `Danger`, named for the action (the primary slot, but not the accent); the others are the preset's one filled button.
            assert!(t.with_key(primary).len() == 1 && (["confirm-ok", "send-confirm", "instructions-save", "export"].contains(&primary) || primaries(&t).iter().filter(|k| *k == primary).count() == 1), "{what}: {primary} is the one primary");
            assert!((bottom(dialog) - bottom(last) - 16.0).abs() <= 0.5, "{what}: 16 below the buttons");
        }
        // The notes list's keys line is the footer's caption: bottom-left, level with the buttons, left of them.
        let t = notes.tree_run(NOTES, &run);
        let (keys, export, row) = (t.rect("notes-keys"), t.rect("export"), t.rect_in("change-notes-dialog", "footer"));
        assert!(t.with_key("notes-keys").len() == 1 && (keys[0] - (row[0] + 16.0)).abs() <= 0.5 && right(keys) <= export[0], "{size}: the keys line is at the footer's left, before the buttons: {keys:?} {export:?}");
        assert!(keys[1] >= row[1] && bottom(keys) <= bottom(row), "{size}: and inside the footer's row");
        assert!(t.elements().iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("/change-notes-dialog/"))).all(|e| bottom(rect_array(e)) <= bottom(row) + 0.5), "{size}: nothing below the buttons");
        // P9: Ask agent is at the right end of the composer's row, before its hint, and not next to Cancel.
        let c = scale_tree("change-compose", size);
        let (add, cancel, ask, hint) = (c.rect("compose-add"), c.rect("compose-cancel"), c.rect("compose-ask"), c.rect("compose-hint"));
        assert!(add[0] < cancel[0] && right(cancel) < ask[0] && right(ask) < hint[0], "{size}: Add note, Cancel, Ask agent, the hint: {add:?} {cancel:?} {ask:?} {hint:?}");
        assert!(ask[0] - right(cancel) > 8.5, "{size}: Ask agent is not beside Cancel");
        assert!((hint[0] - right(ask) - 8.0).abs() <= 0.5, "{size}: it is just before the hint");
        assert_eq!(right(hint), right(c.rect("composer")), "{size}: and the hint ends the row");
        // P5: the Include box of a note that was not sent is on its own line under the reason, at the list's left edge, and the reason has the full width.
        let s = scale_tree("change-send-review", size);
        let (item, reason, label, again) = (s.rect("send-unsent-1"), s.rect_in("send-unsent-1", "reason"), s.rect_in("send-unsent-1/words", "label"), s.rect("send-again-1"));
        assert_eq!((again[0], reason[0], reason[2]), (label[0], label[0], item[2]), "{size}: at the item's left edge, the reason as wide as the item");
        assert!((again[1] - bottom(reason) - 4.0).abs() <= 0.5, "{size}: 4 pt under the reason: {again:?} {reason:?}");
        assert!(reason[3] <= 20.5, "{size}: one line of reason");
    }
}

#[test]
fn p2_p3_p12_the_state_screens_are_one_460_block_with_a_footer_and_a_sub_bar_and_every_mode_has_the_same_body_edges() {
    for size in SCALE_SIZES {
        let mut blocks: Vec<(&str, f64)> = Vec::new();
        let mut edges: Vec<(&str, f64, f64, f64)> = Vec::new();
        // The states (loading, nothing ahead, failed, generating, no walkthrough, the walkthrough's summary) and the three modes.
        for (scene, block, first) in [
            ("change-loading", "change-loading", "change-state-close"),
            ("change-empty", "change-empty", ""),
            ("change-auth-failed", "change-walkthrough-failed", "change-choose-model"),
            ("change-generating", "change-generating-card", "change-generate-cancel"),
            ("change-plan", "change-walkthrough", "change-generate"),
            ("change-walk-summary", "change-walkthrough-summary", "change-generate"),
        ] {
            let t = scale_tree(scene, size);
            let what = format!("{scene} at {size}");
            let (body, card) = (t.rect("change-body"), t.rect(block));
            assert_eq!(card[2], 460.0, "{what}: a 460 pt block");
            assert!(((card[0] + card[2] / 2.0) - (body[0] + body[2] / 2.0)).abs() <= 0.5, "{what}: centred in the body");
            assert_eq!(t.rect_in(block, "title")[0], card[0], "{what}: the title is on the block's left edge");
            for key in ["detail", "how", "summary", "what"] {
                if t.has_in(block, key) {
                    assert_eq!(t.rect_in(block, key)[0], card[0], "{what}: {key} is on the block's left edge");
                }
            }
            if !first.is_empty() {
                let button = t.rect_in(block, first);
                assert_eq!(button[0], card[0], "{what}: the first button starts at the text's edge");
                assert!(button[1] >= bottom(t.rect_in(block, "title")), "{what}: under the text");
            }
            assert!(primaries(&t).len() <= 1, "{what}: at most one primary: {:?}", primaries(&t));
            blocks.push((scene, card[0]));
            let (rule, foot) = (t.rect("change-rule"), t.rect("change-footer"));
            assert!(t.has("change-subbar") && t.rect("change-subbar")[3] == 28.0, "{what}: the sub-bar is there");
            edges.push((scene, bottom(rule), foot[1], bottom(foot)));
        }
        assert!(blocks.iter().all(|(_, x)| *x == blocks[0].1), "{size}: the same block x on every state screen: {blocks:?}");
        // Failed keeps its order: the primary, then Close.
        let failed = scale_tree("change-auth-failed", size);
        assert!(failed.rect("change-choose-model")[0] < failed.rect("change-try-again")[0], "{size}: the primary first");
        for scene in [REVIEW, STEPS, READ, WALK, OVERVIEW, "change-split", "change-notes"] {
            let t = scale_tree(scene, size);
            let (rule, foot) = (t.rect("change-rule"), t.rect("change-footer"));
            edges.push((scene, bottom(rule), foot[1], bottom(foot)));
        }
        for mode in ["1", "2", "3"] {
            let mut s = Script::new();
            s.key(mode);
            let t = s.tree_run(STEPS, &Run { size: Some(size), ..Run::default() });
            let (rule, foot) = (t.rect("change-rule"), t.rect("change-footer"));
            edges.push(("change-steps by key", bottom(rule), foot[1], bottom(foot)));
        }
        assert!(edges.iter().all(|e| (e.1, e.2, e.3) == (edges[0].1, edges[0].2, edges[0].3)), "{size}: the body's top and bottom are one place in every mode and state: {edges:?}");
        // The sub-bar and the body are there on the very first frame, while the change is still loading.
        let first = scale_tree("change-loading", size);
        let early = Script::new().tree_run("change-loading", &Run { size: Some(size), at: Some(0.05), ..Run::default() });
        for t in [&first, &early] {
            assert_eq!((t.rect("change-subbar")[3], bottom(t.rect("change-rule")), t.rect("change-footer")[1]), (28.0, edges[0].1, edges[0].2), "{size}: the loading screen has the band and the body of every other");
        }
    }
}

#[test]
fn p13_the_review_strip_is_never_blank_and_without_a_walkthrough_it_is_not_drawn_and_nothing_jumps() {
    // Outside every step (a file's header) the strip names the nearest, in muted words, and a press goes to it.
    for scene in [STEPS, STEPS_SEEN, COMMITS] {
        for size in SCALE_SIZES {
            let mut s = Script::new();
            s.key("2").key("g").key("g");
            let t = s.tree_run(scene, &Run { size: Some(size), ..Run::default() });
            let what = format!("{scene} at {size}");
            assert!(t.cursor().matches('.').count() == 0, "{what}: the cursor is on a file's header: {}", t.cursor());
            let count = t.text("step-count");
            assert!(count.starts_with("Step ") && count.contains(" of "), "{what}: {count}");
            assert!(t.text("step-title").starts_with('\u{b7}'), "{what}: the nearest step's title, after a dot: {}", t.text("step-title"));
            assert!(t.rect("step-nearest")[3] > 0.0 && t.with_key("step-nearest")[0]["role"] == "button", "{what}: a press target");
            s.tap("step-nearest").wait(0.6);
            let jumped = s.tree_run(scene, &Run { size: Some(size), ..Run::default() });
            assert!(!jumped.has("step-nearest") && jumped.cursor().contains('.'), "{what}: pressed, the cursor is in the step: {}", jumped.cursor());
        }
    }
    // With no walkthrough at all there is no strip, and the diff's top does not move as the cursor does.
    for size in SCALE_SIZES {
        let mut s = Script::new();
        let top = s.tree_run(REVIEW, &Run { size: Some(size), ..Run::default() });
        s.shifted("G");
        let end = s.tree_run(REVIEW, &Run { size: Some(size), ..Run::default() });
        assert!(!top.has("step-strip") && !end.has("step-strip"), "{size}: no strip without a walkthrough");
        assert_eq!(top.rect("chg-diff")[1], end.rect("chg-diff")[1], "{size}: the diff does not jump");
        assert_eq!(top.rect("chg-diff")[1], bottom(top.rect("change-rule")), "{size}: the diff takes the strip's room");
    }
}

#[test]
fn p6_a_card_under_a_line_and_the_overview_s_prose_stop_at_640_and_the_rows_keep_the_column() {
    for (scene, key) in [("change-notes", "note"), ("change-discussion", "thread"), ("change-compose", "composer")] {
        let t = scale_tree(scene, "1600x1000");
        let widths: Vec<f64> = t.with_key(key).iter().map(|e| rect_array(e)[2]).collect();
        assert!(!widths.is_empty() && widths.iter().all(|w| *w <= 640.0 + 0.01), "{scene} at 1600: a {key} is at most 640 wide: {widths:?}");
        assert!(widths.iter().any(|w| *w >= 600.0), "{scene} at 1600: and it reaches it: {widths:?}");
        // At 1280 nothing changes: the card is the room there is.
        let narrow = scale_tree(scene, "1280x800");
        assert!(narrow.with_key(key).iter().all(|e| rect_array(e)[2] < 640.0), "{scene} at 1280: narrower than the measure");
    }
    for size in ["1280x800", "1600x1000"] {
        let t = scale_tree(OVERVIEW, size);
        let markdown = t.rect("overview-markdown");
        assert!(markdown[2] <= 640.0 + 0.01 && markdown[2] > 400.0, "{size}: the description is at most 640 wide: {markdown:?}");
        let column = t.rect("overview");
        let rows: Vec<[f64; 4]> = t.elements().iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("overview-check-") || k.starts_with("overview-commit-"))).map(rect_array).collect();
        assert!(!rows.is_empty() && rows.iter().all(|r| r[2] > 640.0 && r[2] <= column[2]), "{size}: the check and commit rows keep the whole column: {rows:?}");
    }
    // The prose of the other pages keeps its own measures at 1600: Read's 72 characters (470) and Play's narration (640).
    assert!(scale_tree(READ, "1600x1000").rect("read-prose")[2] <= 470.5, "Read's prose is at most 470 wide");
    assert!(scale_tree(WALK, "1600x1000").rect("narration")[2] <= 640.5, "Play's narration is at most 640 wide");
}

#[test]
fn p11_regenerate_sits_one_slot_left_of_where_review_has_diff_options() {
    for size in SCALE_SIZES {
        let review = scale_tree(REVIEW, size);
        let walk = scale_tree(WALK, size);
        let (options, toggle, regenerate) = (review.rect("change-options"), review.rect("change-tree-toggle"), walk.rect("change-generate"));
        assert!(right(regenerate) <= options[0] - 4.0 + 0.5 && !inside(regenerate, options), "{size}: Regenerate is not where Diff options is: {regenerate:?} {options:?}");
        assert_eq!(regenerate[0], toggle[0], "{size}: it is in the slot before the last");
        assert_eq!(options[0] + options[2], right(walk.rect("change-subbar-slot")), "{size}: the last slot is left empty");
    }
}

#[test]
fn the_play_stage_fills_a_large_window_and_a_short_excerpt_leaves_no_empty_panel() {
    for size in ["1280x800", "1600x1000", "1920x1200"] {
        let t = scale_tree(WALK, size);
        // The scroller of the code ends at the panel's bottom; the last line of the excerpt must be within 96 pt of it.
        let rows = ["l3", "l4"].map(|k| t.rect(k));
        let scroller = rect_array(t.elements().iter().find(|e| e["key"] == "walk-code-0").expect("the code scroller"));
        let empty = bottom(scroller) - rows.iter().map(|r| bottom(*r)).fold(0.0, f64::max);
        assert!(empty <= 96.0, "{size}: the empty panel under a two-line excerpt is {empty} pt");
        let (strip, foot) = (t.rect("step-strip"), t.rect("change-footer"));
        assert!(strip[1] < foot[1], "{size}");
    }
}

#[test]
fn no_screen_has_two_primaries() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rundr")).arg("--list-scenes").env("RUNDR_HOME", scratch().join("home")).output().unwrap();
    let listed = String::from_utf8_lossy(&out.stdout).into_owned();
    let scenes: Vec<&str> = listed.split_whitespace().filter(|s| s.starts_with("change-") && *s != "change-git").collect();
    assert!(scenes.len() >= 50, "the scenes of the Changes view: {}", scenes.len());
    for scene in scenes {
        let t = scale_tree(scene, "1280x800");
        assert!(primaries(&t).len() <= 1, "{scene}: at most one primary on a screen: {:?}", primaries(&t));
    }
}

// ==== Layout round 3: the Play diagram, the viewed box's edge, the dialogs' height, the box's contrast ============================================

/// The nodes the Play stage draws (the elements `node-<id>` of the diagram, not what is in them), as rects.
fn drawn_nodes(t: &Tree) -> Vec<[f64; 4]> {
    t.elements().iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("node-")) && e["path"].as_str().is_some_and(|p| p.contains("/diagram/") && p.rsplit('/').next() == e["key"].as_str())).map(rect_array).collect()
}

/// The smallest rect that holds all of `rects`.
fn bounds(rects: &[[f64; 4]]) -> [f64; 4] {
    let lo = |a: usize| rects.iter().map(|r| r[a]).fold(f64::MAX, f64::min);
    let hi = |a: usize| rects.iter().map(|r| r[a] + r[a + 2]).fold(f64::MIN, f64::max);
    [lo(0), lo(1), hi(0) - lo(0), hi(1) - lo(1)]
}

#[test]
fn p14_a_small_diagram_is_drawn_up_to_one_and_six_tenths_and_centred_in_the_stage_and_a_step_is_framed_on_the_nodes_that_came_in() {
    // The commits scene's walkthrough has two nodes and its first step shows one: 104 x 48 as built, drawn 1.6 times, in the middle of the stage at every window size.
    for size in SCALE_SIZES {
        let mut s = Script::new();
        s.key("1");
        let t = s.tree_run("change-commits", &Run { size: Some(size), ..Run::default() });
        let (stage, nodes) = (t.rect("walk-stage"), drawn_nodes(&t));
        assert_eq!(nodes.len(), 1, "{size}: the first step shows one node");
        let b = bounds(&nodes);
        assert!((b[2] - 104.0 * 1.6).abs() <= 0.6 && (b[3] - 48.0 * 1.6).abs() <= 0.6, "{size}: the node is 1.6 times its built size: {b:?}");
        assert!(((b[0] + b[2] / 2.0) - (stage[0] + stage[2] / 2.0)).abs() <= 1.0, "{size}: centred across the stage: {b:?} in {stage:?}");
        assert!(((b[1] + b[3] / 2.0) - (stage[1] + stage[3] / 2.0)).abs() <= 1.0, "{size}: centred down the stage: {b:?} in {stage:?}");
    }
    // The walkthrough scene draws six nodes in all and shows three at its first step. At 1280 the whole of it is larger than the stage (it is drawn at 0.8 and scrolls); at
    // 1600 it fits, and what is shown is drawn at 1.6 times the size it is built at (1.6 / 0.8 = 2 times what 1280 draws) in the middle of the stage.
    let (small, big) = (scale_tree(WALK, "1280x800"), scale_tree(WALK, "1600x1000"));
    let natural = small.rect("node-parse")[2] / 0.8;
    assert!((big.rect("node-parse")[2] - natural * 1.6).abs() <= 0.6, "1600x1000: the node is 1.6 times its built size ({natural}): {:?}", big.rect("node-parse"));
    let (stage, shown) = (big.rect("walk-stage"), bounds(&drawn_nodes(&big)));
    assert!(((shown[0] + shown[2] / 2.0) - (stage[0] + stage[2] / 2.0)).abs() <= 1.0 && ((shown[1] + shown[3] / 2.0) - (stage[1] + stage[3] / 2.0)).abs() <= 1.0, "what is shown is in the middle of the stage: {shown:?} in {stage:?}");
    assert!(shown[0] >= stage[0] + 0.1 * stage[2] && right(shown) <= right(stage) - 0.1 * stage[2], "with a tenth of the stage clear on each side: {shown:?} in {stage:?}");
    // At the smaller windows the diagram is the stage's to scroll: what is shown is whole in the stage and clear of the narration.
    for size in ["1000x700", "1280x800"] {
        let t = scale_tree(WALK, size);
        let (stage, narration) = (t.rect("walk-stage"), t.rect("walk-narration"));
        for n in drawn_nodes(&t) {
            assert!(inside(n, stage) && bottom(n) <= narration[1], "{size}: the node {n:?} is in the stage {stage:?}, above the narration {narration:?}");
        }
    }
}

#[test]
fn the_viewed_box_ends_14_pt_inside_the_diff_whether_the_rail_or_the_tree_is_open_in_unified_and_split_at_every_size_and_the_counts_stay_on_the_hunk_rows() {
    let (mut with_tree, mut without_tree, mut rows) = (0, 0, 0);
    for scene in [REVIEW, NOTES, STEPS, SPLIT, TICKS] {
        for size in SCALE_SIZES {
            for (tree, split) in [(false, false), (true, false), (false, true), (true, true)] {
                let mut s = Script::new();
                if tree {
                    s.key(" ").key("t");
                }
                if split {
                    s.key(" ").key("v");
                }
                let t = s.tree_run(scene, &Run { size: Some(size), ..Run::default() });
                let (card, diff) = (t.rect("change-card"), t.rect("chg-diff"));
                let none_beside = (right(diff) - right(card)).abs() <= 0.5;
                for f in 0..8 {
                    let row = format!("f{f}");
                    if !t.has(&row) || !t.has_in(&row, "tick") {
                        continue;
                    }
                    let what = format!("{scene} at {size}, tree toggled {tree}, split toggled {split}, {row}");
                    let control = t.rect_in(&row, "control");
                    assert_eq!((control[2], control[3]), (16.0, 16.0), "{what}: a 16 pt box");
                    assert!((right(control) - (right(diff) - 14.0)).abs() <= 0.01, "{what}: the box ends 14 pt inside the diff ({}), at {}", right(diff), right(control));
                    if none_beside {
                        assert!((right(control) - (right(card) - 14.0)).abs() <= 0.01, "{what}: with nothing beside the diff the box ends 14 pt inside the card");
                    }
                    // Its counts end where the hunk rows' do.
                    if let Some(h) = (0..4).map(|h| format!("{row}.h{h}")).find(|h| t.has(h) && t.has_in(h, "delta")) {
                        assert_eq!(t.right_in(&row, "delta"), t.right_in(&h, "delta"), "{what}: the counts line up with {h}'s");
                        assert!((t.right_in(&row, "delta") - (right(diff) - 34.0)).abs() <= 0.01, "{what}: and end 34 pt from the diff's edge");
                    }
                    rows += 1;
                    if none_beside {
                        without_tree += 1;
                    } else {
                        with_tree += 1;
                    }
                }
            }
        }
    }
    assert!(rows >= 40 && with_tree > 0 && without_tree > 0, "file rows were measured with the tree open ({with_tree}) and with it hidden ({without_tree})");
}

/// WCAG contrast of two pixels.
fn contrast(a: &[u8], b: &[u8]) -> f64 {
    let luminance = |p: &[u8]| {
        let channel = |i: usize| {
            let c = f64::from(p[i]) / 255.0;
            if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(0) + 0.7152 * channel(1) + 0.0722 * channel(2)
    };
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn the_empty_viewed_box_has_an_edge_that_is_three_to_one_against_its_row_on_the_current_file_and_on_the_others_in_both_themes() {
    for theme in ["dark", "light"] {
        let dir = scratch();
        let (tree, shot) = (dir.join("tree.json"), dir.join("shot.png"));
        common::run_with(REVIEW, theme, &[&"--tree", &tree, &"--snap", &shot, &"--size", &"1280x800"], &[]);
        let tree = Tree(serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap());
        let (width, _, pixels) = common::read_png(&shot);
        let px = |x: f64, y: f64| {
            let at = ((y * 2.0) as usize * width as usize + (x * 2.0) as usize) * 4;
            pixels[at..at + 4].to_vec()
        };
        // The scene's cursor is on the first file: its row is washed, the second's is not.
        let mut measured = Vec::new();
        for (row, tinted) in [("f0", true), ("f1", false)] {
            let control = tree.rect_in(row, "control");
            let (edge, fill) = (px(control[0], control[1] + control[3] / 2.0), px(control[0] - 3.0, control[1] + control[3] / 2.0));
            let ratio = contrast(&edge, &fill);
            assert!(ratio >= 3.0, "{theme}, the {} row: the box's edge {edge:?} against the row's fill {fill:?} is {ratio:.2}:1", if tinted { "current" } else { "other" });
            measured.push(ratio);
        }
        assert_ne!(tree.0["elements"].as_array().unwrap().iter().find(|e| e["key"] == "f0").map(|e| e["fill"].clone()), tree.0["elements"].as_array().unwrap().iter().find(|e| e["key"] == "f1").map(|e| e["fill"].clone()), "{theme}: the current row is tinted");
        eprintln!("{theme}: the viewed box's edge is {:.2}:1 on the current row and {:.2}:1 on another", measured[0], measured[1]);
    }
}

/// What opens a dialog of the Changes view: its name, the scene, the keys, the dialog's key and the keys of the buttons in its footer.
type Opens = (&'static str, &'static str, Vec<Value>, &'static str, Vec<&'static str>);

/// The dialogs of the Changes view and what opens each.
fn dialogs_to_open() -> Vec<Opens> {
    let keys = |names: &[&str]| -> Vec<Value> { names.iter().enumerate().map(|(i, n)| json!({ "t": 0.4 + 0.05 * i as f64, "type": "key", "name": n })).collect() };
    vec![
        ("the summary", "change-summary-rich", Vec::new(), "change-summary-dialog", vec!["export"]),
        ("the notes list", NOTES, keys(&[" ", "n"]), "change-notes-dialog", vec!["export"]),
        ("the repository search", REVIEW, keys(&[" ", "g"]), "change-grep-dialog", Vec::new()),
        ("the instructions", "change-instructions", vec![json!({ "t": 0.4, "type": "secondary-click", "key": "space-sp1" }), json!({ "t": 1.0, "type": "tap", "key": "popup-item-instructions" })], "instructions-dialog", vec!["instructions-clear", "instructions-cancel", "instructions-save"]),
        ("the keys help", REVIEW, vec![json!({ "t": 0.4, "type": "key", "name": "/", "cmd": true, "shift": true })], "help-dialog", Vec::new()),
        ("the commit picker", "change-commits", keys(&[" ", "c"]), "change-commits-popover", Vec::new()),
    ]
}

#[test]
fn every_dialog_is_at_most_the_window_less_64_high_at_least_32_from_its_edge_with_its_footer_inside_it_at_three_window_sizes() {
    for size in ["1000x700", "900x600", "900x420"] {
        let (w, h) = size.split_once('x').map(|(w, h)| (w.parse::<f64>().unwrap(), h.parse::<f64>().unwrap())).unwrap();
        for (name, scene, events, key, buttons) in dialogs_to_open() {
            let mut s = Script::new();
            for e in events {
                s.push(e);
            }
            let t = s.tree_run(scene, &Run { size: Some(size), ..Run::default() });
            let what = format!("{name} at {size}");
            let d = t.rect(key);
            assert!(d[3] <= h - 64.0 + 0.01, "{what}: {} high in a window {h} high: at most {}", d[3], h - 64.0);
            assert!(d[1] >= 16.0 - 0.01 && h - bottom(d) >= 16.0 - 0.01 && d[0] >= 16.0 - 0.01 && w - right(d) >= 16.0 - 0.01, "{what}: the dialog {d:?} is at least 16 pt inside the window");
            if key != "change-commits-popover" {
                assert!(d[1] >= 32.0 - 0.01 && h - bottom(d) >= 32.0 - 0.01, "{what}: and 32 from the top and bottom: {d:?}");
            }
            for b in buttons {
                let r = t.rect(b);
                assert!(inside(r, d) && bottom(r) <= h - 16.0 && r[1] >= 16.0, "{what}: the footer's {b} {r:?} is inside the dialog {d:?} and the window");
            }
        }
    }
}

#[test]
fn a_dialog_with_no_list_of_its_own_scrolls_and_the_footer_stays_where_it_is() {
    // The keys help in a window too short for its list: the body scrolls under the pinned search and above the footer, the wheel moves it a few rows, and the
    // search and Close stay where they are (the search field has the keyboard, so the keys are its own).
    let at = |dy: Option<f64>| {
        let mut s = Script::new();
        s.push(json!({ "t": 0.4, "type": "key", "name": "/", "cmd": true, "shift": true }));
        if let Some(dy) = dy {
            s.push(json!({ "t": 0.8, "type": "wheel", "key": "dialog-body", "dy": dy }));
        }
        s.tree_run(REVIEW, &Run { size: Some("900x420"), at: Some(1.6), ..Run::default() })
    };
    let top = |t: &Tree| t.rect("help-h-everywhere")[1];
    let rest = at(None);
    let dialog = rest.rect("help-dialog");
    assert!(dialog[3] <= 420.0 - 64.0 + 0.5 && bottom(dialog) <= 420.0 - 16.0, "the dialog gave way to the window: {dialog:?}");
    let (search, close) = (rest.rect("help-search"), rest.rect("help-close"));
    assert!(search[1] >= dialog[1] && bottom(close) <= bottom(dialog), "the search and Close are in the dialog: {search:?} {close:?} {dialog:?}");
    let scrolled = at(Some(-240.0));
    assert!(top(&rest) - top(&scrolled) > 100.0, "the wheel scrolls the list: {} to {}", top(&rest), top(&scrolled));
    assert_eq!(rest.rect("help-search"), scrolled.rect("help-search"), "the search stays where it is");
    assert_eq!(rest.rect("help-close"), scrolled.rect("help-close"), "and so does the footer");
    assert!(scrolled.has("help-dialog") && scrolled.has_in("help-dialog", "close"), "the dialog is still open, with its close button");
    // The instructions dialog, where the field has the keyboard and the arrows are its caret's: a page key scrolls the body above the buttons.
    let instructions = |page: bool| {
        let mut s = Script::new();
        s.push(json!({ "t": 0.4, "type": "secondary-click", "key": "space-sp1" })).push(json!({ "t": 1.0, "type": "tap", "key": "popup-item-instructions" }));
        if page {
            s.push(json!({ "t": 1.5, "type": "key", "name": "PageDown" }));
        }
        s.tree_run("change-instructions", &Run { size: Some("900x300"), at: Some(1.8), ..Run::default() })
    };
    let (rest, paged) = (instructions(false), instructions(true));
    let (body, buttons) = (rest.rect("dialog-body"), rest.rect_in("instructions-dialog", "footer"));
    assert!(bottom(body) <= buttons[1] + 0.01 && body[3] < 250.0, "the body gave way to the window: {body:?} over the buttons {buttons:?}");
    assert!(rest.rect("instructions-repo")[1] - paged.rect("instructions-repo")[1] > 4.0, "a page key scrolls the body to its end: {} to {}", rest.rect("instructions-repo")[1], paged.rect("instructions-repo")[1]);
    assert_eq!(rest.rect_in("instructions-dialog", "footer"), paged.rect_in("instructions-dialog", "footer"), "and the buttons stay where they are");
}

#[test]
fn the_empty_state_s_footer_band_is_blank_with_no_rule_and_no_words() {
    for size in SCALE_SIZES {
        let t = scale_tree("change-empty", size);
        let band = t.rect("change-footer");
        assert_eq!(band[3], 28.0, "{size}: the band is there");
        assert_eq!(t.text_in("change-footer", "change-hint"), "", "{size}: and says nothing");
        let inside_band: Vec<&Value> = t.elements().iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("/change-footer/"))).collect();
        assert!(inside_band.iter().all(|e| e["key"] == "change-hint"), "{size}: nothing in the band but the empty hint: {:?}", inside_band.iter().map(|e| &e["key"]).collect::<Vec<_>>());
        assert!(t.elements().iter().all(|e| !(e["role"] != "text" && rect_array(e)[3] <= 1.0 && rect_array(e)[1] >= band[1] - 1.0 && rect_array(e)[1] <= band[1] + 1.0 && e["fill"] != "#00000000" && e["key"] != "change-footer" && rect_array(e)[2] > 100.0)), "{size}: no rule at the band's top");
    }
}

/// A `#rrggbbaa` fill as its three channels.
fn rgb(hex: &str) -> [u8; 3] {
    let n = |i: usize| u8::from_str_radix(&hex[1 + 2 * i..3 + 2 * i], 16).unwrap();
    [n(0), n(1), n(2)]
}

/// A run of `scene` in `theme` at `size` with `events`: its tree and the pixels it drew (`(scale, width, rgba)`).
fn drawn(scene: &str, theme: &str, size: &str, events: &[Value]) -> (Tree, f64, u32, Vec<u8>) {
    let dir = scratch();
    let (tree, shot, script) = (dir.join("tree.json"), dir.join("shot.png"), dir.join("events.json"));
    std::fs::write(&script, serde_json::to_string(events).unwrap()).unwrap();
    let w: f64 = size.split_once('x').unwrap().0.parse().unwrap();
    common::run_with(scene, theme, &[&"--tree", &tree, &"--snap", &shot, &"--script", &script, &"--size", &size, &"--at", &"2.6"], &[]);
    let (width, _, pixels) = common::read_png(&shot);
    (Tree(serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap()), f64::from(width) / w, width, pixels)
}

/// The four dialogs the classic view had on the kit, each as its scene and the keys that open it, the key of its dialog, and whether it is a Large preset (else Normal).
fn classic_dialogs() -> Vec<(&'static str, &'static str, Vec<Value>, &'static str, bool)> {
    let keys = |names: &[&str]| -> Vec<Value> { names.iter().enumerate().map(|(i, n)| json!({ "t": 0.4 + 0.05 * i as f64, "type": "key", "name": n })).collect() };
    vec![
        ("the notes list", NOTES, keys(&[" ", "n"]), "change-notes-dialog", true),
        ("the repository search", REVIEW, keys(&[" ", "g"]), "change-grep-dialog", true),
        ("the summary", "change-summary", Vec::new(), "change-summary-dialog", true),
        ("Which agent?", "change-ask-agents", Vec::new(), "change-ask-agents-dialog", false),
    ]
}

#[test]
fn the_notes_the_search_the_summary_and_which_agent_are_opencodes_presets_in_both_themes_at_two_window_sizes() {
    for theme in ["dark", "light"] {
        // The preset's own fills, from dialogs that were presets already: the keys help (Large) and the replace confirmation (Normal).
        let large = drawn("help", theme, "1280x800", &[]).0.with_key("help-dialog")[0]["fill"].as_str().unwrap().to_owned();
        let normal = drawn("change-replace-confirm", theme, "1280x800", &[]).0.with_key("confirm-dialog")[0]["fill"].as_str().unwrap().to_owned();
        assert_ne!(large, normal, "{theme}: a Large dialog is `bg_base` and a Normal one `layer1`");
        for size in ["1280x800", "1000x700"] {
            let (w, h) = size.split_once('x').map(|(w, h)| (w.parse::<f64>().unwrap(), h.parse::<f64>().unwrap())).unwrap();
            for (name, scene, events, key, is_large) in classic_dialogs() {
                let (t, scale, width, pixels) = drawn(scene, theme, size, &events);
                let what = format!("{name}, {theme}, {size}");
                let dialog = t.with_key(key);
                assert_eq!(dialog.len(), 1, "{what}: one dialog");
                let (d, e) = (rect_array(dialog[0]), dialog[0]);
                assert_eq!(d[2], (w - 32.0).min(if is_large { 680.0 } else { 480.0 }), "{what}: the preset's width");
                assert!(d[3] <= (h - 64.0).min(if is_large { 600.0 } else { 368.0 }) + 0.01, "{what}: at most the preset's height and the window less 64: {d:?}");
                assert!(d[1] >= 32.0 - 0.01 && h - bottom(d) >= 32.0 - 0.01, "{what}: 32 from the window's top and bottom: {d:?}");
                assert_eq!(e["radius"].as_f64(), Some(if is_large { 12.0 } else { 6.0 }), "{what}: 12 pt corners for a Large dialog, 6 for a Normal one");
                let fill = e["fill"].as_str().unwrap();
                assert_eq!(fill, if is_large { &large } else { &normal }, "{what}: `bg_base` for Large, `layer1` for Normal");
                // The title is the preset's: 15 / 530.
                let title = t.elements().iter().find(|e| e["key"] == "title" && e["path"].as_str().is_some_and(|p| p.contains(&format!("/{key}/header/title")))).unwrap_or_else(|| panic!("{what}: a title"));
                assert_eq!((title["textStyle"]["size"].as_f64(), title["textStyle"]["weight"].as_f64()), (Some(15.0), Some(530.0)), "{what}: the title is 15/530");
                // What is drawn is that fill: a point inside the dialog's padding, clear of every row.
                let at = (((d[1] + d[3] / 2.0) * scale) as usize * width as usize + ((d[0] + 6.0) * scale) as usize) * 4;
                assert_eq!(pixels[at..at + 3], rgb(fill), "{what}: the pixel inside the dialog is its fill");
                // One filled button per dialog, and it is the dialog's: `Export notes` of the summary and the notes list; the search and "Which agent?" have only ghosts.
                let filled: Vec<&str> = t.elements().iter().filter(|b| b["role"] == "button" && b["path"].as_str().is_some_and(|p| p.contains(&format!("/{key}/footer/")))).filter(|b| b["fill"].as_str().is_some_and(|f| !f.ends_with("00"))).filter_map(|b| b["key"].as_str()).collect();
                let expected: &[&str] = if key == "change-summary-dialog" || key == "change-notes-dialog" { &["export"] } else { &[] };
                assert_eq!(filled, expected, "{what}: the filled buttons of the footer");
            }
        }
    }
}

#[test]
fn the_notes_list_without_notes_and_the_search_that_finds_nothing_or_fails_are_in_the_same_preset() {
    let keys = |names: &[&str]| -> Vec<Value> { names.iter().enumerate().map(|(i, n)| json!({ "t": 0.4 + 0.05 * i as f64, "type": "key", "name": n })).collect() };
    // Notes: none written. The list says how to write one; there is no Export notes.
    let none = drawn(REVIEW, "dark", "1000x700", &keys(&[" ", "n"])).0;
    assert!(none.has("notes-empty") && !none.has("notes-list"), "no list of rows, only the sentence");
    assert!(none.has("change-notes-dialog") && !none.has("export") && none.has("notes-close"), "no note: nothing to export, and Close is there");
    let said: Vec<String> = none.elements().iter().filter(|e| e["role"] == "text" && e["path"].as_str().is_some_and(|p| p.contains("/notes-empty/"))).filter_map(|e| e["text"].as_str().map(str::to_owned)).collect();
    assert_eq!(said, ["No notes yet. Press c on a line to write one."]);
    // Search: a word that is in no file, and a regular expression that does not parse.
    let search = |typed: &str| {
        let mut s = keys(&[" ", "g"]);
        s.push(json!({ "t": 0.8, "type": "type", "text": typed }));
        s.push(json!({ "t": 1.2, "type": "key", "name": "Enter" }));
        drawn(REVIEW, "dark", "1000x700", &s).0
    };
    let nothing = search("zzzzqqqq");
    assert!(nothing.has("change-grep-dialog") && nothing.with_key("grep-row-0").is_empty(), "a search that finds nothing lists no rows");
    let failed = search("re:(");
    assert!(failed.has("change-grep-dialog") && failed.with_key("grep-row-0").is_empty(), "a failed search lists no rows");
    assert_ne!(nothing.text("grep-status-text"), failed.text("grep-status-text"), "and each says what happened in its own words");
    assert_ne!(failed.with_key("grep-status-text")[0]["color"], nothing.with_key("grep-status-text")[0]["color"], "a search that failed says so in the danger colour, not the muted one of an empty result");
}
