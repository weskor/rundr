//! Read coverage, pure. The unit is a changed line (`+` or `-`). Lockfiles, deleted files and binary files are
//! outside every total, and so are files with no changed lines at all. Port of
//! `tools/explain-mr/src/shared/coverage.ts`, plus the walkthrough step check and the closing summary.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::{
    CoverageFile, DiffFile, DiffIndex, FileStatus, Hunk, HunkCoverage, HunkId, NotesFile, Step,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub lines_seen: u32,
    pub lines_total: u32,
    pub hunks_read: u32,
    pub hunks_total: u32,
}

/// A hunk's own figures (`hunks_total` is 1, `hunks_read` 0 or 1). `countable: false` means the hunk belongs to a
/// lockfile, a deleted file or a binary file and is in no file or overall total.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HunkTally {
    pub tally: Tally,
    pub read: bool,
    pub countable: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub total: Tally,
    /// Keyed by file path.
    pub files: BTreeMap<String, Tally>,
    pub hunks: BTreeMap<HunkId, HunkTally>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeenVia {
    Review,
    Walkthrough,
}

/// Files whose hunks count toward coverage: not lock files, deleted files, binary files or files whose type changed.
pub fn is_countable(file: &DiffFile) -> bool {
    !file.is_lock && file.status != FileStatus::Deleted && !file.binary && !file.typechange
}

fn is_changed(hunk: &Hunk, idx: u32) -> bool {
    hunk.lines.get(idx as usize).is_some_and(|l| l.is_changed())
}

fn changed_total(hunk: &Hunk) -> u32 {
    hunk.lines.iter().filter(|l| l.is_changed()).count() as u32
}

/// How many changed lines of the hunk the entry has seen; every one when it is marked.
fn seen_count(hunk: &Hunk, entry: Option<&HunkCoverage>) -> u32 {
    match entry {
        Some(e) if e.marked => changed_total(hunk),
        Some(e) => e.seen.iter().filter(|i| is_changed(hunk, **i)).collect::<BTreeSet<_>>().len() as u32,
        None => 0,
    }
}

fn tally_hunk(hunk: &Hunk, entry: Option<&HunkCoverage>, countable: bool) -> HunkTally {
    let lines_total = changed_total(hunk);
    let lines_seen = seen_count(hunk, entry);
    let read = entry.is_some_and(|e| e.marked) || (lines_total > 0 && lines_seen == lines_total);
    HunkTally {
        tally: Tally { lines_seen, lines_total, hunks_read: u32::from(read), hunks_total: 1 },
        read,
        countable,
    }
}

/// Per hunk, per file and overall tallies. A hunk is read when it is marked or all its changed lines are seen; a
/// marked hunk counts all its changed lines as seen. Files that are not countable get a zero tally
/// (`lines_total == 0`: no bar) and add nothing to `total`.
pub fn summarize(diff: &DiffIndex, c: &CoverageFile) -> Summary {
    let mut out = Summary::default();
    for file in &diff.files {
        let countable = is_countable(file);
        let mut file_tally = Tally::default();
        for hunk in &file.hunks {
            let tally = tally_hunk(hunk, c.hunks.get(&hunk.id), countable);
            out.hunks.insert(hunk.id.clone(), tally);
            if !countable || tally.tally.lines_total == 0 {
                continue;
            }
            file_tally.lines_seen += tally.tally.lines_seen;
            file_tally.lines_total += tally.tally.lines_total;
            file_tally.hunks_read += tally.tally.hunks_read;
            file_tally.hunks_total += 1;
        }
        out.total.lines_seen += file_tally.lines_seen;
        out.total.lines_total += file_tally.lines_total;
        out.total.hunks_read += file_tally.hunks_read;
        out.total.hunks_total += file_tally.hunks_total;
        out.files.insert(file.path.clone(), file_tally);
    }
    out
}

/// Records lines of `hunk` as seen. Only indices of `+`/`-` lines are kept. Returns whether anything changed, so a
/// caller can skip a save.
pub fn mark_seen(coverage: &mut CoverageFile, hunk: &Hunk, line_idxs: &[u32], via: SeenVia) -> bool {
    let changed: Vec<u32> = line_idxs.iter().copied().filter(|i| is_changed(hunk, *i)).collect();
    if changed.is_empty() {
        return false;
    }
    let entry = coverage.hunks.entry(hunk.id.clone()).or_default();
    let had_via = match via {
        SeenVia::Review => entry.via.review,
        SeenVia::Walkthrough => entry.via.walkthrough,
    };
    let mut seen: BTreeSet<u32> = entry.seen.iter().copied().collect();
    let before = seen.len();
    seen.extend(changed);
    if had_via && seen.len() == before {
        // A fresh default entry has no via, so reaching here means the entry existed before this call.
        return false;
    }
    entry.seen = seen.into_iter().collect();
    match via {
        SeenVia::Review => entry.via.review = true,
        SeenVia::Walkthrough => entry.via.walkthrough = true,
    }
    true
}

