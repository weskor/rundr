//! What needs the person, as data: the first thing the page says. Each line is there only when it is true; when none is, one quiet line says so.

/// One thing that waits for the person, in the order the page lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Need {
    /// A check that failed: its place among the checks the page lists (`Item::Check`), its name and its stage.
    Failing { at: usize, name: String, stage: Option<String> },
    /// Threads that wait for an answer: how many.
    Threads(usize),
    /// What of the person's own review is left: the words.
    Review(String),
    /// An agent answered a note or a question the person sent, or needs them in its terminal: the record, the words, whether the changes since can be shown.
    Agent { record: String, words: String, needs_you: bool, changes: bool },
}

/// `1 thread waits for your answer`, `3 threads wait for your answer`.
pub fn thread_words(n: usize) -> String {
    if n == 1 { "1 thread waits for your answer".to_owned() } else { format!("{n} threads wait for your answer") }
}

/// Where the person's own review stands, in words, while any of it is left: `Your review: 12 of 27 lines seen · 2 of 4 files viewed`. A figure that is done is left out, and none
/// is said when there is nothing to read or all of it is read: that is not a thing that waits.
pub fn review_words(lines_seen: u32, lines_total: u32, files_viewed: u32, files_total: u32) -> Option<String> {
    let mut parts = Vec::new();
    if lines_seen < lines_total {
        parts.push(format!("{lines_seen} of {lines_total} lines seen"));
    }
    if files_viewed < files_total {
        parts.push(format!("{files_viewed} of {files_total} files viewed"));
    }
    (!parts.is_empty()).then(|| format!("Your review: {}", parts.join(" \u{b7} ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_review_that_is_read_or_empty_needs_nothing_and_one_that_is_not_says_what_is_left() {
        assert_eq!(review_words(12, 27, 2, 4).as_deref(), Some("Your review: 12 of 27 lines seen \u{b7} 2 of 4 files viewed"));
        assert_eq!(review_words(27, 27, 2, 4).as_deref(), Some("Your review: 2 of 4 files viewed"));
        assert_eq!(review_words(12, 27, 4, 4).as_deref(), Some("Your review: 12 of 27 lines seen"));
        assert_eq!(review_words(27, 27, 4, 4), None);
        assert_eq!(review_words(0, 0, 0, 0), None, "nothing to read");
    }

    #[test]
    fn threads_are_counted_in_the_singular_and_the_plural() {
        assert_eq!(thread_words(1), "1 thread waits for your answer");
        assert_eq!(thread_words(3), "3 threads wait for your answer");
    }
}
