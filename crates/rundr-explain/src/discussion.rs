//! Where a thread of the request's discussion stands against the change being read: on a row of the diff, or not.
//!
//! [`place`] is pure. A thread is placed when its position's path and line are in the range's diff (a line of a hunk on the side the position names)
//! AND the position was made against the range's head, or the line is unchanged between the commit it was made against and the range's head
//! ([`PathDrift`], built from the diff of the two commits by the diff's own lines: a context line stays, a removed line is gone, and the lines
//! between hunks shift by what the hunks above added or removed). Anything else is outdated, and is not placed inline.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

use rundr_git::change::is_sha;
use rundr_git::diff;
use rundr_forge::{Position, Side, Thread};
use rundr_git::model::{DiffFile, DiffIndex, FileStatus, Marker};

/// Where a thread is in the range's diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// Index into `DiffIndex::files`.
    pub file: usize,
    pub side: Side,
    /// The line, numbered on `side` in the range's diff.
    pub line: u32,
    /// The first line of a range, on the same side, in the range's diff.
    pub start: Option<u32>,
}

/// Why a thread with a line is not on a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The file is not in the range's diff.
    FileNotInDiff,
    /// The file is, and the line is not one of its hunks' lines.
    LineNotInDiff,
    /// The line was changed or removed between the commit the thread was made against and the range's head.
    Changed,
    /// The commit it was made against is unknown or could not be compared with the head.
    NotComparable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placement {
    Inline(Placed),
    Outdated(Why),
    /// A thread on a file as a whole: the file is in the diff, there is no line.
    File(usize),
    /// A thread on the request, not on code.
    General,
}

/// What became of one file between two commits: where each of its lines went. Built from the diff `from..to`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathDrift {
    /// The file's path at `to`.
    pub path: String,
    hunks: Vec<DriftHunk>,
}

/// One hunk as far as line numbers go.
#[derive(Clone, Debug, PartialEq, Eq)]
struct DriftHunk {
    /// The first line at `from` that the hunk covers (for a hunk that covers none, the first line after it).
    first: u32,
    /// How many lines at `from` it covers.
    covers: u32,
    /// What the hunk adds to the length of the file.
    delta: i64,
    /// The lines it keeps: `(at from, at to)`.
    kept: Vec<(u32, u32)>,
}

impl PathDrift {
    /// A file that is not in the diff `from..to`: every line is where it was.
    pub fn identity(path: &str) -> PathDrift {
        PathDrift { path: path.to_string(), hunks: Vec::new() }
    }

    /// A file the diff removes: no line of it is anywhere.
    fn gone(path: &str) -> PathDrift {
        PathDrift { path: path.to_string(), hunks: vec![DriftHunk { first: 1, covers: u32::MAX, delta: 0, kept: Vec::new() }] }
    }

    /// The file as the diff `from..to` has it; none where it is deleted (or has no lines to follow: binary, a changed type).
    pub fn of_file(file: &DiffFile) -> Option<PathDrift> {
        if file.status == FileStatus::Deleted || file.binary || file.typechange {
            return None;
        }
        let hunks = file
            .hunks
            .iter()
            .map(|h| DriftHunk {
                // A pure insertion's `old_start` is the line before it: it covers nothing, and the lines after it start one further on.
                first: if h.old_lines == 0 { h.old_start + 1 } else { h.old_start },
                covers: h.old_lines,
                delta: i64::from(h.new_lines) - i64::from(h.old_lines),
                kept: h.lines.iter().filter(|l| l.marker == Marker::Context).filter_map(|l| Some((l.old_no?, l.new_no?))).collect(),
            })
            .collect();
        Some(PathDrift { path: file.path.clone(), hunks })
    }

    /// Where line `line` (numbered at `from`) is at `to`: none where it was changed or removed.
    pub fn map(&self, line: u32) -> Option<u32> {
        let mut shift = 0i64;
        for h in &self.hunks {
            if line < h.first {
                break;
            }
            if line - h.first < h.covers {
                return h.kept.iter().find(|(old, _)| *old == line).map(|(_, new)| *new);
            }
            shift += h.delta;
        }
        u32::try_from(i64::from(line) + shift).ok()
    }
}

/// How two commits' differences are asked for: `(from, to, path at from)`; none where it cannot be told.
pub type DriftFn<'a> = &'a dyn Fn(&str, &str, &str) -> Option<PathDrift>;

/// Whether two commit ids name the same commit: equal, or one is at least seven characters of the other.
fn same_commit(a: &str, b: &str) -> bool {
    let n = a.len().min(b.len());
    n >= 7 && a.as_bytes()[..n].eq_ignore_ascii_case(&b.as_bytes()[..n])
}

/// The file of `diff` a position on `side` is in. A thread on the new side names the file by its path at the head, one on the old side by its path
/// at the base.
fn file_of(diff: &DiffIndex, side: Side, path: &str, old_path: Option<&str>) -> Option<usize> {
    match side {
        Side::New => diff.files.iter().position(|f| f.path == path),
        Side::Old => {
            let want = old_path.unwrap_or(path);
            diff.files.iter().position(|f| f.old_path.as_deref().unwrap_or(&f.path) == want)
        }
    }
}

