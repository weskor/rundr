//! A fixed, synthetic change for the `change-review` scene and the tests: no git, no repository on disk. Four files:
//! `src/review/parse.rs` with two hunks (each named by a signature) and 21 unchanged lines between them,
//! `src/review/fold.rs` (renamed from `src/review/collapse.rs`) with one hunk 26 lines down, `Cargo.lock` and a deleted
//! `src/review/legacy.rs` (both start folded). The patch is what `git diff --unified=3 --full-index` prints for them; the two texts of each of the first
//! two files are given too, so their collapsed lines can be opened. The repository has a few more files at the head (the
//! lock file, a README and three sources the change does not touch), which the file picker, the file buffer and the grep read.

use super::blobs::{Blobs, Pair};
use super::Loaded;
use rundr_explain::model::{
    AlsoFile, Cli, Commit, CoverageFile, DiffIndex, Excerpt, ExcerptNote, HunkCoverage, Look, LookKind, NodeKind, Note, NoteScope, NotesFile, ResolvedChange, RestGroup, Step, WEdge, WNode, Walkthrough,
    WalkthroughKind, WalkthroughMeta,
};
use rundr_explain::{paths, store};
use std::path::Path;

pub const BASE: &str = "1f0c2b7a94d6e3858b1b0d0c5a7e49f2a6c3d801";
pub const HEAD: &str = "9be4a07d3c15f82e6a470bd9c1e2f35a8d06b7c4";

pub const PARSE: &str = "src/review/parse.rs";
pub const FOLD: &str = "src/review/fold.rs";
/// What `fold.rs` was called at the base: the change renames it, so its file row shows the old path too.
pub const FOLD_FROM: &str = "src/review/collapse.rs";
pub const LOCK: &str = "Cargo.lock";
pub const LEGACY: &str = "src/review/legacy.rs";

/// The signature git puts after the first hunk of `parse.rs`.
#[cfg(any(test, feature = "test-support"))]
pub const PARSE_FIRST: &str = "pub fn read_header(text: &str) -> Option<Header> {";
#[cfg(any(test, feature = "test-support"))]
pub const PARSE_SECOND: &str = "pub fn read_line(raw: &str) -> Option<Line> {";
#[cfg(any(test, feature = "test-support"))]
pub const FOLD_FIRST: &str = "pub fn label(file: &File, hidden: usize) -> String {";

/// Lines the first file's two hunks leave collapsed between them.
#[cfg(any(test, feature = "test-support"))]
pub const PARSE_GAP: u32 = 21;
/// Lines above the first hunk of the second file.
#[cfg(any(test, feature = "test-support"))]
pub const FOLD_GAP: u32 = 26;

const PARSE_OLD: &str = concat!(
    "//! Reads the hunks of a patch.\n",
    "\n",
    "use crate::model::{Header, Line};\n",
    "\n",
    "/// Reads the numbers of a hunk header: `-12,4 +12,6`.\n",
    "pub fn read_header(text: &str) -> Option<Header> {\n",
    "    let text = text.strip_prefix(\"@@ -\")?;\n",
    "    let (old, rest) = text.split_once(' ')?;\n",
    "    let rest = rest.strip_prefix('+')?;\n",
    "    let (new, tail) = rest.split_once(\" @@\")?;\n",
    "    let (old_start, old_len) = split_range(old)?;\n",
    "    let (new_start, new_len) = split_range(new)?;\n",
    "    Some(Header { old_start, old_len, new_start, new_len })\n",
    "}\n",
    "\n",
    "/// Splits `12,4` into its two numbers; a lone `12` is one line.\n",
    "fn split_range(range: &str) -> Option<(u32, u32)> {\n",
    "    match range.split_once(',') {\n",
    "        Some((a, b)) => Some((a.parse().ok()?, b.parse().ok()?)),\n",
    "        None => Some((range.parse().ok()?, 1)),\n",
    "    }\n",
    "}\n",
    "\n",
    "/// Whether a line starts a file's diff.\n",
    "pub fn starts_file(line: &str) -> bool {\n",
    "    line.starts_with(\"diff --git \")\n",
    "}\n",
    "\n",
    "/// Whether a line starts a hunk.\n",
    "pub fn starts_hunk(line: &str) -> bool {\n",
    "    line.starts_with(\"@@ \")\n",
    "}\n",
    "\n",
    "/// Reads one line of a hunk's body.\n",
    "pub fn read_line(raw: &str) -> Option<Line> {\n",
    "    let mut chars = raw.chars();\n",
    "    let marker = chars.next()?;\n",
    "    let text = chars.as_str().to_owned();\n",
    "    match marker {\n",
    "        '+' => Some(Line::Added(text)),\n",
    "        '-' => Some(Line::Removed(text)),\n",
    "        ' ' => Some(Line::Context(text)),\n",
    "        _ => None,\n",
    "    }\n",
    "}\n",
);

