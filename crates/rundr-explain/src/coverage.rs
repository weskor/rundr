//! Read coverage, pure. The unit is a changed line (`+` or `-`). Lockfiles, deleted files and binary files are
//! outside every total, and so are files with no changed lines at all. Port of
//! `tools/explain-mr/src/shared/coverage.ts`, plus the walkthrough step check and the closing summary.

use std::collections::{BTreeMap, BTreeSet};

use sha1::{Digest, Sha1};

use crate::model::{
    CoverageFile, DiffFile, DiffIndex, ExcerptRef, FileStatus, FileView, Hunk, HunkCoverage, HunkId, NotesFile, Step,
};
use crate::whitespace::{Ws, classify_hunk};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub lines_seen: u32,
    pub lines_total: u32,
    /// Hunks that are viewed: marked (by `m`, or by ticking their file). Lines seen by dwell never make one.
    pub hunks_viewed: u32,
    pub hunks_total: u32,
    /// Countable files with changed lines, and how many of them are viewed (see [`Tick`]): on a total, the same two numbers as
    /// `Summary::files_total` and `files_viewed`, so a figure that is only a `Tally` (the sidebar's chip) has them; on a file, 1 and 0 or 1.
    pub files_viewed: u32,
    pub files_total: u32,
}

/// A hunk's own figures (`hunks_total` is 1, `hunks_viewed` 0 or 1). `countable: false` means the hunk belongs to a
/// lockfile, a deleted file or a binary file and is in no file or overall total.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HunkTally {
    pub tally: Tally,
    /// Marked: the hunk is viewed. Lines seen by dwell do not make it so.
    pub viewed: bool,
    pub countable: bool,
}

/// What a file shows next to its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Viewed,
    /// Ticked once, but its hunks are not the ones that were viewed.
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
    let viewed = entry.is_some_and(|e| e.marked);
    HunkTally {
        tally: Tally { lines_seen, lines_total, hunks_viewed: u32::from(viewed), hunks_total: 1, ..Tally::default() },
        viewed,
        countable,
    }
}

/// Per hunk, per file and overall tallies. A hunk is viewed when it is marked (the lines seen by dwell are a different, lesser measure); a
/// marked hunk counts all its counting lines as seen. Excluded lines are in no total, and a hunk whose changed lines
/// are all excluded has `lines_total == 0` like a hunk with none. Files that are not countable get a zero tally
/// (`lines_total == 0`: no figure) and add nothing to `total`.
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
            file_tally.hunks_viewed += tally.tally.hunks_viewed;
            file_tally.hunks_total += 1;
        }
        if file_tally.lines_total > 0 {
            file_tally.files_total = 1;
            out.files_total += 1;
            match file_tick(file, c, excluded) {
                Some(Tick::Viewed) => {
                    file_tally.files_viewed = 1;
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
        out.total.lines_seen += file_tally.lines_seen;
        out.total.lines_total += file_tally.lines_total;
        out.total.hunks_viewed += file_tally.hunks_viewed;
        out.total.hunks_total += file_tally.hunks_total;
        out.total.files_total += file_tally.files_total;
        out.total.files_viewed += file_tally.files_viewed;
        out.files.insert(file.path.clone(), file_tally);
    }
    out
}

/// Hunks of the file that have at least one counting line.
fn counting_hunks<'a>(file: &'a DiffFile, excluded: &'a Excluded) -> impl Iterator<Item = &'a Hunk> {
    file.hunks.iter().filter(|h| changed_total(h, excluded) > 0)
}

/// Every countable hunk-with-counting-lines of `file` is marked; false for a file that is not countable or has none. A hunk whose lines have
/// all been seen by dwell is not viewed: only a mark (`m`, the file's box, `M`) is.
pub fn all_viewed(file: &DiffFile, c: &CoverageFile, excluded: &Excluded) -> bool {
    if !is_countable(file) {
        return false;
    }
    let mut any = false;
    for hunk in counting_hunks(file, excluded) {
        any = true;
        if !c.hunks.get(&hunk.id).is_some_and(|e| e.marked) {
            return false;
        }
    }
    any
}

/// The files that the rule before "viewed is explicit" counted as viewed and this one does not: countable files with counting lines whose
/// every hunk is marked or has every counting line seen, and not every hunk marked (a file read through by dwell alone). Paths, in diff order.
/// What the toast "Files now count as viewed only when you tick them" is about.
pub fn read_through_unticked<'a>(diff: &'a DiffIndex, c: &CoverageFile, excluded: &Excluded) -> Vec<&'a str> {
    diff.files
        .iter()
        .filter(|f| is_countable(f) && !all_viewed(f, c, excluded))
        .filter(|f| {
            let mut any = false;
            for hunk in counting_hunks(f, excluded) {
                any = true;
                let entry = c.hunks.get(&hunk.id);
                if !(entry.is_some_and(|e| e.marked) || seen_count(hunk, entry, excluded) == changed_total(hunk, excluded)) {
                    return false;
                }
            }
            any
        })
        .map(|f| f.path.as_str())
        .collect()
}

