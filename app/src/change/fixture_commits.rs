//! A fixed change of three commits for the `change-commits` scene and the tests: no git, no repository on disk. A header reader is written
//! over three commits:
//!
//! - `a1…` "Add the header reader": `src/head.rs`, new, 14 lines.
//! - `b2…` "Trim the name and add is_empty": line 8 of `src/head.rs` is rewritten (so the range's line 8 was written by this commit, not by
//!   `a1…`), four lines are added at its end, and `src/util.rs` is new (5 lines).
//! - `c3…` "Merge branch 'docs' into header" (a merge, read against its first parent): line 4 of `src/util.rs` is rewritten and `README.md` is new.
//!
//! The range is `BASE..c3…`; its diff is three new files (27 added lines), each line with the commit that wrote it
//! ([`origins`]: what `git blame` gives), so reading adds up between the range and each commit as it does with git. The commits' own
//! diffs are made from the file texts below, one hunk per file, with three lines of context.

use rundr_change::blobs::{Blobs, Pair};
use rundr_change::commits::{Commits, Loader};
use rundr_change::{Extra, Loaded};
use rundr_explain::blame::{Origin, OriginTable};
use rundr_explain::commits::CommitInfo;
use rundr_explain::model::{Cli, Commit, DiffIndex, NodeKind, ResolvedChange, Step, WEdge, WNode, Walkthrough, WalkthroughKind, WalkthroughMeta};
use rundr_explain::{paths, store};
use rundr_explain::worktree::{self, Probe};
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

pub const BASE: &str = "c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00";
pub const A: &str = "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1";
pub const B: &str = "b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2";
pub const C: &str = "c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3";

pub const HEAD_RS: &str = "src/head.rs";
pub const UTIL_RS: &str = "src/util.rs";
pub const README: &str = "README.md";

fn lines(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|t| (*t).to_owned()).collect()
}

/// `src/head.rs` as `a1…` wrote it: 14 lines.
fn head_a() -> Vec<String> {
    lines(&[
        "//! Reads the header of a patch.",
        "",
        "pub struct Header {",
        "    pub name: String,",
        "}",
        "",
        "pub fn parse(text: &str) -> Header {",
        "    let name = text.lines().next().unwrap_or(\"\");",
        "    Header { name: name.to_owned() }",
        "}",
        "",
        "pub fn empty() -> Header {",
        "    Header { name: String::new() }",
        "}",
    ])
}

/// `src/head.rs` as `b2…` left it: line 8 trims, and `is_empty` follows.
fn head_b() -> Vec<String> {
    let mut text = head_a();
    text[7] = "    let name = text.lines().next().unwrap_or(\"\").trim();".to_owned();
    text.extend(lines(&["", "pub fn is_empty(header: &Header) -> bool {", "    header.name.is_empty()", "}"]));
    text
}

/// `src/util.rs` as `b2…` wrote it.
fn util_b() -> Vec<String> {
    lines(&["//! Small helpers.", "", "pub fn shout(text: &str) -> String {", "    text.to_uppercase()", "}"])
}

/// `src/util.rs` as `c3…` left it: line 4 is another line.
fn util_c() -> Vec<String> {
    let mut text = util_b();
    text[3] = "    format!(\"{}!\", text.to_uppercase())".to_owned();
    text
}

fn readme_c() -> Vec<String> {
    lines(&["# header", "", "A tiny reader for patch headers.", "Run `cargo test` to try it."])
}