const FOLD_OLD: &str = concat!(
    "//! Which files start folded.\n",
    "\n",
    "use crate::model::{File, Status};\n",
    "\n",
    "/// Lock files are long and say little.\n",
    "const LOCKS: &[&str] = &[\"Cargo.lock\", \"package-lock.json\", \"yarn.lock\", \"pnpm-lock.yaml\"];\n",
    "\n",
    "/// Whether `path` names a lock file.\n",
    "pub fn is_lock(path: &str) -> bool {\n",
    "    let name = path.rsplit('/').next().unwrap_or(path);\n",
    "    LOCKS.contains(&name)\n",
    "}\n",
    "\n",
    "/// Counts the files that start folded.\n",
    "pub fn count(files: &[File]) -> usize {\n",
    "    files.iter().filter(|f| starts_folded(f)).count()\n",
    "}\n",
    "\n",
    "/// Whether a file starts folded.\n",
    "pub fn starts_folded(file: &File) -> bool {\n",
    "    file.status == Status::Deleted || file.binary || is_lock(&file.path)\n",
    "}\n",
    "\n",
    "/// Names the file a fold bar belongs to.\n",
    "pub fn label(file: &File, hidden: usize) -> String {\n",
    "    let noun = if hidden == 1 { \"line\" } else { \"lines\" };\n",
    "    let name = file.path.rsplit('/').next().unwrap_or(&file.path);\n",
    "    let verb = \"collapsed\";\n",
    "    let mut out = String::new();\n",
    "    out.push_str(&format!(\"{hidden} {noun} {verb} in {name}\"));\n",
    "    out\n",
    "}\n",
    "\n",
    "/// Whether the cursor sits on a fold bar.\n",
    "pub fn on_bar(row: usize, bars: &[usize]) -> bool {\n",
    "    bars.contains(&row)\n",
    "}\n",
    "\n",
    "/// Where the next fold bar is.\n",
    "pub fn next_bar(row: usize, bars: &[usize]) -> Option<usize> {\n",
    "    bars.iter().copied().find(|b| *b > row)\n",
    "}\n",
);

/// What `git diff --unified=3 --full-index` prints for the four files.
pub fn patch() -> String {
    concat!(
        "diff --git a/src/review/parse.rs b/src/review/parse.rs\n",
        "index 3a7c1e2b5d9f40a8c6e1b7d3f2a09c84e5b6d7f1..c81d5e0a3b9f27d4e6a1c8b05f3d29e7a4c6b1d0 100644\n",
        "--- a/src/review/parse.rs\n",
        "+++ b/src/review/parse.rs\n",
        "@@ -7,10 +7,10 @@ pub fn read_header(text: &str) -> Option<Header> {\n",
        "     let text = text.strip_prefix(\"@@ -\")?;\n",
        "     let (old, rest) = text.split_once(' ')?;\n",
        "     let rest = rest.strip_prefix('+')?;\n",
        "-    let (new, tail) = rest.split_once(\" @@\")?;\n",
        "+    let (new, section) = rest.split_once(\" @@\")?;\n",
        "     let (old_start, old_len) = split_range(old)?;\n",
        "     let (new_start, new_len) = split_range(new)?;\n",
        "-    Some(Header { old_start, old_len, new_start, new_len })\n",
        "+    Some(Header { old_start, old_len, new_start, new_len, section: section.trim().to_owned() })\n",
        " }\n",
        " \n",
        " /// Splits `12,4` into its two numbers; a lone `12` is one line.\n",
        "@@ -38,8 +38,9 @@ pub fn read_line(raw: &str) -> Option<Line> {\n",
        "     let text = chars.as_str().to_owned();\n",
        "     match marker {\n",
        "         '+' => Some(Line::Added(text)),\n",
        "-        '-' => Some(Line::Removed(text)),\n",
        "+        '-' | '~' => Some(Line::Removed(text)),\n",
        "         ' ' => Some(Line::Context(text)),\n",
        "+        '\\\\' => Some(Line::NoNewline),\n",
        "         _ => None,\n",
        "     }\n",
        " }\n",
        "diff --git a/src/review/collapse.rs b/src/review/fold.rs\n",
        "similarity index 91%\n",
        "rename from src/review/collapse.rs\n",
        "rename to src/review/fold.rs\n",
        "index 52e0b9c7a1d3f48e6b2a0c95d7f1e3a8b4c62d09..0d7a3f19c5e8b2a64d1f0e9c37a5b8d2e6f4a1c3 100644\n",
        "--- a/src/review/collapse.rs\n",
        "+++ b/src/review/fold.rs\n",
        "@@ -27,7 +27,8 @@ pub fn label(file: &File, hidden: usize) -> String {\n",
        "     let name = file.path.rsplit('/').next().unwrap_or(&file.path);\n",
        "     let verb = \"collapsed\";\n",
        "     let mut out = String::new();\n",
        "-    out.push_str(&format!(\"{hidden} {noun} {verb} in {name}\"));\n",
        "+    out.push_str(&format!(\"{hidden} {noun} {verb}\"));\n",
        "+    out.push_str(&format!(\" in {name}\"));\n",
        "     out\n",
        " }\n",
        " \n",
        "diff --git a/Cargo.lock b/Cargo.lock\n",
        "index 8e2d4b6a0c1f3957d8a2e4c6b0d1f3a5978e2c4b..b5f7d9a1c3e5072948a6c8e0b2d4f6a8190c3e5d 100644\n",
        "--- a/Cargo.lock\n",
        "+++ b/Cargo.lock\n",
        "@@ -41,6 +41,6 @@ dependencies = [\n",
        " [[package]]\n",
        " name = \"sha1\"\n",
        "-version = \"0.10.6\"\n",
        "+version = \"0.11.0\"\n",
        " source = \"registry+https://github.com/rust-lang/crates.io-index\"\n",
        " dependencies = [\n",
        "  \"cfg-if\",\n",
        "diff --git a/src/review/legacy.rs b/src/review/legacy.rs\n",
        "deleted file mode 100644\n",
        "index 6a1c3e5b7d9f02486a0c2e4b6d8f1a3c5e7b9d02..0000000000000000000000000000000000000000\n",
        "--- a/src/review/legacy.rs\n",
        "+++ /dev/null\n",
        "@@ -1,3 +0,0 @@\n",
        "-//! The first review view.\n",
        "-\n",
        "-pub fn show() {}\n",
    )
    .to_owned()
}

