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

    /// Whether the titlebar's Changes button draws as the shown one: the view is in front.
    fn changes_active(&self) -> bool {
        let button = self.with_key("titlebar-changes");
        assert_eq!(button.len(), 1, "one Changes button in the titlebar");
        button[0]["itemSelected"] == true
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
        let found: Vec<&Value> = self.with_key(key).into_iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains(&format!("/{container}/")))).collect();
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

    /// `row N of M`, as the footer says: the cursor's row (from 1) and how many rows there are.
    fn rows(&self) -> (usize, usize) {
        let words = self.text("change-rows");
        let numbers: Vec<usize> = words.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        (numbers[0], numbers[1])
    }

    fn rect(&self, key: &str) -> [f64; 4] {
        let e = self.with_key(key)[0];
        let r = e["rect"].as_array().unwrap();
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
    }

    /// The rect (x, y, width, height) of the one element with `key` inside the row whose element is keyed `row`.
    fn rect_in(&self, row: &str, key: &str) -> [f64; 4] {
        let found: Vec<&Value> = self.with_key(key).into_iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains(&format!("/{row}/")))).collect();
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
        let found: Vec<&Value> = self.with_key(key).into_iter().filter(|e| key == row || e["path"].as_str().is_some_and(|p| p.contains(&format!("/{row}/")))).collect();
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
    assert_eq!(tree.text("change-position"), "file 1/4");
    // The hunk headers say what they are in, never the `@@` numbers; the lock file and the deleted file are folded.
    assert_eq!(tree.texts("title"), [PARSE_FIRST, PARSE_SECOND, FOLD_FIRST]);
    assert!(tree.texts("title").iter().all(|t| !t.contains("@@")));
    assert_eq!(tree.texts("bar-text"), ["6 unmodified lines", "21 unmodified lines", "26 unmodified lines"]);
    assert_eq!(tree.texts("folded"), ["folded", "folded"]);
    // The header: the change, its title, its commits, the coverage (nothing seen yet, the lock file and deletion left out).
    assert_eq!(tree.text("change-label"), "rundr feature/hunk-signatures");
    assert_eq!(tree.text("change-title"), "Name each hunk by the signature above it");
    assert_eq!(tree.text("change-commits"), "3 commits \u{b7} vs origin/main");
    assert_eq!(tree.text("change-coverage"), "0 of 10 lines seen \u{b7} 0 of 3 hunks");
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
    assert_eq!(after.texts("bar-text"), ["6 unmodified lines", "26 unmodified lines"]);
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
    assert_eq!(pressed.texts("bar-text"), ["6 unmodified lines", "1 unmodified line", "26 unmodified lines"]);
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
    assert_eq!(kept.text("change-position"), "file 1/4 \u{b7} hunk 1/5 \u{b7} line 10");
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
    assert!(!walk.has("change-footer"));
    let review = s.key("2").tree(REVIEW);
    assert!(!review.has("change-walkthrough"));
    assert_eq!(review.cursor(), "f0.h0", "the cursor is where it was");
    // The segmented control presses too.
    let mut p = Script::new();
    let pressed = p.tap("segment0").tree(REVIEW);
    assert!(pressed.has("change-walkthrough"));
    assert!(p.tap("segment1").tree(REVIEW).has("rows"));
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
fn the_changes_button_opens_the_tab_goes_back_to_the_real_tab_with_the_tab_still_there_and_returns_to_it() {
    let mut s = Script::new();
    // Closed: no tab, a quiet button. Pressing the button opens the selected space's view, in front of the panes, as a selected tab.
    let closed = s.key("q").tree(REVIEW);
    assert!(closed.has("main") && !closed.changes_active() && !closed.has_changes_tab());
    let opened = s.tap("titlebar-changes").tree(REVIEW);
    assert!(opened.has("change") && !opened.has("main"), "the press opens the view");
    assert!(opened.changes_active() && opened.changes_tab_selected(), "active while it is in front, and its tab is the selected one");
    assert_eq!(opened.strip(), ["tab1", "tab2", CHANGES_TAB]);
    assert_eq!(opened.with_key("space-sp1")[0]["itemSelected"], true, "of the selected space");
    // Pressed again it shows the real tab that was shown before, as a press on that tab does; the tab stays in the strip. There is no dot.
    s.key("j");
    let back_to_tabs = s.tap("titlebar-changes").tree(REVIEW);
    assert!(!back_to_tabs.has("change") && back_to_tabs.has("main"), "the panes are back");
    assert!(!back_to_tabs.changes_active() && back_to_tabs.has_changes_tab(), "the view is open behind: its tab is in the strip, the button has no active look");
    assert!(!back_to_tabs.has("changes-open"), "the button has no mark of an open view: the tab says it");
    assert_eq!(back_to_tabs.selected_tabs(), ["tab1"], "the tab that was shown before is shown again");
    // Another tab, then the button: the tab, selected, with the view where it was left.
    let other = s.primary("2").tree(REVIEW);
    assert!(!other.has("change") && other.has_changes_tab());
    assert_eq!(other.selected_tabs(), ["tab2"]);
    let again = s.tap("titlebar-changes").tree(REVIEW);
    assert!(again.has("change") && !again.has("main") && again.changes_active() && again.changes_tab_selected());
    assert_eq!(again.cursor(), "f0.g0", "the view comes back as it was left");
    // Pressing the tab does what the button does when the view is behind; a real tab leaves it.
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
fn the_titlebar_has_the_new_tab_button_and_the_changes_button_and_nothing_else_to_press() {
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
    assert_eq!(buttons, ["new-tab", "titlebar-changes"], "the controls of the titlebar");
    for gone in ["palette", "machines", "settings", "tools"] {
        assert!(!tree.has(gone), "{gone} is not in the titlebar any more");
    }
    // Its tooltip: the label, then the keycaps of `change.open`'s key (the key's label in this keymap is `Ctrl+Shift+D`, the Mac's `\u{2318}\u{21e7}R`).
    let help = tree.with_key("titlebar-changes")[0]["help"].as_str().unwrap().to_owned();
    let key = if cfg!(target_os = "macos") { "\u{2318} \u{21e7} R" } else { "Ctrl Shift D" };
    assert_eq!(help, format!("Changes {key}"));
    // Nothing to review on the empty window: no button.
    assert!(!Script::new().tree("empty").has("titlebar-changes"));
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
    assert!(!empty.has("change-footer"));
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
    let t = m.t;
    m.push(json!({ "t": t, "type": "menu-pick", "id": "change" }));
    let menu = m.tree(REVIEW);
    assert!(menu.has("change") && menu.changes_active(), "Open change in the space menu opens a view for that space");
    assert_eq!(menu.text_in("change-failed", "title"), "Can\u{2019}t read this change");
    assert_eq!(menu.with_key("space-sp2")[0]["itemSelected"], true, "and that space is the selected one");
    assert_eq!(menu.text_in("change-failed", "detail"), "/work/herdr-core is not a directory.", "with the reason, in the words of the load");
    // The keys help lists the view's single keys (the keymap's) and the sequences (the sequencer's).
    let mut h = Script::new();
    let t = h.t;
    h.push(json!({ "t": t, "type": "key", "name": "/", "cmd": true, "shift": true }));
    let help = h.tree(REVIEW);
    assert!(help.elements().iter().any(|e| e["text"] == "In the change view"), "the help has a section for the change view");
    assert!((0..11).all(|n| help.has(&format!("help-seq-{n}"))), "and a row for each of the sequences");
    let described: Vec<String> = help.elements().iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("help-seq-")) && e["role"] == "text").filter_map(|e| e["text"].as_str().map(str::to_owned)).collect();
    assert!(described.iter().any(|t| t == "Go to the top") && described.iter().any(|t| t == "Next hunk"), "{described:?}");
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
    assert_eq!(second.texts("old"), ["src/review/collapse.rs"]);
    assert_eq!(second.texts("status").iter().filter(|t| *t == "Renamed").count(), 1);
    assert_eq!(second.rect_in("f1", "path")[0], second.rect_in("f1", "new")[0]);
    // A plain file has its directory and its name in two pieces, the name after the directory.
    let (dir, base) = (first.rect_in("f0", "dir"), first.rect_in("f0", "name"));
    assert_eq!(dir[0] + dir[2], base[0]);
}

// ---- reading: coverage, its saving, the rail of steps, the sidebar's chip -----------------------------------------------

/// A window short enough that the first screen holds the first hunk's changed lines and nothing of the second.
const SMALL: &str = "1000x320";
/// The same with the rail's strip above the diff: the first screen holds the same two changed lines.
const SMALL_STEPS: &str = "1000x360";
const STEPS: &str = "change-steps";
const STEPS_SEEN: &str = "change-steps-seen";

impl Tree {
    /// The keys of the rows whose changed lines carry the thin "seen" mark in the gutter.
    fn seen_rows(&self) -> Vec<String> {
        let mut rows: Vec<String> = self.with_key("seen").iter().filter_map(|e| e["path"].as_str()).filter_map(|p| p.split('/').rev().nth(3)).map(str::to_owned).collect();
        rows.sort();
        rows
    }

    /// The header's figure: `N of M lines seen · H of K hunks`.
    fn figure(&self) -> String {
        self.text("change-coverage")
    }

    /// The text of the chip on `space`'s sidebar row (`seen/total`).
    fn chip(&self, space: &str) -> String {
        let chip = format!("/change-chip-{space}/");
        let found: Vec<&Value> = self.elements().iter().filter(|e| e["role"] == "text" && e["path"].as_str().is_some_and(|p| p.contains(&chip))).collect();
        assert_eq!(found.len(), 1, "the chip of {space}: {} texts", found.len());
        found[0]["text"].as_str().unwrap().to_owned()
    }

