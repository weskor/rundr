//! A third fixed, synthetic change, made for the split layout: no git, no repository on disk. Two files:
//! `src/diff/pair.rs` with two hunks and fifteen unchanged lines between them (the texts of both sides are given, so the collapsed
//! lines open in chunks), and `src/diff/hatch.rs`, an added file (one side only, so it is drawn unified even in the split layout).
//!
//! The first hunk holds a changed pair with a word that changed, a run of three removed lines and two added (two pairs and a pure
//! removal), a pure addition and a pure removal. The second holds a reindented block (whitespace only, so "hide whitespace changes" makes it
//! one plain row per pair) and a pair of long lines that differ at their ends (they wrap in a half). It is what the `change-split` scene
//! shows and what the tests of the split layout read.

use super::blobs::{Blobs, Pair};
use super::Loaded;
use rundr_explain::model::{Commit, DiffIndex, ResolvedChange};
use rundr_explain::store;
use std::path::Path;

pub const BASE: &str = "2c9e41d7a05b38f6e1d4a7c0b93f5e28d6a1c4f7";
pub const HEAD: &str = "b7f3a95d0c1e46288d5b0a3c7e91f4d26a8b0c35";

pub const PAIR: &str = "src/diff/pair.rs";
pub const HATCH: &str = "src/diff/hatch.rs";

/// The signature git puts after the first hunk of `pair.rs`.
pub const FIRST: &str = "pub fn pair_lines(hunk: &mut Hunk) {";
pub const SECOND: &str = "pub fn is_added(line: &Line) -> bool {";

/// Unchanged lines between the two hunks of `pair.rs`.
pub const GAP: u32 = 15;

/// The line the second hunk's long pair has in the old and in the new text, which wraps in a half of a split row.
pub const LONG_OLD: &str = "/// Text that is long enough to wrap inside one half of the split view: the old half says one thing and stops here, so its words differ from the new half only at the end.";
pub const LONG_NEW: &str = "/// Text that is long enough to wrap inside one half of the split view: the old half says one thing and stops here, so its words differ from the new half only at the very end of the line.";

/// A stretch of a file: lines nothing changes, or a hunk (its signature and its lines, each with the marker it has in the patch).
enum Seg {
    Fill(u32),
    Hunk(&'static str, Vec<(char, &'static str)>),
}

fn pair_segments() -> Vec<Seg> {
    let c = |t: &'static str| (' ', t);
    let del = |t: &'static str| ('-', t);
    let add = |t: &'static str| ('+', t);
    vec![
        Seg::Fill(8),
        Seg::Hunk(
            FIRST,
            vec![
                c("    // Rows are laid out by position."),
                c("    let width = column_width(rows);"),
                c("    let mut out = Vec::new();"),
                del("    for line in hunk.lines.drain(..) {"),
                add("    for line in hunk.lines.drain(1..) {"),
                c("        let cells = line.cells();"),
                del("        let joined = cells.join(\" | \");"),
                del("        out.push(joined);"),
                del("        out.push(String::new());"),
                add("        let joined = cells.join(&sep);"),
                add("        out.push(joined.trim().to_owned());"),
                c("    }"),
                add("    out.dedup();"),
                c("    let tail = out.len();"),
                del("    out.sort();"),
                c("    hunk.lines = out;"),
                c("}"),
                c(""),
            ],
        ),
        Seg::Fill(GAP),
        Seg::Hunk(
            SECOND,
            vec![
                c("    matches!(line, Line::Added(_))"),
                c("}"),
                c(""),
                del("\t\tlet a = 1;"),
                del("\t\tlet b = 2;"),
                add("        let a = 1;"),
                add("        let b = 2;"),
                c("    // The long pair."),
                del(LONG_OLD),
                add(LONG_NEW),
                c("pub fn is_removed(line: &Line) -> bool {"),
                c("    matches!(line, Line::Removed(_))"),
                c("}"),
            ],
        ),
        Seg::Fill(4),
    ]
}