/// `git diff --raw -z`: what the paths and statuses are read from.
pub fn raw_z() -> Vec<u8> {
    let mut out = Vec::new();
    for (status, paths) in [("M", vec![PARSE]), ("R091", vec![FOLD_FROM, FOLD]), ("M", vec![LOCK]), ("D", vec![LEGACY])] {
        out.extend_from_slice(format!(":100644 100644 0000000 0000000 {status}\0").as_bytes());
        for path in paths {
            out.extend_from_slice(format!("{path}\0").as_bytes());
        }
    }
    out
}

pub fn index() -> DiffIndex {
    rundr_explain::diff::parse(&patch(), &raw_z(), &BASE.to_owned(), &HEAD.to_owned())
}

/// The two texts of each of the first two files.
pub fn blobs() -> Blobs {
    let parse_new = PARSE_OLD
        .replace("let (new, tail) = rest", "let (new, section) = rest")
        .replace("new_len })\n", "new_len, section: section.trim().to_owned() })\n")
        .replace("        '-' => Some(Line::Removed(text)),\n", "        '-' | '~' => Some(Line::Removed(text)),\n")
        .replace("        ' ' => Some(Line::Context(text)),\n", "        ' ' => Some(Line::Context(text)),\n        '\\\\' => Some(Line::NoNewline),\n");
    let fold_new = FOLD_OLD.replace(
        "    out.push_str(&format!(\"{hidden} {noun} {verb} in {name}\"));\n",
        "    out.push_str(&format!(\"{hidden} {noun} {verb}\"));\n    out.push_str(&format!(\" in {name}\"));\n",
    );
    Blobs::fixed(vec![
        Pair { path: PARSE.into(), old: PARSE_OLD.into(), new: parse_new },
        Pair { path: FOLD.into(), old: FOLD_OLD.into(), new: fold_new },
    ])
    .with_others(others())
}

/// What is at the head besides the first two files: `Cargo.lock` (a changed file whose texts are not needed to open
/// anything, but which is there to be read), and files the change does not touch, with a few mentions of `Header` for the grep.
fn others() -> Vec<(String, String)> {
    let lock: String = (1..=40).map(|n| format!("# package {n}\n")).chain(["[[package]]\n", "name = \"sha1\"\n", "version = \"0.11.0\"\n", "source = \"registry+https://github.com/rust-lang/crates.io-index\"\n", "dependencies = [\n", " \"cfg-if\",\n", "]\n"].map(str::to_owned)).collect();
    vec![
        (LOCK.into(), lock),
        (README.into(), "# rundr-wt-signatures\n\nA worktree where each hunk of a diff is named by the signature above it.\n\nRun `cargo test` to check the review parser.\n".into()),
        (MODEL.into(), MODEL_TEXT.into()),
        (MOD.into(), MOD_TEXT.into()),
        (MAIN.into(), "use review::parse;\n\nmod model;\nmod review;\n\nfn main() {\n    let patch = std::fs::read_to_string(\"change.patch\").unwrap_or_default();\n    for line in patch.lines().filter(|l| parse::starts_hunk(l)) {\n        println!(\"{line}\");\n    }\n}\n".into()),
    ]
}

pub const README: &str = "README.md";
pub const MODEL: &str = "src/model.rs";
pub const MOD: &str = "src/review/mod.rs";
pub const MAIN: &str = "src/main.rs";

