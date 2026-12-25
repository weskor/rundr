//! A second fixed, synthetic change for the Diff options and the file ticks: no git, no repository on disk. Three files:
//! `src/render.rs` with three hunks (the first mixes real changes with a reindented block and an added blank line, the second is whitespace
//! only from end to end, the third adds one 300-character line), `src/layout.rs` whose only hunk is a reindentation, and `src/table.rs` with one
//! real hunk. 17 of the changed lines are whitespace only; with "hide whitespace changes" on they are in no total. It is what the
//! `change-spaces`, `change-wrap` and `change-ticks` scenes show, and what the tests of those options read.

use super::Loaded;
use super::blobs::Blobs;
use rundr_explain::model::{Cli, CoverageFile, FileView, HunkCoverage, NodeKind, Step, Via, WEdge, WNode, Walkthrough, WalkthroughKind, WalkthroughMeta};
use rundr_git::model::{Commit, DiffIndex, ResolvedChange};
use rundr_explain::{coverage, paths, store};
use std::path::Path;

pub const BASE: &str = "5d0a93e1c7b2468f0e9d3a15b7c4f2860d1e3a9b";
pub const HEAD: &str = "c40e7a29b13d85f6e0a1d9c3b7524f8e61a0d3b5";

pub const RENDER: &str = "src/render.rs";
pub const LAYOUT: &str = "src/layout.rs";
pub const TABLE: &str = "src/table.rs";

/// The words of the long line `src/render.rs` gains: 300 characters, with spaces, so it wraps at words in a column a hundred wide.
pub fn long_line() -> String {
    let words = "Draws one row of the table: every cell in its own column, the columns as wide as the widest cell of their rows, joined by a bar with a space on each side, and a newline at the end of the row so the next one starts on a line of its own";
    let mut line = format!("/// {words}");
    while line.chars().count() < 300 {
        line.push_str(" and then some");
    }
    line.chars().take(300).collect()
}

/// `git diff --unified=2 --full-index` for the three files.
pub fn patch() -> String {
    patch_for(false)
}

/// [`patch`], or, for `pushed` (the range after a commit that edits `src/layout.rs` and adds a file), that: `layout.rs` gets a second hunk, so its
/// hunks are no longer the ones that were; the first is the same hunk it was, with the same id.
fn patch_for(pushed: bool) -> String {
    let mut out = String::new();
    let mut file = |header: &str, hunks: &[(&str, Vec<(char, String)>)]| {
        out.push_str(header);
        for (at, lines) in hunks {
            out.push_str(at);
            out.push('\n');
            for (marker, text) in lines {
                out.push(*marker);
                out.push_str(text);
                out.push('\n');
            }
        }
    };
    let c = |t: &str| (' ', t.to_owned());
    let del = |t: &str| ('-', t.to_owned());
    let add = |t: &str| ('+', t.to_owned());
    file(
        "diff --git a/src/render.rs b/src/render.rs\nindex 3a7c1e2b5d9f40a8c6e1b7d3f2a09c84e5b6d7f1..c81d5e0a3b9f27d4e6a1c8b05f3d29e7a4c6b1d0 100644\n--- a/src/render.rs\n+++ b/src/render.rs\n",
        &[
            (
                "@@ -10,9 +10,11 @@ pub fn draw_rows(rows: &[Row], out: &mut String) {",
                vec![
                    c("    let width = column_width(rows);"),
                    c("    for row in rows {"),
                    del("        let cells = row.cells();"),
                    del("        let line = cells.join(\" | \");"),
                    del("        out.push_str(&line);"),
                    del("        out.push('\\n');"),
                    add("            let cells = row.cells();"),
                    add("            let line = cells.join(\" | \");"),
                    add("            out.push_str(&line);"),
                    add("            out.push('\\n');"),
                    c("    }"),
                    del("    out.truncate(out.trim_end().len());"),
                    add("    let kept = out.trim_end().len();"),
                    add("    out.truncate(kept);"),
                    add(""),
                    c("}"),
                ],
            ),
            (
                "@@ -40,5 +42,5 @@ fn column_width(rows: &[Row]) -> usize {",
                vec![
                    c("    rows.iter()"),
                    c("        .map(|r| r.cells().len())"),
                    del("        .max()  "),
                    del("\t.unwrap_or(0)"),
                    add("        .max()"),
                    add("        .unwrap_or(0)"),
                    c("}"),
                ],
            ),
            (
                "@@ -70,3 +72,4 @@ fn column_width(rows: &[Row]) -> usize {",
                vec![c("/// Draws one row of the table."), ('+', long_line()), c("pub fn draw(row: &Row) -> String {"), c("    row.cells().join(\" | \")")],
            ),
        ],
    );
    let mut layout = vec![(
        "@@ -4,5 +4,5 @@ pub struct Layout {",
        vec![
            c("/// How a table is laid out."),
            c("pub struct Layout {"),
            del("  pub width: usize,"),
            del("  pub height: usize,"),
            add("    pub width: usize,"),
            add("    pub height: usize,"),
            c("}"),
        ],
    )];
    if pushed {
        layout.push(("@@ -12,2 +12,3 @@ impl Layout {", vec![c("impl Layout {"), add("    pub const DEPTH: usize = 2;"), c("}")]));
    }
    file("diff --git a/src/layout.rs b/src/layout.rs\nindex 5b2e8c1a4d7f30962e1b8c5d3a7f0e49c6b1d2a8..0e9d4a7c3b1f58e62d0a9c4b7e3f1a25d8c6b0e7 100644\n--- a/src/layout.rs\n+++ b/src/layout.rs\n", &layout);
    file(
        "diff --git a/src/table.rs b/src/table.rs\nindex 7d3f1a9c5e2b40861d3e7a5c9b1f2048d6e3a7c1..a12c8e4f0b6d37952c1a8d4e7f3b0c69e5a2d814 100644\n--- a/src/table.rs\n+++ b/src/table.rs\n",
        &[(
            "@@ -1,4 +1,5 @@",
            vec![c("//! Rows of a table."), c(""), add("use crate::render::draw;"), c("pub struct Table {"), c("    pub rows: Vec<Row>,")],
        )],
    );
    if pushed {
        file(
            "diff --git a/src/depth.rs b/src/depth.rs\nnew file mode 100644\nindex 0000000000000000000000000000000000000000..e3b0c44298fc1c149afbf4c8996fb92427ae41e4\n--- /dev/null\n+++ b/src/depth.rs\n",
            &[("@@ -0,0 +1,2 @@", vec![add("//! How deep a table goes."), add("pub const MAX: usize = 8;")])],
        );
    }
    out
}