    /// Whether the row keyed `row` holds an element keyed `key`.
    fn has_in(&self, row: &str, key: &str) -> bool {
        self.with_key(key).iter().any(|e| e["path"].as_str().is_some_and(|p| p.contains(&format!("/{row}/"))))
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
    assert_eq!(read.figure(), "2 of 10 lines seen \u{b7} 0 of 3 hunks");
    assert_eq!(read.chip("sp1"), "2/10");
    // Just short of the dwell nothing is.
    let early = s.tree_run(REVIEW, &Run { size: Some(SMALL), at: Some(t + 0.5), ..Run::default() });
    assert_eq!(early.seen_rows(), Vec::<String>::new());
    assert_eq!(early.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks");
    // No key since the view was opened: waiting marks nothing.
    let idle = Script::new().wait(4.0).tree_run(REVIEW, &Run { size: Some(SMALL), ..Run::default() });
    assert_eq!(idle.seen_rows(), Vec::<String>::new());
    assert_eq!(idle.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks");
    // A key the view does not use (Tab) is not one that starts it.
    let tab = Script::new().key("Tab").wait(3.0).tree_run(REVIEW, &Run { size: Some(SMALL), ..Run::default() });
    assert_eq!(tab.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks");
}

#[test]
fn a_jump_that_takes_the_lines_out_of_view_before_the_dwell_marks_nothing() {
    let mut s = Script::new();
    let t = s.t;
    s.key("j").shifted("G");
    // G came 0.4 s after the first key: the first hunk's lines had 0.2 s of their 0.6 s.
    let landed = s.tree_run(REVIEW, &Run { size: Some(SMALL), at: Some(t + 0.7), ..Run::default() });
    assert_eq!(landed.cursor(), "f3");
    assert_eq!(landed.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks");
    // Later, what stayed in view at the end is seen (the last screen: the second file's three changed lines), and what
    // left early still is not.
    let later = s.tree_run(REVIEW, &Run { size: Some(SMALL), at: Some(t + 2.5), ..Run::default() });
    assert_eq!(later.seen_rows(), ["f1.h0.l3", "f1.h0.l4", "f1.h0.l5"]);
    assert_eq!(later.figure(), "3 of 10 lines seen \u{b7} 1 of 3 hunks");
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
    assert_eq!((first.figure().as_str(), first.chip("sp1").as_str()), ("2 of 10 lines seen \u{b7} 0 of 3 hunks", "2/10"));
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
    assert_eq!((again.figure(), again.chip("sp1")), (first.figure(), first.chip("sp1")));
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
    assert_eq!(one.figure(), "4 of 10 lines seen \u{b7} 1 of 3 hunks");
    assert_eq!(one.text_in("f0.h0", "figure"), "4/4");
    assert!(one.with_key("read").iter().any(|e| e["path"].as_str().is_some_and(|p| p.contains("/f0.h0/"))), "a check on the read hunk's header");
    assert_eq!(one.text_in("f0.h1", "figure"), "0/3");
    assert_eq!(one.seen_rows(), ["f0.h0.l3", "f0.h0.l4", "f0.h0.l7", "f0.h0.l8"]);
    // `m` again takes the mark off.
    let off = s.key("m").tree_run(REVIEW, &NO_DWELL);
    assert_eq!(off.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks");
    // `M` marks both hunks of the file, from a line of either.
    let all = s.shifted("M").tree_run(REVIEW, &NO_DWELL);
    assert_eq!(all.figure(), "7 of 10 lines seen \u{b7} 2 of 3 hunks");
    assert_eq!(all.chip("sp1"), "7/10");
    assert_eq!(all.rect_in("f0", "fill")[2], 48.0, "the file's bar is full");
    // The lock file: `]` twice reaches its header, Enter opens it, and the cursor goes to its hunk; neither key counts it.
    let mut l = Script::new();
    l.key("]").key("]").key("Enter").key("j").key("j").key("m");
    let lock = l.tree_run(REVIEW, &NO_DWELL);
    assert_eq!(lock.cursor(), "f2.h0");
    assert_eq!(lock.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks", "unchanged");
    assert!(lock.says("Cargo.lock is not counted toward coverage"), "and it says why");
    assert!(!lock.has("figure") || lock.with_key("figure").iter().all(|e| !e["path"].as_str().unwrap().contains("/f2.h0/")), "no figure on a hunk that is not counted");
    assert_eq!(lock.text_in("f2", "not-counted"), "not counted", "the lock file's row says so, where the bar would be");
    let upper = l.shifted("M").tree_run(REVIEW, &NO_DWELL);
    assert_eq!(upper.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks", "M on it neither");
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
    let plain = Script::new().tree(REVIEW);
    assert!(!plain.has("rail") && !plain.has("step-strip") && !plain.has("step-0"));
    let with = Script::new().tree(STEPS);
    assert!(with.has("rail") && with.has("step-strip"));
    let (plain_diff, with_diff) = (plain.rect("chg-diff"), with.rect("chg-diff"));
    let rail = with.rect("rail");
    assert!((rail[2] - 280.0).abs() < 0.001, "the rail is 280 wide: {rail:?}");
    assert!((plain_diff[2] - with_diff[2] - rail[2]).abs() < 0.001, "the diff gives the rail its width and no more: {plain_diff:?} {with_diff:?}");
    assert_eq!(with.rect("rows")[0], with_diff[0], "and the rows start at the diff's left edge");
    // Pressing the mode switch away and back keeps it either way.
    assert!(Script::new().key("1").key("2").tree(STEPS).has("rail"));
    // Walkthrough mode is the player now: the same rail, over a stage and no diff.
    let player = Script::new().key("1").tree(STEPS);
    assert!(player.has("rail") && player.has("walk-stage") && !player.has("chg-diff"), "the player has Review's rail and no diff");
}

#[test]
fn the_rail_lists_each_step_with_its_number_title_and_file_and_the_strip_names_the_step_that_owns_the_cursor() {
    let tree = Script::new().tree(STEPS);
    assert_eq!(tree.texts("number"), ["1", "2", "3"]);
    let titles: Vec<String> = ["step-0", "step-1", "step-2"].iter().map(|k| tree.with_key(k)[0]["label"].as_str().unwrap().to_owned()).collect();
    assert_eq!(titles, ["Step 1: Keep the section git finds, parse.rs, not read yet", "Step 2: Carry it in the header, parse.rs, not read yet", "Step 3: Read the surroundings, fold.rs, context only"]);
    assert!(tree.says("Keep the section git finds") && tree.says("parse.rs") && tree.says("fold.rs"));
    // The file's header belongs to no step: the strip is blank (and keeps its height).
    assert!(!tree.has("step-count"));
    let strip = tree.rect("step-strip");
    // On the first hunk's header: the first step on it. On line 7 of the hunk (row 10): the second.
    let mut s = Script::new();
    s.key("j").key("j");
    let header = s.tree(STEPS);
    assert_eq!((header.text("step-count").as_str(), header.text("step-title").as_str()), ("Step 1 of 3", "Keep the section git finds"));
    assert_eq!(header.rect("step-strip")[3], strip[3], "the strip does not change height as steps come and go");
    let mut t = Script::new();
    for _ in 0..10 {
        t.key("j");
    }
    let second = t.tree(STEPS);
    assert_eq!(second.cursor(), "f0.h0.l7");
    assert_eq!((second.text("step-count").as_str(), second.text("step-title").as_str()), ("Step 2 of 3", "Carry it in the header"));
    // The second hunk of parse.rs has no step.
    let mut u = Script::new();
    u.quickly("]", "c").quickly("]", "c");
    let none = u.tree(STEPS);
    assert_eq!(none.cursor(), "f0.h1");
    assert!(!none.has("step-count") && !none.has("step-title"));
}

#[test]
fn a_step_is_checked_only_after_the_dwell_on_its_hunk_and_a_context_only_step_is_a_dash_until_its_hunk_is_marked() {
    // Nothing is checked at first; the third step (unchanged lines) has the dash and its tooltip.
    let first = Script::new().tree_run(STEPS, &Run { size: Some(SMALL_STEPS), ..Run::default() });
    assert_eq!((0..3).map(|n| box_of(&first, n)).collect::<Vec<_>>(), ["open", "open", "context"]);
    assert_eq!(first.with_key("context")[0]["help"], "context only");
    // A key, then the dwell on the screen that holds the first step's two changed lines (and not the second step's).
    let mut s = Script::new();
    let t = s.t;
    s.key("j");
    let before = s.tree_run(STEPS, &Run { size: Some(SMALL_STEPS), at: Some(t + 0.5), ..Run::default() });
    assert_eq!((0..3).map(|n| box_of(&before, n)).collect::<Vec<_>>(), ["open", "open", "context"], "not before the dwell");
    let after = s.tree_run(STEPS, &Run { size: Some(SMALL_STEPS), at: Some(t + READ_BY), ..Run::default() });
    assert_eq!((0..3).map(|n| box_of(&after, n)).collect::<Vec<_>>(), ["done", "open", "context"], "the first step's lines were seen, the second's were not on screen");
    // `m` on the fold.rs hunk checks the context-only step (nothing of it could be seen), and `m` again puts the dash back.
    let mut m = Script::new();
    m.key("]").key("j").key("j").key("m");
    let marked = m.tree_run(STEPS, &NO_DWELL);
    assert_eq!(marked.cursor(), "f1.h0");
    assert_eq!((0..3).map(|n| box_of(&marked, n)).collect::<Vec<_>>(), ["open", "open", "done"]);
    assert_eq!(marked.figure(), "3 of 10 lines seen \u{b7} 1 of 3 hunks");
    let unmarked = m.key("m").tree_run(STEPS, &NO_DWELL);
    assert_eq!(box_of(&unmarked, 2), "context");
}

#[test]
fn space_s_moves_the_keys_to_the_rail_where_j_k_and_enter_work_and_a_press_on_a_step_moves_the_cursor() {
    // `space s`: j goes down the rail, not the diff; the rail's cursor is drawn on its row.
    let mut s = Script::new();
    s.key(" ").key("s");
    let on_rail = s.tree_run(STEPS, &NO_DWELL);
    assert!(on_rail.has("rail-cursor"));
    assert_eq!(on_rail.cursor(), "f0", "the diff's cursor has not moved");
    s.key("j").key("j");
    let down = s.tree_run(STEPS, &NO_DWELL);
    assert_eq!(down.cursor(), "f0", "j moved the rail's cursor");
    assert!(down.rect_in("step-2", "rail-cursor")[3] > 0.0);
    // Enter on the third step (in fold.rs, folded first) puts the cursor on its first excerpt line and gives the keys back.
    let enter = s.key("Enter").tree_run(STEPS, &NO_DWELL);
    assert_eq!(enter.cursor(), "f1.h0.l0");
    assert!(!enter.has("rail-cursor"), "the diff has the keys again");
    assert_eq!((enter.text("step-count").as_str(), enter.text("step-title").as_str()), ("Step 3 of 3", "Read the surroundings"));
    // And space s again moves them back, Escape too.
    let back = s.key(" ").key("s").key("Escape").tree_run(STEPS, &NO_DWELL);
    assert!(!back.has("rail-cursor"));
    assert!(back.has("change"), "Escape in the rail gives the keys back; it does not close the view");
    // k goes up the rail; Enter on the first step goes to line 3, the first of its excerpt.
    let mut k = Script::new();
    k.key(" ").key("s").key("j").key("k").key("Enter");
    assert_eq!(k.tree_run(STEPS, &NO_DWELL).cursor(), "f0.h0.l3");
    // A press on a step does the same.
    let pressed = Script::new().tap("step-1").tree_run(STEPS, &NO_DWELL);
    assert_eq!(pressed.cursor(), "f0.h0.l7");
    // With no rail `space s` does nothing.
    assert!(!Script::new().key(" ").key("s").tree(REVIEW).has("rail-cursor"));
}

#[test]
fn a_step_in_a_folded_file_opens_it_when_the_cursor_goes_to_it() {
    let mut s = Script::new();
    s.key("]").key("Enter");
    let folded = s.tree_run(STEPS, &NO_DWELL);
    assert_eq!(folded.cursor(), "f1", "fold.rs folded: its header only");
    assert!(!folded.has("f1.h0"));
    let shown = s.tap("step-2").tree_run(STEPS, &NO_DWELL);
    assert_eq!(shown.cursor(), "f1.h0.l0");
    assert!(shown.has("f1.h0"), "and its hunk is open");
}

#[test]
fn pressing_a_chip_in_the_sidebar_opens_that_space_s_view_and_pressing_its_row_only_selects_the_space() {
    let tree = Script::new().tree(STEPS_SEEN);
    // The chip is at the trailing edge of the row, after the commits ahead, and says what it is.
    assert_eq!(tree.chip("sp2"), "12/40");
    assert_eq!(tree.with_key("change-chip-sp2")[0]["help"], "Open change \u{b7} 12 of 40 lines seen");
    assert_eq!(tree.chip("sp1"), "5/10");
    let (row, tail, chip, ahead) = (tree.rect("space-sp1"), tree.rect("tail-sp1"), tree.rect("change-chip-sp1"), tree.rect("ahead"));
    assert!(chip[0] >= ahead[0] + ahead[2], "after the ahead count: {chip:?} {ahead:?}");
    assert!(chip[0] + chip[2] <= row[0] + row[2] && tail[0] + tail[2] <= row[0] + row[2], "inside the row");
    // The row's words (the repository and branch) do not fit beside the figure in a sidebar this wide: they are gone, not a bare "…".
    let words: Vec<String> = tree.elements().iter().filter(|e| e["role"] == "text" && e["path"].as_str().is_some_and(|p| p.contains("/tail-sp1/"))).filter_map(|e| e["text"].as_str().map(str::to_owned)).collect();
    assert_eq!(words, ["\u{2191}3", "5/10"], "the counts and the chip, nothing cut: {words:?}");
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
    assert!(help.says("change.mark hunk") && help.says("change.mark file"), "m and M are in the change section");
    let described: Vec<String> = help.elements().iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("help-seq-")) && e["role"] == "text").filter_map(|e| e["text"].as_str().map(str::to_owned)).collect();
    assert!(described.iter().any(|t| t.contains("chunk of them, up")) && described.iter().any(|t| t.contains("chunk of them, down")), "{described:?}");
}

#[test]
fn the_keys_help_lists_the_note_the_selection_and_the_file_keys_and_the_space_sequences() {
    let mut h = Script::new();
    let t = h.t;
    h.push(json!({ "t": t, "type": "key", "name": "/", "cmd": true, "shift": true }));
    let help = h.tree(REVIEW);
    for command in ["change.note line", "change.note hunk", "change.note edit", "change.select start", "change.files", "change.back"] {
        assert!(help.says(command), "{command} is bound in the change section");
    }
    let described: Vec<String> = help.elements().iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("help-seq-")) && e["role"] == "text").filter_map(|e| e["text"].as_str().map(str::to_owned)).collect();
    for part in ["List the notes", "Jump to any file", "Search the whole repository", "closing summary", "Delete the note"] {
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
fn a_bar_reads_its_unmodified_lines_and_their_range_and_has_three_buttons_each_with_a_tooltip() {
    let tree = Script::new().tree(REVIEW);
    assert_eq!(tree.texts("bar-text"), ["6 unmodified lines", "21 unmodified lines", "26 unmodified lines"]);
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
    assert_eq!((one.texts("bar-text"), one.texts("bar-range")), (["6 unmodified lines", "1 unmodified line", "26 unmodified lines"].map(str::to_owned).to_vec(), ["1\u{2013}6", "37", "1\u{2013}26"].map(str::to_owned).to_vec()));
    assert_eq!(one.cursor(), "f0.g1", "the cursor is on the bar that was pressed");
    // Down again: the last line opens too and the bar is gone.
    let two = s.tap(&button("f0.g1", "down")).tree(REVIEW);
    assert_eq!(two.rows().1, rows + 21 - 1);
    assert_eq!(two.texts("bar-text"), ["6 unmodified lines", "26 unmodified lines"]);
    // Up on the 26 lines above fold.rs's hunk (the third bar, below the second file's header): twenty, then the six left.
    let mut u = Script::new();
    u.key("]").wait(0.8).tap(&button("f1.g0", "up"));
    let up = u.tree(REVIEW);
    // (Reading the file's text shows how many lines follow its hunk: nine, a bar of their own, one row more.)
    assert_eq!(up.rows().1, rows + 20 + 1);
    assert_eq!((up.texts("bar-text")[2].as_str(), up.texts("bar-range")[2].as_str()), ("6 unmodified lines", "1\u{2013}6"));
    let last = u.wait(0.4).tap(&button("f1.g0", "up")).tree(REVIEW);
    assert_eq!(last.rows().1, rows + 26 - 1 + 1);
    assert_eq!(last.texts("bar-text"), ["6 unmodified lines", "21 unmodified lines", "9 unmodified lines"]);
    // All of it: column A's button.
    let all = Script::new().tap(&button("f0.g1", "slot")).tree(REVIEW);
    assert_eq!(all.rows().1, rows + 21 - 1);
    assert_eq!(all.texts("bar-text"), ["6 unmodified lines", "26 unmodified lines"]);
    // The first file's last range, after its last hunk, has no hunk below: the file's own text shows none is left (it ends
    // there), and the second file's, once opened, has nine lines after its hunk with only a down button.
    let mut f = Script::new();
    f.key("]").wait(0.8).tap(&button("f1.g0", "slot"));
    let opened = f.tree(REVIEW);
    let after = opened.texts("bar-text");
    assert_eq!(after.last().map(String::as_str), Some("9 unmodified lines"));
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
    assert_eq!(saved.text_in("f0.h0.n0", "place"), "2 lines");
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
    let tree = Script::new().tree(NOTES);
    assert_eq!(tree.text_in("f0", "notes-count"), "2", "parse.rs has both notes");
    assert!(!tree.with_key("notes-count").iter().any(|e| e["path"].as_str().is_some_and(|p| p.contains("/f1/"))), "fold.rs has none");
    let label = |n: usize| tree.with_key(&format!("step-{n}"))[0]["label"].as_str().unwrap().to_owned();
    assert_eq!(label(0), "Step 1: Keep the section git finds, parse.rs, read, 1 note", "the first step's lines hold the first note");
    assert_eq!(label(1), "Step 2: Carry it in the header, parse.rs, read", "the second step's lines hold none");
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
    assert_eq!(w.tree(REVIEW).figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks");
    // ... where the diff, the same wait, does move it.
    let mut d = Script::new();
    d.key("j").wait(2.0);
    assert_ne!(d.tree(REVIEW).figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks");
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
        ("Hunk reviewed".to_owned(), "Hunk only scrolled past".into(), "Hunk pending".into()),
        "one hunk in each tile: the words are singular"
    );
    assert_eq!(summary.text("summary-lines"), "5 of 10 changed lines seen \u{b7} 2 notes");
    assert_eq!(
        summary.texts_in("/summary-list/", "title"),
        ["pub fn read_header(text: &str) -> Option<Header> {", "pub fn read_line(raw: &str) -> Option<Line> {", "pub fn label(file: &File, hidden: usize) -> String {"],
        "reviewed, only scrolled past, pending"
    );
    assert_eq!(summary.text_in("export", "label"), "Export notes");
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
    assert_eq!(all.text("change-offer-text"), "Every hunk is read.");
    assert_eq!(all.text_in("change-offer", "label"), "Closing summary");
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
    let tree = Script::new().tree(WALK);
    assert_eq!(tree.text("step-count"), "Step 1 of 3");
    assert_eq!(tree.text("step-title"), "Keep the section git finds");
    assert_eq!(tree.text("walk-position"), "Step 1 of 3 \u{b7} 1x \u{b7} paused");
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
    // Every icon button has a tooltip with its key.
    for (key, words) in [("walk-prev", "Previous step"), ("walk-play", "Play"), ("walk-next", "Next step")] {
        let help = tree.with_key(key)[0]["help"].as_str().unwrap_or_default().to_owned();
        assert!(help.contains(words), "{key}: {help:?}");
    }
    assert_eq!(tree.with_key("walk-play")[0]["help"], "Play Space", "the key is in the tooltip with its label");
    assert!(tree.has("walk-open") && tree.has("walk-speed"));
    assert_eq!(tree.text("change-hint").split(" \u{b7} ").count(), 8, "the footer names the keys");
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
    play.key(" ");
    let mut seen_words = Vec::new();
    for word in [3, 12] {
        let at = mid(word);
        let tree = play.tree_run(WALK, &Run { at: Some(t0 + at), ..SLOW });
        let (lit, of) = tree.word();
        assert_eq!(of, 35);
        assert_eq!(lit, word_at(&starts, total, at), "{at:.2} s in: the schedule's word");
        assert_eq!(tree.text("walk-position"), "Step 1 of 3 \u{b7} 1x \u{b7} playing");
        seen_words.push(lit);
    }
    assert!(seen_words[1] > seen_words[0], "the lit word moved on: {seen_words:?}");
    // Paused at 12 s in: whatever time it is later, it is the same word.
    let pause = mid(12);
    let mut paused = Script::new();
    paused.key(" ");
    paused.t = t0 + pause;
    paused.key(" ");
    let held = word_at(&starts, total, pause);
    for later in [pause + 0.5, pause + 6.0] {
        let tree = paused.tree_run(WALK, &Run { at: Some(t0 + later), ..SLOW });
        assert_eq!(tree.word().0, held, "paused at {pause:.2} s, looked at {later:.2} s");
        assert_eq!(tree.text("walk-position"), "Step 1 of 3 \u{b7} 1x \u{b7} paused");
    }
}

#[test]
fn an_edge_draws_in_along_the_narration_and_a_node_is_absent_dim_or_lit_by_the_step() {
    let text = first_narration();
    let (_, total) = spoken(&text, 60.0);
    let mut play = Script::new();
    let t0 = play.t;
    play.key(" ");
    // The first edge draws between 15% of the narration and 0.9 s after: half drawn is 0.875 of the line with the ease.
    let start = 0.15 * total;
    let before = play.tree_run(WALK, &Run { at: Some(t0 + start - 0.5), ..SLOW });
    assert_eq!(before.edge(0), Some((0.0, true)), "not started");
    assert_eq!(before.edge(1), Some((0.0, true)));
    let half = play.tree_run(WALK, &Run { at: Some(t0 + start + 0.45), ..SLOW });
    let (drawn, active) = half.edge(0).unwrap();
    assert!(active && (drawn - 0.875).abs() < 0.07, "edge 0 half way along its window: {drawn}");
    assert_eq!(half.edge(1), Some((0.0, true)), "the second edge waits for the first");
    // Its label comes in over the second half.
    assert!(half.has("edge-label-0"));
    let after = play.tree_run(WALK, &Run { at: Some(t0 + total * 0.9), ..SLOW });
    assert_eq!([after.edge(0), after.edge(1)], [Some((1.0, true)), Some((1.0, true))], "both drawn by 85% of the narration");
    // The nodes: this step's focus lit, the rest of what it introduced dim, later ones absent.
    assert_eq!([half.node("patch"), half.node("read_header"), half.node("parse")], [Some("lit".into()), Some("lit".into()), Some("dim".into())]);
    assert!(half.node("header").is_none() && half.node("viewer").is_none());
    // Step 2 by hand: the node it focuses comes in, the first step's go dim, and the first step's edges are hairlines.
    let mut next = Script::new();
    next.key("l");
    let second = next.tree(WALK);
    assert_eq!(second.node("header"), Some("lit".into()));
    assert_eq!([second.node("patch"), second.node("read_header"), second.node("parse")], [Some("dim".into()), Some("dim".into()), Some("dim".into())]);
    assert!(second.node("label").is_none());
    assert_eq!(second.edge(0), Some((1.0, false)), "an earlier step's edge stays, whole, not this step's");
    assert_eq!(second.edge(2), Some((1.0, true)), "read_header to header: this step's");
    // Step 3: earlier nodes dim, its own lit.
    let mut third = Script::new();
    third.key("l").key("l");
    let last = third.tree(WALK);
    assert_eq!([last.node("label"), last.node("viewer"), last.node("header"), last.node("patch")], [Some("lit".into()), Some("lit".into()), Some("dim".into()), Some("dim".into())]);
}

#[test]
fn a_step_arrived_at_by_hand_is_seen_after_the_dwell_and_checked_in_the_rail_and_playing_into_the_next_one_changes_nothing() {
    let dwell = Run { step_ms: Some("400"), dwell_ms: Some("600000"), ..Default::default() };
    let mut by_hand = Script::new();
    by_hand.key("l");
    let t = by_hand.t;
    let early = by_hand.tree_run(WALK, &Run { at: Some(t - 0.3 + 0.2), ..dwell });
    assert_eq!(early.text("change-coverage"), "0 of 10 lines seen \u{b7} 0 of 3 hunks");
    assert!(!early.checked(1));
    let late = by_hand.tree_run(WALK, &Run { at: Some(t + 0.6), ..dwell });
    assert_eq!(late.text("change-coverage"), "2 of 10 lines seen \u{b7} 0 of 3 hunks", "the two changed lines of the step's excerpt");
    assert!(late.checked(1) && !late.checked(0) && !late.checked(2), "the rail's check, live, on that step only");
    // The same lines in Review: seen marks on the two lines.
    by_hand.wait(0.8).key("2");
    let review = by_hand.tree_run(WALK, &Run { at: Some(by_hand.t + 0.4), ..dwell });
    assert_eq!(review.with_key("seen").len(), 2);
    // Play on the first step; it is over (at 12000 words a minute) in about 0.8 s and the second step arrives by itself. Paused there
    // for four seconds, longer than the dwell: nothing counts, not the first step (left before the dwell) and not the second.
    let by_clock = Run { wpm: Some("12000"), step_ms: Some("1300"), ..Default::default() };
    let mut auto = Script::new();
    let t0 = auto.t;
    auto.key(" ");
    auto.t = t0 + 1.1;
    auto.key(" ");
    let tree = auto.tree_run(WALK, &Run { at: Some(t0 + 5.0), ..by_clock });
    assert_eq!(tree.text("walk-position"), "Step 2 of 3 \u{b7} 1x \u{b7} paused", "it moved on by itself");
    assert_eq!(tree.text("change-coverage"), "0 of 10 lines seen \u{b7} 0 of 3 hunks");
    assert!(!tree.checked(0) && !tree.checked(1));
}

#[test]
fn the_player_plays_on_by_itself_and_stops_at_the_end_of_the_last_step() {
    let mut play = Script::new();
    let t0 = play.t;
    play.key(" ");
    let end = play.tree_run(WALK, &Run { at: Some(t0 + 8.0), wpm: Some("12000"), ..Default::default() });
    assert_eq!(end.text("walk-position"), "Step 3 of 3 \u{b7} 1x \u{b7} paused", "stopped at the end of the last step");
    assert_eq!(end.word(), (end.word().1 as i64, end.word().1), "every word of it spoken");
    assert_eq!(end.text("change-coverage"), "0 of 10 lines seen \u{b7} 0 of 3 hunks");
}

#[test]
fn enter_opens_the_step_in_review_on_its_first_line_and_w_comes_back_to_the_same_step() {
    let mut s = Script::new();
    s.key("l").key("Enter");
    let review = s.tree(WALK);
    assert_eq!(review.cursor(), "f0.h0.l7", "the first line of step 2's excerpt");
    assert_eq!(review.text("step-count"), "Step 2 of 3", "Review's strip is the player's step");
    assert!(review.has("rows") && !review.has("walk-stage"));
    s.key("w");
    let back = s.tree(WALK);
    assert_eq!(back.text("walk-position"), "Step 2 of 3 \u{b7} 1x \u{b7} paused");
    assert!(back.has("walk-stage") && !back.has("rows"));
    // o does the same as Enter, from the other step.
    let mut o = Script::new();
    o.key("o");
    assert_eq!(o.tree(WALK).cursor(), "f0.h0.l3");
    // The cursor moved to the third step's hunk in Review: w goes to that step.
    o.quickly("]", "c").quickly("]", "c");
    o.key("w");
    let third = o.tree(WALK);
    assert!(third.text("walk-position").starts_with("Step 3 of 3"), "{}", third.text("walk-position"));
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
    review.key("l").key("o");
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
    assert_eq!(with_text(&tree, "Replace walkthrough?").len(), 1, "the dialog is titled as the plan says");
    assert!(says(&tree, "replaced only if the new one passes its checks"));
    assert_eq!(with_text(&tree, "Replace walkthrough").len(), 1, "one button named for the action");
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
fn the_stale_scene_says_newer_commits_are_available_and_offers_refresh() {
    let tree = Script::new().tree("change-stale");
    assert_eq!(tree.text("change-newer-text"), "Newer commits available");
    assert_eq!(tree.text("change-newer-count"), "4 commits now");
    assert!(tree.has("change-refresh"));
    // Nothing refreshes by itself: the view is still on the range it pinned (its header says 3 commits).
    assert_eq!(tree.text("change-commits"), "3 commits \u{b7} vs origin/main");
}

#[test]
fn the_chip_scene_has_the_quiet_review_and_the_figure_and_pressing_a_chip_opens_that_space_s_view() {
    let tree = Script::new().tree("change-chips");
    // The chip's own words: the text inside its element.
    let words = |id: &str| -> Vec<String> { tree.elements().iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains(&format!("/change-chip-{id}/")))).filter_map(|e| e["text"].as_str().map(str::to_owned)).collect() };
    assert_eq!(words("sp1"), ["Review"]);
    assert_eq!(words("sp2"), ["12/40"]);
    assert_eq!(tree.with_key("change-chip-sp1")[0]["label"], "Open change");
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
    // The strip is under the header, not in it, and the label is cut rather than drawn over the figures.
    let (header, strip) = (tree.rect("change-header"), tree.rect("change-generating"));
    assert!(strip[1] >= header[1] + header[3], "under the header");
    let (label, commits) = (tree.rect("change-label"), tree.rect("change-commits"));
    assert!(label[0] + label[2] <= commits[0] + 0.5, "the label ends before the commit count starts");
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
    // A window where the drawing is larger than its stage both ways (a stage 344 x 430 over a drawing of 724 x 540).
    let size = "900x1200";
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
    let first = s.tree_run(WALK_FILE, &big("900x800"));
    let start = offset(&first);
    let end = [first.rect("diagram")[2] - first.rect("walk-stage")[2], first.rect("diagram")[3] - first.rect("walk-stage")[3]];
    assert!(start[0] > 64.0 && start[1] > 0.0 && end[0] > 64.0 && end[1] > 64.0, "a drawing larger than the stage both ways: {start:?} of {end:?}");
    let hold = |v: f64, to: f64, end: f64| (v + to).clamp(0.0, end);
    // shift-h shows what is to the left (the offset shrinks) and shift-l brings it back; shift-k and shift-j the same up and down.
    s.shifted("H").wait(0.3);
    let left = offset(&s.tree_run(WALK_FILE, &big("900x800")));
    assert!(near(left[0], hold(start[0], -64.0, end[0])) && near(left[1], start[1]), "{left:?} from {start:?}");
    s.shifted("L").wait(0.3);
    let right = offset(&s.tree_run(WALK_FILE, &big("900x800")));
    assert!(near(right[0], start[0]) && near(right[1], start[1]), "{right:?}");
    s.shifted("K").wait(0.3);
    let up = offset(&s.tree_run(WALK_FILE, &big("900x800")));
    assert!(near(up[1], hold(start[1], -64.0, end[1])) && near(up[0], start[0]), "{up:?}");
    s.shifted("J").shifted("J").shifted("J").wait(0.3);
    let down = offset(&s.tree_run(WALK_FILE, &big("900x800")));
    assert!(near(down[1], end[1]) && near(down[0], start[0]), "shift-j goes as far as the end and no further: {down:?}");
    s.shifted("L").shifted("L").shifted("L").shifted("L").wait(0.3);
    let right = offset(&s.tree_run(WALK_FILE, &big("900x800")));
    assert!(near(right[0], end[0]), "and shift-l: {right:?}");
}

#[test]
fn diagram2_dragging_the_background_and_the_wheel_move_the_drawing_both_ways_and_stop_at_its_ends() {
    let mut s = Script::new();
    to_the_last_step(&mut s);
    let first = s.tree_run(WALK_FILE, &big("900x800"));
    let start = offset(&first);
    // The drag starts in the middle of the stage (the drawing's own middle is out of it, to the left, over the rail).
    let stage = first.rect("walk-stage");
    let mid = [stage[0] + stage[2] / 2.0, stage[1] + stage[3] / 2.0];
    let t = s.t;
    // The drawing goes with the pointer: 60 to the right and 50 down shows what was above and to the left.
    s.push(json!({ "t": t, "type": "drag", "x": mid[0], "y": mid[1], "dx": 60, "dy": 50, "dur": 0.3 })).wait(0.5);
    let dragged = s.tree_run(WALK_FILE, &big("900x800"));
    let moved = offset(&dragged);
    assert!(near(moved[0], start[0] - 60.0) && near(moved[1], start[1] - 50.0), "{moved:?} from {start:?}");
    assert!(dragged.has("walk-recentre"), "and it is away from the step's focus");
    // The wheel moves it the same way (a positive delta shows what is above), on one axis and then the other (a trackpad moves the axis it starts on).
    let t = s.t;
    s.push(json!({ "t": t, "type": "wheel", "key": "walk-stage", "dx": 20, "dy": 0 })).wait(0.5);
    let wheeled = offset(&s.tree_run(WALK_FILE, &big("900x800")));
    assert!(near(wheeled[0], moved[0] - 20.0) && near(wheeled[1], moved[1]), "{wheeled:?} from {moved:?}");
    let t = s.t;
    s.push(json!({ "t": t, "type": "wheel", "key": "walk-stage", "dx": 0, "dy": 10 })).wait(0.5);
    let wheeled = offset(&s.tree_run(WALK_FILE, &big("900x800")));
    assert!(near(wheeled[0], moved[0] - 20.0) && near(wheeled[1], moved[1] - 10.0), "{wheeled:?} from {moved:?}");
    // A long drag stops where the drawing does.
    let t = s.t;
    s.push(json!({ "t": t, "type": "drag", "x": mid[0], "y": mid[1], "dx": 5000, "dy": 5000, "dur": 0.3 })).wait(0.5);
    let end = s.tree_run(WALK_FILE, &big("900x800"));
    assert!(near(offset(&end)[0], 0.0) && near(offset(&end)[1], 0.0), "held to the start: {:?}", offset(&end));
    let (stage, d) = (end.rect("walk-stage"), end.rect("diagram"));
    assert!(d[0] <= stage[0] + 0.5 && d[0] + d[2] >= stage[0] + 48.0 && d[1] + d[3] >= stage[1] + 48.0, "the drawing is not dragged out of view");
}

#[test]
fn diagram2_a_pan_by_hand_holds_while_the_step_does_and_a_step_whose_focus_is_not_whole_puts_the_view_back() {
    // A window where the drawing is larger than its stage both ways (a stage 344 x 430 over a drawing of 724 x 540).
    let size = "900x1200";
    // The step's own view of the third step.
    let third = offset(&Script::new().key("l").key("l").wait(1.0).tree_run(WALK_FILE, &big(size)));
    // Panned down a press at the first step (the focus is the top nodes, so the view is away from it), left for a good while: it holds.
    let mut s = Script::new();
    s.shifted("J").wait(3.0);
    let held = s.tree_run(WALK_FILE, &big(size));
    assert!(near(offset(&held)[1], 64.0), "{:?}", offset(&held));
    assert!(held.has("walk-recentre"), "away from the first step's focus");
    // The next step's focus is whole in the stage where the view is: it does not move, and nothing is offered.
    s.key("l").wait(1.0);
    let kept = s.tree_run(WALK_FILE, &big(size));
    assert!(near(offset(&kept)[1], 64.0) && !kept.has("walk-recentre"), "{:?}", offset(&kept));
    // At the second step panned down to the end of the drawing (540 less the stage's 430): its focus is no longer whole, the button shows.
    let mut s = Script::new();
    s.key("l").wait(1.0).shifted("J").shifted("J").wait(0.3);
    let away = s.tree_run(WALK_FILE, &big(size));
    assert!(near(offset(&away)[1], 109.6) && away.has("walk-recentre"), "{:?}", offset(&away));
    // A new step puts the view where that step has it, whatever was done by hand, and the button goes.
    s.key("l").wait(1.0);
    let arrived = s.tree_run(WALK_FILE, &big(size));
    assert_eq!(offset(&arrived), third, "the third step's own view");
    assert!(!arrived.has("walk-recentre"));
    // And `0` at the second step goes back to its focus: the view leaves where the hand put it and the button goes.
    let mut s = Script::new();
    s.key("l").wait(1.0).shifted("J").shifted("J").wait(0.3).key("0").wait(1.0);
    let zero = s.tree_run(WALK_FILE, &big(size));
    assert!(near(offset(&zero)[1], 16.0), "the second step's focus is centred: {:?}", offset(&zero));
    assert!(!zero.has("walk-recentre"));
}

#[test]
fn diagram2_a_diagram_that_fits_ignores_the_pan_keys_and_shows_no_viewport_no_offset_and_no_button() {
    let mut s = Script::new();
    s.shifted("H").shifted("J").shifted("K").shifted("L").key("0").wait(0.5);
    // A window wide enough for the fixture's drawing at its own size (at 1280 it is wider than its stage and scrolls).
    let fits = s.tree_run(WALK, &Run { size: Some("1600x900"), ..Run::default() });
    assert!(!fits.has("walk-pan") && !fits.has("walk-recentre"), "no viewport and no button");
    assert_eq!(fits.rect("diagram")[..2], fits.rect("walk-stage")[..2], "the drawing starts where the stage does");
    assert_eq!(fits.rect("diagram")[2..], fits.rect("walk-stage")[2..], "and is the stage's size");
    assert_eq!(fits.text("step-count"), "Step 1 of 3", "and the keys did nothing else");
}

#[test]
fn diagram2_the_keys_help_lists_the_pan_keys_and_the_recentre_key() {
    let mut h = Script::new();
    let t = h.t;
    h.push(json!({ "t": t, "type": "key", "name": "/", "cmd": true, "shift": true }));
    let help = h.tree(REVIEW);
    for command in ["change.walk pan-left", "change.walk pan-right", "change.walk pan-up", "change.walk pan-down", "change.walk recentre", "change.walk code-grow", "change.walk code-shrink", "change.walk code-auto"] {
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
// test above sees the diff alone; these run at 1280x800, where the view is about 1004 wide and the tree has its 264.

const WIDE: &str = "1280x800";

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
    let ink = |row: &str| tree.with_key("label").into_iter().find(|e| e["path"].as_str().is_some_and(|p| p.contains(&format!("/{row}/")))).and_then(|e| e["color"].as_str().map(str::to_owned)).unwrap();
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
    assert!((diff[0] + diff[2] - panel[0]).abs() < 0.001 && (panel[2] - 264.0).abs() < 0.001, "{diff:?} {panel:?}");
    assert_eq!(tree.rect("chg-tree-body")[2], 263.0, "the hairline takes one of its 264");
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
    assert_eq!(wheeled.text("change-position"), "file 1/4", "the cursor stayed in the first file");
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
    assert_eq!(jumped.text("change-position"), "file 2/4");
    assert!(jumped.tree_has_keys());
    // A folded file (the lock file) is unfolded by selecting it.
    assert_eq!(jumped.texts("folded"), ["folded", "folded"]);
    s.key("j").key("j").key("j").key("Enter");
    let lock = s.tree_run(REVIEW, &wide());
    assert_eq!((lock.cursor().as_str(), lock.tree_selected()), ("f2", vec!["Cargo.lock".to_owned()]));
    assert_eq!(lock.texts("folded"), ["folded"], "Cargo.lock is open now, legacy.rs is still folded");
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
    assert!(!all.with_key("tree-letter").iter().any(|e| e["path"].as_str().is_some_and(|p| p.contains(&format!("/{T_MOD}/")) || p.contains("/README.md/"))), "an unchanged file has none");
    let badges: Vec<(String, String)> = all.with_key("badge").iter().filter_map(|e| Some((e["path"].as_str()?.to_owned(), e["text"].as_str()?.to_owned()))).collect();
    assert!(badges.iter().any(|(p, t)| p.ends_with("/rows/src/badge") && t == "3") && badges.iter().any(|(p, t)| p.ends_with("/rows/src/review/badge") && t == "3"), "folders count the changed files beneath them only: {badges:?}");
    // Selecting a file the change does not touch opens the whole file, as the file jump does.
    s.tap(T_MOD);
    let opened = s.tree_run(REVIEW, &wide());
    assert!(opened.text("change-position").starts_with(&format!("{T_MOD} \u{b7} line 1 of ")), "{}", opened.text("change-position"));
    assert_eq!(opened.tree_selected(), [T_MOD], "and the tree follows the open file");
    // A changed file leaves the buffer for its place in the diff.
    s.tap(T_FOLD);
    let back = s.tree_run(REVIEW, &wide());
    assert_eq!((back.cursor().as_str(), back.text("change-position")), ("f1", "file 2/4".to_owned()));
    // The switch goes back to the change's own files.
    s.tap("change-tree-scope/segment0");
    assert_eq!(s.tree_run(REVIEW, &wide()).tree_rows(), ["src/review", T_FOLD, T_LEGACY, T_PARSE, "Cargo.lock"]);
}

#[test]
fn a_file_gets_its_check_in_the_tree_after_the_dwell_and_never_from_the_tree_alone() {
    // Select a file with the keys: the view has been used, so what lands in view is read after the dwell, not before.
    let mut s = Script::new();
    s.key(" ").key("o").key("k").key("k");
    let t = s.t;
    s.key("Enter");
    let in_fold = |tree: &Tree, key: &str| tree.with_key(key).iter().any(|e| e["path"].as_str().is_some_and(|p| p.contains(&format!("/{T_FOLD}/"))));
    let early = s.tree_run(REVIEW, &Run { size: Some(WIDE), at: Some(t + 0.5), ..Run::default() });
    assert_eq!(early.cursor(), "f1");
    assert!(!in_fold(&early, "tree-read") && in_fold(&early, "tree-coverage"), "the dwell is not over: the bar, no check");
    // fold.rs's one hunk is on screen and read after the dwell: a check where its bar was.
    // (The bar leaves with a short fade, so the picture is taken a moment after the check comes.)
    let read = s.tree_run(REVIEW, &Run { size: Some(WIDE), at: Some(t + READ_BY + 0.7), ..Run::default() });
    assert!(in_fold(&read, "tree-read") && !in_fold(&read, "tree-coverage"), "the bar gave way to the check");
    // A press on the tree alone is a jump that the view does not count as use: nothing is marked, however long it stays in view.
    let mut p = Script::new();
    p.tap(T_FOLD).wait(3.0);
    let pressed = p.tree_run(REVIEW, &wide());
    assert_eq!(pressed.cursor(), "f1");
    assert_eq!(pressed.figure(), "0 of 10 lines seen \u{b7} 0 of 3 hunks");
    assert!(!pressed.has("tree-read"));
}

#[test]
fn a_file_with_notes_shows_their_count_in_the_tree() {
    let tree = Script::new().tree_run("change-notes", &wide());
    assert_eq!(tree.text_in(T_PARSE, "tree-notes-count"), "2");
    assert!(!tree.with_key("tree-notes-count").iter().any(|e| e["path"].as_str().is_some_and(|p| p.contains(&format!("/{T_FOLD}/")))));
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
    assert!((diff[2] - 480.0).abs() < 0.001 && panel[2] >= 200.0 && panel[2] <= 264.0, "{diff:?} {panel:?}");
    // 1600 wide: the tree is back by itself, at its width.
    let big = Script::new().tree_run(REVIEW, &Run { size: Some("1600x1000"), ..Run::default() });
    assert_eq!(big.rect("chg-tree")[2], 264.0);
    // The walkthrough player has no tree.
    let mut p = Script::new();
    p.key("1");
    assert!(!p.tree_run(STEPS, &wide()).has("chg-tree"));
}

#[test]
fn with_the_steps_rail_the_three_panels_share_the_view_and_the_diff_keeps_480() {
    let tree = Script::new().tree_run(STEPS, &wide());
    let (rail, diff, panel) = (tree.rect("rail"), tree.rect("chg-diff"), tree.rect("chg-tree"));
    assert!(rail[0] < diff[0] && diff[0] < panel[0], "rail, diff, tree from left to right: {rail:?} {diff:?} {panel:?}");
    assert!(diff[2] >= 480.0 - 0.001, "{diff:?}");
    assert!((200.0..=264.0).contains(&panel[2]), "the tree gave up width for the diff: {panel:?}");
    assert_eq!(tree.rect("chg-diff")[1], tree.rect("chg-tree")[1] + tree.rect("step-strip")[3], "the strip is above the diff only");
    // Both side panels end at the card's bottom edge.
    assert_eq!(rail[1] + rail[3], panel[1] + panel[3]);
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
    assert!((wider.rect("chg-tree")[2] - 324.0).abs() < 1.0, "{:?}", wider.rect("chg-tree"));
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

#[test]
fn the_failure_card_keeps_the_whole_reason_with_try_again_and_choose_model_and_the_plan_card_says_what_will_be_used() {
    let failed = Script::new().tree_run("change-auth-failed", &Run { size: Some("1280x800"), ..Run::default() });
    let reason = failed.text("generate-failure-reason");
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
    once.tap("change-generate").wait(3.0);
    let failed = run(&once);
    let reason = failed.text("generate-failure-reason");
    for needle in ["Neither omp nor claude can be used.", "omp \u{b7} your default model: `omp` is not on PATH", "claude \u{b7} Anthropic \u{b7} its default model: `claude` is not on PATH", "Install oh-my-pi so that `omp` is on PATH"] {
        assert!(reason.contains(needle), "{needle:?} is missing from: {reason}");
    }
    assert!(failed.has("change-try-again") && failed.has("change-choose-model") && !failed.has("change-generate"), "the two buttons of the failure card");
    assert!(says(&failed, "Neither omp nor claude is on PATH"), "and the toast, which is only a line of it");
    // Pressing "Try again" is the same command as the first press: it runs again, fails the same way, and leaves the same card (a press that did
    // nothing would leave it too, so the run itself is shown by `try_again_starts_the_run_again…` in the crate's own tests, over a CLI that works by then).
    let mut twice = Script::new();
    twice.tap("change-generate").wait(3.0).tap("change-try-again").wait(3.0);
    let again = run(&twice);
    assert_eq!(again.text("generate-failure-reason"), reason);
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

/// The five parts are one under the other and fill the column to the point, whatever the window, and none is under its least; the caption band is
/// a rule, its padding and whole lines, of which the text is shown whole when it has four or fewer and four of it when it has more (in `auto`,
/// where the layout is not squeezed by a drag, which may take lines from the band, but never part of one).
fn assert_column_is_whole(t: &Tree, step: usize, what: &str, auto: bool) {
    let c = column(t);
    let bottom = |r: [f64; 4]| r[1] + r[3];
    assert_eq!(c.strip[1], c.main[1], "{what}: the strip is the column's first row");
    assert_eq!([bottom(c.strip), bottom(c.stage), bottom(c.band), bottom(c.transport)], [c.stage[1], c.band[1], c.transport[1], c.code[1]], "{what}: one under the other");
    assert_eq!(bottom(c.code), bottom(c.main), "{what}: the code panel ends the column");
    assert!(c.stage[3] >= 120.0 && c.code[3] >= 96.0, "{what}: the least of each: stage {} code {}", c.stage[3], c.code[3]);
    let lines = (c.band[3] - 25.0) / CAPTION_LINE;
    assert!(lines.fract() == 0.0 && (1.0..=4.0).contains(&lines), "{what}: the band is whole lines, one to four: {} high", c.band[3]);
    let (text, view) = (t.rect("narration"), t.rect(&format!("walk-words-{step}")));
    assert_eq!(view[3], lines * CAPTION_LINE, "{what}: the caption's viewport is exactly the band's lines, so no line is cut at either edge");
    assert!((text[3] / CAPTION_LINE).fract() == 0.0, "{what}: the text is whole lines: {}", text[3]);
    if auto {
        assert_eq!(text[3].min(4.0 * CAPTION_LINE), view[3], "{what}: the band shows what the narration needs, up to four lines");
    } else {
        assert!(view[3] <= text[3].min(4.0 * CAPTION_LINE), "{what}: never more than it needs");
    }
}

fn at_1280(home: Option<&std::path::Path>) -> Run<'_> {
    Run { size: Some("1280x800"), home, ..Run::default() }
}

#[test]
fn walk_layout_at_1280_by_800_the_code_is_the_main_area_and_the_caption_has_every_line_whole() {
    let t = Script::new().tree_run(WALK, &at_1280(None));
    assert_column_is_whole(&t, 0, "change-walk", true);
    let c = column(&t);
    assert!(c.stage[3] <= (0.4 * c.main[3]).floor() && c.stage[3] < c.code[3] && c.band[3] < c.code[3], "the code panel is the largest part: {:?}", [c.stage[3], c.band[3], c.code[3]]);
    // The panel's rows: the viewport under its head holds at least 14 (the fixture's excerpts are two and three lines; the rest is the panel's own background).
    let rows = t.rect("walk-code-0")[3] / ROW;
    assert!(rows >= 14.0, "{rows} rows of room");
    assert_eq!(t.rect("walk-code-0")[1] + t.rect("walk-code-0")[3], c.code[1] + c.code[3], "the scroller reaches the panel's bottom edge, so the background under the last row is the panel's");
    // The stage is not a hall: it is the height the drawing was laid out for, and what the code panel has beyond the excerpt is the code panel's.
    assert!(c.stage[3] <= 150.0, "the fixture's three-rank drawing needs no more than that: {}", c.stage[3]);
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
    assert_eq!(c0.code[3], 360.0, "auto");
    // Up 400 (past the most), down 300 (past the least), then up 60 from the press: three places the same pointer can be.
    let t0 = prefix.t + 0.2;
    let events = pointer(x, y0, &[y0 - 400.0, y0 + 300.0, y0 - 60.0], t0, false);
    let up = column(&after(&prefix, &events, t0 + 0.3 + 0.15));
    let most = main - 28.0 - 44.0 - 51.0 - 120.0;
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
    s.key("-").key("-").wait(0.3);
    assert_eq!(column(&s.tree_run(WALK, &at_1280(None))).code[3], 240.0, "two presses of - made it a share");
    let t = s.t;
    s.push(json!({ "t": t, "type": "double-click", "key": "walk-code-resize" })).wait(0.6);
    assert_eq!(column(&s.tree_run(WALK, &at_1280(None))).code[3], 360.0, "auto again");
    // One press is not enough: it only starts a drag that goes nowhere.
    let mut one = Script::new();
    one.key("-").key("-").wait(0.3);
    let t = one.t;
    one.push(json!({ "t": t, "type": "tap", "key": "walk-code-resize" })).wait(0.6);
    assert_eq!(column(&one.tree_run(WALK, &at_1280(None))).code[3], 240.0, "a single press keeps the share");
}

#[test]
fn walk_layout_equals_and_minus_change_the_panel_by_three_rows_and_backslash_gives_it_back_to_auto() {
    let auto = column(&Script::new().tree_run(WALK, &at_1280(None)));
    assert_eq!(auto.code[3], 360.0);
    let mut s = Script::new();
    s.key("=").wait(0.3);
    assert_eq!(column(&s.tree_run(WALK, &at_1280(None))).code[3], 420.0, "three rows of 20 more");
    // Held at the most (the stage keeps its 120 and the caption a line): the second press has 12 points to go, and the third none.
    s.key("=").key("=").wait(0.3);
    let most = auto.main[3] - 28.0 - 44.0 - 51.0 - 120.0;
    assert_eq!(column(&s.tree_run(WALK, &at_1280(None))).code[3], most);
    s.key("-").key("-").wait(0.3);
    assert_eq!(column(&s.tree_run(WALK, &at_1280(None))).code[3], most - 120.0, "and three rows less each");
    // `\` is auto again.
    s.key("\\").wait(0.3);
    assert_eq!(column(&s.tree_run(WALK, &at_1280(None))).code[3], 360.0);
    // They are the player's keys: in Review they do nothing, and `\` has not changed what the player shows after them.
    let mut r = Script::new();
    r.key("2").key("=").key("=").key("1").wait(0.5);
    assert_eq!(column(&r.tree_run(WALK, &at_1280(None))).code[3], 360.0);
}

#[test]
fn walk_layout_a_manual_share_stays_a_share_across_steps_and_the_auto_layout_runs_again_for_each_step() {
    let mut s = Script::new();
    s.key("-").key("-").key("-").wait(0.3);
    let first = column(&s.tree_run(WALK, &at_1280(None)));
    assert_eq!(first.code[3], 180.0);
    for _ in 0..2 {
        s.key("l").wait(1.0);
        let c = column(&s.tree_run(WALK, &at_1280(None)));
        assert_eq!(c.code[3], 180.0, "the same panel at every step");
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
        assert_eq!(c.stage[3], steps[0].stage[3]);
        assert_eq!(c.code[3] + c.band[3], steps[0].code[3] + steps[0].band[3]);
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
    for _ in 0..6 {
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
        let found: Vec<&Value> = self.with_key(key).into_iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains(&format!("/{row}/")))).collect();
        assert_eq!(found.len(), 1, "{row}/{key}: {} elements", found.len());
        found[0]["help"].as_str().unwrap_or_default().to_owned()
    }
}

#[test]
fn space_w_hides_whitespace_changes_a_pair_is_one_plain_row_a_whitespace_only_hunk_is_one_bar_and_the_header_says_what_is_not_counted() {
    let shown = Script::new().tree_run(SPACES, &no_dwell());
    assert_eq!(shown.figure(), "0 of 22 lines seen \u{b7} 0 of 5 hunks");
    for row in ["f0.h0.l2", "f0.h0.l5", "f0.h0.l6", "f0.h1"] {
        assert!(shown.has(row), "{row}: every line is a row while whitespace changes are shown");
    }
    let mut s = Script::new();
    s.key(" ").key("w");
    let hidden = s.tree_run(SPACES, &no_dwell());
    assert_eq!(hidden.figure(), "0 of 5 lines seen \u{b7} 0 of 3 hunks \u{b7} 17 whitespace-only not counted");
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
    assert_eq!(read.figure(), "4 of 5 lines seen \u{b7} 2 of 3 hunks \u{b7} 17 whitespace-only not counted");
    let dir = session_in(&home);
    let before = std::fs::read(dir.join("coverage.json")).unwrap();
    let stored: Value = serde_json::from_slice(&before).unwrap();
    let mut seen: Vec<Vec<u64>> = stored["hunks"].as_object().unwrap().values().map(|h| h["seen"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap()).collect()).collect();
    seen.sort();
    assert_eq!(seen, [vec![1], vec![11, 12, 13]], "the three real lines of the first hunk and the 300-character one, by index in their hunks");
    assert_eq!(stored["files"].as_object().unwrap().keys().collect::<Vec<_>>(), ["src/render.rs"], "read through, with the 17 hidden: it is recorded as viewed, and that is all that is written for the hidden lines");
    // The option off, with nothing read after it: the 17 are in the totals and nobody has seen them; the file stored is the same bytes.
    let mut b = Script::new();
    b.key(" ").key("w");
    let shown = b.tree_run(SPACES_HIDDEN, &Run { dwell_ms: Some("600000"), ..hidden_run(&home) });
    assert_eq!(shown.figure(), "4 of 22 lines seen \u{b7} 1 of 5 hunks", "the first hunk is not read through any more: its 9 whitespace lines are unseen");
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
    assert_eq!([0, 1, 4, 5, 6].map(|n| item(&open, n)), ["Hide whitespace changes", "Wrap lines", "Fill", "Bars", "Classic"].map(|s| Some(s.to_owned())));
    assert!(open.says("space w") && open.says("space l") && open.says("Change style"), "each has its key");
    assert!(open.rect("rows")[2] > open.rect("scroll")[2], "not wrapped: the list is as wide as its longest line");
    // Hide whitespace changes: the rows and the figure change at once, and the menu is still there.
    s.tap("change-options-menu-item0");
    let one = s.tree_run(SPACES, &run);
    assert!(one.figure().ends_with("17 whitespace-only not counted") && one.has("f0.h1.ws") && one.has("change-options-menu-menu"));
    // Wrap lines: the list is the view's width, with no sideways to scroll.
    s.tap("change-options-menu-item1");
    let two = s.tree_run(SPACES, &run);
    assert_eq!(two.rect("rows")[2], two.rect("scroll")[2]);
    // The change style is the setting the Settings window has: Bars washes no row.
    s.tap("change-options-menu-item5");
    let bars = s.tree_run(SPACES, &run);
    assert_eq!(bars.fill_in("f0.h0.l12", "f0.h0.l12"), bars.fill_in("f0.h0.l0", "f0.h0.l0"), "bars: no wash across a changed line any more");
    // Toggled off again by the same items, and Fill picked.
    s.tap("change-options-menu-item0").tap("change-options-menu-item1").tap("change-options-menu-item4");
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
    y.push(json!({ "t": t, "type": "key", "name": "p", "cmd": true, "shift": true })).type_text("change style").key("Enter");
    assert!(!fill(&y.tree_run(SPACES, &run)), "Next change style: bars");
    // And the keys help lists the three keys.
    let mut h = Script::new();
    let t = h.t;
    h.push(json!({ "t": t, "type": "key", "name": "/", "cmd": true, "shift": true }));
    let help = h.tree_run(SPACES, &no_dwell());
    assert!(help.says("Hide the changes that are only whitespace") && help.says("Wrap long lines in the text column") && help.says("Change style: fill, bars, classic"));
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
    let narrow = whole(&to_it(&[]).tree_run(WRAP, &Run { size: Some("900x800"), ..Run::default() }));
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
    assert_eq!(t.viewed(), "2 of 3 files viewed \u{b7} 1 changed");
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
    assert_eq!(t.with_key("tree-changed")[0]["help"], "Changed: pushed to since you viewed it");
    assert_eq!(t.chip("sp1"), "18/22", "a viewed file's lines are read: the sidebar says so");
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
    assert_eq!(unticked.figure(), "5 of 22 lines seen \u{b7} 2 of 5 hunks", "render.rs's 17 lines are not read any more");
}

#[test]
fn m_ticks_and_folds_the_file_under_the_cursor_enter_unfolds_it_without_unticking_and_the_file_keys_land_on_folded_files() {
    let run = no_dwell();
    // On the first file's header (folded, ticked): `Enter` opens it and it stays ticked.
    let mut s = Script::new();
    s.key("Enter");
    let open = s.tree_run(TICKS, &run);
    assert!(open.has("f0.g0") && open.ticked(0) && open.viewed() == "2 of 3 files viewed \u{b7} 1 changed");
    // `z a` folds it again, still ticked.
    s.key("z").key("a");
    let folded = s.tree_run(TICKS, &run);
    assert!(!folded.has("f0.g0") && folded.ticked(0));
    // `M` on a ticked file unticks it (and opens it); on the file that is not ticked it ticks it and folds it.
    let mut m = Script::new();
    m.shifted("M");
    let off = m.tree_run(TICKS, &run);
    assert!(!off.ticked(0) && off.has("f0.g0"), "M on a ticked file takes the tick off");
    assert_eq!(off.viewed(), "1 of 3 files viewed \u{b7} 1 changed");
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
fn a_file_read_through_by_dwell_alone_is_shown_ticked_and_is_not_folded_and_the_box_or_m_folds_it() {
    // A window tall enough for the whole change, and a short dwell: every changed line is read without a key but the one that starts it.
    let tall = Run { size: Some("1280x1500"), dwell_ms: Some("100"), ..Run::default() };
    let mut s = Script::new();
    s.key("j").wait(1.2);
    let read = s.tree_run(SPACES, &tall);
    assert_eq!(read.figure(), "22 of 22 lines seen \u{b7} 5 of 5 hunks");
    assert_eq!(read.viewed(), "3 of 3 files viewed");
    assert!((0..3).all(|f| read.ticked(f)), "every file is ticked");
    assert!(read.has("f0.h0.l0") && read.has("f1.h0.l0") && read.has("f2.h0.l0"), "and none of them folded: no surprise jump while reading");
    // The box folds it (every hunk marked too), and it stays ticked.
    s.tap("f2/pin/inner/cell/tick");
    let boxed = s.tree_run(SPACES, &tall);
    assert!(boxed.ticked(2) && !boxed.has("f2.h0.l0") && boxed.has("f1.h0.l0"));
    // `M` does the same on the file under the cursor.
    s.key("[").shifted("M");
    let keyed = s.tree_run(SPACES, &tall);
    assert!(keyed.ticked(1) && !keyed.has("f1.h0.l0"));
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
    let number = |row: &str, side: &str| -> Vec<String> { t.elements().iter().filter(|e| e["role"] == "text" && e["path"].as_str().is_some_and(|p| p.contains(&format!("/{row}/")) && p.contains(&format!("/{side}/")))).filter_map(|e| e["text"].as_str().map(str::to_owned)).collect() };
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
    assert_eq!([9, 10].map(|n| item(&open, n)), ["Unified", "Split"].map(|s| Some(s.to_owned())));
    assert!(open.says("Layout") && open.says("space v"), "the group says its key");
    assert!(!open.says("Split needs a wider view"), "there is room: nothing to say");
    assert!(in_split(&open));
    m.tap("change-options-menu-item9");
    let picked = m.tree_run(SPLIT, &run);
    assert!(!in_split(&picked) && picked.has("change-options-menu-menu"), "Unified, and the menu is still open");
    m.tap("change-options-menu-item10");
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
    // Full width: the composer starts where the old text cell does and runs to the right edge of the new half.
    let card = open.rect_in("f0.h0.compose", "composer");
    let (old_cell, new_cell) = (open.rect_in(JOIN_ROW, "code"), open.rect_in(JOIN_ROW, "code-new"));
    assert!((card[0] - old_cell[0]).abs() < 0.5, "{card:?} {old_cell:?}");
    assert!((card[0] + card[2] - (new_cell[0] + new_cell[2])).abs() < 0.5, "to the new half's right edge: {card:?} {new_cell:?}");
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
    // A window that shows the first two pairs and nothing of the third (the dwell is the real 600 ms).
    let run = Run { size: Some("1600x330"), ..Run::default() };
    let mut s = Script::new();
    let t = s.t;
    s.key("j");
    let read = s.tree_run(SPLIT, &Run { at: Some(t + READ_BY + 0.2), ..run });
    assert_eq!(read.seen_rows(), [PAIR_ROW, JOIN_ROW], "one mark for each pair's row");
    assert_eq!(read.figure(), "4 of 21 lines seen \u{b7} 0 of 3 hunks", "the removed line and the added line of each are seen");
    // Nothing before the dwell is over.
    let early = s.tree_run(SPLIT, &Run { at: Some(t + 0.5), size: Some("1600x330"), ..Run::default() });
    assert!(early.seen_rows().is_empty() && early.figure().starts_with("0 of 21"));
}

#[test]
fn hide_whitespace_makes_a_whitespace_only_pair_one_untinted_row_in_the_split_layout_and_the_figures_agree_with_unified() {
    let run = split_run();
    // The reindented pair (`f0.h1.l5`, the tab against eight spaces): tinted, with its words marked, while shown.
    let shown = Script::new().tree_run(SPLIT, &run);
    assert_ne!(shown.fill_in("f0.h1.l5", "code"), shown.fill_in("f0.h1.l0", "code"));
    assert_eq!(shown.figure(), "0 of 21 lines seen \u{b7} 0 of 3 hunks");
    let mut s = Script::new();
    s.key(" ").key("w");
    let hidden = s.tree_run(SPLIT, &run);
    assert_eq!(hidden.figure(), "0 of 16 lines seen \u{b7} 0 of 3 hunks \u{b7} 5 whitespace-only not counted");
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
        s.tap(OPTIONS).tap("change-coverage");
    });
}

#[test]
fn menu_focus_choosing_an_item_by_press_keeps_the_menu_open_and_the_next_key_of_the_view_closes_it_and_is_the_view_s() {
    let mut s = Script::new();
    s.tap(OPTIONS).tap("change-options-menu-item1");
    let picked = s.tree(REVIEW);
    assert!(picked.has(OPTIONS_MENU), "a pick keeps the menu open");
    assert_eq!(picked.rect("rows")[2], picked.rect("scroll")[2], "Wrap lines is on");
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap(OPTIONS).tap("change-options-menu-item1");
    });
    // Escape after the pick closes it the same way.
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap(OPTIONS).tap("change-options-menu-item1").key("Escape");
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
    let mut s = Script::new();
    s.tap("change-generate");
    assert!(s.tree(STEPS).has("confirm-ok"), "the header's button asks first");
    the_view_has_the_keys_after(STEPS, &Run::default(), |s| {
        s.tap("change-generate").key("Escape");
    });
    the_view_has_the_keys_after(STEPS, &Run::default(), |s| {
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
    s.tap("change-files").tap("f0.h0.l3");
    let closed = s.tree(REVIEW);
    assert!(!closed.has("change-files-picker-content"), "a press on the diff closes it");
    assert_eq!(closed.cursor(), "f0", "and is not also a press on the row");
    assert_eq!(closed.focused(), None);
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap("change-files").tap("f0.h0.l3");
    });
    // The same where the jump was opened by its key, and with the press on the header.
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.key(" ").key("f").tap("f0.h0.l3");
    });
    the_view_has_the_keys_after(REVIEW, &Run::default(), |s| {
        s.tap("change-files").tap("change-coverage");
    });
}

#[test]
fn pressing_the_scrim_of_the_replace_walkthrough_dialog_closes_it_and_the_view_has_the_keys() {
    // The dialog closes on a press outside it, as the kit's dialogs do (the Escape and Cancel tests are above): nothing is replaced, the press
    // does not reach what is under the scrim, and the keys are the view's.
    let mut open = Script::new();
    open.tap("change-generate");
    assert!(open.tree(STEPS).has("confirm-ok"), "the dialog is open before the press");
    let mut s = Script::new();
    s.tap("change-generate").tap("f0.h0.l3");
    let closed = s.tree(STEPS);
    assert!(!closed.has("confirm-ok") && !closed.has("confirm-cancel"), "a press on the scrim closes it");
    assert_eq!(closed.cursor(), "f0", "and is not also a press on the row under it");
    the_view_has_the_keys_after(STEPS, &Run::default(), |s| {
        s.tap("change-generate").tap("f0.h0.l3");
    });
    the_view_has_the_keys_after(STEPS, &Run::default(), |s| {
        s.tap("change-generate").tap("change-coverage");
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
    // A headless run opens no window (rune ignores window requests there), so this is the press and the way back to Review.
    the_view_has_the_keys_after_from("change-auth-failed", &Run::default(), &["2"], |s| {
        s.tap("change-choose-model").key("2");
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
    if t.has("walk-position") {
        o.push(t.text("walk-position"));
        o.push(t.text("step-count"));
    } else {
        o.push(format!("{} {:?}", t.cursor(), t.rows()));
        o.extend(t.texts("change-pending"));
    }
    o
}

/// Pressing `button` and then each of Space, `l` and `j` leaves the view where its key `same` and then that key do, with nothing focused.
/// `before` are keys pressed first; `wait` is how long a press takes to settle.
fn a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(scene: &str, run: &Run, before: &[&str], button: &str, same: &str, wait: f64) {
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
            s.key(same);
        })
        .tree_run(scene, run);
        assert_eq!(pressed.focused(), None, "{button} then {follow:?}: the button does not hold the keyboard");
        assert_eq!(observed(&pressed), observed(&keyed), "{button} then {follow:?}: the same as {same:?} then {follow:?}");
    }
}

#[test]
fn previous_leaves_the_keys_with_the_player() {
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &["l"], "walk-prev", "h", 0.0);
}

#[test]
fn next_leaves_the_keys_with_the_player_and_is_pressed_once() {
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &[], "walk-next", "l", 0.0);
    // Space after the press is the player's play, once: the step stays where the press put it.
    let mut s = Script::new();
    s.tap("walk-next").key(" ");
    assert_eq!(s.tree(WALK).text("walk-position"), "Step 2 of 3 \u{b7} 1x \u{b7} playing", "next was pressed once");
}

#[test]
fn play_leaves_the_keys_with_the_player() {
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &[], "walk-play", " ", 0.2);
}

