//! Golden snapshots: each scene (`app/src/scenes.rs`) is drawn headless by the real binary,
//! in light and dark, and compared with the PNG in `tests/golden/`.
//!
//! ```sh
//! cargo test -p rundr --test golden                          # compare
//! RUNDR_UPDATE_GOLDENS=1 cargo test -p rundr --test golden   # rewrite after an intended change
//! ```
//!
//! A scene is synthetic (no core, no shell), so a render depends only on the drawing. Text and
//! blending differ by platform, so the comparison runs on macOS, where the goldens are made.
//! A render that differs is copied to `target/tmp/golden-actual/`, and the failure names it.

use std::path::{Path, PathBuf};

mod common;

/// How far a channel may move before a pixel counts as different: GPU drivers differ in the
/// last bits of blending and glyph coverage; a layout or colour change moves far more.
const TOLERANCE: u8 = 12;
/// How many pixels may differ by more than that: a moved glyph or a changed colour is far over.
const BUDGET: usize = 200;

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn check(scene: &str) {
    check_sized(scene, None);
}

/// A render that missed, kept for looking at: in cargo's own scratch folder under `target`, which a failure names, not in the system's
/// temp dir. The render the test made is removed with its folder.
fn keep(actual: &Path, name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("golden-actual");
    std::fs::create_dir_all(&dir).unwrap();
    let kept = dir.join(format!("{name}-actual.png"));
    std::fs::copy(actual, &kept).unwrap();
    kept
}

