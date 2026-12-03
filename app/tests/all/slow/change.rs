//! The Change view, through the real binary headless: scene `change-review` with key scripts on top, and after each step
//! the cursor's row (file, hunk, line), the row count, the header texts and the tab strip read back from `--tree`. A
//! scene has no git and no core, so nothing here needs a repository; a real one is `app/src/change/tests.rs`'s.
//!
//! One run draws one frame at a time, so a step is a run: the same events up to that step, stopped a moment after it.
//! Row keys are `f<file>` (a file's header), `f<file>.h<hunk>` (a hunk's header), `f<file>.h<hunk>.l<line>`,
//! `f<file>.g<gap>` (the bar of collapsed lines before a hunk) and `f<file>.c<line>` (an unchanged line that was opened).

use serde_json::{Value, json};
use std::path::PathBuf;

use crate::common;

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

    /// The path of the element that has the keyboard, if one has.
    fn focused(&self) -> Option<String> {
        self.elements().iter().find(|e| e["focused"] == true).map(|e| e["path"].as_str().unwrap_or_default().to_owned())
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

    fn tap(&mut self, key: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "tap", "key": key }))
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

// ---- reading: coverage, its saving, the rail of steps, the sidebar's chip -----------------------------------------------

impl Tree {

}


// ---- the bar of unmodified lines ---------------------------------------------------------------------------------------

// ---- the pinned header, line selection, notes, the file jump, the repository search, the summary and the change styles ----


// ---- the walkthrough player ---------------------------------------------------------------------------------------------

impl Tree {

}


// ---- generating a walkthrough from the window ----------------------------------------------------------------------------------
//
// Scene `change-git` is the Change view of a real worktree (made here, in a temp folder) read by the real loader; the generator takes
// its `claude` from `RUNDR_TEST_CLAUDE_DIR`: a fake in a temp folder (`common::fake_claude`). Scenes `change-generating`,
// `change-replace-confirm` and `change-stale` are literal data.

use crate::common::fake_claude::{Fake, Mode};
use crate::common::repo::worktree;

/// A real worktree, a fake `claude` and a `$RUNDR_HOME` for scene `change-git`, removed when it goes.
struct Git {
    _root: common::tmp::Tmp,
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
        Git { _root: root, wt, home, fake }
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

    fn tree(&self, s: &Script, at: Option<f64>) -> Tree {
        let (repo, dir) = (self.wt.to_str().unwrap().to_owned(), self.fake.dir.to_str().unwrap().to_owned());
        s.tree_run("change-git", &Run { home: Some(&self.home), at, env: &[("RUNDR_CHANGE_REPO", &repo), ("RUNDR_TEST_CLAUDE_DIR", &dir)], ..Run::default() })
    }
}

/// Whether any element of the tree (a toast's title or body, say) says something that contains `words`.
fn says(tree: &Tree, words: &str) -> bool {
    tree.elements().iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains(words)))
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

// ---- the diagram's pan -----------------------------------------------------------------------------------------------------

// ---- the file tree beside the diff ---------------------------------------------------------------------------------------
//
// At 1000x640 (a test's usual window) the Change view is 724 points wide, under the 900 the tree needs, so it hides itself and every
// test above sees the diff alone; these run at 1280x800, where the view is about 1004 wide and the tree has its 280 (the side-panel width).

impl Tree {

}

impl Script {
}

// ---- the model that makes walkthroughs: what the card says before a run, and why, whole, after a failure ----------------------------

// ---- the walkthrough player's layout: the code first, and a boundary that follows the pointer ---------------------------------------

// ---- Review tab: diff options (hide whitespace changes, wrap lines), file ticks, changed since you viewed it -----------------------------
// The fixture is `app/src/change/fixture_ws.rs`: `src/render.rs` (a reindented block with a real change and a blank line, a hunk of whitespace
// only, one 300-character line), `src/layout.rs` (a reindentation only) and `src/table.rs` (one real hunk): 22 changed lines, 17 of them whitespace.


impl Tree {

}