#[test]
fn the_speed_button_leaves_the_keys_with_the_player_and_is_pressed_once() {
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &[], "walk-speed", ">", 0.0);
    let mut s = Script::new();
    s.tap("walk-speed").key(" ");
    assert_eq!(s.tree(WALK).text("walk-position"), "Step 1 of 3 \u{b7} 1.25x \u{b7} playing", "the speed was pressed once");
}

#[test]
fn a_segment_of_the_scrubber_leaves_the_keys_with_the_player() {
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &[], "scrub-1", "l", 0.0);
}

#[test]
fn open_in_review_leaves_the_keys_with_review() {
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &[], "walk-open", "Enter", 0.5);
    the_view_has_the_keys_after_from(WALK, &Run::default(), &["Enter"], |s| {
        s.tap("walk-open");
    });
}

#[test]
fn open_in_review_for_a_step_that_is_not_in_the_diff_leaves_the_keys_with_the_player() {
    // The model's own walkthrough has no hunk in the fixture's diff: the press is refused with a toast and the player stays, so the button
    // must not be where Space goes next (it would be refused again instead of playing).
    let run = big("1000x640");
    let mut s = Script::new();
    s.tap("walk-open").wait(0.3);
    let refused = s.tree_run(WALK_FILE, &run);
    assert!(refused.has("walk-stage") && says(&refused, "is not in this diff"), "the press was refused and the player is still there");
    assert_eq!(refused.focused(), None);
    s.key(" ");
    let spaced = s.tree_run(WALK_FILE, &run);
    assert_eq!(spaced.focused(), None);
    assert_eq!(spaced.text("walk-position"), "Step 1 of 6 \u{b7} 1x \u{b7} playing", "Space is the player's play");
}

