//! What needs the person, as data: the first thing the page says. Each line is there only when it is true; when none is, one quiet line says so.

/// One thing that waits for the person, in the order the page lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Need {
    /// A check that failed: its place among the checks the page lists (`Item::Check`), its name and its stage.
    Failing { at: usize, name: String, stage: Option<String> },
    /// Threads that wait for an answer: how many.
    Threads(usize),
    /// An agent answered a note or a question the person sent, or needs them in its terminal: the record, the words, whether the changes since can be shown.
    Agent { record: String, words: String, needs_you: bool, changes: bool },
}

/// `1 thread waits for your answer`, `3 threads wait for your answer`.
pub fn thread_words(n: usize) -> String {
    if n == 1 { "1 thread waits for your answer".to_owned() } else { format!("{n} threads wait for your answer") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threads_are_counted_in_the_singular_and_the_plural() {
        assert_eq!(thread_words(1), "1 thread waits for your answer");
        assert_eq!(thread_words(3), "3 threads wait for your answer");
    }
}