/// `git diff --raw -z`.
pub fn raw_z() -> Vec<u8> {
    raw_z_for(false)
}

fn raw_z_for(pushed: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut files = vec![("M", RENDER), ("M", LAYOUT), ("M", TABLE)];
    if pushed {
        files.push(("A", DEPTH));
    }
    for (status, path) in files {
        out.extend_from_slice(format!(":100644 100644 0000000 0000000 {status}\0{path}\0").as_bytes());
    }
    out
}

pub fn index() -> DiffIndex {
    rundr_git::diff::parse(&patch(), &raw_z(), &BASE.to_owned(), &HEAD.to_owned())
}

pub fn change() -> ResolvedChange {
    let commit = |sha: &str, subject: &str| Commit { sha: sha.to_owned(), subject: subject.to_owned(), body: String::new() };
    ResolvedChange {
        repo_root: "/work/rundr".into(),
        repo_key: "rundr-5c1e9a3f".into(),
        base: BASE.into(),
        head: HEAD.into(),
        title: "Tidy the table renderer".into(),
        description: String::new(),
        commits: vec![commit("9a1d4c7e2b5f80361d9e4a7c2b5f8036a1d9e4c7", "Reindent the row loop"), commit(HEAD, "Say how wide a row can be")],
        pr: None,
        forge: None,
        label: "rundr feature/table-tidy".into(),
        against: Some("origin/main".into()),
        branch: Some("feature/table-tidy".into()),
        worktree: false,
    }
}

/// What a scene's session holds before the view opens it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reading {
    #[default]
    Nothing,
    /// `src/render.rs` and `src/table.rs` ticked (every hunk of each marked, each recorded as viewed), and `src/layout.rs` recorded as viewed
    /// when its hunks were other ones: it comes up as "Changed", its box empty and its file open.
    Ticks,
    /// [`walkthrough`] as the session's `walkthrough.json`, and nothing read.
    Steps,
}