#[test]
fn recentre_leaves_the_keys_with_the_player() {
    // A window where the drawing is larger than its stage: panned by hand, the button shows (see the diagram's pan tests).
    let run = big("900x1200");
    let mut s = Script::new();
    s.shifted("H").wait(0.3).tap("walk-recentre").wait(1.0).key(" ");
    let pressed = s.tree_run(WALK_FILE, &run);
    let mut k = Script::new();
    k.shifted("H").wait(0.3).key("0").wait(1.0).key(" ");
    let keyed = k.tree_run(WALK_FILE, &run);
    assert!(!pressed.has("walk-recentre"), "the press went back to the step's focus");
    assert_eq!(pressed.focused(), None);
    assert_eq!(observed(&pressed), observed(&keyed), "Space after the press is the player's: it plays");
    assert_eq!(pressed.text("walk-position"), "Step 1 of 6 \u{b7} 1x \u{b7} playing");
}

#[test]
fn the_mute_button_leaves_the_keys_with_the_player_where_there_is_one() {
    // The narration is spoken on macOS only: elsewhere the button is not drawn (so it is unproven on this machine: it is the same `leaves_keys` line).
    let drawn = Script::new().tree(WALK).has("walk-mute");
    assert_eq!(drawn, cfg!(target_os = "macos"), "the mute button is on a Mac and nowhere else");
    if !drawn {
        return;
    }
    a_press_on_it_is_its_key_and_leaves_the_keys_to_the_view(WALK, &Run::default(), &[], "walk-mute", "m", 0.0);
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
    // It opens the Settings window (a headless run ignores that): nothing holds the keyboard after it.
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
    let open = s.tree(STEPS);
    assert!(open.focused().is_some_and(|p| p.contains("confirm-cancel")), "the dialog opens on Cancel: {:?}", open.focused());
    // Tab goes on to the Danger button and round; both are Tab stops.
    s.key("Tab");
    let second = s.tree(STEPS);
    assert!(second.focused().is_some_and(|p| p.contains("confirm-ok")), "Tab reaches Replace walkthrough: {:?}", second.focused());
    s.key("Tab");
    assert!(s.tree(STEPS).focused().is_some_and(|p| !p.contains("confirm-ok")), "and goes on");
    // The press on a dialog button is a press that takes the keyboard like any button's: Cancel closes it, and the view has the keys.
    the_view_has_the_keys_after(STEPS, &Run::default(), |s| {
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
    Run { size: Some("1000x1700"), ..Run::default() }
}

#[test]
fn the_rail_puts_the_cursor_on_the_row_drawn_for_a_whitespace_line_and_opens_a_bar() {
    let start = Script::new().tree(HIDDEN_STEPS);
    assert!(start.has("f0.h1.ws") && start.has("f1.h0.ws") && !start.has("f0.h1"), "the two whitespace-only hunks are bars");
    // Step 1 starts on removed line 2, which has no row: its twin, line 6, is where the cursor goes.
    let mut s = Script::new();
    s.tap("step-0");
    let first = s.tree(HIDDEN_STEPS);
    assert_eq!(first.cursor(), "f0.h0.l6");
    assert!(first.has("f0.h1.ws"), "and nothing else was opened");
    // Step 2 starts on an added half: its own row.
    assert_eq!(Script::new().tap("step-1").tree(HIDDEN_STEPS).cursor(), "f0.h0.l6");
    // Step 3 is in a bar: the bar opens, and the cursor is on the line that stands for the excerpt's first.
    let third = Script::new().tap("step-2").tree(HIDDEN_STEPS);
    assert_eq!(third.cursor(), "f0.h1.l4");
    assert!(!third.has("f0.h1.ws") && third.has("f0.h1") && third.has("f0.h1.l5") && third.has("f1.h0.ws"), "that bar is open, the other is still one");
    // Step 4 is in a file that is one bar.
    let fourth = Script::new().tap("step-3").tree(HIDDEN_STEPS);
    assert_eq!(fourth.cursor(), "f1.h0.l4");
    assert!(!fourth.has("f1.h0.ws"));
    // Enter on the rail's row does the same as a press.
    let mut e = Script::new();
    e.key(" ").key("s").key("j").key("j").key("Enter");
    assert_eq!(e.tree(HIDDEN_STEPS).cursor(), "f0.h1.l4");
    // With the changes shown, every line is its own row: the excerpt starts where it says.
    let mut shown = Script::new();
    shown.key(" ").key("w").tap("step-0");
    assert_eq!(shown.tree(HIDDEN_STEPS).cursor(), "f0.h0.l2");
    let mut shown = Script::new();
    shown.key(" ").key("w").tap("step-2");
    assert_eq!(shown.tree(HIDDEN_STEPS).cursor(), "f0.h1.l2");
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
    // Step 2 (`o` this time): 6..=13, the twins and the real changes.
    let mut s = Script::new();
    s.key("1").key("l").key("o");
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
    s.key("1").key("l").key("l").key("l").tap("walk-open");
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
    let run = Run { size: Some("1280x800"), ..Run::default() };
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
fn search_does_not_look_inside_a_folded_bar_a_collapsed_file_or_the_unmodified_lines_and_finds_a_bar_by_its_own_words() {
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
    u.key("/").type_text("unmodified").key("Enter");
    assert!(u.tree_run(HIDDEN_STEPS, &tall()).cursor().contains(".g"), "the bar of unmodified lines is found by its words");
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
