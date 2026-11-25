//! What a change view has read: the session's coverage, its summary, and the saving of it. All of the rules are
//! `rundr_explain::coverage`'s (`mark_seen`, `toggle_marked`, `summarize`); this holds the state between them and the
//! disk: the file is written through `rundr_explain::store` (atomic), a moment after the last change (the debounce
//! of the reference, 150 ms on the window's clock) and at once when the view closes, the space is left or the app quits.
//!
//! A [`Cover`] is a handle: every view of one session in this process holds the same one (see [`super::shared`]), so two spaces on
//! one worktree add to one coverage and neither's write deletes the other's. A write that fails keeps the change unsaved, so the
//! debounce tries again, and the next forced write (the view closing, the app quitting) does too; it is reported once for a run of
//! failures, not once per try.

use super::shared::Registry;
use rundr_explain::coverage::{self, Excluded, SeenVia, Summary, is_countable};
use rundr_explain::credit::{self, Credits};
use rundr_explain::model::{CoverageFile, DiffFile, DiffIndex, Hunk};
use rundr_explain::store::{self, StoreError};
use std::cell::{Ref, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

/// How long after the last change coverage is written, in seconds.
pub const SAVE_AFTER: f64 = 0.15;

#[derive(Debug, Default)]
struct State {
    /// The session's folder; without one (a view with no session) nothing is written.
    dir: Option<PathBuf>,
    /// What the person read in this session: the file as it is written.
    coverage: CoverageFile,
    /// Lines of this session's diff that count as seen because they were read where they came from (the commit they were written in, or the
    /// range they are in; see `commits`). In memory only: recomputed from the origins whenever either side changes, never written.
    credit: Credits,
    /// `coverage` with the credits added (`via.commit` on the hunks that gained a line): what every figure and mark reads.
    effective: CoverageFile,
    summary: Summary,
    /// The changed lines that count for nothing while "hide whitespace changes" is on (see `rundr_explain::whitespace`): in no total, never
    /// marked as seen, never written. Empty while the option is off. A display filter: `coverage` is the same either way.
    excluded: Excluded,
    /// The clock reading of the last change that is not written yet.
    changed: Option<f64>,
    /// The last write failed and it has been reported: a failure in a run of them says nothing more.
    failing: bool,
    /// Counts the changes the person made (`coverage`); what the credits are recomputed on.
    generation: u64,
    /// How many lines of the figure were read in the range this session's view was refreshed from (see [`Cover::absorb`]): in memory only, so a
    /// restart forgets it, and the lines then count as plain reading. Never cleared while the session is open.
    carried: u32,
}

thread_local! {
    static LIVE: Registry<State> = Registry::default();
}

#[derive(Clone, Debug, Default)]
pub struct Cover {
    shared: Rc<RefCell<State>>,
}

impl Cover {
    /// The coverage of the session in `dir`: the one another view of it holds, when there is one (what was read from the disk is
    /// older than that), else a new one starting from `coverage`. Without a folder it is the view's own. A credit (`via.commit`) in a
    /// file is never believed: credits are made again from the origins of the lines.
    pub fn open(index: &DiffIndex, mut coverage: CoverageFile, dir: Option<PathBuf>) -> Cover {
        for entry in coverage.hunks.values_mut() {
            entry.via.commit = false;
        }
        let make = || State {
            summary: coverage::summarize(index, &coverage, &Excluded::new()),
            effective: coverage.clone(),
            coverage,
            credit: Credits::new(),
            dir: dir.clone(),
            excluded: Excluded::new(),
            changed: None,
            failing: false,
            generation: 0,
            carried: 0,
        };
        match &dir {
            Some(dir) => {
                let shared = LIVE.with(|live| live.get_or(dir, make));
                // A live one may have been made for another diff of this session (the uncommitted changes, read again): its figures are of that diff.
                shared.borrow_mut().refresh(index);
                Cover { shared }
            }
            None => Cover { shared: Rc::new(RefCell::new(make())) },
        }
    }

    /// The changed lines that are outside every total (see [`State::excluded`]).
    pub fn excluded(&self) -> Ref<'_, Excluded> {
        Ref::map(self.shared.borrow(), |s| &s.excluded)
    }

    /// Puts `excluded` in force (empty: every line counts). The figures are made again from the coverage as it is; nothing is changed in it
    /// and nothing is due to be written. True when the set was another one.
    pub fn set_excluded(&self, index: &DiffIndex, excluded: Excluded) -> bool {
        let mut s = self.shared.borrow_mut();
        if s.excluded == excluded {
            return false;
        }
        s.excluded = excluded;
        s.summary = coverage::summarize(index, &s.effective, &s.excluded);
        true
    }

    /// Whether line `i` of the hunk `id` is outside the totals just now.
    pub fn is_excluded(&self, id: &str, i: u32) -> bool {
        self.shared.borrow().excluded.get(id).is_some_and(|lines| lines.contains(&i))
    }

    pub fn summary(&self) -> Ref<'_, Summary> {
        Ref::map(self.shared.borrow(), |s| &s.summary)
    }

    /// What every figure and mark reads: what was read here and the lines credited from where they came from.
    pub fn file(&self) -> Ref<'_, CoverageFile> {
        Ref::map(self.shared.borrow(), |s| &s.effective)
    }

    /// What was read in this session itself, without the credits: the file that is written, and what credits are made from.
    pub fn own(&self) -> Ref<'_, CoverageFile> {
        Ref::map(self.shared.borrow(), |s| &s.coverage)
    }

    /// How many times what was read here changed (credits are not such a change): a cheap way to know the credits are stale.
    pub fn generation(&self) -> u64 {
        self.shared.borrow().generation
    }

    /// Puts `credit` in force: the lines of this session's diff that count as seen because the commit (or the range) they came from
    /// was read. The figures are made again; nothing is due to be written. True when the credits were others than before.
    pub fn set_credits(&self, index: &DiffIndex, credit: Credits) -> bool {
        let mut s = self.shared.borrow_mut();
        if s.credit == credit {
            return false;
        }
        s.credit = credit;
        s.refresh(index);
        true
    }

    /// Whether line `i` of `hunk` has been seen: marked with the hunk, dwelt on, or credited. Only a changed line ever is, and not one that
    /// is outside the totals.
    pub fn line_seen(&self, hunk: &Hunk, i: u32) -> bool {
        if !hunk.lines.get(i as usize).is_some_and(|l| l.is_changed()) {
            return false;
        }
        let s = self.shared.borrow();
        !s.excluded.get(&hunk.id).is_some_and(|lines| lines.contains(&i)) && s.effective.hunks.get(&hunk.id).is_some_and(|e| e.marked || e.seen.binary_search(&i).is_ok())
    }

    /// Whether line `i` of `hunk` is seen only because the commit that wrote it was read: credited, and not read here itself.
    pub fn line_credited(&self, hunk: &Hunk, i: u32) -> bool {
        if !self.line_seen(hunk, i) {
            return false;
        }
        let s = self.shared.borrow();
        s.credit.get(&hunk.id).is_some_and(|lines| lines.contains(&i)) && !s.coverage.hunks.get(&hunk.id).is_some_and(|e| e.marked || e.seen.contains(&i))
    }

    /// Whether this handle and `other` are the one coverage.
    pub fn is_same(&self, other: &Cover) -> bool {
        Rc::ptr_eq(&self.shared, &other.shared)
    }

    /// Records the lines of a hunk that were in view long enough: the thin per-line "seen" mark and nothing more (a hunk or a file is never viewed
    /// by it). Lock files, deleted files and binary files never count. True when something changed.
    pub fn mark_seen(&self, index: &DiffIndex, file: &DiffFile, hunk: &Hunk, lines: &[u32], now: f64) -> bool {
        self.mark_via(index, file, hunk, lines, SeenVia::Review, now)
    }

    /// [`Cover::mark_seen`] for the lines of a walkthrough step's excerpt, which a person came to on purpose and stayed on
    /// (`via.walkthrough`).
    pub fn mark_walkthrough(&self, index: &DiffIndex, file: &DiffFile, hunk: &Hunk, lines: &[u32], now: f64) -> bool {
        self.mark_via(index, file, hunk, lines, SeenVia::Walkthrough, now)
    }

    fn mark_via(&self, index: &DiffIndex, file: &DiffFile, hunk: &Hunk, lines: &[u32], via: SeenVia, now: f64) -> bool {
        let mut s = self.shared.borrow_mut();
        let State { coverage, excluded, .. } = &mut *s;
        // Lines outside the totals cannot be marked seen, and nothing is written for them.
        let outside = excluded.get(&hunk.id);
        let counted: Vec<u32> = lines.iter().copied().filter(|i| !outside.is_some_and(|set| set.contains(i))).collect();
        if !is_countable(file) || !coverage::mark_seen(coverage, hunk, &counted, via) {
            return false;
        }
        // Seeing lines changes no mark, so no file's tick (`c.files`) either: nothing to sync.
        s.changed(index, now);
        true
    }

    /// `m` and `M`: marks the hunks as viewed, or, when every one already is, takes the mark off. Hunks of files that are
    /// not counted are left out; false when none is left.
    pub fn toggle_marked(&self, index: &DiffIndex, file: &DiffFile, hunks: &[usize], now: f64) -> bool {
        if !is_countable(file) {
            return false;
        }
        let mut s = self.shared.borrow_mut();
        let State { coverage, excluded, .. } = &mut *s;
        // A hunk with no line that counts (no change at all, or every change whitespace only while those are hidden) has nothing to mark.
        let counts = |h: &Hunk| h.lines.iter().enumerate().any(|(i, l)| l.is_changed() && !excluded.get(&h.id).is_some_and(|set| set.contains(&(i as u32))));
        let ids: Vec<&str> = hunks.iter().filter_map(|h| file.hunks.get(*h)).filter(|h| counts(h)).map(|h| h.id.as_str()).collect();
        if !coverage::toggle_marked(coverage, &ids) {
            return false;
        }
        coverage::sync_file(coverage, file, excluded);
        s.changed(index, now);
        true
    }

    /// The box of a file's header: ticking marks every hunk of it that has lines to read (and records the file as viewed, with its digest),
    /// unticking takes the marks off (the lines that were seen stay seen). Not for a file that is not counted. True when anything changed.
    pub fn set_file_viewed(&self, index: &DiffIndex, file: &DiffFile, viewed: bool, now: f64) -> bool {
        if !is_countable(file) {
            return false;
        }
        let mut s = self.shared.borrow_mut();
        let State { coverage, excluded, .. } = &mut *s;
        if !coverage::set_file_viewed(coverage, file, viewed, excluded) {
            return false;
        }
        s.changed(index, now);
        true
    }

    /// A view of the next range takes what the range it left held of the files viewed (see `rundr_explain::coverage::carry_files`): a file
    /// whose hunks are the same stays ticked, one whose hunks changed is left with its old digest, which is what "Changed" is. True when
    /// this coverage changed (it is then due to be written, from `now`).
    pub fn carry_files(&self, old_index: &DiffIndex, left: &Cover, new_index: &DiffIndex, now: f64) -> bool {
        if self.is_same(left) {
            return false;
        }
        let (theirs, outside) = {
            let l = left.shared.borrow();
            (l.coverage.clone(), l.excluded.clone())
        };
        let mut s = self.shared.borrow_mut();
        if !coverage::carry_files(old_index, &theirs, &outside, new_index, &mut s.coverage) {
            return false;
        }
        s.changed(new_index, now);
        true
    }

    /// Takes into this coverage what `other`, the coverage of the range a view has left, holds for the hunks of `index`: lines seen and
    /// marks are added to what is there, and nothing is taken away. What was done in `other` while the new range loaded is kept this
    /// way. True when this coverage changed (it is then due to be written, from `now`).
    pub fn absorb(&self, index: &DiffIndex, other: &Cover, now: f64) -> bool {
        if self.is_same(other) {
            return false;
        }
        let theirs = other.shared.borrow().coverage.hunks.clone();
        let in_diff: HashSet<&str> = index.files.iter().flat_map(|f| f.hunks.iter().map(|h| h.id.as_str())).collect();
        let mut s = self.shared.borrow_mut();
        let (mut changed, was) = (false, s.summary.total.lines_seen);
        for (id, entry) in theirs {
            if !in_diff.contains(id.as_str()) {
                continue;
            }
            match s.coverage.hunks.get_mut(&id) {
                None => {
                    s.coverage.hunks.insert(id, entry);
                    changed = true;
                }
                Some(mine) => {
                    let before = mine.clone();
                    let mut seen: std::collections::BTreeSet<u32> = mine.seen.iter().copied().collect();
                    seen.extend(entry.seen.iter().copied());
                    mine.seen = seen.into_iter().collect();
                    mine.marked |= entry.marked;
                    mine.via.review |= entry.via.review;
                    mine.via.walkthrough |= entry.via.walkthrough;
                    changed |= *mine != before;
                }
            }
        }
        if changed {
            s.changed(index, now);
            // What the figure gained from the range it left: the caveat mark says so (see [`Cover::carried`]).
            s.carried += s.summary.total.lines_seen.saturating_sub(was);
        }
        changed
    }

    /// The lines of the figure that a refresh took from the range before it (see [`Cover::absorb`]); the mark by the coverage figure says so.
    /// It is what was gained when the range was refreshed, summed over this session's refreshes while it is open; lines a hunk loses by being
    /// unmarked later are not taken off, so the mark reads `min(carried, lines seen)` ([`Cover::carried_in_figure`]).
    pub fn carried(&self) -> u32 {
        self.shared.borrow().carried
    }

    /// [`Cover::carried`], never more than the lines the figure counts as seen now.
    pub fn carried_in_figure(&self) -> u32 {
        self.carried().min(self.shared.borrow().summary.total.lines_seen)
    }

    /// Puts `n` as the lines carried over from the previous range: what a scene of a refreshed change starts from.
    pub fn set_carried(&self, n: u32) {
        self.shared.borrow_mut().carried = n;
    }

    /// When the coverage is due to be written, on the clock the changes were stamped with.
    pub fn save_at(&self) -> Option<f64> {
        self.shared.borrow().changed.map(|at| at + SAVE_AFTER)
    }

    /// Whether a change is waiting to be written.
    pub fn unsaved(&self) -> bool {
        self.shared.borrow().changed.is_some()
    }

    /// Writes the coverage when the debounce is over. True when it did. A write that fails leaves the change unsaved and starts the
    /// debounce again from `now`, so it is tried again a moment later.
    pub fn save_if_due(&self, now: f64) -> Result<bool, StoreError> {
        match self.save_at() {
            Some(at) if now >= at => {
                let done = self.flush();
                if let Some(changed) = self.shared.borrow_mut().changed.as_mut() {
                    *changed = now;
                }
                done.map(|()| !self.unsaved())
            }
            _ => Ok(false),
        }
    }

    /// Writes what is unsaved now. A change stays unsaved until a write succeeds. The error is the first of a run of failures: while the
    /// writes keep failing the others are `Ok`, so a toast is made once, not on every try.
    pub fn flush(&self) -> Result<(), StoreError> {
        let mut s = self.shared.borrow_mut();
        if s.changed.is_none() {
            return Ok(());
        }
        let Some(dir) = s.dir.clone() else {
            s.changed = None;
            return Ok(());
        };
        match store::save_coverage(&dir, &s.coverage) {
            Ok(()) => {
                s.changed = None;
                s.failing = false;
                Ok(())
            }
            Err(_) if s.failing => Ok(()),
            Err(e) => {
                s.failing = true;
                Err(e)
            }
        }
    }
}