/// `check` at a window size other than the usual 1000x640 (a scene that is taller than that).
fn check_sized(scene: &str, size: Option<&str>) {
    if cfg!(not(target_os = "macos")) {
        eprintln!("skipping golden {scene}: goldens are drawn on macOS");
        return;
    }
    let tmp = common::tmp::Tmp::new("golden");
    let mut misses = Vec::new();
    for theme in ["light", "dark"] {
        let name = format!("{scene}-{theme}");
        let golden = golden_dir().join(format!("{name}.png"));
        let actual = tmp.join(format!("{name}-actual.png"));
        match size {
            Some(size) => common::run(scene, theme, &[&"--size", &size, &"--snap", &actual]),
            None => common::run(scene, theme, &[&"--snap", &actual]),
        };
        if std::env::var("RUNDR_UPDATE_GOLDENS").as_deref() == Ok("1") {
            std::fs::create_dir_all(golden_dir()).unwrap();
            std::fs::copy(&actual, &golden).unwrap();
            continue;
        }
        if !golden.exists() {
            misses.push(format!("{name}: {} is missing; run with RUNDR_UPDATE_GOLDENS=1 (render at {})", golden.display(), keep(&actual, &name).display()));
            continue;
        }
        let (width, height, drawn) = common::read_png(&actual);
        let (golden_width, golden_height, expected) = common::read_png(&golden);
        if (width, height) != (golden_width, golden_height) {
            misses.push(format!("{name}: size changed from {golden_width}x{golden_height} to {width}x{height}; render at {}", keep(&actual, &name).display()));
            continue;
        }
        let differing = drawn.chunks(4).zip(expected.chunks(4)).filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > TOLERANCE)).count();
        if differing > BUDGET {
            misses.push(format!("{name}: {differing} pixels differ (limit {BUDGET}); render at {}", keep(&actual, &name).display()));
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn empty() {
    check("empty");
}

#[test]
fn pane() {
    check("pane");
}

#[test]
fn split() {
    check("split");
}

#[test]
fn palette() {
    check("palette");
}

#[test]
fn toast() {
    check("toast");
}

#[test]
fn needs_you() {
    check("needs-you");
}

#[test]
fn toasts() {
    check("toasts");
}

#[test]
fn confirm() {
    check("confirm");
}

#[test]
fn peek() {
    check("peek");
}

#[test]
fn rail() {
    check("rail");
}

#[test]
fn avatars() {
    check("avatars");
}

#[test]
fn names() {
    check("names");
}

#[test]
fn trees() {
    check("trees");
}

#[test]
fn sidebar() {
    check_sized("sidebar", Some("1000x900"));
}

#[test]
fn sidebar_local() {
    check("sidebar-local");
}

// The Change view's scenes (`change-git` needs a git repository and `change-walk-file` a file a model wrote, so neither is here).

#[test]
fn change_review() {
    check("change-review");
}

#[test]
fn change_tree() {
    check_sized("change-tree", Some("1280x800"));
}

#[test]
fn change_steps() {
    check("change-steps");
}

#[test]
fn change_steps_seen() {
    check("change-steps-seen");
}

#[test]
fn change_empty() {
    check("change-empty");
}

#[test]
fn change_loading() {
    check("change-loading");
}

#[test]
fn change_notes() {
    check("change-notes");
}

#[test]
fn change_compose() {
    check("change-compose");
}

#[test]
fn change_summary() {
    check("change-summary");
}

#[test]
fn change_fill() {
    check("change-fill");
}

#[test]
fn change_bars() {
    check("change-bars");
}

#[test]
fn change_classic() {
    check("change-classic");
}

#[test]
fn change_walk() {
    check("change-walk");
}

#[test]
fn change_walk_summary() {
    check("change-walk-summary");
}

#[test]
fn change_walk_look() {
    check("change-walk-look");
}

#[test]
fn change_rest() {
    check("change-rest");
}

#[test]
fn change_read() {
    check_sized("change-read", Some("1600x1000"));
}

#[test]
fn change_read_narrow() {
    check_sized("change-read-narrow", Some("1000x700"));
}

#[test]
fn change_read_rest() {
    check_sized("change-read-rest", Some("1280x800"));
}

#[test]
fn change_stale_walk() {
    check_sized("change-stale-walk", Some("1600x1000"));
}

#[test]
fn change_summary_look() {
    check("change-summary-look");
}

#[test]
fn change_generating() {
    check("change-generating");
}

#[test]
fn change_replace_confirm() {
    check("change-replace-confirm");
}

#[test]
fn change_stale() {
    check("change-stale");
}

// The Diff options menu open under its button, and the file ticks (two files ticked and folded, one that was pushed to since it was viewed).
#[test]
fn change_options() {
    check("change-options");
}

#[test]
fn change_ticks() {
    check_sized("change-ticks", Some("1280x800"));
}

// The split layout: a changed pair with its words marked on both halves, a run with an unpaired removal, a pure addition and a pure removal
// (their empty halves), a reindent and a wrapped pair, and an added file drawn unified. It needs room for two halves.
#[test]
fn change_split() {
    check_sized("change-split", Some("1600x1000"));
}

#[test]
fn change_chips() {
    check("change-chips");
}

// The change of three commits read as All changes: the source picker at the left of the header.
#[test]
fn change_commits() {
    check_sized("change-commits", Some("1280x800"));
}

// The uncommitted changes of the worktree as the source: two tracked files changed on disk, two untracked files and two rows that say they are not shown; the
// caveat mark on the figure says what is read here does not carry into commits.
#[test]
fn change_uncommitted() {
    check_sized("change-uncommitted", Some("1280x800"));
}

// A change with a file of every kind, in Overview: the breakdown by kind under the commit.
#[test]
fn change_kinds() {
    check_sized("change-kinds", Some("1280x800"));
}

// The same in Review with "Hide test files" on: the bar at the end of the diff, the figure's mark, the tree's chips.
#[test]
fn change_tests_hidden() {
    check_sized("change-tests-hidden", Some("1280x800"));
}

#[test]
fn requests_native() {
    check_sized("requests-native", Some("1280x800"));
}

#[test]
fn change_request() {
    check_sized("change-request", Some("1280x800"));
}

// The Change view's Overview for a worktree with a merge request: its title, state, people, description (Markdown), checks and commits.
#[test]
fn change_overview() {
    check_sized("change-overview", Some("1280x800"));
}

// The same page for a branch with no request: named by its first commit, a quiet line, the commits.
#[test]
fn change_overview_none() {
    check_sized("change-overview-none", Some("1280x800"));
}

// The same request with every check passed: the Checks heading and one summary line, the discussion, the description, the commits, and the head's "⋯" menu closed.
#[test]
fn change_overview_passing() {
    check_sized("change-overview-passing", Some("1280x800"));
}

// The request's existing discussion in Review: threads under their lines (one with replies, one on a removed line, one with a picture shown as words, a
// resolved one folded to a line), a bubble in column A, "5 unresolved" in the header.
#[test]
fn change_discussion() {
    check_sized("change-discussion", Some("1280x800"));
}

// The same in the split layout (a thread is a row across both halves), and the Overview's list of every thread.
#[test]
fn change_discussion_split() {
    check_sized("change-discussion-split", Some("1600x1000"));
}

#[test]
fn change_discussion_overview() {
    check_sized("change-discussion-overview", Some("1280x800"));
}

// The Change view open behind a real tab: its tab in the strip, not selected, the panes of the first tab below.
#[test]
fn change_tab_behind() {
    check("change-tab-behind");
}

// The caveat marks (task F): a walkthrough header with marks for the hunks the model did not see, the hunk it saw cut, the lines carried over and the
// group the generator filled; Review with whitespace hidden after a refresh; the Overview over a list of checks the forge cut.
#[test]
fn change_caveats() {
    check_sized("change-caveats", Some("1280x800"));
}

#[test]
fn change_caveats_review() {
    check_sized("change-caveats-review", Some("1280x800"));
}

#[test]
fn change_caveats_overview() {
    check_sized("change-caveats-overview", Some("1280x800"));
}

// The Walkthrough written with the repository's own instructions: the quiet mark in the sub-bar (the dialog is not open; a script opens it).
#[test]
fn change_instructions() {
    check_sized("change-instructions", Some("1280x800"));
}

// Asking the agent about a selection: Review with two lines selected and the prompt open under the diff, a question typed in it.
#[test]
fn change_ask() {
    check_sized("change-ask", Some("1280x800"));
}

// Sending a review: the preview dialog over Review ("Send 5 comments to !565?", the five comments as they will be posted, what is not sent and why).
#[test]
fn change_send_review() {
    check_sized("change-send-review", Some("1280x800"));
}
