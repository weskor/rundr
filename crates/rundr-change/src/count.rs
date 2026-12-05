//! The one count of files (`docs/design-system.md`, "Words"): the files that count, how many of them are viewed, and which files are not counted (a lock file, a deleted or binary file, a
//! file whose changed lines are all left out). The Review tab, the bar, the Summary, Your review and the panel's tab all read a [`FileCount`] and write its words, so no two of them can
//! say a different number of files for one change. [`StepCount`] is the same for a walkthrough's steps.

use rundr_explain::coverage::{StepsDone, Summary, Tally};

/// How many files count in a change, how many of those are viewed, and the files that do not count.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileCount {
    pub viewed: u32,
    pub counted: u32,
    /// The paths of the files that are not counted, in the diff's order.
    pub not_counted: Vec<String>,
}

impl FileCount {
    /// The count of a change's summary: the files the figures count, and by path the files they leave out.
    pub fn of(summary: &Summary) -> FileCount {
        let not_counted = summary.files.iter().filter(|(_, t)| t.files_total == 0).map(|(path, _)| path.clone()).collect();
        FileCount { viewed: summary.files_viewed, counted: summary.files_total, not_counted }
    }

    /// The count of a figure that is only a [`Tally`] (the sidebar's chip, the panel's tab): it cannot name the files that are left out.
    pub fn of_tally(t: &Tally) -> FileCount {
        FileCount { viewed: t.files_viewed, counted: t.files_total, not_counted: Vec::new() }
    }

    /// The files still to view.
    pub fn left(&self) -> u32 {
        self.counted.saturating_sub(self.viewed)
    }

    /// The count of a tab: the files left to view, none when nothing is left.
    pub fn tab(&self) -> Option<String> {
        Some(self.left()).filter(|n| *n > 0).map(|n| n.to_string())
    }

    /// The tooltip of a tab's count.
    pub fn tab_tip(&self) -> Option<String> {
        Some(self.left()).filter(|n| *n > 0).map(|n| format!("{n} {} left to view", if n == 1 { "file" } else { "files" }))
    }

    /// The figure of a row: `2 of 4`.
    pub fn figure(&self) -> String {
        format!("{} of {}", self.viewed, self.counted)
    }

    /// The bar's words: `2 of 4 viewed`.
    pub fn viewed_words(&self) -> String {
        format!("{} viewed", self.figure())
    }

    /// What is not counted, in words, where a person would wonder why the number is smaller than the tree: `2 not counted (Cargo.lock, legacy.rs)`. At most three names; none when
    /// every file counts.
    pub fn not_counted_words(&self) -> Option<String> {
        if self.not_counted.is_empty() {
            return None;
        }
        let name = |p: &String| p.rsplit('/').next().unwrap_or(p).to_owned();
        let shown: Vec<String> = self.not_counted.iter().take(3).map(name).collect();
        let more = self.not_counted.len().saturating_sub(3);
        let names = if more > 0 { format!("{}, and {more} more", shown.join(", ")) } else { shown.join(", ") };
        Some(format!("{} not counted ({names})", self.not_counted.len()))
    }
}

/// The one count of a walkthrough's steps: the steps that count (an outdated step is not one), how many of them are done, and how many are outdated. The Walkthrough tab, the list's head, the
/// rail's head and the bar's tooltip all write their words from it, so no two of them can say a different number of steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepCount {
    pub done: usize,
    pub counted: usize,
    pub outdated: usize,
}

impl StepCount {
    /// The count of `listed` steps of which `progress` counts some.
    pub fn of(progress: StepsDone, listed: usize) -> StepCount {
        StepCount { done: progress.done, counted: progress.total, outdated: listed.saturating_sub(progress.total) }
    }

    /// The tab's count: `2/4 done`.
    pub fn tab(&self) -> String {
        format!("{}/{} done", self.done, self.counted)
    }

    /// The head of the list: `4 steps`.
    pub fn steps_words(&self) -> String {
        format!("{} {}", self.counted, if self.counted == 1 { "step" } else { "steps" })
    }

    /// The value of the list's head: `2 done`.
    pub fn done_words(&self) -> String {
        format!("{} done", self.done)
    }

    /// The rail's figure: `2 of 4 done`.
    pub fn of_words(&self) -> String {
        format!("{} of {} done", self.done, self.counted)
    }

    /// `1 outdated`, in a run of its own after the count; none when no step is outdated.
    pub fn outdated_words(&self) -> Option<String> {
        (self.outdated > 0).then(|| format!("{} outdated", self.outdated))
    }