/// What `git diff` prints for one file as one hunk with three lines of context; `old` is `None` for a file that is new.
fn file_diff(path: &str, old: Option<&[String]>, new: &[String], section: &str) -> String {
    let mut out = format!("diff --git a/{path} b/{path}\n");
    let Some(old) = old else {
        out.push_str(&format!("new file mode 100644\nindex 0000000000000000000000000000000000000000..1111111111111111111111111111111111111111\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{} @@\n", new.len()));
        for line in new {
            out.push_str(&format!("+{line}\n"));
        }
        return out;
    };
    // The lines kept, removed and added, in order (the longest common subsequence, as `git diff` finds changes), then hunks of three lines
    // of context, joined where their context meets.
    let (n, m) = (old.len(), new.len());
    let mut common = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            common[i][j] = if old[i] == new[j] { common[i + 1][j + 1] + 1 } else { common[i + 1][j].max(common[i][j + 1]) };
        }
    }
    let mut ops: Vec<(char, &str)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && old[i] == new[j] {
            ops.push((' ', old[i].as_str()));
            (i, j) = (i + 1, j + 1);
        } else if j == m || (i < n && common[i + 1][j] >= common[i][j + 1]) {
            ops.push(('-', old[i].as_str()));
            i += 1;
        } else {
            ops.push(('+', new[j].as_str()));
            j += 1;
        }
    }
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (at, _) in ops.iter().enumerate().filter(|(_, (kind, _))| *kind != ' ') {
        let (lo, hi) = (at.saturating_sub(3), (at + 3).min(ops.len() - 1));
        match spans.last_mut() {
            Some(last) if lo <= last.1 + 1 => last.1 = hi,
            _ => spans.push((lo, hi)),
        }
    }
    out.push_str(&format!("index 2222222222222222222222222222222222222222..3333333333333333333333333333333333333333 100644\n--- a/{path}\n+++ b/{path}\n"));
    for (lo, hi) in spans {
        let before = &ops[..lo];
        let (old_before, new_before) = (before.iter().filter(|(k, _)| *k != '+').count(), before.iter().filter(|(k, _)| *k != '-').count());
        let body = &ops[lo..=hi];
        let (old_count, new_count) = (body.iter().filter(|(k, _)| *k != '+').count(), body.iter().filter(|(k, _)| *k != '-').count());
        out.push_str(&format!("@@ -{},{} +{},{} @@ {section}\n", old_before + 1, old_count, new_before + 1, new_count));
        for (kind, line) in body {
            out.push_str(&format!("{kind}{line}\n"));
        }
    }
    out
}

/// `git diff --raw -z` for the files given as (status letter, path).
fn raw_z(files: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (status, path) in files {
        let (from, to) = if *status == "A" { ("000000", "100644") } else { ("100644", "100644") };
        out.extend_from_slice(format!(":{from} {to} 0000000 0000000 {status}\0{path}\0").as_bytes());
    }
    out
}

/// One diff of the fixture: its patch and index.
pub struct Piece {
    pub patch: String,
    pub index: DiffIndex,
}

/// One file of a diff of the fixture: its path, status letter, text before (none for a new file) and text after.
type Spec<'a> = (&'a str, &'a str, Option<Vec<String>>, Vec<String>);