impl State {
    /// The effective coverage and the figures, made again from what was read and what is credited.
    fn refresh(&mut self, index: &DiffIndex) {
        self.effective = if self.credit.is_empty() { self.coverage.clone() } else { credit::with_credits(&self.coverage, &self.credit) };
        self.summary = coverage::summarize(index, &self.effective, &self.excluded);
    }

    fn changed(&mut self, index: &DiffIndex, now: f64) {
        self.generation += 1;
        self.refresh(index);
        self.changed = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_explain::model::HunkCoverage;
    use crate::change::fixture;

    /// A coverage over a scratch folder, which goes when the returned guard does: keep it for as long as the coverage is used.
    fn setup() -> (DiffIndex, Cover, crate::tmp::Tmp) {
        let dir = crate::tmp::Tmp::new("cover");
        let index = fixture::index();
        let cover = Cover::open(&index, CoverageFile::default(), Some(dir.to_path_buf()));
        (index, cover, dir)
    }

    fn parse(index: &DiffIndex) -> &DiffFile {
        index.files.iter().find(|f| f.path == fixture::PARSE).unwrap()
    }

    fn changed_lines(h: &Hunk) -> Vec<u32> {
        h.lines.iter().enumerate().filter(|(_, l)| l.is_changed()).map(|(i, _)| i as u32).collect()
    }

    #[test]
    fn lines_dwelt_on_are_seen_and_the_summary_follows() {
        let (index, c, _dir) = setup();
        let file = parse(&index);
        let lines = changed_lines(&file.hunks[0]);
        assert_eq!(c.summary().total.lines_seen, 0);
        assert!(c.mark_seen(&index, file, &file.hunks[0], &lines[..2], 1.0));
        assert!(c.line_seen(&file.hunks[0], lines[0]) && c.line_seen(&file.hunks[0], lines[1]) && !c.line_seen(&file.hunks[0], lines[2]));
        assert_eq!(c.summary().total.lines_seen, 2);
        assert!(!c.mark_seen(&index, file, &file.hunks[0], &lines[..2], 1.1), "the same lines again change nothing");
        assert_eq!(c.save_at(), Some(1.0 + SAVE_AFTER), "and the debounce runs from the change that did something");
        assert!(!c.line_seen(&file.hunks[0], 0), "a context line is never seen");
    }

    #[test]
    fn every_line_of_every_file_seen_by_dwell_marks_no_hunk_and_ticks_no_file() {
        let (index, c, _dir) = setup();
        for file in index.files.iter().filter(|f| is_countable(f)) {
            for (h, hunk) in file.hunks.iter().enumerate() {
                let lines = changed_lines(hunk);
                if !lines.is_empty() {
                    c.mark_seen(&index, file, &file.hunks[h], &lines, 1.0);
                }
            }
        }
        let s = c.summary();
        assert_eq!((s.total.lines_seen, s.total.hunks_viewed, s.total.files_viewed), (s.total.lines_total, 0, 0), "every line is seen and nothing is viewed");
        assert!(s.ticks.is_empty() && s.total.files_total > 0);
        assert!(c.file().files.is_empty(), "and no file entry is written for it");
    }

    #[test]
    fn lock_files_and_deleted_files_cannot_be_marked_or_seen() {
        let (index, c, _dir) = setup();
        for path in [fixture::LOCK, fixture::LEGACY] {
            let file = index.files.iter().find(|f| f.path == path).unwrap();
            let lines = changed_lines(&file.hunks[0]);
            assert!(!c.mark_seen(&index, file, &file.hunks[0], &lines, 1.0), "{path}");
            assert!(!c.toggle_marked(&index, file, &[0], 1.0), "{path}");
        }
        assert!(!c.unsaved());
        assert_eq!(c.summary().total, coverage::summarize(&index, &CoverageFile::default(), &Excluded::new()).total);
    }

    #[test]
    fn marking_toggles_a_hunk_and_the_group_of_a_file() {
        let (index, c, _dir) = setup();
        let file = parse(&index);
        assert!(c.toggle_marked(&index, file, &[0], 2.0));
        assert_eq!(c.summary().total.hunks_viewed, 1);
        assert_eq!(c.summary().total.lines_seen, changed_lines(&file.hunks[0]).len() as u32, "a marked hunk counts every changed line as seen");
        assert!(c.line_seen(&file.hunks[0], changed_lines(&file.hunks[0])[0]));
        // M: one is marked and one is not, so the group is marked; then all of them, so the group is unmarked.
        assert!(c.toggle_marked(&index, file, &[0, 1], 3.0));
        assert_eq!(c.summary().files[fixture::PARSE].hunks_viewed, 2);
        assert!(c.toggle_marked(&index, file, &[0, 1], 4.0));
        assert_eq!(c.summary().files[fixture::PARSE].hunks_viewed, 0);
    }

    #[test]
    fn coverage_is_written_a_moment_after_the_last_change_and_not_before() {
        let (index, c, dir) = setup();
        let file = parse(&index);
        let path = dir.join(store::COVERAGE_FILE);
        c.mark_seen(&index, file, &file.hunks[0], &changed_lines(&file.hunks[0])[..1], 5.0);
        assert!(!c.save_if_due(5.149).unwrap() && !path.exists(), "inside the debounce");
        c.mark_seen(&index, file, &file.hunks[0], &changed_lines(&file.hunks[0])[1..2], 5.1);
        assert!(!c.save_if_due(5.249).unwrap(), "a second change pushes the write back");
        assert!(c.save_if_due(5.25).unwrap(), "due 150 ms after the last change");
        assert!(!c.unsaved());
        let on_disk = store::load_coverage(&dir).unwrap();
        assert_eq!(on_disk, *c.file());
        assert_eq!(on_disk.hunks[&file.hunks[0].id].seen.len(), 2);
        assert!(!c.save_if_due(9.0).unwrap(), "nothing more to write");
    }

    #[test]
    fn a_flush_writes_at_once_and_a_view_with_no_session_writes_nothing() {
        let (index, c, dir) = setup();
        let file = parse(&index);
        c.toggle_marked(&index, file, &[1], 1.0);
        c.flush().unwrap();
        assert!(store::load_coverage(&dir).unwrap().hunks[&file.hunks[1].id].marked);
        let bare = Cover::open(&index, CoverageFile::default(), None);
        bare.toggle_marked(&index, file, &[1], 1.0);
        assert!(bare.flush().is_ok() && !bare.unsaved());
    }

    #[test]
    fn coverage_read_from_disk_is_the_start_and_unknown_hunks_survive_a_save() {
        let (index, _, dir) = setup();
        let file = parse(&index);
        let mut start = CoverageFile::default();
        start.hunks.insert("0123456789ab".into(), HunkCoverage { seen: vec![1], marked: false, via: Default::default() });
        start.hunks.insert(file.hunks[0].id.clone(), HunkCoverage { seen: vec![], marked: true, via: Default::default() });
        let c = Cover::open(&index, start, Some(dir.to_path_buf()));
        assert_eq!(c.summary().total.hunks_viewed, 1);
        c.toggle_marked(&index, file, &[1], 1.0);
        c.flush().unwrap();
        let back = store::load_coverage(&dir).unwrap();
        assert!(back.hunks.contains_key("0123456789ab"), "a hunk of another range is kept for when it is back");
    }

    /// A session folder that cannot be written to: a file stands where its folder should be.
    fn blocked() -> (crate::tmp::Tmp, PathBuf) {
        let base = crate::tmp::Tmp::new("cover-blocked");
        let dir = base.join("session");
        std::fs::write(&dir, "in the way").unwrap();
        (base, dir)
    }

    #[test]
    fn review_2_a_failed_save_stays_unsaved_is_tried_again_and_is_reported_once_for_a_run_of_failures() {
        let (_base, dir) = blocked();
        let index = fixture::index();
        let c = Cover::open(&index, CoverageFile::default(), Some(dir.clone()));
        let file = parse(&index);
        c.toggle_marked(&index, file, &[0], 1.0);
        assert!(c.save_if_due(1.15).is_err(), "the first failure is the one that is reported");
        assert!(c.unsaved(), "and the change is still waiting");
        assert_eq!(c.save_at(), Some(1.15 + SAVE_AFTER), "the debounce runs again from the failed try");
        assert!(!c.save_if_due(1.2).unwrap(), "not tried before it is due");
        assert!(matches!(c.save_if_due(1.31), Ok(false)), "tried again, failing again and saying nothing more");
        assert!(c.flush().is_ok() && c.unsaved(), "a forced write (the view closing, the app quitting) tries too, and the change is still there");
        // The folder can be made: the next try writes, and a later failure is reported afresh.
        std::fs::remove_file(&dir).unwrap();
        assert!(matches!(c.save_if_due(1.5), Ok(true)));
        assert!(!c.unsaved());
        assert!(store::load_coverage(&dir).unwrap().hunks[&file.hunks[0].id].marked, "what was marked before the failures is on the disk");
    }

    #[test]
    fn review_2_a_forced_write_that_fails_keeps_the_change_for_the_next_try() {
        let (_base, dir) = blocked();
        let index = fixture::index();
        let c = Cover::open(&index, CoverageFile::default(), Some(dir.clone()));
        c.toggle_marked(&index, parse(&index), &[1], 1.0);
        assert!(c.flush().is_err(), "closing the view: reported");
        assert!(c.unsaved(), "not forgotten");
        std::fs::remove_file(&dir).unwrap();
        c.flush().unwrap();
        assert!(!c.unsaved() && store::load_coverage(&dir).unwrap().hunks.len() == 1);
    }

    #[test]
    fn review_4_views_of_one_session_hold_one_coverage_so_neither_deletes_what_the_other_added() {
        let (index, a, dir) = setup();
        let b = Cover::open(&index, CoverageFile::default(), Some(dir.to_path_buf()));
        assert!(a.is_same(&b));
        let file = parse(&index);
        a.toggle_marked(&index, file, &[0], 1.0);
        assert_eq!(b.summary().total.hunks_viewed, 1, "the second view sees what the first marked");
        b.toggle_marked(&index, file, &[1], 1.1);
        a.flush().unwrap();
        let on_disk = store::load_coverage(&dir).unwrap();
        assert!(on_disk.hunks[&file.hunks[0].id].marked && on_disk.hunks[&file.hunks[1].id].marked, "one write holds both");
    }

    #[test]
    fn review_3_what_was_read_in_the_range_a_view_left_is_added_to_the_new_one_for_the_hunks_still_there() {
        let (index, old, _dir) = setup();
        let file = parse(&index);
        old.toggle_marked(&index, file, &[0], 1.0);
        old.mark_seen(&index, file, &file.hunks[1], &changed_lines(&file.hunks[1])[..1], 1.0);
        // The new range knows the second hunk already, with another line seen, and does not have the first.
        let mut start = CoverageFile::default();
        start.hunks.insert(file.hunks[1].id.clone(), HunkCoverage { seen: vec![changed_lines(&file.hunks[1])[1]], marked: false, via: Default::default() });
        let other = crate::tmp::Tmp::new("cover-new");
        let new = Cover::open(&index, start, Some(other.to_path_buf()));
        assert!(new.absorb(&index, &old, 2.0));
        assert!(new.file().hunks[&file.hunks[0].id].marked);
        assert_eq!(new.file().hunks[&file.hunks[1].id].seen.len(), 2, "lines seen in both are added together");
        assert!(new.unsaved(), "and it is due to be written");
        assert!(!new.absorb(&index, &old, 3.0), "the same again changes nothing");
        let mut gone = CoverageFile::default();
        gone.hunks.insert("0123456789ab".into(), HunkCoverage { seen: vec![1], marked: true, via: Default::default() });
        let foreign = Cover::open(&index, gone, None);
        assert!(!new.absorb(&index, &foreign, 4.0), "a hunk that is not in the new diff is not carried");
    }

    #[test]
    fn the_lines_a_refresh_took_from_the_range_before_are_counted_for_the_mark_and_never_more_than_the_figure_holds() {
        let (index, old, _dir) = setup();
        let file = parse(&index);
        old.toggle_marked(&index, file, &[0], 1.0);
        old.mark_seen(&index, file, &file.hunks[1], &changed_lines(&file.hunks[1])[..1], 1.0);
        let mut start = CoverageFile::default();
        start.hunks.insert(file.hunks[1].id.clone(), HunkCoverage { seen: vec![changed_lines(&file.hunks[1])[1]], marked: false, via: Default::default() });
        let other = crate::tmp::Tmp::new("cover-carried");
        let new = Cover::open(&index, start, Some(other.to_path_buf()));
        assert_eq!((old.carried(), new.carried()), (0, 0), "nothing was carried before the refresh");
        let before = new.summary().total.lines_seen;
        assert!(new.absorb(&index, &old, 2.0));
        assert_eq!(new.carried(), new.summary().total.lines_seen - before, "what the figure gained from the range it left");
        assert_eq!(new.carried(), old.summary().total.lines_seen, "here, every line the old range had read that the new one had not");
        assert!(!new.absorb(&index, &old, 3.0));
        assert_eq!(new.carried(), old.summary().total.lines_seen, "the same again gains nothing more");
        assert_eq!(new.carried_in_figure(), new.carried());
        // Taking the hunk's mark off leaves fewer lines in the figure than were carried: the mark says no more than is there.
        new.toggle_marked(&index, file, &[0], 4.0);
        assert!(new.summary().total.lines_seen < new.carried());
        assert_eq!(new.carried_in_figure(), new.summary().total.lines_seen);
        new.set_carried(3);
        assert_eq!(new.carried(), 3);
    }

    #[test]
    fn a_credit_is_seen_in_the_figures_and_the_marks_but_is_never_written_and_one_in_a_file_is_not_believed() {
        let (index, c, dir) = setup();
        let file = parse(&index);
        let lines = changed_lines(&file.hunks[0]);
        let mut credit = Credits::new();
        credit.insert(file.hunks[0].id.clone(), lines[..2].iter().copied().collect());
        assert!(c.set_credits(&index, credit.clone()));
        assert!(!c.set_credits(&index, credit), "the same credits again change nothing");
        assert_eq!(c.summary().total.lines_seen, 2);
        assert!(c.line_seen(&file.hunks[0], lines[0]) && !c.line_seen(&file.hunks[0], lines[2]));
        assert!(c.file().hunks[&file.hunks[0].id].via.commit, "the effective coverage says it came from a commit");
        assert!(c.own().hunks.is_empty() && !c.unsaved(), "what was read here is nothing, and nothing is due to be written");
        // Reading the other lines on top adds to them; what is written is what was read here, not the credits.
        let generation = c.generation();
        c.mark_seen(&index, file, &file.hunks[0], &lines[2..], 1.0);
        assert!(c.generation() > generation);
        assert_eq!(c.summary().total.lines_seen, lines.len() as u32);
        c.flush().unwrap();
        let on_disk = store::load_coverage(&dir).unwrap();
        assert_eq!(on_disk.hunks[&file.hunks[0].id].seen, lines[2..].to_vec());
        assert!(!on_disk.hunks[&file.hunks[0].id].via.commit);
        // A file that says `via.commit` (written by hand, or by something older than this) is opened as read there: the claim is dropped.
        let mut claimed = CoverageFile::default();
        claimed.hunks.insert(file.hunks[1].id.clone(), HunkCoverage { seen: vec![3], marked: false, via: rundr_explain::model::Via { review: true, walkthrough: false, commit: true } });
        let other = crate::tmp::Tmp::new("cover-claim");
        let opened = Cover::open(&index, claimed, Some(other.to_path_buf()));
        assert!(!opened.file().hunks[&file.hunks[1].id].via.commit);
        // No credits: the effective coverage is the own one.
        assert!(!opened.set_credits(&index, Credits::new()) && opened.file().hunks == opened.own().hunks);
    }
}