const MODEL_TEXT: &str = concat!(
    "//! What a patch is made of.\n",
    "\n",
    "/// The numbers of a hunk's header.\n",
    "#[derive(Clone, Debug, PartialEq, Eq)]\n",
    "pub struct Header {\n",
    "    pub old_start: u32,\n",
    "    pub old_len: u32,\n",
    "    pub new_start: u32,\n",
    "    pub new_len: u32,\n",
    "    pub section: String,\n",
    "}\n",
    "\n",
    "/// One line of a hunk's body.\n",
    "#[derive(Clone, Debug, PartialEq, Eq)]\n",
    "pub enum Line {\n",
    "    Added(String),\n",
    "    Removed(String),\n",
    "    Context(String),\n",
    "    NoNewline,\n",
    "}\n",
);

const MOD_TEXT: &str = concat!(
    "//! Reading a patch hunk by hunk.\n",
    "\n",
    "pub mod fold;\n",
    "pub mod parse;\n",
    "\n",
    "pub use crate::model::{Header, Line};\n",
    "\n",
    "/// A hunk: its header and its lines.\n",
    "pub struct Hunk {\n",
    "    pub header: Header,\n",
    "    pub lines: Vec<Line>,\n",
    "}\n",
);

/// The three commits the change is made of, compared with `origin/main`.
pub fn change() -> ResolvedChange {
    let commit = |sha: &str, subject: &str| Commit { sha: sha.to_owned(), subject: subject.to_owned(), body: String::new() };
    ResolvedChange {
        repo_root: "/work/rundr".into(),
        repo_key: "rundr-5c1e9a3f".into(),
        base: BASE.into(),
        head: HEAD.into(),
        title: "Name each hunk by the signature above it".into(),
        description: String::new(),
        commits: vec![
            commit("4c2e8a1f6b3d9075e1a4c8b2d6f0391e5a7c3b90", "Keep the signature git finds above each hunk"),
            commit("a3d71c5e9b2f40861d3e7a5c9b1f2048d6e3a7c1", "Fold lock files and deleted files at the start"),
            commit(HEAD, "Show the collapsed lines as a bar"),
        ],
        pr: None,
        forge: None,
        label: "rundr feature/hunk-signatures".into(),
        against: Some("origin/main".into()),
        branch: Some("feature/hunk-signatures".into()),
        worktree: false,
    }
}