fn piece(base: &str, head: &str, files: &[Spec<'_>]) -> Piece {
    let section = |path: &str| if path == UTIL_RS { "pub fn shout(text: &str) -> String {" } else { "pub fn parse(text: &str) -> Header {" };
    let patch: String = files.iter().map(|(path, _, old, new)| file_diff(path, old.as_deref(), new, if old.is_some() { section(path) } else { "" })).collect();
    let statuses: Vec<(&str, &str)> = files.iter().map(|(path, status, ..)| (*status, *path)).collect();
    let index = rundr_explain::diff::parse(&patch, &raw_z(&statuses), &base.to_owned(), &head.to_owned());
    Piece { patch, index }
}

/// `a1…` against the base.
pub fn piece_a() -> Piece {
    piece(BASE, A, &[(HEAD_RS, "A", None, head_a())])
}

/// `b2…` against `a1…`.
pub fn piece_b() -> Piece {
    piece(A, B, &[(HEAD_RS, "M", Some(head_a()), head_b()), (UTIL_RS, "A", None, util_b())])
}

/// `c3…` against its first parent, `b2…`.
pub fn piece_c() -> Piece {
    piece(B, C, &[(UTIL_RS, "M", Some(util_b()), util_c()), (README, "A", None, readme_c())])
}

/// The range: the three files as they are at the head, new.
pub fn piece_range() -> Piece {
    piece(BASE, C, &[(HEAD_RS, "A", None, head_b()), (UTIL_RS, "A", None, util_c()), (README, "A", None, readme_c())])
}

/// Where each added line of the range was written: line `n` of a file as the commit that wrote it had the file.
pub fn origins() -> OriginTable {
    let from = |commit: &str, path: &str, line: u32| Some(Origin { commit: commit.to_owned(), path: path.to_owned(), line });
    let mut files = BTreeMap::new();
    files.insert(HEAD_RS.to_owned(), (1..=18).map(|n| if n == 8 || n > 14 { from(B, HEAD_RS, n) } else { from(A, HEAD_RS, n) }).collect());
    files.insert(UTIL_RS.to_owned(), (1..=5).map(|n| if n == 4 { from(C, UTIL_RS, n) } else { from(B, UTIL_RS, n) }).collect());
    files.insert(README.to_owned(), (1..=4).map(|n| from(C, README, n)).collect());
    OriginTable::from_files(files)
}

fn pairs(files: &[(&str, Vec<String>, Vec<String>)]) -> Vec<Pair> {
    files.iter().map(|(path, old, new)| Pair { path: (*path).to_owned(), old: old.join("\n") + if old.is_empty() { "" } else { "\n" }, new: new.join("\n") + "\n" }).collect()
}

/// What the repository has at the head besides these files.
fn others() -> Vec<(String, String)> {
    vec![("src/main.rs".to_owned(), "mod head;\nmod util;\n\nfn main() {\n    println!(\"{}\", head::parse(\"name\").name);\n}\n".to_owned())]
}

fn range_change() -> ResolvedChange {
    let commit = |sha: &str, subject: &str| Commit { sha: sha.to_owned(), subject: subject.to_owned(), body: String::new() };
    ResolvedChange {
        repo_root: "/work/rundr".into(),
        repo_key: "rundr-5c1e9a3f".into(),
        base: BASE.into(),
        head: C.into(),
        title: "Read the header of a patch".into(),
        description: String::new(),
        commits: vec![commit(A, "Add the header reader"), commit(B, "Trim the name and add is_empty"), commit(C, "Merge branch 'docs' into header")],
        pr: None,
        forge: None,
        label: "rundr feature/header".into(),
        against: Some("origin/main".into()),
        branch: Some("feature/header".into()),
        worktree: false,
    }
}

/// The commits newest first, as the picker lists them: ages of 2 hours, 26 hours and 5 days (counted from the clock when this is called), figures from the
/// diffs.
pub fn infos() -> Vec<CommitInfo> {
    let now = (rundr_core::model::now_ms() / 1000) as i64;
    let info = |sha: &str, parent: &str, merge: bool, subject: &str, hours: i64, piece: &Piece| {
        let (additions, deletions) = piece.index.files.iter().fold((0, 0), |(a, d), f| (a + f.additions, d + f.deletions));
        CommitInfo { sha: sha.to_owned(), parent: Some(parent.to_owned()), merge, subject: subject.to_owned(), time: now - hours * 3600, additions, deletions }
    };
    vec![
        info(C, B, true, "Merge branch 'docs' into header", 2, &piece_c()),
        info(B, A, false, "Trim the name and add is_empty", 26, &piece_b()),
        info(A, BASE, false, "Add the header reader", 120, &piece_a()),
    ]
}

/// The walkthrough of the range: a step on `src/head.rs` (the parser) and one on `src/util.rs`.
pub fn walkthrough(index: &DiffIndex) -> Walkthrough {
    let step = |n: usize, title: &str, path: &str, from: u32, to: u32, narration: &str, focus: &[&str]| {
        let hunk = index.files.iter().find(|f| f.path == path).map(|f| f.hunks[0].clone()).expect("a hunk of the fixture");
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
            edges: Vec::new(),
            look: None,
            ..Step::default()
        }
    };
    let node = |id: &str, label: &str, kind: NodeKind| WNode { id: id.to_owned(), label: label.to_owned(), kind, detail: None };
    Walkthrough {
        version: Default::default(),
        kind: WalkthroughKind::Walkthrough,
        title: "Read the header of a patch".to_owned(),
        summary: "A small module reads the first line of a patch as its header, trims the name and shouts it.".to_owned(),
        nodes: vec![node("head", "head.rs", NodeKind::File), node("util", "util.rs", NodeKind::File)],
        edges: vec![WEdge { from: "head".to_owned(), to: "util".to_owned(), label: None }],
        steps: vec![
            step(1, "Parse and trim the name", HEAD_RS, 6, 8, "The parser takes the first line of the text as the name of the header and trims it, so a header written with spaces around it reads the same as one without. A later commit added the trim.", &["head"]),
            step(2, "Shout the name", UTIL_RS, 2, 3, "The helper turns a name into the shout the viewer prints, and the last commit puts an exclamation mark after it. It is the one place the text is changed on its way out.", &["util"]),
        ],
        rest: Vec::new(),
        meta: WalkthroughMeta { generated_at: "2026-11-19T10:00:00.000Z".to_owned(), cli: Cli::Claude, model: Some("fixture".to_owned()), attempts: 1, base: BASE.to_owned(), head: C.to_owned(), tools_off: None, fallback_reasons: None, omitted_hunks: None, cut_hunks: None, appended_files: None, stale_from: None, instructions: None },
    }
}

