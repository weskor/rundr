//! Sentences the Changes view says in more than one place, as data.

/// What the empty state says, where `against` is what the change was compared with. Nothing in it suggests something is wrong: a
/// branch that equals its own remote copy, or the default branch fully pushed, has simply nothing to review.
pub fn empty_copy(against: Option<&str>) -> (String, String) {
    match against {
        Some(target) => (format!("Nothing ahead of {target}"), format!("This branch has no changes beyond {target}. Commit some work and it shows here.")),
        None => ("Nothing ahead yet".to_owned(), "There is nothing to compare this branch with yet. Commit some work and it shows here.".to_owned()),
    }
}

/// `+4 \u{2212}3`, a side that is 0 left out (zero is not a change): the words of a change's lines wherever they are one string (a tooltip, a picker's detail). Nothing changed is empty.
pub fn counts<T: Default + PartialEq + std::fmt::Display>(added: T, removed: T) -> String {
    let zero = T::default();
    match (added != zero, removed != zero) {
        (false, false) => String::new(),
        (true, false) => format!("+{added}"),
        (false, true) => format!("\u{2212}{removed}"),
        (true, true) => format!("+{added} \u{2212}{removed}"),
    }
}

#[cfg(test)]
mod counts_tests {
    use super::counts;

    #[test]
    fn a_zero_side_is_never_written() {
        assert_eq!((counts(4, 0).as_str(), counts(0, 3).as_str(), counts(4, 3).as_str(), counts(0, 0).as_str()), ("+4", "\u{2212}3", "+4 \u{2212}3", ""));
    }
}

/// The sentence of a change that could not be read, where git's own error is one a person can act on: another git process holds the repository (a lock file, a repack), the folder is no
/// repository, the revision it compares with is not there. Anything else gets the general sentence and the line git wrote, which is under it as it was written.
pub fn read_failed(git_said: &str) -> &'static str {
    let said = git_said.to_lowercase();
    if said.contains("repack") || said.contains("gc --auto") || said.contains("garbage collect") {
        "Git is busy repacking. Try again in a moment."
    } else if said.contains(".lock") || said.contains("another git process") {
        "Another git process is using this repository. Try again in a moment."
    } else if said.contains("not a git repository") {
        "This folder is not a git repository."
    } else if said.contains("unknown revision") || said.contains("bad revision") || said.contains("bad object") {
        "A commit this change compares with is not in this repository. Fetch it, then try again."
    } else {
        "Try again in a moment. If it keeps failing, the line below says why."
    }
}

#[cfg(test)]
mod read_failed_tests {
    use super::read_failed;

    #[test]
    fn git_errors_a_person_can_act_on_are_said_and_the_rest_keep_the_general_sentence() {
        assert_eq!(read_failed("fatal: Unable to create '/r/.git/index.lock': File exists."), "Another git process is using this repository. Try again in a moment.");
        assert_eq!(read_failed("error: cannot lock ref; gc --auto is running (repack)"), "Git is busy repacking. Try again in a moment.");
        assert_eq!(read_failed("fatal: not a git repository (or any of the parent directories): .git"), "This folder is not a git repository.");
        assert_eq!(read_failed("fatal: ambiguous argument 'origin/x': unknown revision or path not in the working tree."), "A commit this change compares with is not in this repository. Fetch it, then try again.");
        assert!(read_failed("fatal: something new").starts_with("Try again in a moment."));
    }
}