/// The tick a file shows. `None`: not countable, no counting lines, or not viewed. `Changed`: `c.files` has a viewed
/// entry whose digest is not the file's now. `Viewed`: otherwise, when every hunk is marked (the file's box, `M`, or `m` on each hunk).
pub fn file_tick(file: &DiffFile, c: &CoverageFile, excluded: &Excluded) -> Option<Tick> {
    if !is_countable(file) || counting_hunks(file, excluded).next().is_none() {
        return None;
    }
    match c.files.get(&file.path) {
        Some(v) if v.viewed && v.digest != file_digest(file) => Some(Tick::Changed),
        _ => all_viewed(file, c, excluded).then_some(Tick::Viewed),
    }
}

/// Keeps `c.files` honest for `file` after a mutation that touched it (marking). When every hunk is marked the
/// entry is written with the current digest (which also clears Changed: the new hunks have now been viewed). Otherwise
/// an entry with the current digest is removed (the tick was taken off); one with another digest stays (still
/// Changed). A file that is not countable is left alone. Never touches `c.hunks`. Returns whether `c.files` changed.
pub fn sync_file(c: &mut CoverageFile, file: &DiffFile, excluded: &Excluded) -> bool {
    if !is_countable(file) {
        return false;
    }
    let digest = file_digest(file);
    if all_viewed(file, c, excluded) {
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
/// the entry, which clears Changed. `false` takes the marks off every hunk of the file and the file's entry goes whatever its
/// digest; the lines that were seen stay seen (a hunk left with no seen line is dropped, via flags with it). Returns whether `c` changed.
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
        if entry.marked {
            entry.marked = false;
            changed = true;
        }
        if entry.seen.is_empty() {
            c.hunks.remove(&hunk.id);
            changed = true;
        }
    }
    changed | c.files.remove(&file.path).is_some()
}

/// A refresh or new range of the same branch: carries "viewed" from `old` to `new`. A countable file present in both
/// indexes whose tick in `old_cov` is Viewed (every hunk marked) or Changed (an entry with another digest) and that has no entry in
/// `new_cov.files` gets one, with the old file's digest (Viewed) or the old entry's (Changed). Same hunks then show Viewed, edited hunks show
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
        let digest = match file_tick(old, old_cov, old_excluded) {
            Some(Tick::Viewed) => file_digest(old),
            Some(Tick::Changed) => match old_cov.files.get(&old.path) {
                Some(v) => v.digest.clone(),
                None => continue,
            },
            None => continue,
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

/// How far one excerpt of a step has been read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// Its hunk is marked, or every counting (non-excluded changed) line of it is seen.
    Read,
    /// A counting line of it is not seen, or its hunk is not in the diff.
    Unread,
    /// It has no counting line and its hunk is not marked: nothing to see.
    Nothing,
}

/// [`Reading`] of one excerpt (`excerpt.line_start..=excerpt.line_end` of its hunk).
pub fn excerpt_reading(excerpt: &ExcerptRef, diff: &DiffIndex, coverage: &CoverageFile, excluded: &Excluded) -> Reading {
    let Some(hunk) = find_hunk(diff, excerpt.hunk_id) else { return Reading::Unread };
    let entry = coverage.hunks.get(&hunk.id);
    if entry.is_some_and(|e| e.marked) {
        return Reading::Read;
    }
    let end = (excerpt.line_end as usize).min(hunk.lines.len().saturating_sub(1));
    let mut any = false;
    for idx in excerpt.line_start as usize..=end {
        if counts(hunk, idx as u32, excluded) {
            any = true;
            if !entry.is_some_and(|e| e.seen.contains(&(idx as u32))) {
                return Reading::Unread;
            }
        }
    }
    if any { Reading::Read } else { Reading::Nothing }
}

