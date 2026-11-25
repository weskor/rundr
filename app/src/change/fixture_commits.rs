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

use super::blobs::{Blobs, Pair};
use super::commits::{Commits, Loader};
use super::Loaded;
use rundr_explain::blame::{Origin, OriginTable};
use rundr_explain::commits::CommitInfo;
use rundr_explain::model::{Cli, Commit, DiffIndex, NodeKind, ResolvedChange, Step, WEdge, WNode, Walkthrough, WalkthroughKind, WalkthroughMeta};
use rundr_explain::{paths, store};
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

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
        meta: WalkthroughMeta { generated_at: "2026-11-19T10:00:00.000Z".to_owned(), cli: Cli::Claude, model: Some("fixture".to_owned()), attempts: 1, base: BASE.to_owned(), head: C.to_owned(), tools_off: None, fallback_reasons: None, omitted_hunks: None, cut_hunks: None, appended_files: None },
    }
}

fn open(root: &Path, change: &ResolvedChange, piece: Piece, blobs: Blobs) -> Loaded {
    let (session, warning) = match store::open_session(root, change, &piece.index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    Loaded { change: change.clone(), patch: piece.patch, index: piece.index, blobs, session, warning }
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