/// A walkthrough of three steps over the diff: two on the first hunk of `parse.rs` (the lines that name the section, and
/// the line that carries it), and one over the unchanged lines at the top of `fold.rs`'s hunk, which has nothing to see.
/// The second hunk of `parse.rs` has no step. Its diagram has six nodes (of five kinds) and five edges, three of them with a label;
/// the first step introduces the nodes it focuses and draws two edges.
pub fn walkthrough() -> Walkthrough {
    let index = index();
    let hunk = |path: &str, h: usize| index.files.iter().find(|f| f.path == path).map(|f| f.hunks[h].clone()).expect("a hunk of the fixture");
    let step = |n: usize, title: &str, path: &str, h: usize, from: u32, to: u32, narration: &str, focus: &[&str], edges: &[(&str, &str)]| {
        let hunk = hunk(path, h);
        let excerpt = hunk.lines[from as usize..=to as usize].iter().map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect::<Vec<_>>().join("\n");
        Step {
            id: format!("s{n}"),
            title: title.to_owned(),
            narration: narration.to_owned(),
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
    let edge = |from: &str, to: &str, label: Option<&str>| WEdge { from: from.to_owned(), to: to.to_owned(), label: label.map(str::to_owned) };
    Walkthrough {
        version: Default::default(),
        kind: WalkthroughKind::Walkthrough,
        title: "Name each hunk by the signature above it".to_owned(),
        summary: "The header of a hunk keeps the text git prints after its second @@.".to_owned(),
        nodes: vec![
            node("patch", "git diff", NodeKind::External, "The patch git prints for the change."),
            node("parse", "review/parse.rs", NodeKind::File, "Reads the hunks of a patch."),
            node("read_header", "read_header()", NodeKind::Function, "Reads the numbers of a hunk header, and now the section after them."),
            node("header", "Header", NodeKind::Type, "What the parser returns for a hunk header; it gains the section."),
            node("label", "label()", NodeKind::Function, "Builds the words of a bar from a file and the lines it hides."),
            node("viewer", "Reviewer", NodeKind::Actor, "Whoever reads the change in the window."),
        ],
        edges: vec![
            edge("patch", "read_header", Some("@@ line")),
            edge("parse", "read_header", None),
            edge("read_header", "header", Some("builds")),
            edge("header", "label", Some("section")),
            edge("label", "viewer", None),
        ],
        steps: vec![
            step(
                1,
                "Keep the section git finds",
                PARSE,
                0,
                3,
                4,
                "The parser used to drop what follows the second @@ on a hunk header. Git prints the signature of the code around the hunk there, so now read_header keeps it instead of throwing it away.",
                &["patch", "read_header"],
                &[("patch", "read_header"), ("parse", "read_header")],
            ),
            step(
                2,
                "Carry it in the header",
                PARSE,
                0,
                7,
                8,
                "The header the parser returns has a new field for it. Anything that reads a hunk can ask the header for its section, with no second pass over the patch.",
                &["header"],
                &[("read_header", "header")],
            ),
            step(
                3,
                "Read the surroundings",
                FOLD,
                0,
                0,
                2,
                "The label of a collapsed bar is built from these lines, and nothing in them changed. The reviewer finally sees the signature as the hunk's title, where raw line numbers used to be.",
                &["label", "viewer"],
                &[("header", "label"), ("label", "viewer")],
            ),
        ],
        rest: Vec::new(),
        meta: WalkthroughMeta { generated_at: "2026-11-19T10:00:00.000Z".to_owned(), cli: Cli::Claude, model: Some("fixture".to_owned()), attempts: 1, base: BASE.to_owned(), head: HEAD.to_owned(), tools_off: None, fallback_reasons: None, omitted_hunks: None, cut_hunks: None, appended_files: None, stale_from: None, instructions: None },
    }
}

/// [`walkthrough`] as a model that marks what needs a person would write it: the second and the third step ask for a close look (the second
/// changes a header every caller builds, the third is the unchanged surroundings of a renamed file, where only marking the hunk reads it), and
/// the mechanical rest of the change is in two groups: the lockfile with the deleted file, and the renamed file (which the third step also
/// names: a file may be in a step and in a group). The first step has no mark.
pub fn walkthrough_look() -> Walkthrough {
    let mut w = walkthrough();
    let look = |reason: &str| Some(Look::new(reason));
    w.steps[1].look = look("Every caller that builds a Header by hand must now give a section.");
    w.steps[2].look = look("The bar's words changed with no test over them: check the wording.");
    w.rest = vec![
        RestGroup { title: "Lockfile and removal".to_owned(), note: "Cargo.lock is regenerated and legacy.rs is only deleted, so neither needs a close reading.".to_owned(), files: vec![LOCK.to_owned(), LEGACY.to_owned()] },
        RestGroup { title: "Renamed file".to_owned(), note: "fold.rs moved from collapse.rs with its text kept, apart from the label that the steps above explain.".to_owned(), files: vec![FOLD.to_owned()] },
    ];
    w
}

/// [`walkthrough_look`] and a fourth step, "Two small follow-ups", that has what a model may now write: two excerpts from two files (the
/// tilde arm of `read_line` in `parse.rs`, the two pushes of `label` in `fold.rs`), each with a caption, three notes lettered A, B and C across
/// them (one on the first excerpt, two on the second), a look of kind `contract`, `also` naming the deleted `legacy.rs` (which a rest group lists
/// too) and two questions. The other three steps are the look variant's, as they were.
pub fn walkthrough_rich() -> Walkthrough {
    let mut w = walkthrough_look();
    let index = index();
    let excerpt = |path: &str, h: usize, from: u32, to: u32, caption: &str, notes: &[(u32, &str, &str)]| {
        let hunk = index.files.iter().find(|f| f.path == path).map(|f| f.hunks[h].clone()).expect("a hunk of the fixture");
        Excerpt {
            hunk_id: hunk.id.clone(),
            hunk_ref: hunk.ref_.clone(),
            path: path.to_owned(),
            line_start: from,
            line_end: to,
            excerpt: hunk.lines[from as usize..=to as usize].iter().map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect::<Vec<_>>().join("\n"),
            caption: caption.to_owned(),
            notes: notes.iter().map(|(line, title, body)| ExcerptNote { line: *line, title: (*title).to_owned(), body: (*body).to_owned() }).collect(),
            stale: false,
        }
    };
    let mut step = Step {
        id: "s4".to_owned(),
        title: "Two small follow-ups".to_owned(),
        narration: "Two smaller edits go with the header change. The line reader now takes a tilde for a removed line, and the label of a fold bar is built in two pushes, so the file name can be dropped from it later without touching the count.".to_owned(),
        focus: vec!["parse".to_owned(), "label".to_owned()],
        edges: vec![("parse".to_owned(), "read_header".to_owned())],
        look: Some(Look { reason: "The markers the reader accepts are a contract with whatever prints the patch.".to_owned(), kind: Some(LookKind::Contract) }),
        also: vec![AlsoFile { path: LEGACY.to_owned(), note: Some("Its show() was the only other reader of the old format.".to_owned()) }],
        questions: vec!["Does anything else print a tilde in a patch?".to_owned(), "Why are the two pushes not one?".to_owned()],
        ..Step::default()
    };
    step.set_excerpts(vec![
        excerpt(PARSE, 1, 3, 4, "The reader takes a tilde as a removed line", &[(1, "Why a tilde?", "Only the minus and the plus were in the patch format.")]),
        excerpt(
            FOLD,
            0,
            3,
            5,
            "The count and the name are pushed apart",
            &[(1, "The count alone", "The bar's number no longer shares a format string with the name."), (2, "The name", "It keeps its own push, so dropping it later is a one-line delete.")],
        ),
    ]);
    w.steps.push(step);
    w
}

/// [`walkthrough_rich`] as it reads after a push, carried into the new range by `rundr_explain::lineage` and written for the head `STALE_HEAD`: the second step's
/// excerpts and the second excerpt of the fourth no longer match (they are stale: the old text stays, under an id the diff does not have), the other
/// excerpts still do, and `legacy.rs`, which the walkthrough never placed, is in the generated group "New since the walkthrough".
pub fn walkthrough_stale() -> Walkthrough {
    let mut w = walkthrough_rich();
    let outdate = |e: &mut Excerpt| {
        e.stale = true;
        e.hunk_id = "0".repeat(12);
        e.hunk_ref = "H0".to_owned();
    };
    let mut second = w.steps[1].excerpts().map(|e| e.to_excerpt()).collect::<Vec<_>>();
    second.iter_mut().for_each(outdate);
    w.steps[1].set_excerpts(second);
    let mut fourth = w.steps[3].excerpts().map(|e| e.to_excerpt()).collect::<Vec<_>>();
    fourth.iter_mut().skip(1).for_each(outdate);
    w.steps[3].set_excerpts(fourth);
    w.steps[3].also.clear();
    w.rest[0].files = vec![LOCK.to_owned()];
    w.rest.push(RestGroup { title: rundr_explain::lineage::NEW_SINCE_TITLE.to_owned(), note: rundr_explain::lineage::NEW_SINCE_NOTE.to_owned(), files: vec![LEGACY.to_owned()] });
    w.meta.stale_from = Some(rundr_explain::model::StaleFrom { base: BASE.to_owned(), head: STALE_HEAD.to_owned(), generated_at: w.meta.generated_at.clone() });
    w.meta.generated_at = "2026-11-24T10:00:00.000Z".to_owned();
    w
}

/// The head [`walkthrough_stale`] was written for: a commit before the fixture's own.
pub const STALE_HEAD: &str = "5a9c1e07f3d24b86a1c0e9d57b3f48a2c6d10e93";

/// A walkthrough the generator could only summarise: its checks failed twice, so it has no steps, nodes or edges, and says why.
pub fn summary_walkthrough() -> Walkthrough {
    Walkthrough {
        version: Default::default(),
        kind: WalkthroughKind::Summary,
        title: "Name each hunk by the signature above it".to_owned(),
        summary: "The change makes a hunk's header keep the signature git prints after its second @@, carries it in the parser's Header and shows it as the hunk's title in the viewer, where the raw line numbers were. Collapsed lines became a bar that says how many lines it hides.".to_owned(),
        nodes: Vec::new(),
        edges: Vec::new(),
        steps: Vec::new(),
        rest: Vec::new(),
        meta: WalkthroughMeta {
            generated_at: "2026-11-19T10:00:00.000Z".to_owned(),
            cli: Cli::Claude,
            model: Some("fixture".to_owned()),
            attempts: 2,
            base: BASE.to_owned(),
            head: HEAD.to_owned(),
            tools_off: None,
            fallback_reasons: Some(vec!["step s2: its excerpt is not lines 7 to 8 of hunk H2".to_owned(), "step s3: the narration has 7 words, 12 to 120 are accepted".to_owned()]),
            omitted_hunks: None,
            cut_hunks: None,
            appended_files: None,
            stale_from: None,
            instructions: None,
        },
    }
}

/// Coverage part way through: the first hunk of `parse.rs` read line by line (4 of 4 changed lines, by hand through the walkthrough's first steps),
/// one of the 3 changed lines of its second hunk, nothing of `fold.rs`: 5 of 10 lines seen, no hunk and no file viewed.
pub fn partial_coverage() -> CoverageFile {
    let index = index();
    let parse = index.files.iter().find(|f| f.path == PARSE).expect("parse.rs");
    let entry = |seen: Vec<u32>, by_hand: bool| HunkCoverage { seen, marked: false, via: rundr_explain::model::Via { review: true, walkthrough: by_hand, commit: false } };
    let mut coverage = CoverageFile::default();
    coverage.hunks.insert(parse.hunks[0].id.clone(), entry(vec![3, 4, 7, 8], true));
    coverage.hunks.insert(parse.hunks[1].id.clone(), entry(vec![3], false));
    coverage
}

/// Coverage part way through with the first hunk of `parse.rs` marked as viewed (so it is "viewed" in the summary, the
/// second hunk is "seen, not viewed" and `fold.rs`'s is not seen): 5 of 10 lines seen, 1 of 3 hunks viewed, no file viewed.
pub fn marked_coverage() -> CoverageFile {
    let mut coverage = partial_coverage();
    let index = index();
    let parse = index.files.iter().find(|f| f.path == PARSE).expect("parse.rs");
    if let Some(entry) = coverage.hunks.get_mut(&parse.hunks[0].id) {
        entry.marked = true;
    }
    coverage
}

/// Two notes: a line of the first hunk of `parse.rs` (the one that carries the section), and a selection of three lines in its
/// second hunk (the removed `'-'` arm, the arm that replaces it and the line after it: lines 41 and 42 of the new file), with
/// fixed ids and times.
pub fn two_notes() -> NotesFile {
    let index = index();
    let parse = index.files.iter().find(|f| f.path == PARSE).expect("parse.rs");
    let stamp = |n: u32| format!("2026-11-19T10:0{n}:00.000Z");
    let note = |n: u32, hunk: usize, from: u32, to: Option<u32>, body: &str| {
        let h = &parse.hunks[hunk];
        let line = &h.lines[from as usize];
        Note {
            id: format!("nfixture{n}"),
            hunk_id: h.id.clone(),
            path: PARSE.to_owned(),
            scope: NoteScope::Line,
            line_idx: Some(from),
            line_end: to,
            old_no: line.old_no,
            new_no: line.new_no,
            quote: Some(format!("{}{}", line.marker.as_char(), line.text)),
            body: body.to_owned(),
            created_at: stamp(n),
            updated_at: stamp(n),
            posted: None,
            told: None,
        }
    };
    NotesFile {
        notes: vec![
            note(1, 0, 4, None, "Is `section` trimmed anywhere else? The header keeps whatever git prints."),
            note(2, 1, 3, Some(5), "Why a tilde? Only the minus and the plus were in the patch format."),
        ],
        ..NotesFile::default()
    }
}

/// What `change-send-review` has written, with times counted back from `now_ms` so the picture reads the same on any day: the two notes of [`two_notes`]
/// (a line, and a selection of three lines that starts on a removed one), a note on a removed line, a note on the whole first hunk of `fold.rs`, a note
/// whose hunk is no longer in the change (it goes as a comment on the request, its place quoted), one written and left empty, one that was sent two hours
/// ago and has not been touched, and one that was sent and edited since (the preview offers "Send again"). Five of them are sent.
pub fn send_notes(now_ms: u64) -> NotesFile {
    let index = index();
    let at = |ago_ms: u64| store::iso_from_millis(now_ms.saturating_sub(ago_ms) as i64);
    let hours = |n: u64| n * 3_600_000;
    let mut notes = two_notes().notes;
    let mut next = 3u32;
    let mut make = |hunk: &rundr_explain::model::Hunk, path: &str, scope: NoteScope, line: Option<u32>, body: &str| {
        let line_of = line.and_then(|i| hunk.lines.get(i as usize));
        let note = Note {
            id: format!("nfixture{next}"),
            hunk_id: hunk.id.clone(),
            path: path.to_owned(),
            scope,
            line_idx: line,
            line_end: None,
            old_no: line_of.and_then(|l| l.old_no),
            new_no: line_of.and_then(|l| l.new_no),
            quote: line_of.map(|l| format!("{}{}", l.marker.as_char(), l.text)),
            body: body.to_owned(),
            created_at: at(hours(30)),
            updated_at: at(hours(30)),
            posted: None,
            told: None,
        };
        next += 1;
        note
    };
    let parse = index.files.iter().find(|f| f.path == PARSE).expect("parse.rs");
    let fold = index.files.iter().find(|f| f.path == FOLD).expect("fold.rs");
    notes.push(make(&parse.hunks[1], PARSE, NoteScope::Line, Some(3), "Was the minus arm used by anything outside this file?"));
    notes.push(make(&fold.hunks[0], FOLD, NoteScope::Hunk, None, "The new label reads well; the plural could come from one place."));
    let mut gone = make(&parse.hunks[0], "src/review/older.rs", NoteScope::Line, Some(2), "This file's reader was dropped: is the fallback still needed?");
    gone.hunk_id = "0f0f0f0f0f0f".to_owned();
    gone.line_idx = Some(2);
    gone.new_no = Some(17);
    notes.push(gone);
    notes.push(make(&parse.hunks[0], PARSE, NoteScope::Line, Some(1), "   "));
    let mark = |ago: u64| rundr_explain::model::PostMark { at: at(ago), url: Some("https://gitlab.com/acme/rundr/-/merge_requests/565".to_owned()), request_number: 565, head_sha: HEAD.to_owned() };
    let mut sent = make(&fold.hunks[0], FOLD, NoteScope::Line, Some(2), "Nit: name this after what it counts.");
    sent.posted = Some(mark(hours(2)));
    notes.push(sent);
    let mut edited = make(&parse.hunks[0], PARSE, NoteScope::Line, Some(5), "Should this keep the trailing space the header has?");
    edited.posted = Some(mark(hours(2)));
    edited.updated_at = at(hours(1));
    edited.body = "Should this keep the trailing space the header has? (I tried it: it does.)".to_owned();
    notes.push(edited);
    NotesFile { notes, ..NotesFile::default() }
}

/// How read the fixture's session is when a scene opens it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reading {
    #[default]
    Nothing,
    /// [`partial_coverage`].
    Partial,
    /// [`marked_coverage`].
    Marked,
}

/// What a scene's session holds before the view opens it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seed {
    /// The fixture's `walkthrough.json`.
    pub walkthrough: bool,
    /// [`walkthrough_look`] (steps that ask for a close look, and the rest in two groups) as `walkthrough.json` instead.
    pub look: bool,
    /// [`walkthrough_rich`] (the look variant and a fourth step with two excerpts, notes, a kind, `also` and questions) as `walkthrough.json` instead.
    pub rich: bool,
    /// [`summary_walkthrough`] as `walkthrough.json` instead.
    pub summary: bool,
    /// [`walkthrough_stale`] (the rich variant carried from an earlier head, with stale excerpts) as `walkthrough.json` instead.
    pub stale: bool,
    pub reading: Reading,
    /// [`two_notes`] as `notes.json`.
    pub notes: bool,
    /// [`fixture_mermaid::walkthrough`] (the rich variant with diagrams in the narrations, over the caps given) as `walkthrough.json` instead of any other.
    pub mermaid: Option<super::fixture_mermaid::Caps>,
}

