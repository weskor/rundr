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

    #[test]
    fn whitespace_says_how_many_lines_are_left_out_and_why() {
        assert_eq!(whitespace(17), "17 whitespace-only lines are not counted while whitespace changes are hidden");
        assert_eq!(whitespace(1), "1 whitespace-only line is not counted while whitespace changes are hidden");
    }

    #[test]
    fn omitted_and_cut_hunks_name_their_files_once_each_and_say_how_many_hunks() {
        assert_eq!(omitted(&[]), None);
        assert_eq!(cut(&[]), None);
        let two = [note("a.rs", 1), note("b.rs", 2), note("a.rs", 3)];
        assert_eq!(omitted(&two).as_deref(), Some("The model did not see 3 hunks: a.rs, b.rs"));
        assert_eq!(omitted(&two[..1]).as_deref(), Some("The model did not see 1 hunk: a.rs"));
        assert_eq!(cut(&two).as_deref(), Some("The model saw only the start of 3 hunks: a.rs, b.rs"));
        assert_eq!(cut(&two[1..2]).as_deref(), Some("The model saw only the start of 1 hunk: b.rs"));
    }

    #[test]
    fn a_list_of_files_stops_at_five_and_counts_the_rest() {
        let many: Vec<HunkNote> = (0..8).map(|n| note(&format!("f{n}.rs"), n)).collect();
        assert_eq!(omitted(&many).as_deref(), Some("The model did not see 8 hunks: f0.rs, f1.rs, f2.rs, f3.rs, f4.rs and 3 more"));
        assert_eq!(omitted(&many[..5]).as_deref(), Some("The model did not see 5 hunks: f0.rs, f1.rs, f2.rs, f3.rs, f4.rs"));
        assert_eq!(omitted(&many[..6]).as_deref(), Some("The model did not see 6 hunks: f0.rs, f1.rs, f2.rs, f3.rs, f4.rs and 1 more"));
    }

    #[test]
    fn the_uncommitted_and_hidden_test_caveats_say_what_is_not_carried_and_what_is_still_counted() {
        assert_eq!(uncommitted(), "Coverage of uncommitted changes does not carry into commits");
        assert_eq!(hidden_tests(12), "12 test files hidden, still counted");
        assert_eq!(hidden_tests(1), "1 test file hidden, still counted");
    }

    #[test]
    fn the_other_caveats_say_exactly_what_was_left_out() {
        assert_eq!(appended(3), "The generator added these 3 files: the model did not place them.");
        assert_eq!(appended(1), "The generator added this file: the model did not place it.");
        assert_eq!(grep(2000), "Showing the first 2000 matches; more were found");
        assert_eq!(buffer(), "Only the first 2 MB of this file are shown");
        assert_eq!(removed(4), "Removed lines count in All changes only: this commit's figure leaves out its 4 removed lines");
        assert_eq!(removed(1), "Removed lines count in All changes only: this commit's figure leaves out its 1 removed line");
        assert_eq!(checks(100), "Only the first 100 checks were read; the request has more");
        assert_eq!(carried(12), "Includes 12 lines read in the previous range of this change");
        assert_eq!(carried(1), "Includes 1 line read in the previous range of this change");
    }
}