fn open(root: &Path, change: &ResolvedChange, piece: Piece, blobs: Blobs) -> Loaded {
    let (session, warning) = match store::open_session(root, change, &piece.index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    Loaded { change: change.clone(), patch: piece.patch, index: piece.index, blobs, session, warning, extra: Default::default() }
}

/// The range as a worker would load it, with its walkthrough saved in its session (a second run over the same `root` finds what the
/// first left read and noted).
pub fn loaded(root: &Path) -> Loaded {
    let change = range_change();
    let range = piece_range();
    if let Ok(dir) = paths::session_dir_in(root, &change) {
        let _ = store::save_walkthrough(&dir, &walkthrough(&range.index));
    }
    let blobs = Blobs::fixed(pairs(&[(HEAD_RS, Vec::new(), head_b()), (UTIL_RS, Vec::new(), util_c()), (README, Vec::new(), readme_c())])).with_others(others());
    open(root, &change, range, blobs)
}

/// One commit as a worker would load it: against its first parent, its own session under `root`.
pub fn loaded_commit(root: &Path, info: &CommitInfo) -> Result<Loaded, String> {
    let (piece, files) = match info.sha.as_str() {
        A => (piece_a(), pairs(&[(HEAD_RS, Vec::new(), head_a())])),
        B => (piece_b(), pairs(&[(HEAD_RS, head_a(), head_b()), (UTIL_RS, Vec::new(), util_b())])),
        C => (piece_c(), pairs(&[(UTIL_RS, util_b(), util_c()), (README, Vec::new(), readme_c())])),
        other => return Err(format!("{other} is not a commit of the fixture")),
    };
    let change = rundr_explain::commits::change_of(&range_change(), info);
    Ok(open(root, &change, piece, Blobs::fixed(files).with_others(others())))
}

/// What the range's view knows of its commits in the scene: the three commits, the origins of their lines, and a loader that reads them from
/// the fixture (at once) and opens their sessions under `root`.
pub fn commits(root: &Path) -> Commits {
    let root = root.to_owned();
    Commits::fixed(infos(), 3, Loader::Fixed(Rc::new(move |info: &CommitInfo| loaded_commit(&root, info))), origins())
}

// ---- the uncommitted changes, and a change with a file of every kind ----------------------------------------------------------------

/// The sha a commit of the kinds fixture has.
pub const K: &str = "d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4";

/// `src/head.rs` as the working tree has it, over the range's: line 8 reads the name another way, and `len` follows.
fn head_w() -> Vec<String> {
    let mut text = head_b();
    text[7] = "    let name = text.lines().next().map(str::trim).unwrap_or(\"\");".to_owned();
    text.extend(lines(&["", "pub fn len(header: &Header) -> usize {", "    header.name.len()", "}"]));
    text
}

/// `src/util.rs` as the working tree has it: `whisper` follows `shout`.
fn util_w() -> Vec<String> {
    let mut text = util_c();
    text.extend(lines(&["", "pub fn whisper(text: &str) -> String {", "    text.to_lowercase()", "}"]));
    text
}

fn notes_w() -> Vec<String> {
    lines(&["//! Notes the reader keeps.", "", "pub struct Note {", "    pub text: String,", "}"])
}

fn notes_test_w() -> Vec<String> {
    lines(&["use rundr::notes::Note;", "", "#[test]", "fn a_note_holds_its_text() {", "    assert_eq!(Note { text: \"x\".into() }.text, \"x\");", "}"])
}

/// What the working tree has in a scene: two tracked files changed on disk, an untracked source file and its test, an untracked image (a row that says it is not
/// shown) and a nested repository (one row, not entered). Against `C`, which HEAD is at.
pub fn loaded_worktree(root: &Path) -> Loaded {
    let change = worktree::change_of(&range_change(), &C.to_owned());
    let section = "pub fn parse(text: &str) -> Header {";
    let mut patch = file_diff(HEAD_RS, Some(&head_b()), &head_w(), section);
    patch.push_str(&file_diff(UTIL_RS, Some(&util_c()), &util_w(), "pub fn shout(text: &str) -> String {"));
    patch.push_str(&file_diff("src/notes.rs", None, &notes_w(), ""));
    patch.push_str(&file_diff("tests/notes_test.rs", None, &notes_test_w(), ""));
    for path in ["assets/logo.png", "vendor-sub"] {
        patch.push_str(&format!("diff --git a/{path} b/{path}\nnew file mode 100644\nBinary files /dev/null and b/{path} differ\n"));
    }
    let raw = raw_z(&[("M", HEAD_RS), ("M", UTIL_RS), ("A", "src/notes.rs"), ("A", "tests/notes_test.rs"), ("A", "assets/logo.png"), ("A", "vendor-sub")]);
    let index = rundr_explain::diff::parse(&patch, &raw, &C.to_owned(), &C.to_owned());
    let (session, warning) = match store::open_session(root, &change, &index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let files = pairs(&[(HEAD_RS, head_b(), head_w()), (UTIL_RS, util_c(), util_w()), ("src/notes.rs", Vec::new(), notes_w()), ("tests/notes_test.rs", Vec::new(), notes_test_w())]);
    let notices = [("assets/logo.png", "Binary file not shown"), ("vendor-sub", "A nested repository: listed, not entered")].into_iter().map(|(p, w)| (p.to_owned(), w.to_owned())).collect();
    let extra = Extra { notices, print: Some(1), ..Extra::default() };
    Loaded { change, patch, index, blobs: Blobs::fixed(files).with_others(others()), session, warning, extra }
}

/// What a scene says it found of the tree: dirty, with the figures of what [`loaded_worktree`] holds, and that loader.
pub fn worktree_state(root: &Path) -> rundr_change::uncommitted::State {
    let probe = {
        let loaded = loaded_worktree(root);
        let (additions, deletions) = loaded.index.files.iter().fold((0, 0), |(a, d), f| (a + f.additions, d + f.deletions));
        Probe { print: 1, files: loaded.index.files.len() as u32, additions, deletions }
    };
    let root = root.to_owned();
    rundr_change::uncommitted::State { probe: Some(probe), fixed: Some(Arc::new(move || Ok(loaded_worktree(&root)))), fresh: rundr_change::uncommitted::fresh::State::Fresh { shown: Some(1) }, ..Default::default() }
}

fn cargo_lock(version: &str) -> Vec<String> {
    lines(&["# This file is automatically @generated by Cargo.", "version = 3", "", "[[package]]", "name = \"header\"", version])
}

fn kinds_change() -> ResolvedChange {
    let mut change = range_change();
    change.base = A.into();
    change.head = K.into();
    change.title = "Test the header reader and write it up".into();
    change.commits = vec![Commit { sha: K.to_owned(), subject: "Test the header reader and write it up".to_owned(), body: String::new() }];
    change
}

/// A change with a file of every kind: source (`src/head.rs`, `src/util.rs`), tests (two files), generated (`Cargo.lock`, which is outside the totals, and
/// `dist/app.min.js`, which is in them), docs and config (`Cargo.toml` and a workflow). For the breakdown and for hiding test files.
pub fn loaded_kinds(root: &Path) -> Loaded {
    let change = kinds_change();
    let test_a = lines(&["use rundr::head::parse;", "", "#[test]", "fn it_reads_the_name() {", "    assert_eq!(parse(\"a\\nb\").name, \"a\");", "}"]);
    let test_b = lines(&["use rundr::util::shout;", "", "#[test]", "fn it_shouts() {", "    assert_eq!(shout(\"a\"), \"A!\");", "}", "", "#[test]", "fn it_shouts_again() {", "    assert_eq!(shout(\"b\"), \"B!\");", "}"]);
    let docs = lines(&["# header", "", "Reads the header of a patch."]);
    let ci = lines(&["name: ci", "on: push", "jobs:", "  test:", "    runs-on: ubuntu-latest", "    steps:", "      - run: cargo test"]);
    let min = lines(&["!function(){var h=1;console.log(h)}();", "//# sourceMappingURL=app.min.js.map"]);
    let toml_old = lines(&["[package]", "name = \"header\"", "version = \"0.1.0\""]);
    let toml_new = lines(&["[package]", "name = \"header\"", "version = \"0.2.0\"", "edition = \"2024\""]);
    let (lock_old, lock_new) = (cargo_lock("version = \"0.1.0\""), cargo_lock("version = \"0.2.0\""));
    let section = "pub fn parse(text: &str) -> Header {";
    let mut patch = file_diff(HEAD_RS, Some(&head_a()), &head_b(), section);
    patch.push_str(&file_diff(UTIL_RS, Some(&util_b()), &util_c(), "pub fn shout(text: &str) -> String {"));
    patch.push_str(&file_diff("tests/head_test.rs", None, &test_a, ""));
    patch.push_str(&file_diff("tests/util_test.rs", None, &test_b, ""));
    patch.push_str(&file_diff("Cargo.lock", Some(&lock_old), &lock_new, ""));
    patch.push_str(&file_diff("Cargo.toml", Some(&toml_old), &toml_new, ""));
    patch.push_str(&file_diff("dist/app.min.js", None, &min, ""));
    patch.push_str(&file_diff("docs/header.md", None, &docs, ""));
    patch.push_str(&file_diff(".github/workflows/ci.yml", None, &ci, ""));
    let raw = raw_z(&[("M", HEAD_RS), ("M", UTIL_RS), ("A", "tests/head_test.rs"), ("A", "tests/util_test.rs"), ("M", "Cargo.lock"), ("M", "Cargo.toml"), ("A", "dist/app.min.js"), ("A", "docs/header.md"), ("A", ".github/workflows/ci.yml")]);
    let index = rundr_explain::diff::parse(&patch, &raw, &A.to_owned(), &K.to_owned());
    let (session, warning) = match store::open_session(root, &change, &index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let files = pairs(&[
        (HEAD_RS, head_a(), head_b()),
        (UTIL_RS, util_b(), util_c()),
        ("tests/head_test.rs", Vec::new(), test_a),
        ("tests/util_test.rs", Vec::new(), test_b),
        ("Cargo.lock", lock_old, lock_new),
        ("Cargo.toml", toml_old, toml_new),
        ("dist/app.min.js", Vec::new(), min),
        ("docs/header.md", Vec::new(), docs),
        (".github/workflows/ci.yml", Vec::new(), ci),
    ]);
    Loaded { change, patch, index, blobs: Blobs::fixed(files).with_others(others()), session, warning, extra: Extra::default() }
}

/// The kinds fixture's one commit, for a scene's Overview: nothing opens it (a scene has the range only).
pub fn kinds_commits() -> Commits {
    let info = CommitInfo { sha: K.to_owned(), parent: Some(A.to_owned()), merge: false, subject: "Test the header reader and write it up".to_owned(), time: (rundr_core::model::now_ms() / 1000) as i64 - 3 * 3600, additions: 38, deletions: 3 };
    Commits::fixed(vec![info], 1, Loader::Fixed(Rc::new(|_: &CommitInfo| Err("the scene has the range's view only".to_owned()))), OriginTable::default())
}

// ---- files with no lines to show, and a hunk at the top of a file -----------------------------------------------------------------------

fn lib_a() -> Vec<String> {
    lines(&["pub fn open(path: &str) -> Reader {", "    let text = read(path);", "    Reader::new(&text)", "}", "", "pub fn close(reader: Reader) {", "    drop(reader);", "}", "", "pub fn size(reader: &Reader) -> usize {", "    reader.len()", "}"])
}

fn lib_b() -> Vec<String> {
    let mut text = lib_a();
    text[1] = "    let text = read(path).unwrap_or_default();".to_owned();
    text[10] = "    reader.len().max(1)".to_owned();
    text
}

/// The path of the file that is too large to read, and what the uncommitted changes' reader says of such a file (`rundr_explain::worktree`).
pub const LARGE: &str = "data/dump.json";
pub const LARGE_WORDS: &str = "Too large to show (over 2 MB)";

/// A change with a file of each kind that has no lines to show: an image that changed (binary), a file that was moved and not changed, and a file too large to
/// read (a notice of its own), beside `src/lib.rs`, whose first hunk starts on line 1. Git names no function for a hunk there; this patch does, as
/// the two hunks of it name the one the hunk below them is in, so the signature of the first has a row of its own where no "unmodified lines" row is above it.
pub fn loaded_files(root: &Path) -> Loaded {
    let mut change = range_change();
    change.title = "Move the reader and look at what is not text".into();
    let section = "pub fn open(path: &str) -> Reader {";
    let mut patch = file_diff("src/lib.rs", Some(&lib_a()), &lib_b(), section);
    // The second hunk is in `size`, not `open`.
    if let Some(at) = patch.rfind(&format!(" {section}\n")) {
        patch.replace_range(at..at + section.len() + 2, " pub fn size(reader: &Reader) -> usize {\n");
    }
    patch.push_str("diff --git a/assets/logo.png b/assets/logo.png\nindex 1111111..2222222 100644\nBinary files a/assets/logo.png and b/assets/logo.png differ\n");
    patch.push_str("diff --git a/src/old_name.rs b/src/new_name.rs\nsimilarity index 100%\nrename from src/old_name.rs\nrename to src/new_name.rs\n");
    patch.push_str(&format!("diff --git a/{LARGE} b/{LARGE}\nnew file mode 100644\nBinary files /dev/null and b/{LARGE} differ\n"));
    let mut raw = raw_z(&[("M", "src/lib.rs"), ("M", "assets/logo.png")]);
    raw.extend_from_slice(b":100644 100644 0000000 0000000 R100\0src/old_name.rs\0src/new_name.rs\0");
    raw.extend_from_slice(raw_z(&[("A", LARGE)]).as_slice());
    let index = rundr_explain::diff::parse(&patch, &raw, &BASE.to_owned(), &C.to_owned());
    let (session, warning) = match store::open_session(root, &change, &index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let notices = [(LARGE.to_owned(), LARGE_WORDS.to_owned())].into_iter().collect();
    let extra = Extra { notices, ..Extra::default() };
    Loaded { change, patch, index, blobs: Blobs::fixed(pairs(&[("src/lib.rs", lib_a(), lib_b())])).with_others(others()), session, warning, extra }
}

// ---- what changed since a snapshot ----------------------------------------------------------------------------------------------------

/// When the scenes' snapshot of "the agent stopped" was taken: 2025-11-30 14:02:00 UTC (a scene reads times in UTC). "My last look" is two hours earlier.
pub const SNAP_AT: u64 = 1_764_511_320_000;
const SNAP_ID: &str = "5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e";
const LOOK_ID: &str = "10101010101010101010101010101010101010ab";
/// The file of the capped scene that has no old text to compare with.
pub const BIG_RS: &str = "src/generated_big.rs";
pub const BIG_WORDS: &str = "Changed since the snapshot. Over 512 KB when it was taken: no copy was kept";

/// How much a scene's "Since" source holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SinceShape {
    /// Three files: `src/head.rs` edited, `src/util.rs` with a function more, and `src/notes.rs` new.
    Some,
    /// Nothing changed since the snapshot.
    Nothing,
    /// The same, and a snapshot that was capped: a file over its cap changed (a row with no lines) and some changed files were not recorded.
    Capped,
}

/// What a scene says of the snapshots: both exist (the picker's rows have their times), the loader is the fixture's, and a capped snapshot says so.
pub fn since_state(root: &Path, shape: SinceShape) -> rundr_change::since::State {
    use rundr_explain::snapshot::{Brief, Capped, Kind};
    let capped = if shape == SinceShape::Capped { Capped { files_over: 3, unkept: 1 } } else { Capped::default() };
    let root = root.to_owned();
    rundr_change::since::State {
        stopped: Some(Brief { id: SNAP_ID.to_owned(), kind: Kind::Stopped, taken_at: SNAP_AT, files: 3, capped }),
        look: Some(Brief { id: LOOK_ID.to_owned(), kind: Kind::Look, taken_at: SNAP_AT - 2 * 3_600_000, files: 1, capped: Capped::default() }),
        fixed: Some(Arc::new(move |kind| Ok(loaded_since(&root, kind, shape)))),
    }
}

/// What the working tree has since a snapshot, in a scene: against `C`, which HEAD is at. The session is named by the snapshot (`<id12>..since`).
pub fn loaded_since(root: &Path, kind: rundr_explain::snapshot::Kind, shape: SinceShape) -> Loaded {
    let mut change = worktree::change_of(&range_change(), &C.to_owned());
    change.base = if kind == rundr_explain::snapshot::Kind::Stopped { SNAP_ID } else { LOOK_ID }.to_owned();
    change.title = rundr_change::since::title(kind).to_owned();
    let (mut patch, mut statuses, mut files, mut notices) = (String::new(), Vec::new(), Vec::new(), BTreeMap::new());
    if shape != SinceShape::Nothing {
        patch.push_str(&file_diff(HEAD_RS, Some(&head_b()), &head_w(), "pub fn parse(text: &str) -> Header {"));
        patch.push_str(&file_diff(UTIL_RS, Some(&util_c()), &util_w(), "pub fn shout(text: &str) -> String {"));
        patch.push_str(&file_diff("src/notes.rs", None, &notes_w(), ""));
        statuses.extend([("M", HEAD_RS), ("M", UTIL_RS), ("A", "src/notes.rs")]);
        files.extend([(HEAD_RS, head_b(), head_w()), (UTIL_RS, util_c(), util_w()), ("src/notes.rs", Vec::new(), notes_w())]);
    }
    if shape == SinceShape::Capped {
        patch.push_str(&format!("diff --git a/{BIG_RS} b/{BIG_RS}\nindex 0000000..0000000 100644\nBinary files a/{BIG_RS} and b/{BIG_RS} differ\n"));
        statuses.push(("M", BIG_RS));
        notices.insert(BIG_RS.to_owned(), BIG_WORDS.to_owned());
    }
    let index = rundr_explain::diff::parse(&patch, &raw_z(&statuses), &change.base, &C.to_owned());
    let (session, warning) = match store::open_session(root, &change, &index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let extra = Extra { notices, print: Some(1), ..Extra::default() };
    Loaded { change, patch, index, blobs: Blobs::fixed(pairs(&files)).with_others(others()), session, warning, extra }
}