/// The fixture's change, patch, index and blobs, with no session: what a view over it holds before any coverage or notes are read or written.
pub fn bare() -> Loaded {
    Loaded { change: change(), patch: patch(), index: index(), blobs: blobs(), session: None, warning: None, extra: Default::default() }
}

/// What `m` did before the view ticked whole files only: marks (or takes the mark off) the hunk the cursor is on. The coverage rules the tests are about
/// are the same through it.
#[cfg(any(test, feature = "test-support"))]
pub fn mark_hunk<V: super::Views>(v: &mut super::Change<V>, now: f64) -> Result<(), String> {
    use super::rows::Row;
    let Some(row) = v.row(v.nav.cursor) else { return Ok(()) };
    let Some(file) = super::index_file(&v.subject.index, &v.body.file_map, row.file()) else { return Ok(()) };
    if !rundr_explain::coverage::is_countable(file) {
        return Err(format!("{} is not counted toward coverage", file.path));
    }
    let h = match row {
        Row::Ws { h, .. } | Row::Line { h, .. } | Row::Saved { h, .. } | Row::Thread { h, .. } | Row::Compose { h, .. } => h as usize,
        Row::Bar { gap, .. } | Row::Ctx { gap, .. } => gap as usize,
        Row::File(_) | Row::Note(_) | Row::Code { .. } => return Ok(()),
    };
    if let Some(index) = v.subject.index.as_ref() {
        v.reading.cover.toggle_marked(index, file, &[h], now);
    }
    Ok(())
}