/// The patch of one file's segments, and its old and new text. Line numbers come from the segments, so the `@@` lines, the two texts and the
/// hunks agree by construction.
fn render(segments: &[Seg]) -> (String, String, String) {
    let (mut patch, mut old, mut new) = (String::new(), String::new(), String::new());
    let (mut old_at, mut new_at) = (1u32, 1u32);
    for seg in segments {
        match seg {
            Seg::Fill(n) => {
                for _ in 0..*n {
                    let line = format!("// unchanged line {old_at}\n");
                    old.push_str(&line);
                    new.push_str(&line);
                    old_at += 1;
                    new_at += 1;
                }
            }
            Seg::Hunk(section, lines) => {
                let removed = lines.iter().filter(|(m, _)| *m != '+').count() as u32;
                let added = lines.iter().filter(|(m, _)| *m != '-').count() as u32;
                patch.push_str(&format!("@@ -{old_at},{removed} +{new_at},{added} @@ {section}\n"));
                for (marker, text) in lines {
                    patch.push(*marker);
                    patch.push_str(text);
                    patch.push('\n');
                    if *marker != '+' {
                        old.push_str(text);
                        old.push('\n');
                    }
                    if *marker != '-' {
                        new.push_str(text);
                        new.push('\n');
                    }
                }
                old_at += removed;
                new_at += added;
            }
        }
    }
    (patch, old, new)
}

const HATCH_TEXT: &str = concat!(
    "//! A hatch for the empty half of a split row.\n",
    "\n",
    "/// Whether a half has nothing on it.\n",
    "pub fn is_empty(half: Option<&str>) -> bool {\n",
    "    half.is_none()\n",
    "}\n",
);

/// What `git diff --unified=3 --full-index` prints for the two files.
pub fn patch() -> String {
    let (body, ..) = render(&pair_segments());
    let mut out = String::from("diff --git a/src/diff/pair.rs b/src/diff/pair.rs\nindex 3a7c1e2b5d9f40a8c6e1b7d3f2a09c84e5b6d7f1..c81d5e0a3b9f27d4e6a1c8b05f3d29e7a4c6b1d0 100644\n--- a/src/diff/pair.rs\n+++ b/src/diff/pair.rs\n");
    out.push_str(&body);
    out.push_str("diff --git a/src/diff/hatch.rs b/src/diff/hatch.rs\nnew file mode 100644\nindex 0000000000000000000000000000000000000000..e3b0c44298fc1c149afbf4c8996fb92427ae41e4\n--- /dev/null\n+++ b/src/diff/hatch.rs\n");
    out.push_str(&format!("@@ -0,0 +1,{} @@\n", HATCH_TEXT.lines().count()));
    for line in HATCH_TEXT.lines() {
        out.push('+');
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// `git diff --raw -z`.
pub fn raw_z() -> Vec<u8> {
    let mut out = Vec::new();
    for (status, path) in [("M", PAIR), ("A", HATCH)] {
        out.extend_from_slice(format!(":100644 100644 0000000 0000000 {status}\0{path}\0").as_bytes());
    }
    out
}

pub fn index() -> DiffIndex {
    rundr_explain::diff::parse(&patch(), &raw_z(), &BASE.to_owned(), &HEAD.to_owned())
}

/// The two texts of `pair.rs`, and the new text of the added file.
pub fn blobs() -> Blobs {
    let (_, old, new) = render(&pair_segments());
    Blobs::fixed(vec![Pair { path: PAIR.into(), old, new }, Pair { path: HATCH.into(), old: String::new(), new: HATCH_TEXT.into() }])
}

pub fn change() -> ResolvedChange {
    let commit = |sha: &str, subject: &str| Commit { sha: sha.to_owned(), subject: subject.to_owned(), body: String::new() };
    ResolvedChange {
        repo_root: "/work/rundr".into(),
        repo_key: "rundr-5c1e9a3f".into(),
        base: BASE.into(),
        head: HEAD.into(),
        title: "Pair the lines of a change for the split layout".into(),
        description: String::new(),
        commits: vec![commit("5e1a9c3d7b2f40861d9e3a7c5b1f8042d6e9a3c1", "Pair removed and added lines"), commit(HEAD, "Hatch the empty half")],
        pr: None,
        forge: None,
        label: "rundr feature/split-view".into(),
        against: Some("origin/main".into()),
        branch: Some("feature/split-view".into()),
        worktree: false,
    }
}

/// The change as a worker would load it, its session opened under `root`.
pub fn loaded(root: &Path) -> Loaded {
    let change = change();
    let index = index();
    let (session, warning) = match store::open_session(root, &change, &index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    Loaded { change, patch: patch(), index, blobs: blobs(), session, warning, extra: Default::default() }
}
