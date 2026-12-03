//! What the Change view knows of the space's request, as data: where a read of its details stands ([`Fetch`]). The watcher that reads it, and the page that shows it, are the window's.

use rundr_explain::forge::ForgeError;

/// Where a space's details stand.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Fetch {
    /// Nothing asked yet.
    #[default]
    Idle,
    Loading,
    Ready,
    /// The forge has no open request for the branch.
    Empty,
    Failed(ForgeError),
}

/// Whether a request that targets `target` is aimed somewhere else than the branch the Change view compared the work with (`against`, as
/// `origin/main` or `main`). A view that compared with nothing has nothing to differ from.
pub fn targets_elsewhere(against: Option<&str>, target: &str) -> bool {
    let Some(against) = against else { return false };
    !target.is_empty() && against != target && against.split_once('/').is_none_or(|(_, branch)| branch != target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_to_a_branch_other_than_the_one_the_view_compares_with_is_noticed() {
        assert!(!targets_elsewhere(Some("origin/main"), "main"));
        assert!(!targets_elsewhere(Some("main"), "main"));
        assert!(!targets_elsewhere(Some("origin/release/1.2"), "release/1.2"));
        assert!(targets_elsewhere(Some("origin/main"), "develop"));
        assert!(targets_elsewhere(Some("origin/main"), "release/1.2"));
        assert!(!targets_elsewhere(None, "develop"), "compared with no branch: nothing to differ from");
        assert!(!targets_elsewhere(Some("origin/main"), ""), "a target the forge did not say");
    }
}