    /// Why the bar's position can name more steps than the count: `1 outdated step is not counted`.
    pub fn outdated_tip(&self) -> Option<String> {
        let n = self.outdated;
        (n > 0).then(|| format!("{n} outdated {} not counted", if n == 1 { "step is" } else { "steps are" }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_explain::coverage::Tally;

    fn summary(files: &[(&str, u32, u32)]) -> Summary {
        let mut s = Summary::default();
        for (path, total, viewed) in files {
            s.files.insert((*path).to_owned(), Tally { files_total: *total, files_viewed: *viewed, ..Tally::default() });
            s.files_total += total;
            s.files_viewed += viewed;
        }
        s
    }

    /// The number every reader writes is the summary's counted files, never the rows of the tree: a lock file and a deleted file are in the tree and not in the count.
    #[test]
    fn counts_only_the_files_the_figures_count() {
        let c = FileCount::of(&summary(&[("Cargo.lock", 0, 0), ("src/a.rs", 1, 1), ("src/b.rs", 1, 0), ("src/gone.rs", 0, 0)]));
        assert_eq!((c.viewed, c.counted, c.left()), (1, 2, 1));
        assert_eq!(c.viewed_words(), "1 of 2 viewed");
        assert_eq!(c.figure(), "1 of 2");
        assert_eq!(c.tab().as_deref(), Some("1"));
        assert_eq!(c.not_counted_words().as_deref(), Some("2 not counted (Cargo.lock, gone.rs)"));
    }

    /// A reader that only has the sidebar's tally says the same number as one that has the whole summary.
    #[test]
    fn tally_and_summary_agree() {
        let s = summary(&[("a", 1, 1), ("b", 1, 0), ("c", 0, 0)]);
        let t = Tally { files_total: s.files_total, files_viewed: s.files_viewed, ..Tally::default() };
        let (a, b) = (FileCount::of(&s), FileCount::of_tally(&t));
        assert_eq!((a.tab(), a.figure(), a.viewed_words()), (b.tab(), b.figure(), b.viewed_words()));
    }

    #[test]
    fn nothing_left_has_no_tab_count_and_nothing_uncounted_says_nothing() {
        let c = FileCount::of(&summary(&[("a", 1, 1)]));
        assert_eq!((c.tab(), c.tab_tip(), c.not_counted_words()), (None, None, None));
        let many = FileCount { viewed: 0, counted: 1, not_counted: (0..5).map(|i| format!("d/f{i}.lock")).collect() };
        assert_eq!(many.not_counted_words().as_deref(), Some("5 not counted (f0.lock, f1.lock, f2.lock, and 2 more)"));
    }

    /// An outdated step is in no number: the tab, the list's head and the rail say the steps that count, and the outdated one is told apart, so three readers never give three denominators.
    #[test]
    fn outdated_steps_are_in_no_count_and_are_told_apart() {
        let c = StepCount::of(StepsDone { done: 1, total: 3, looks_left: 0 }, 4);
        assert_eq!((c.tab().as_str(), c.steps_words().as_str(), c.done_words().as_str(), c.of_words().as_str()), ("1/3 done", "3 steps", "1 done", "1 of 3 done"));
        assert_eq!((c.outdated_words().as_deref(), c.outdated_tip().as_deref()), (Some("1 outdated"), Some("1 outdated step is not counted")));
        let none = StepCount::of(StepsDone { done: 0, total: 1, looks_left: 0 }, 1);
        assert_eq!((none.steps_words().as_str(), none.outdated_words(), none.outdated_tip()), ("1 step", None, None));
    }

    /// What "done", "counted" and "outdated" mean did not change with the one count (81c95d9): before, the tab said `done/total` of `steps_done` (a step that counts and was reached by hand or whose hunks are marked), the
    /// list's head counted the steps that are not `Check::Outdated`, and the outdated ones were counted by their check. Every combination of outdated steps and coverage gives the same three numbers now.
    #[test]
    fn done_counted_and_outdated_mean_what_the_per_step_checks_say() {
        use crate::steps::{Check, check};
        use rundr_explain::coverage::{Excluded, steps_done};
        use rundr_explain::model::{CoverageFile, HunkCoverage};
        let index = crate::fixture::index();
        let walk = crate::fixture::walkthrough();
        let marked = |ids: &[&String]| {
            let mut cov = CoverageFile::default();
            for id in ids {
                cov.hunks.insert((*id).clone(), HunkCoverage { seen: vec![], marked: true, via: Default::default() });
            }
            cov
        };
        let all_ids: Vec<&String> = walk.steps.iter().map(|s| &s.hunk_id).collect();
        let coverages = [("nothing read", marked(&[])), ("the first step's hunk marked", marked(&[&walk.steps[0].hunk_id])), ("every hunk marked", marked(&all_ids))];
        for (read, cov) in &coverages {
            for mask in 0..(1u32 << walk.steps.len()) {
                let mut steps = walk.steps.clone();
                for (n, step) in steps.iter_mut().enumerate().filter(|(n, _)| mask & (1 << n) != 0) {
                    let mut excerpt = step.excerpt_at(0).unwrap().to_excerpt();
                    excerpt.stale = true;
                    step.set_excerpts(vec![excerpt]);
                    let _ = n;
                }
                let checks: Vec<Check> = steps.iter().map(|s| check(s, &index, cov, &Excluded::new())).collect();
                let want = (checks.iter().filter(|c| **c == Check::Done).count(), checks.iter().filter(|c| **c != Check::Outdated).count(), checks.iter().filter(|c| **c == Check::Outdated).count());
                let c = StepCount::of(steps_done(&steps, &index, cov, &Excluded::new()), steps.len());
                assert_eq!((c.done, c.counted, c.outdated), want, "{read}, outdated mask {mask:03b}");
                assert_eq!(c.tab(), format!("{}/{} done", want.0, want.1), "{read}, outdated mask {mask:03b}");
                assert_eq!(c.counted + c.outdated, steps.len(), "every listed step is counted or outdated");
                assert!(c.done <= c.counted);
            }
        }
    }
}