/// Toggles `marked` on the given hunks as one group: when every one of them is already marked they are all
/// unmarked, otherwise they are all marked. Seen lines are kept either way. Returns whether anything changed.
pub fn toggle_marked<S: AsRef<str>>(coverage: &mut CoverageFile, hunk_ids: &[S]) -> bool {
    if hunk_ids.is_empty() {
        return false;
    }
    let unmark = hunk_ids.iter().all(|id| coverage.hunks.get(id.as_ref()).is_some_and(|e| e.marked));
    for id in hunk_ids {
        let id = id.as_ref();
        if !unmark {
            coverage.hunks.entry(id.to_string()).or_default().marked = true;
        } else if let Some(entry) = coverage.hunks.get_mut(id) {
            if entry.seen.is_empty() {
                coverage.hunks.remove(id);
            } else {
                entry.marked = false;
            }
        }
    }
    true
}

fn find_hunk<'a>(diff: &'a DiffIndex, id: &str) -> Option<&'a Hunk> {
    diff.files.iter().flat_map(|f| &f.hunks).find(|h| h.id == id)
}

/// A walkthrough step counts as covered when its hunk is marked or every changed line of its excerpt
/// (`step.line_start..=step.line_end` of the hunk) is seen. An excerpt with no changed line has nothing to see and is
/// never covered by this rule (only by marking its hunk), as is a step whose hunk is not in the diff.
pub fn step_covered(step: &Step, diff: &DiffIndex, coverage: &CoverageFile) -> bool {
    let Some(hunk) = find_hunk(diff, &step.hunk_id) else { return false };
    let entry = coverage.hunks.get(&hunk.id);
    if entry.is_some_and(|e| e.marked) {
        return true;
    }
    let Some(entry) = entry else { return false };
    let end = (step.line_end as usize).min(hunk.lines.len().saturating_sub(1));
    let start = step.line_start as usize;
    let mut any = false;
    for idx in start..=end {
        if hunk.lines.get(idx).is_some_and(|l| l.is_changed()) {
            any = true;
            if !entry.seen.contains(&(idx as u32)) {
                return false;
            }
        }
    }
    any
}

/// What the closing panel shows. Counts only countable hunks with changed lines, so the three hunk figures add up
/// to `summarize(..).total.hunks_total`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClosingSummary {
    /// Marked, or fully seen with a manual walkthrough step.
    pub hunks_reviewed: u32,
    /// Some or all lines seen by review dwell only, and not marked.
    pub hunks_scrolled: u32,
    /// Nothing seen.
    pub hunks_pending: u32,
    pub lines_seen: u32,
    pub lines_total: u32,
    pub notes: u32,
}

/// Where a hunk stands in the closing summary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Reviewed,
    Scrolled,
    Pending,
}

/// Every hunk the closing summary counts, as (file index, hunk index, standing) in diff order: the countable hunks that
/// have changed lines. [`closing_summary`] counts these, so the lists and the figures cannot disagree.
pub fn hunk_standings(diff: &DiffIndex, coverage: &CoverageFile) -> Vec<(usize, usize, Standing)> {
    let summary = summarize(diff, coverage);
    let mut out = Vec::new();
    for (f, file) in diff.files.iter().enumerate().filter(|(_, f)| is_countable(f)) {
        for (h, hunk) in file.hunks.iter().enumerate() {
            let Some(own) = summary.hunks.get(&hunk.id) else { continue };
            if own.tally.lines_total == 0 {
                continue;
            }
            let entry = coverage.hunks.get(&hunk.id);
            let by_walkthrough = entry.is_some_and(|e| e.via.walkthrough);
            let standing = if entry.is_some_and(|e| e.marked) || (own.read && by_walkthrough) {
                Standing::Reviewed
            } else if own.tally.lines_seen > 0 {
                Standing::Scrolled
            } else {
                Standing::Pending
            };
            out.push((f, h, standing));
        }
    }
    out
}

pub fn closing_summary(diff: &DiffIndex, coverage: &CoverageFile, notes: &NotesFile) -> ClosingSummary {
    let summary = summarize(diff, coverage);
    let standings = hunk_standings(diff, coverage);
    let count = |s: Standing| standings.iter().filter(|(_, _, standing)| *standing == s).count() as u32;
    ClosingSummary {
        hunks_reviewed: count(Standing::Reviewed),
        hunks_scrolled: count(Standing::Scrolled),
        hunks_pending: count(Standing::Pending),
        lines_seen: summary.total.lines_seen,
        lines_total: summary.total.lines_total,
        notes: notes.notes.len() as u32,
    }
}
