//! Read coverage, pure. The unit is a changed line (`+` or `-`). Lockfiles, deleted files and binary files are
//! outside every total, and so are files with no changed lines at all. Port of
//! `tools/explain-mr/src/shared/coverage.ts`, plus the walkthrough step check and the closing summary.

use std::collections::{BTreeMap, BTreeSet};

use sha1::{Digest, Sha1};

use crate::model::{
    CoverageFile, DiffFile, DiffIndex, FileStatus, FileView, Hunk, HunkCoverage, HunkId, NotesFile, Step,
};
use crate::whitespace::{Ws, classify_hunk};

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

/// What a file shows next to its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Viewed,
    /// Ticked once, but its hunks are not the ones that were read.
    Changed,
}

/// Changed lines that do not count while "hide whitespace changes" is on: per hunk id, the indices (into
/// `hunk.lines`) of changed lines. Empty means nothing is excluded.
pub type Excluded = BTreeMap<HunkId, BTreeSet<u32>>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub total: Tally,
    /// Keyed by file path.
    pub files: BTreeMap<String, Tally>,
    pub hunks: BTreeMap<HunkId, HunkTally>,
    /// Excluded changed lines inside countable files.
    pub excluded: u32,
    /// Countable files with at least one countable (non-excluded changed) line.
    pub files_total: u32,
    pub files_viewed: u32,
    /// A Changed file is in `files_total` but not in `files_viewed`.
    pub files_changed: u32,
    /// By path; only files that are Viewed or Changed.
    pub ticks: BTreeMap<String, Tick>,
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