/// Whether a step is done: it was reached by a manual arrival and stayed for the step dwell (`via.walkthrough` on its hunks, which only a manual arrival
/// that has been shown for the dwell records: auto-play never does), or its hunks are marked, AND every excerpt of it is read ([`Reading`]): its hunk is
/// marked or every counting (non-excluded changed) line of it is seen, so one excerpt read out of two is not enough. Lines seen by scrolling past
/// in Review alone (`via.review`) do not make a step done. An excerpt with no changed line has nothing to see and does not hold the step back, but a
/// step none of whose excerpts has a changed line is never done by this rule (only by marking a hunk), as is a step with an excerpt whose hunk is
/// not in the diff. Only live excerpts count ([`Step::live_excerpts`]): a stale one quotes lines the change no longer has, so a step with no
/// live excerpt is never done. `via` is the hunk's, not the line's, so a hunk that two steps share counts for both once one of them was arrived at
/// by hand and the other's lines were seen. Viewing is a different measure: a done step ticks no file.
pub fn step_done(step: &Step, diff: &DiffIndex, coverage: &CoverageFile, excluded: &Excluded) -> bool {
    let mut read = false;
    for excerpt in step.live_excerpts() {
        match excerpt_reading(&excerpt, diff, coverage, excluded) {
            Reading::Unread => return false,
            Reading::Read => {
                read = true;
                if !coverage.hunks.get(excerpt.hunk_id).is_some_and(|e| e.marked || e.via.walkthrough) {
                    return false;
                }
            }
            Reading::Nothing => {}
        }
    }
    read
}

/// A remark of a look-closely step, as the closing summary and the export list it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookNote {
    /// A, B, C... across the step's excerpts, in order.
    pub letter: char,
    /// `path:line` of the line it is on (the new-side number; the old side with ` (old)` for a removed line).
    pub place: String,
    pub title: String,
    pub body: String,
}

/// One step that asks for a close look, as the closing summary and the export list it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookEntry {
    /// The step's index in the walkthrough.
    pub step: usize,
    pub title: String,
    /// `path:lines` of the first excerpt (new-side numbers; old-side with ` (old)` when the excerpt holds removed lines only), or just the path when
    /// its hunk is not in the diff.
    pub place: String,
    /// The `place` of every excerpt, the first one first.
    pub places: Vec<String>,
    /// The step's lettered notes.
    pub notes: Vec<LookNote>,
    pub reason: String,
    pub done: bool,
}

fn span_text(first: u32, last: u32) -> String {
    if first == last { first.to_string() } else { format!("{first}-{last}") }
}

/// `path:lines` of an excerpt: the new-side numbers of its lines, the old side with ` (old)` when it holds removed lines only, the path alone
/// when its hunk is not in the diff or it has no numbered line.
pub fn excerpt_place(diff: &DiffIndex, excerpt: &ExcerptRef) -> String {
    let path = excerpt.path;
    let Some(hunk) = find_hunk(diff, excerpt.hunk_id) else { return path.to_string() };
    let end = (excerpt.line_end as usize).min(hunk.lines.len().saturating_sub(1));
    let lines = hunk.lines.get(excerpt.line_start as usize..=end).unwrap_or(&[]);
    let numbers = |pick: fn(&crate::model::DiffLine) -> Option<u32>| {
        let all: Vec<u32> = lines.iter().filter_map(pick).collect();
        all.iter().min().copied().zip(all.iter().max().copied())
    };
    match (numbers(|l| l.new_no), numbers(|l| l.old_no)) {
        (Some((a, b)), _) => format!("{path}:{}", span_text(a, b)),
        (None, Some((a, b))) => format!("{path}:{} (old)", span_text(a, b)),
        (None, None) => path.to_string(),
    }
}

/// `path:line` of line `line` (0-based, inside the excerpt) of an excerpt, numbered as [`excerpt_place`] numbers.
fn note_place(diff: &DiffIndex, excerpt: &ExcerptRef, line: u32) -> String {
    let path = excerpt.path;
    let at = find_hunk(diff, excerpt.hunk_id).and_then(|h| h.lines.get((excerpt.line_start + line) as usize));
    match at {
        Some(l) => match (l.new_no, l.old_no) {
            (Some(n), _) => format!("{path}:{n}"),
            (None, Some(o)) => format!("{path}:{o} (old)"),
            (None, None) => path.to_string(),
        },
        None => path.to_string(),
    }
}

