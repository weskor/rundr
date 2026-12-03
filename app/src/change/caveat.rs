//! Caveat marks: wherever a figure is partial or something was left out, a small warning glyph next to it whose tooltip says exactly what.
//! A figure is never a silent partial number. One helper draws every mark ([`mark`]) and one pure function per caveat says what the
//! tooltip reads ([`whitespace`], [`omitted`], [`cut`], [`appended`], [`grep`], [`buffer`], [`removed`], [`checks`], [`carried`], [`uncommitted`], [`hidden_tests`]), so every
//! mark reads alike and the words are tested without a window. The keys are `caveat-<site>` (the `KEY_*` constants): what a script finds a
//! mark by; the tooltip is the element's `help` and its accessible label is `Caveat: <what>`.

use rune::{El, icon};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;
use rundr_explain::model::HunkNote;

pub const KEY_WHITESPACE: &str = "caveat-whitespace";
pub const KEY_OMITTED: &str = "caveat-omitted";
pub const KEY_CUT: &str = "caveat-cut";
pub const KEY_APPENDED: &str = "caveat-appended";
pub const KEY_GREP: &str = "caveat-grep";
pub const KEY_BUFFER: &str = "caveat-buffer";
pub const KEY_REMOVED: &str = "caveat-removed";
pub const KEY_CHECKS: &str = "caveat-checks";
pub const KEY_CARRIED: &str = "caveat-carried";
pub const KEY_UNCOMMITTED: &str = "caveat-uncommitted";
pub const KEY_HIDDEN_TESTS: &str = "caveat-hidden-tests";
pub const KEY_OUTDATED: &str = "caveat-outdated";
pub const KEY_THREADS: &str = "caveat-threads";

/// The mark's size, a 14 pt glyph: next to `text_xsmall` and `small` figures without outweighing them.
pub const SIZE: f32 = super::layout::icon::SMALL;

/// The mark: a 14 pt warning glyph (`warning.icon`) with `what` as its tooltip and `Caveat: <what>` as its accessible name, keyed `key`.
/// It is a picture, not a control: nothing on it presses and it never takes the keyboard.
pub fn mark(k: &Kit, key: impl Into<String>, what: impl Into<String>) -> El {
    let what = what.into();
    icon(&ic::CIRCLE_EXCLAMATION, SIZE).color(k.c.warning.icon).key(key).role("img").label(format!("Caveat: {what}")).help(what)
}

fn plural(n: usize, one: &'static str, many: &'static str) -> &'static str {
    if n == 1 { one } else { many }
}

/// What a figure in the Review header counts, as the model knows it: the inputs that decide which marks stand beside it. One function ([`figure_marks`]) says which, so the figure
/// and its marks are never two answers (a window draws them with [`marks`]; the tests ask the function).
pub enum Figure {
    /// A commit's own figure (`this commit 3 of 9 · all changes 4 of 20`): reading a commit is credited to All changes by added lines only.
    Commit {
        /// The removed lines of the commit's countable files.
        removed: u32,
        /// The test files that are not listed.
        hidden_tests: usize,
    },
    /// The files viewed, of All changes or of the uncommitted changes.
    Files {
        /// The test files that are not listed (their lines are in every total all the same).
        hidden_tests: usize,
        /// The figure is of the uncommitted changes, whose coverage does not carry into commits.
        local_tree: bool,
        /// The whitespace-only lines left out of every total (0 where whitespace changes are shown).
        whitespace: u32,
        /// The lines read in the previous range of the change that the figure holds after a refresh.
        carried: u32,
    },
}

