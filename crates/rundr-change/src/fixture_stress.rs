//! Changes of a size no one reviews by hand, generated in a loop, for the stress scenes (`rundr --scene perf-… --measure`, `app/src/scenes/perf.rs`): a diff of 10,000 changed lines over 200 files, 5,000 files
//! of one changed line, a walkthrough of 40 steps with a large diagram, and 400 threads of discussion. Nothing is read from a disk or a forge, and nothing is checked in: the same call gives the same bytes.

use super::fixture;
use crate::blobs::Blobs;
use crate::{Extra, Loaded};
use rundr_explain::discussion::{Placed, Placement};
use rundr_forge::{Discussions, Note, Position, Resolution, Side, Thread};
use rundr_git::model::{DiffIndex, Forge};
use rundr_explain::model::{Step, Walkthrough};
use std::fmt::Write as _;

fn path(f: usize) -> String {
    format!("src/d{:02}/m{f:04}.rs", f / 100)
}

/// A change of `files` files, each section of the patch written by `body` (what follows the `+++` line). The raw entries and the sections are in one order: the index pairs them by position.
fn build(files: usize, body: impl Fn(usize, &mut String)) -> Loaded {
    let (mut patch, mut raw) = (String::new(), Vec::new());
    for f in 0..files {
        let p = path(f);
        let _ = writeln!(patch, "diff --git a/{p} b/{p}\nindex {:040x}..{:040x} 100644\n--- a/{p}\n+++ b/{p}", f + 1, f + 1_000_000);
        body(f, &mut patch);
        raw.extend_from_slice(format!(":100644 100644 0000000 0000000 M\0{p}\0").as_bytes());
    }
    let index = rundr_git::diff::parse(&patch, &raw, &fixture::BASE.to_owned(), &fixture::HEAD.to_owned());
    Loaded { change: fixture::change(), patch, index, blobs: Blobs::fixed(Vec::new()), session: None, warning: None, extra: Extra::default() }
}

/// `files` files of `per` added lines each: 200 and 50 are the 10,000 changed lines.
pub fn lines(files: usize, per: usize) -> Loaded {
    build(files, |f, s| {
        let _ = writeln!(s, "@@ -0,0 +1,{per} @@");
        for i in 0..per {
            let _ = writeln!(s, "+let v{i} = {f} * {i}; // {}", "the quick brown fox ".repeat(1 + (i + f) % 3).trim_end());
        }
    })
}

/// `files` files of one changed line each: the file tree's size.
pub fn tree(files: usize) -> Loaded {
    build(files, |f, s| {
        let _ = write!(s, "@@ -1 +1 @@\n-old {f}\n+new {f}\n");
    })
}

/// The change of the fixture, for the walkthrough of [`walk`]: its steps point at its hunks.
pub fn read_loaded() -> Loaded {
    Loaded { change: fixture::change(), patch: fixture::patch(), index: fixture::index(), blobs: fixture::blobs(), session: None, warning: None, extra: Extra::default() }
}

/// A flowchart of `n` nodes in a chain: about 42 bytes a node, so 400 is under the diagram source's cap (20 KiB).
fn flow(n: usize) -> String {
    let mut s = String::from("flowchart LR\n");
    for i in 0..n {
        let _ = writeln!(s, "  n{i}[\"node {i}\"] --> n{}[\"node {}\"]", i + 1, i + 1);
    }
    s
}

/// A walkthrough of `n` steps over the fixture's hunks, every other one with a large flowchart in its narration.
pub fn walk(n: usize) -> Walkthrough {
    let rich = fixture::walkthrough_rich();
    let pool = rich.steps.clone();
    let big = flow(400);
    let steps = (0..n)
        .map(|i| {
            let base = &pool[i % pool.len()];
            let diagram = if i % 2 == 0 { format!("\n\n```mermaid\n{big}\n```") } else { String::new() };
            Step { id: format!("s{i}"), title: format!("Step {}", i + 1), narration: format!("{}{diagram}", base.narration), ..base.clone() }
        })
        .collect();
    Walkthrough { steps, ..rich }
}

/// A change of `files` files of 50 added lines with `n` threads of a request's discussion on them: the change, the threads, where each sits, and the range they were made against.
pub fn discussed(files: usize, n: usize, now_ms: u64) -> (Loaded, Discussions, Vec<Placement>, (String, String)) {
    let loaded = lines(files, 50);
    let (discussions, placed) = threads(now_ms, &loaded.index, n);
    let range = (loaded.index.base.clone(), loaded.index.head.clone());
    (loaded, discussions, placed, range)
}

/// `n` threads of a GitLab merge request on the files of `index`, one to three notes each, a quarter of them resolved, with where each sits against the diff.
pub fn threads(now_ms: u64, index: &DiffIndex, n: usize) -> (Discussions, Vec<Placement>) {
    let now = (now_ms / 1000) as i64;
    let (mut list, mut placed) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        let f = i % index.files.len();
        let line = 1 + (i % 50) as u32;
        let resolution = match i % 4 {
            0 | 1 => Resolution::Unresolved,
            2 => Resolution::NotResolvable,
            _ => Resolution::Resolved,
        };
        let notes = (0..1 + i % 3)
            .map(|k| Note {
                id: format!("n{i}-{k}"),
                author: format!("user{}", (i + k) % 9),
                created_at: Some(now - ((i * 37 + k * 11) % 500 * 600) as i64),
                body: format!("Thread {i}, note {k}: a **bold** comment with `code` and [a link](https://example.com/{i})."),
                body_cut: false,
            })
            .collect();
        let position = Position {
            path: index.files[f].path.clone(),
            old_path: None,
            side: Side::New,
            line: Some(line),
            start: None,
            base_sha: Some(fixture::BASE.to_owned()),
            start_sha: Some(fixture::BASE.to_owned()),
            head_sha: Some(fixture::HEAD.to_owned()),
        };
        list.push(Thread { id: format!("t{i}"), resolution, notes, position: Some(position) });
        placed.push(Placement::Inline(Placed { file: f, side: Side::New, line, start: None }));
    }
    (Discussions { number: 565, forge: Forge::Gitlab, threads: list, truncated: false }, placed)
}
