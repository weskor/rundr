//! The one count of files (`docs/design-system.md`, "Words"): the files that count, how many of them are viewed, and which files are not counted (a lock file, a deleted or binary file, a
//! file whose changed lines are all left out). The Review tab, the bar, the Summary, Your review and the panel's tab all read a [`FileCount`] and write its words, so no two of them can
//! say a different number of files for one change.

use rundr_explain::coverage::{Summary, Tally};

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
}