/// The change as a worker would load it, its session opened under `root`, with what `reading` says already read.
pub fn loaded(root: &Path, reading: Reading) -> Loaded {
    let change = change();
    if let Ok(dir) = paths::session_dir_in(root, &change) {
        if reading == Reading::Steps {
            let _ = store::save_walkthrough(&dir, &walkthrough());
        }
        if reading == Reading::Ticks && !dir.join(store::COVERAGE_FILE).exists() {
            let _ = store::save_coverage(&dir, &ticks());
        }
    }
    let index = index();
    let (session, warning) = match store::open_session(root, &change, &index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    Loaded { change, patch: patch(), index, blobs: Blobs::fixed(Vec::new()), session, warning, extra: Default::default() }
}

/// A walkthrough over the whitespace changes, for what a step's first line is when those are hidden: step 1 starts on the removed line of a
/// whitespace-only pair in a hunk that has real changes (`src/render.rs`, lines 2 to 5: the removed half of the reindented block, drawn with its
/// added twins), step 2 on the added line of a pair (lines 6 to 13: the twins and the real changes after them), step 3 in a hunk whose every change
/// is whitespace only (the second hunk of `src/render.rs`, lines 2 to 5: one bar while the changes are hidden) and step 4 in the only hunk of the
/// file that is a reindentation from end to end (`src/layout.rs`, lines 2 to 5).
pub fn walkthrough() -> Walkthrough {
    let index = index();
    let hunk = |path: &str, h: usize| index.files.iter().find(|f| f.path == path).map(|f| f.hunks[h].clone()).expect("a hunk of the fixture");
    let step = |n: usize, title: &str, path: &str, h: usize, from: u32, to: u32, focus: &[&str], edges: &[(&str, &str)]| {
        let hunk = hunk(path, h);
        let excerpt = hunk.lines[from as usize..=to as usize].iter().map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect::<Vec<_>>().join("\n");
        Step {
            id: format!("s{n}"),
            title: title.to_owned(),
            narration: "The loop body moves one level deeper, and nothing in it changes but the white space in front of each line, so a reader can pass over it quickly and spend the time on the lines that do change.".to_owned(),
            hunk_id: hunk.id,
            hunk_ref: hunk.ref_,
            path: path.to_owned(),
            line_start: from,
            line_end: to,
            excerpt,
            focus: focus.iter().map(|f| (*f).to_owned()).collect(),
            edges: edges.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect(),
            look: None,
            ..Step::default()
        }
    };
    let node = |id: &str, label: &str, kind: NodeKind, detail: &str| WNode { id: id.to_owned(), label: label.to_owned(), kind, detail: Some(detail.to_owned()) };
    Walkthrough {
        version: Default::default(),
        kind: WalkthroughKind::Walkthrough,
        title: "Tidy the table renderer".to_owned(),
        summary: "The row loop of the renderer is indented one level deeper and the length of the output is kept in a variable.".to_owned(),
        nodes: vec![
            node("draw_rows", "draw_rows()", NodeKind::Function, "Joins the cells of every row into one string."),
            node("column_width", "column_width()", NodeKind::Function, "Finds the widest cell of the rows."),
            node("layout", "Layout", NodeKind::Type, "How a table is laid out."),
        ],
        edges: vec![WEdge { from: "draw_rows".to_owned(), to: "column_width".to_owned(), label: None }, WEdge { from: "column_width".to_owned(), to: "layout".to_owned(), label: None }],
        steps: vec![
            step(1, "Indent the loop body", RENDER, 0, 2, 5, &["draw_rows"], &[]),
            step(2, "Keep the trimmed length", RENDER, 0, 6, 13, &["draw_rows"], &[("draw_rows", "column_width")]),
            step(3, "Indent the chain", RENDER, 1, 2, 5, &["column_width"], &[]),
            step(4, "Indent the fields", LAYOUT, 0, 2, 5, &["layout"], &[("column_width", "layout")]),
        ],
        rest: Vec::new(),
        meta: WalkthroughMeta { generated_at: "2026-11-24T10:00:00.000Z".to_owned(), cli: Cli::Claude, model: Some("fixture".to_owned()), attempts: 1, base: BASE.to_owned(), head: HEAD.to_owned(), tools_off: None, fallback_reasons: None, omitted_hunks: None, cut_hunks: None, appended_files: None, stale_from: None, instructions: None },
    }
}

/// The coverage of [`Reading::Ticks`].
pub fn ticks() -> CoverageFile {
    let index = index();
    let mut c = CoverageFile::default();
    for file in index.files.iter().filter(|f| f.path != LAYOUT) {
        for hunk in &file.hunks {
            c.hunks.insert(hunk.id.clone(), HunkCoverage { seen: Vec::new(), marked: true, via: Via { review: true, walkthrough: false, commit: false } });
        }
        c.files.insert(file.path.clone(), FileView { viewed: true, digest: coverage::file_digest(file) });
    }
    // Viewed when it had other hunks: the digest of what was seen is not the digest of what is there now.
    c.files.insert(LAYOUT.to_owned(), FileView { viewed: true, digest: "0123456789ab".to_owned() });
    c
}

/// The commit that was pushed on top of [`HEAD`]: it edits `src/layout.rs` (a second hunk) and adds [`DEPTH`]; `src/render.rs` and `src/table.rs` are
/// as they were.
#[cfg(any(test, feature = "test-support"))]
pub const HEAD_PUSHED: &str = "e7b25a0d93c16f48a2e0b7d51c3f9486a0d2e5b7";
pub const DEPTH: &str = "src/depth.rs";

/// The range after that commit, as a refresh loads it (its session is another folder than [`loaded`]'s: the base is the same, the head is not).
#[cfg(any(test, feature = "test-support"))]
pub fn pushed(root: &Path) -> Loaded {
    let mut change = change();
    change.head = HEAD_PUSHED.into();
    let patch = patch_for(true);
    let index = rundr_git::diff::parse(&patch, &raw_z_for(true), &BASE.to_owned(), &HEAD_PUSHED.to_owned());
    let (session, warning) = match store::open_session(root, &change, &index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    Loaded { change, patch, index, blobs: Blobs::fixed(Vec::new()), session, warning, extra: Default::default() }
}