/// The fixture's change as a worker would load it, its session opened under `root` (`$RUNDR_HOME/explain`), so a scene
/// reads and writes what the app does and a second run over the same home finds what the first left. `seed` puts the
/// fixture's files in the session; coverage and notes it already has stay (a scene never overwrites what was read or written).
pub fn loaded(root: &Path, seed: Seed) -> Loaded {
    let change = change();
    if let Ok(dir) = paths::session_dir_in(root, &change) {
        if let Some(caps) = seed.mermaid {
            let _ = store::save_walkthrough(&dir, &super::fixture_mermaid::walkthrough(caps));
        } else if seed.summary {
            let _ = store::save_walkthrough(&dir, &summary_walkthrough());
        } else if seed.stale {
            let _ = store::save_walkthrough(&dir, &walkthrough_stale());
        } else if seed.rich {
            let _ = store::save_walkthrough(&dir, &walkthrough_rich());
        } else if seed.look {
            let _ = store::save_walkthrough(&dir, &walkthrough_look());
        } else if seed.walkthrough {
            let _ = store::save_walkthrough(&dir, &self::walkthrough());
        }
        if !dir.join(store::COVERAGE_FILE).exists() {
            let seeded = match seed.reading {
                Reading::Nothing => None,
                Reading::Partial => Some(partial_coverage()),
                Reading::Marked => Some(marked_coverage()),
            };
            if let Some(coverage) = seeded {
                let _ = store::save_coverage(&dir, &coverage);
            }
        }
        if seed.notes && !dir.join(store::NOTES_FILE).exists() {
            let _ = store::save_notes(&dir, &two_notes());
        }
    }
    let index = index();
    let (session, warning) = match store::open_session(root, &change, &index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    Loaded { change, patch: patch(), index, blobs: blobs(), session, warning, extra: Default::default() }
}