/// The steps that carry a `look`, in walkthrough order, each with where its excerpts are, its notes and whether it is done ([`step_done`]).
pub fn look_entries(steps: &[Step], diff: &DiffIndex, coverage: &CoverageFile, excluded: &Excluded) -> Vec<LookEntry> {
    steps
        .iter()
        .enumerate()
        .filter_map(|(n, step)| {
            let look = step.look.as_ref()?;
            if step.is_outdated() {
                return None;
            }
            let places: Vec<String> = step.live_excerpts().map(|e| excerpt_place(diff, &e)).collect();
            let notes = step
                .lettered_notes()
                .into_iter()
                .filter_map(|(letter, at, note)| {
                    let excerpt = step.excerpt_at(at)?;
                    Some(LookNote { letter, place: note_place(diff, &excerpt, note.line), title: note.title.clone(), body: note.body.clone() })
                })
                .collect();
            Some(LookEntry {
                step: n,
                title: step.title.clone(),
                place: places.first().cloned().unwrap_or_else(|| step.path.clone()),
                places,
                notes,
                reason: look.reason.clone(),
                done: step_done(step, diff, coverage, excluded),
            })
        })
        .collect()
}

/// The walkthrough's steps by how far they are: the steps that count (an outdated step, whose excerpts the change no longer has, does not), how
/// many are done ([`step_done`]), and how many of the steps that ask for a close look are not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepsDone {
    pub done: usize,
    pub total: usize,
    pub looks_left: usize,
}

pub fn steps_done(steps: &[Step], diff: &DiffIndex, coverage: &CoverageFile, excluded: &Excluded) -> StepsDone {
    let mut out = StepsDone::default();
    for step in steps.iter().filter(|s| !s.is_outdated()) {
        let done = step_done(step, diff, coverage, excluded);
        out.total += 1;
        out.done += usize::from(done);
        out.looks_left += usize::from(step.look.is_some() && !done);
    }
    out
}

/// What the summary shows: three buckets of hunks that add up to `summarize(..).total.hunks_total` (countable hunks with changed lines), and
/// the files' own figure, which is the sub-bar's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClosingSummary {
    /// Viewed: marked (by `m`, or by ticking the file, which marks them all).
    pub hunks_viewed: u32,
    /// Seen, not viewed: some or all lines seen by dwell (or credited), and not marked.
    pub hunks_seen: u32,
    /// Not seen: nothing of it seen.
    pub hunks_unseen: u32,
    pub lines_seen: u32,
    pub lines_total: u32,
    pub files_viewed: u32,
    pub files_total: u32,
    pub notes: u32,
}

/// Where a hunk stands in the summary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Viewed,
    Seen,
    NotSeen,
}

/// Every hunk the summary counts, as (file index, hunk index, standing) in diff order: the countable hunks that
/// have changed lines. [`closing_summary`] counts these, so the lists and the figures cannot disagree, and a file's box and its hunks'
/// marks cannot disagree with them either.
pub fn hunk_standings(diff: &DiffIndex, coverage: &CoverageFile, excluded: &Excluded) -> Vec<(usize, usize, Standing)> {
    let summary = summarize(diff, coverage, excluded);
    let mut out = Vec::new();
    for (f, file) in diff.files.iter().enumerate().filter(|(_, f)| is_countable(f)) {
        for (h, hunk) in file.hunks.iter().enumerate() {
            let Some(own) = summary.hunks.get(&hunk.id) else { continue };
            if own.tally.lines_total == 0 {
                continue;
            }
            let standing = if own.viewed {
                Standing::Viewed
            } else if own.tally.lines_seen > 0 {
                Standing::Seen
            } else {
                Standing::NotSeen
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
        hunks_viewed: count(Standing::Viewed),
        hunks_seen: count(Standing::Seen),
        hunks_unseen: count(Standing::NotSeen),
        lines_seen: summary.total.lines_seen,
        lines_total: summary.total.lines_total,
        files_viewed: summary.files_viewed,
        files_total: summary.files_total,
        notes: notes.notes.len() as u32,
    }
}