/// The marks that stand beside `figure`, in the order they are drawn: each a key and the tooltip's words. None where the figure says everything.
pub fn figure_marks(figure: &Figure) -> Vec<(&'static str, String)> {
    let mut marks = Vec::new();
    match *figure {
        Figure::Commit { removed, hidden_tests: hidden } => {
            if removed > 0 {
                marks.push((KEY_REMOVED, self::removed(removed)));
            }
            if hidden > 0 {
                marks.push((KEY_HIDDEN_TESTS, hidden_tests(hidden)));
            }
        }
        Figure::Files { hidden_tests: hidden, local_tree, whitespace: excluded, carried: n } => {
            if hidden > 0 {
                marks.push((KEY_HIDDEN_TESTS, hidden_tests(hidden)));
            }
            if local_tree {
                marks.push((KEY_UNCOMMITTED, uncommitted().to_owned()));
            }
            if excluded > 0 {
                marks.push((KEY_WHITESPACE, whitespace(excluded)));
            }
            if n > 0 {
                marks.push((KEY_CARRIED, carried(n)));
            }
        }
    }
    marks
}

/// [`figure_marks`] drawn.
pub fn marks(k: &Kit, figure: &Figure) -> Vec<El> {
    figure_marks(figure).into_iter().map(|(key, what)| mark(k, key, what)).collect()
}

/// The most file names a tooltip lists before it says how many more there are.
const NAMES: usize = 5;

/// The files of `notes`, once each in the order they come, as a tooltip lists them: the first five, then `and K more`.
fn files_of(notes: &[HunkNote]) -> String {
    let mut files: Vec<&str> = Vec::new();
    for note in notes {
        if !files.contains(&note.path.as_str()) {
            files.push(&note.path);
        }
    }
    named(&files)
}

/// `a, b, c, d, e and 3 more`: at most five names.
fn named(names: &[&str]) -> String {
    match names.len() {
        0..=NAMES => names.join(", "),
        n => format!("{} and {} more", names[..NAMES].join(", "), n - NAMES),
    }
}

/// Whitespace-only changes are in no total while whitespace changes are hidden (`n` lines of them).
pub fn whitespace(n: u32) -> String {
    format!("{n} whitespace-only {} not counted while whitespace changes are hidden", if n == 1 { "line is" } else { "lines are" })
}

/// Hunks the generator left out of the model's prompt because of its size budget, with their files. None where there are none.
pub fn omitted(notes: &[HunkNote]) -> Option<String> {
    (!notes.is_empty()).then(|| format!("The model did not see {} {}: {}", notes.len(), plural(notes.len(), "hunk", "hunks"), files_of(notes)))
}

/// Hunks that were in the model's prompt but cut short (too many lines, or a line too long), with their files. None where there are none.
pub fn cut(notes: &[HunkNote]) -> Option<String> {
    (!notes.is_empty()).then(|| format!("The model saw only the start of {} {}: {}", notes.len(), plural(notes.len(), "hunk", "hunks"), files_of(notes)))
}

/// Files the generator put in the group the model did not place, `n` of them.
pub fn appended(n: usize) -> String {
    if n == 1 { "The generator added this file: the model did not place it.".to_owned() } else { format!("The generator added these {n} files: the model did not place them.") }
}

/// The repository search stopped at its limit with `n` matches.
pub fn grep(n: usize) -> String {
    format!("Showing the first {n} matches; more were found")
}

/// A file buffer holds the start of a file that is longer than what is read of one.
pub fn buffer() -> String {
    "Only the first 2 MB of this file are shown".to_owned()
}

/// A commit's figure leaves out its `n` removed lines: reading is credited between a commit and All changes by added lines only.
pub fn removed(n: u32) -> String {
    format!("Removed lines count in All changes only: this commit's figure leaves out its {n} removed {}", if n == 1 { "line" } else { "lines" })
}

/// A request's list of checks was cut at what was read: `n` of them are listed.
pub fn checks(n: usize) -> String {
    format!("Only the first {n} checks were read; the request has more")
}

/// A refresh added `n` lines read in the previous range of the change to the figure.
pub fn carried(n: u32) -> String {
    format!("Includes {n} {} read in the previous range of this change", if n == 1 { "line" } else { "lines" })
}

/// What is read in the uncommitted changes stays in their own session: when they are committed the lines are in a commit that has its own.
pub fn uncommitted() -> &'static str {
    "Coverage of uncommitted changes does not carry into commits"
}

/// `n` files of kind tests are not listed (Hide test files): their lines are still in every total, so the figure is not about the files in view.
pub fn hidden_tests(n: usize) -> String {
    format!("{n} test {} hidden, still counted", if n == 1 { "file" } else { "files" })
}