// ---- the split layout ----------------------------------------------------------------------------------------------------
//
// Scene `change-split` (`fixture_split`: `src/diff/pair.rs` with two hunks, and an added file) in a window wide enough for two halves beside
// the file tree. Row keys are the unified ones, by the line a row is named by: the added line of a changed pair (`f0.h0.l4` is the pair
// of lines 3 and 4 of the first hunk), the one line of any other row.

 // `for line in hunk.lines.drain(..) {` beside `drain(1..)`
 // `let joined = cells.join(" | ");` beside `join(&sep)`: words marked on both halves
 // `out.push(joined);` beside `out.push(joined.trim().to_owned());`
 // `out.push(String::new());` with nothing beside it
 // `out.dedup();` with nothing beside it
 // `out.sort();` with nothing beside it
 // `let width = column_width(rows);`

// ---- the keyboard after something floating over the view closes ---------------------------------------------------------------

// ---- the walkthrough's own buttons: a press leaves the keys with the view -----------------------------------------------------
//
// A focused button takes Space (and with it the start of every sequence, and the player's play and pause) before the window's keys do. So after
// a press on one of the transport's buttons or a card's the next Space must be the view's, and the button must not have been pressed twice.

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

// ---- jumps while whitespace changes are hidden --------------------------------------------------------------------------------
//
// `change-spaces-steps` is the whitespace fixture with "hide whitespace changes" on and a walkthrough of four steps: step 1 starts on the removed
// half of a whitespace-only pair (drawn with its added twin, line 6), step 2 on an added half, step 3 in a hunk that is one bar (`f0.h1.ws`) and
// step 4 in a file that is one (`f1.h0.ws`). A jump to a line goes to the row that stands for it and opens a bar; it never lands on a row that is not there.

// ---- the steps that ask for a close look, and the rest ----------------------------------------------------------------------

impl Tree {

}

// ---- one commit at a time -------------------------------------------------------------------------------------------------------


impl Tree {

}

// ---- the Overview: the request, its checks and the commits on one page ------------------------------------------------------------------
//
// `change-overview` is the three-commit change in Overview mode with a request (a GitLab merge request aimed at `develop`, checks of four stages
// and every status, a description in Markdown) and `change-overview-none` is the same page for a branch with no request. A scene calls no forge.

impl Tree {

}

// ---- steps with several excerpts ---------------------------------------------------------------------------------------------

// ---- the closing summary's keys over its look-closely rows, the credit mark and the picker's half mark (addendum) ------------------------

impl Tree {
}

impl Script {
}

// ==== The Change header (two rows on one grid) and the caveat marks ===============================================================================
// Task F, slice "header": `change-header` (44 pt: the source picker, the request, the name, the mode switch, close), `change-subbar` (28 pt: the
// figures of the mode at the left in `change-subbar-figures`, its tools at the right in `change-subbar-tools`) and one `caveat-<site>` mark for
// every figure that is partial (the element keyed so, role `img`, labelled `Caveat: <what>`, the tooltip in `help`).

// ---- the Read layout of Walkthrough mode, the step rail's dropdown (task F) -------------------------------------------------------------

impl Tree {

}

impl Tree {
}

// ---- the uncommitted changes, and the kinds of file -------------------------------------------------------------------------------

// ---- the request's discussion ---------------------------------------------------------------------------------------------------------

// ---- sending a review ------------------------------------------------------------------------------------------------------------------------

// ---- UI/UX round 1: the audit's quick wins, each read back from the screen ---------------------------------------------------------------------

// ==== The layout scale, read back from the tree =====================================================================================================
// `change/layout.rs` names the spacing steps, the heights of controls, bands and rows and the type roles; a review of the layout measured the
// Changes view against them. These tests read the result back from `--tree` in the main scenes at three window sizes: the shared edges of the card's
// bands, the height of every button of a kind, the dialogs' distance from the window, the one size of a heading role and the header's first row.

// The confirmation (`confirm-cancel`, `confirm-ok`) is OpenCode's `DialogSize::Normal` dialog, whose buttons are its own 28 pt ones; it is not a kit control.
// The buttons of the dialogs that are OpenCode's presets (the send review, the walkthrough instructions, the notes list, the summary and "Which agent?", like the confirmation) are its own 28 pt ones.

// ==== Layout round 2: where the controls sit =======================================================================================================
// The placement changes of the layout review (P1 to P13), read back from `--tree` at three window sizes: the step arrows, the bands and the body's
// edges, the state cards' one form, the viewed box, the dialog footers, the composer's and the send preview's rows, the measures, Regenerate's slot and the
// strip that is never blank.

// ==== Layout round 3: the Play diagram, the viewed box's edge, the dialogs' height, the box's contrast ============================================