/// Digest of a file's hunks: the first 12 hex of sha1 over the hunk ids in order joined by `\n`. A tick taken at one
/// digest shows as Changed once the digest is another.
pub fn file_digest(file: &DiffFile) -> String {
    let ids: Vec<&str> = file.hunks.iter().map(|h| h.id.as_str()).collect();
    Sha1::digest(ids.join("\n").as_bytes()).iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// Whitespace-only changed lines of every countable file, both lines of a pair included.
pub fn excluded_lines(diff: &DiffIndex) -> Excluded {
    let mut out = Excluded::new();
    for file in diff.files.iter().filter(|f| is_countable(f)) {
        for hunk in &file.hunks {
            let set: BTreeSet<u32> = classify_hunk(hunk)
                .iter()
                .enumerate()
                .filter(|(_, ws)| **ws != Ws::No)
                .map(|(i, _)| i as u32)
                .collect();
            if !set.is_empty() {
                out.insert(hunk.id.clone(), set);
            }
        }
    }
    out
}

fn is_changed(hunk: &Hunk, idx: u32) -> bool {
    hunk.lines.get(idx as usize).is_some_and(|l| l.is_changed())
}

/// Whether line `idx` of the hunk is a changed line that counts.
fn counts(hunk: &Hunk, idx: u32, excluded: &Excluded) -> bool {
    is_changed(hunk, idx) && !excluded.get(&hunk.id).is_some_and(|s| s.contains(&idx))
}

fn changed_total(hunk: &Hunk, excluded: &Excluded) -> u32 {
    (0..hunk.lines.len() as u32).filter(|i| counts(hunk, *i, excluded)).count() as u32
}

/// How many counting lines of the hunk the entry has seen; every one when it is marked.
fn seen_count(hunk: &Hunk, entry: Option<&HunkCoverage>, excluded: &Excluded) -> u32 {
    match entry {
        Some(e) if e.marked => changed_total(hunk, excluded),
        Some(e) => e.seen.iter().filter(|i| counts(hunk, **i, excluded)).collect::<BTreeSet<_>>().len() as u32,
        None => 0,
    }
}

fn tally_hunk(hunk: &Hunk, entry: Option<&HunkCoverage>, countable: bool, excluded: &Excluded) -> HunkTally {
    let lines_total = changed_total(hunk, excluded);
    let lines_seen = seen_count(hunk, entry, excluded);
    let read = entry.is_some_and(|e| e.marked) || (lines_total > 0 && lines_seen == lines_total);
    HunkTally {
        tally: Tally { lines_seen, lines_total, hunks_read: u32::from(read), hunks_total: 1 },
        read,
        countable,
    }
}

/// Per hunk, per file and overall tallies. A hunk is read when it is marked or all its counting lines are seen; a
/// marked hunk counts all its counting lines as seen. Excluded lines are in no total, and a hunk whose changed lines
/// are all excluded has `lines_total == 0` like a hunk with none. Files that are not countable get a zero tally
/// (`lines_total == 0`: no bar) and add nothing to `total`.
pub fn summarize(diff: &DiffIndex, c: &CoverageFile, excluded: &Excluded) -> Summary {
    let mut out = Summary::default();
    for file in &diff.files {
        let countable = is_countable(file);
        let mut file_tally = Tally::default();
        for hunk in &file.hunks {
            let tally = tally_hunk(hunk, c.hunks.get(&hunk.id), countable, excluded);
            out.hunks.insert(hunk.id.clone(), tally);
            if !countable {
                continue;
            }
            out.excluded += excluded
                .get(&hunk.id)
                .map_or(0, |s| s.iter().filter(|i| hunk.lines.get(**i as usize).is_some_and(|l| l.is_changed())).count() as u32);
            if tally.tally.lines_total == 0 {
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
        if file_tally.lines_total > 0 {
            out.files_total += 1;
            match file_tick(file, c, excluded) {
                Some(Tick::Viewed) => {
                    out.files_viewed += 1;
                    out.ticks.insert(file.path.clone(), Tick::Viewed);
                }
                Some(Tick::Changed) => {
                    out.files_changed += 1;
                    out.ticks.insert(file.path.clone(), Tick::Changed);
                }
                None => {}
            }
        }
        out.files.insert(file.path.clone(), file_tally);
    }
    out
}

/// Hunks of the file that have at least one counting line.
fn counting_hunks<'a>(file: &'a DiffFile, excluded: &'a Excluded) -> impl Iterator<Item = &'a Hunk> {
    file.hunks.iter().filter(|h| changed_total(h, excluded) > 0)
}

/// Every countable hunk-with-counting-lines of `file` is read (marked, or every counting line seen); false for a file
/// that is not countable or has none.
pub fn all_read(file: &DiffFile, c: &CoverageFile, excluded: &Excluded) -> bool {
    if !is_countable(file) {
        return false;
    }
    let mut any = false;
    for hunk in counting_hunks(file, excluded) {
        any = true;
        if !tally_hunk(hunk, c.hunks.get(&hunk.id), true, excluded).read {
            return false;
        }
    }
    any
}

/// The tick a file shows. `None`: not countable, no counting lines, or not viewed. `Changed`: `c.files` has a viewed
/// entry whose digest is not the file's now. `Viewed`: otherwise, when every hunk is read.
pub fn file_tick(file: &DiffFile, c: &CoverageFile, excluded: &Excluded) -> Option<Tick> {
    if !is_countable(file) || counting_hunks(file, excluded).next().is_none() {
        return None;
    }
    match c.files.get(&file.path) {
        Some(v) if v.viewed && v.digest != file_digest(file) => Some(Tick::Changed),
        _ => all_read(file, c, excluded).then_some(Tick::Viewed),
    }
}

/// Keeps `c.files` honest for `file` after a mutation that touched it (dwell, marking). When every hunk is read the
/// entry is written with the current digest (which also clears Changed: the new hunks have now been read). Otherwise
/// an entry with the current digest is removed (the tick was taken off); one with another digest stays (still
/// Changed). A file that is not countable is left alone. Never touches `c.hunks`. Returns whether `c.files` changed.
pub fn sync_file(c: &mut CoverageFile, file: &DiffFile, excluded: &Excluded) -> bool {
    if !is_countable(file) {
        return false;
    }
    let digest = file_digest(file);
    if all_read(file, c, excluded) {
        let view = FileView { viewed: true, digest };
        if c.files.get(&file.path) == Some(&view) {
            return false;
        }
        c.files.insert(file.path.clone(), view);
        return true;
    }
    if c.files.get(&file.path).is_some_and(|v| v.digest == digest) {
        c.files.remove(&file.path);
        return true;
    }
    false
}

/// The person's explicit tick (box / key). `true` marks every hunk with counting lines (seen lists are kept) and syncs
/// the entry, which clears Changed. `false` takes back everything read in the file: every hunk is un-marked and loses
/// its seen lines except the excluded ones (hidden lines cannot be seen, so they keep what they had); a hunk left with
/// nothing is dropped, via flags with it; and the file's entry goes whatever its digest. Returns whether `c` changed.
pub fn set_file_viewed(c: &mut CoverageFile, file: &DiffFile, viewed: bool, excluded: &Excluded) -> bool {
    if !is_countable(file) {
        return false;
    }
    let mut changed = false;
    if viewed {
        for hunk in counting_hunks(file, excluded) {
            let entry = c.hunks.entry(hunk.id.clone()).or_default();
            if !entry.marked {
                entry.marked = true;
                changed = true;
            }
        }
        return changed | sync_file(c, file, excluded);
    }
    for hunk in &file.hunks {
        let Some(entry) = c.hunks.get_mut(&hunk.id) else { continue };
        let hidden = excluded.get(&hunk.id);
        let before = entry.clone();
        entry.marked = false;
        entry.seen.retain(|i| hidden.is_some_and(|s| s.contains(i)));
        if entry.seen.is_empty() {
            c.hunks.remove(&hunk.id);
            changed = true;
        } else if *entry != before {
            changed = true;
        }
    }
    changed | c.files.remove(&file.path).is_some()
}

/// A refresh or new range of the same branch: carries "viewed" from `old` to `new`. A countable file present in both
/// indexes that was viewed (an entry in `old_cov.files`, or its tick is Viewed) and has no entry in `new_cov.files`
/// gets one, with the old entry's digest (else the old file's digest). Same hunks then show Viewed, edited hunks show
/// Changed, and a file that was Changed stays so. Files gone from `new_index` are dropped; hunks are not touched.
/// Returns whether `new_cov.files` changed.
pub fn carry_files(
    old_index: &DiffIndex,
    old_cov: &CoverageFile,
    old_excluded: &Excluded,
    new_index: &DiffIndex,
    new_cov: &mut CoverageFile,
) -> bool {
    let mut changed = false;
    for old in old_index.files.iter().filter(|f| is_countable(f)) {
        if new_cov.files.contains_key(&old.path) || !new_index.files.iter().any(|f| f.path == old.path && is_countable(f)) {
            continue;
        }
        let digest = match old_cov.files.get(&old.path) {
            Some(v) if v.viewed => v.digest.clone(),
            _ if file_tick(old, old_cov, old_excluded) == Some(Tick::Viewed) => file_digest(old),
            _ => continue,
        };
        new_cov.files.insert(old.path.clone(), FileView { viewed: true, digest });
        changed = true;
    }
    changed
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

/// A walkthrough step counts as covered when its hunk is marked or every counting (non-excluded changed) line of its excerpt
/// (`step.line_start..=step.line_end` of the hunk) is seen. An excerpt with no changed line has nothing to see and is
/// never covered by this rule (only by marking its hunk), as is a step whose hunk is not in the diff.
pub fn step_covered(step: &Step, diff: &DiffIndex, coverage: &CoverageFile, excluded: &Excluded) -> bool {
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
        if counts(hunk, idx as u32, excluded) {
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
pub fn hunk_standings(diff: &DiffIndex, coverage: &CoverageFile, excluded: &Excluded) -> Vec<(usize, usize, Standing)> {
    let summary = summarize(diff, coverage, excluded);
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

pub fn closing_summary(diff: &DiffIndex, coverage: &CoverageFile, notes: &NotesFile, excluded: &Excluded) -> ClosingSummary {
    let summary = summarize(diff, coverage, excluded);
    let standings = hunk_standings(diff, coverage, excluded);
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