/// Whether `line` is a row of the file's hunks on `side`: an added or unchanged line on the new side, a removed or unchanged one on the old.
fn on_row(file: &DiffFile, side: Side, line: u32) -> bool {
    file.hunks.iter().flat_map(|h| &h.lines).any(|l| match side {
        Side::New => l.marker != Marker::Del && l.new_no == Some(line),
        Side::Old => l.marker != Marker::Add && l.old_no == Some(line),
    })
}

/// `line` (and a range's `start`) in the file of `diff` found by `file_of`, as a row, or why it is not one.
fn inline(diff: &DiffIndex, side: Side, path: &str, old_path: Option<&str>, line: u32, start: Option<u32>) -> Placement {
    let Some(file) = file_of(diff, side, path, old_path) else { return Placement::Outdated(Why::FileNotInDiff) };
    if on_row(&diff.files[file], side, line) { Placement::Inline(Placed { file, side, line, start }) } else { Placement::Outdated(Why::LineNotInDiff) }
}

fn place_line(pos: &Position, line: u32, diff: &DiffIndex, drift: DriftFn<'_>) -> Placement {
    let side = pos.side;
    let (made_at, range_at) = match side {
        Side::New => (pos.head_sha.as_deref(), diff.head.as_str()),
        Side::Old => (pos.base_sha.as_deref(), diff.base.as_str()),
    };
    // An old-side position that does not say its base is as good as the head it was made against.
    let exact = match made_at {
        Some(sha) => same_commit(sha, range_at),
        None => side == Side::Old && pos.head_sha.as_deref().is_some_and(|h| same_commit(h, &diff.head)),
    };
    if exact {
        return inline(diff, side, &pos.path, pos.old_path.as_deref(), line, pos.start);
    }
    let Some(from) = made_at else { return Placement::Outdated(Why::NotComparable) };
    let path_at_from = match side {
        Side::New => pos.path.as_str(),
        Side::Old => pos.old_path.as_deref().unwrap_or(&pos.path),
    };
    let Some(moved) = drift(from, range_at, path_at_from) else { return Placement::Outdated(Why::NotComparable) };
    let Some(line) = moved.map(line) else { return Placement::Outdated(Why::Changed) };
    // A range whose first line was changed keeps its last line only.
    let start = pos.start.and_then(|s| moved.map(s));
    inline(diff, side, &moved.path, None, line, start)
}

/// Where `thread` stands against `diff`.
pub fn place(thread: &Thread, diff: &DiffIndex, drift: DriftFn<'_>) -> Placement {
    let Some(pos) = &thread.position else { return Placement::General };
    match pos.line {
        Some(line) => place_line(pos, line, diff, drift),
        None => match diff.files.iter().position(|f| f.path == pos.path || f.old_path.as_deref() == Some(&pos.path)) {
            Some(file) => Placement::File(file),
            None => Placement::Outdated(Why::FileNotInDiff),
        },
    }
}

/// `place` for every thread, in the same order.
pub fn place_all(threads: &[Thread], diff: &DiffIndex, drift: DriftFn<'_>) -> Vec<Placement> {
    threads.iter().map(|t| place(t, diff, drift)).collect()
}

/// The most pairs of commits [`place_in_repo`] compares for one set of threads; more are "not comparable".
pub const MOST_PAIRS: usize = 8;

/// Places every thread against `diff` with the real repository at `root`: the diffs between commits are read with `git diff` (once per pair,
/// at most [`MOST_PAIRS`] pairs) only for threads that were not made against the range's own head. Blocks: call it on a worker thread.
pub fn place_in_repo(root: &Path, threads: &[Thread], diff: &DiffIndex) -> Vec<Placement> {
    let pairs: RefCell<HashMap<(String, String), Option<DiffIndex>>> = RefCell::new(HashMap::new());
    let drift = |from: &str, to: &str, path: &str| -> Option<PathDrift> {
        if !is_sha(from) || !is_sha(to) {
            return None;
        }
        let key = (from.to_string(), to.to_string());
        let mut pairs = pairs.borrow_mut();
        if !pairs.contains_key(&key) {
            if pairs.len() >= MOST_PAIRS {
                return None;
            }
            let loaded = diff::load(root, &key.0, &key.1).ok().map(|(_, index)| index);
            pairs.insert(key.clone(), loaded);
        }
        let index = pairs.get(&key)?.as_ref()?;
        Some(match index.files.iter().find(|f| f.old_path.as_deref().unwrap_or(&f.path) == path) {
            Some(file) => PathDrift::of_file(file).unwrap_or_else(|| PathDrift::gone(&file.path)),
            None => PathDrift::identity(path),
        })
    };
    place_all(threads, diff, &drift)
}