/// A thread of the request's discussion that is not under a line of this change, and why (see `discuss::outdated_words`): it was written on a
/// line that is not in the change any more.
pub fn outdated(why: rundr_explain::discussion::Why) -> String {
    super::discuss::outdated_words(why).to_owned()
}

/// The request has more threads than were read (the forge's pages ran out at the cap): `n` are listed.
pub fn threads(n: usize) -> String {
    format!("Only the first {n} threads were read; the request has more")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str, n: usize) -> HunkNote {
        HunkNote { path: path.to_owned(), hunk_ref: format!("h{n}"), hunk_id: format!("id{n}") }
    }

    // ---- the figure and its mark agree: pure functions of the model's numbers, no window ----------------------------------------------------

    use crate::change::since::capped_text;
    use rundr_explain::snapshot::Capped;

    fn keys(marks: &[(&'static str, String)]) -> Vec<&'static str> {
        marks.iter().map(|(k, _)| *k).collect()
    }

    fn says(marks: &[(&'static str, String)], key: &str) -> String {
        marks.iter().find(|(k, _)| *k == key).unwrap_or_else(|| panic!("no mark {key} in {marks:?}")).1.clone()
    }

    #[test]
    fn a_figure_that_leaves_nothing_out_has_no_mark() {
        assert!(figure_marks(&Figure::Files { hidden_tests: 0, local_tree: false, whitespace: 0, carried: 0 }).is_empty());
        assert!(figure_marks(&Figure::Commit { removed: 0, hidden_tests: 0 }).is_empty());
    }

    #[test]
    fn lines_carried_over_from_the_range_before_are_a_mark_that_says_how_many_and_only_while_there_are_some() {
        for n in [1, 2, 27] {
            let marks = figure_marks(&Figure::Files { hidden_tests: 0, local_tree: false, whitespace: 0, carried: n });
            assert_eq!(keys(&marks), [KEY_CARRIED]);
            assert!(says(&marks, KEY_CARRIED).contains(&format!("Includes {n} ")), "{marks:?}");
        }
        assert!(figure_marks(&Figure::Files { hidden_tests: 0, local_tree: false, whitespace: 0, carried: 0 }).is_empty());
        // A commit's figure has no carried lines: reading a commit is credited by added lines, and says so with the removed ones.
        assert!(!keys(&figure_marks(&Figure::Commit { removed: 4, hidden_tests: 0 })).contains(&KEY_CARRIED));
    }

    #[test]
    fn test_files_that_are_hidden_are_still_counted_and_the_mark_says_so_on_both_figures() {
        for figure in [Figure::Files { hidden_tests: 3, local_tree: false, whitespace: 0, carried: 0 }, Figure::Commit { removed: 0, hidden_tests: 3 }] {
            let marks = figure_marks(&figure);
            assert_eq!(keys(&marks), [KEY_HIDDEN_TESTS]);
            assert_eq!(says(&marks, KEY_HIDDEN_TESTS), "3 test files hidden, still counted");
        }
    }

    #[test]
    fn lines_a_figure_does_not_count_are_named_with_their_number_whitespace_in_all_changes_removed_lines_in_a_commit() {
        let files = figure_marks(&Figure::Files { hidden_tests: 0, local_tree: false, whitespace: 17, carried: 0 });
        assert_eq!(says(&files, KEY_WHITESPACE), "17 whitespace-only lines are not counted while whitespace changes are hidden");
        let commit = figure_marks(&Figure::Commit { removed: 4, hidden_tests: 0 });
        assert_eq!(says(&commit, KEY_REMOVED), "Removed lines count in All changes only: this commit's figure leaves out its 4 removed lines");
        // Where whitespace changes are shown, `whitespace` is 0 and nothing is said: it is the caller's number, and a mark never outlives the lines it names.
        assert!(figure_marks(&Figure::Files { hidden_tests: 0, local_tree: false, whitespace: 0, carried: 0 }).is_empty());
    }

    #[test]
    fn the_uncommitted_figure_says_that_what_is_read_there_does_not_carry_into_commits() {
        let marks = figure_marks(&Figure::Files { hidden_tests: 0, local_tree: true, whitespace: 0, carried: 0 });
        assert_eq!(keys(&marks), [KEY_UNCOMMITTED]);
        assert_eq!(says(&marks, KEY_UNCOMMITTED), "Coverage of uncommitted changes does not carry into commits");
    }

    #[test]
    fn several_things_left_out_are_several_marks_in_one_order_each_with_its_own_numbers() {
        let marks = figure_marks(&Figure::Files { hidden_tests: 2, local_tree: true, whitespace: 5, carried: 9 });
        assert_eq!(keys(&marks), [KEY_HIDDEN_TESTS, KEY_UNCOMMITTED, KEY_WHITESPACE, KEY_CARRIED]);
        assert_eq!(says(&marks, KEY_HIDDEN_TESTS), "2 test files hidden, still counted");
        assert!(says(&marks, KEY_WHITESPACE).starts_with("5 whitespace-only lines"));
        assert!(says(&marks, KEY_CARRIED).starts_with("Includes 9 lines"));
    }

    #[test]
    fn hunks_the_model_did_not_see_whole_are_counted_as_hunks_and_each_file_is_named_once_however_many_of_its_hunks_there_are() {
        let notes: Vec<HunkNote> = [("a.rs", 1), ("a.rs", 2), ("b.rs", 3), ("a.rs", 4), ("c.rs", 5), ("d.rs", 6), ("e.rs", 7), ("f.rs", 8)].iter().map(|(p, n)| note(p, *n)).collect();
        // Not seen at all (`omitted`) and seen only at the start (`cut`) are two marks with the same count: hunks, not files, and the files after the fifth only counted.
        assert_eq!(omitted(&notes).as_deref(), Some("The model did not see 8 hunks: a.rs, b.rs, c.rs, d.rs, e.rs and 1 more"));
        assert_eq!(cut(&notes).as_deref(), Some("The model saw only the start of 8 hunks: a.rs, b.rs, c.rs, d.rs, e.rs and 1 more"));
        assert_eq!(omitted(&notes[..2]).as_deref(), Some("The model did not see 2 hunks: a.rs"));
        assert_eq!((omitted(&[]), cut(&[])), (None, None));
    }

    #[test]
    fn a_snapshot_that_a_cap_cut_says_how_many_files_and_one_that_no_cap_touched_says_nothing() {
        assert_eq!(capped_text(Capped::default()), None);
        let text = capped_text(Capped { files_over: 3, unkept: 0 }).expect("a cap on the files");
        assert!(text.contains("3 changed files past the"), "{text}");
        let text = capped_text(Capped { files_over: 0, unkept: 1 }).expect("a cap on a file's text");
        assert!(text.contains("1 file over"), "{text}");
        let both = capped_text(Capped { files_over: 2, unkept: 2 }).expect("both");
        assert!(both.contains("2 changed files") && both.contains("2 files over"), "{both}");
    }

    #[test]
    fn every_caveat_kind_has_its_own_key_and_a_pure_text_naming_its_number_and_the_lists_stop_where_they_say() {
        // The texts every mark can have, with the number each is given: the number is in the words, so a figure's mark cannot say another one.
        let all: Vec<(&str, String)> = vec![
            (KEY_WHITESPACE, whitespace(31)),
            (KEY_APPENDED, appended(4)),
            (KEY_GREP, grep(2000)),
            (KEY_REMOVED, removed(31)),
            (KEY_CHECKS, checks(31)),
            (KEY_CARRIED, carried(31)),
            (KEY_HIDDEN_TESTS, hidden_tests(31)),
            (KEY_THREADS, threads(31)),
        ];
        for (key, words) in &all {
            assert!(key.starts_with("caveat-"), "{key}");
            assert!(words.contains("31") || words.contains('4') || words.contains("2000"), "{key}: {words}");
        }
        let keys: Vec<&str> = all.iter().map(|(k, _)| *k).collect();
        let mut unique = keys.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), keys.len(), "one key a kind");
    }
}
