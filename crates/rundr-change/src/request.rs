//! What the Change view knows of the space's request, as data: where a read of its details stands ([`Fetch`]). The watcher that reads it, and the page that shows it, are the window's.

use rundr_explain::change::Origin;
use rundr_explain::forge::{ForgeError, RequestDetails, RequestInfo};
use std::time::Duration;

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

/// How the watcher is doing with a space's request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Watch {
    #[default]
    Watching,
    /// The request was not read 8 times in a row: it is not watched until a refresh asks again.
    GivenUp,
}

/// What the window's watcher has of a space's request, as one value of borrowed data: what the last read said and brought, the sidebar's line, how the watcher is doing, where the
/// request is and the checkout its calls run in. A space the watcher knows nothing of has `Facts::default()`.
#[derive(Clone, Debug, Default)]
pub struct Facts<'a> {
    /// Where the read of the details stands (`None`: it was never asked for).
    pub fetch: Option<&'a Fetch>,
    /// The details, when they were read (kept while they are read again, and after a failure).
    pub details: Option<&'a RequestDetails>,
    /// The request the space has, from the native watcher.
    pub info: Option<&'a RequestInfo>,
    /// The words of the latest event of the request, while they are shown, and how long ago it happened.
    pub event: Option<(&'a str, Duration)>,
    /// The watcher's own trouble with the space (a rate limit, a login), if any.
    pub problem: Option<&'a ForgeError>,
    /// How the watcher is doing with the space.
    pub watch: Watch,
    /// Where the request is (its forge and the argument that names its project), when the watcher found it.
    pub origin: Option<&'a Origin>,
    /// The top of the space's repository as the watcher found it (empty or `None`: not known).
    pub top: Option<&'a str>,
}

/// The request watcher's facts about a space.
pub trait RequestFacts {
    fn request(&self, space: &str) -> Facts<'_>;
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

/// What of the request the bar says: its number where the panel's tab does not say it (Walkthrough), and what fails in it (`1 failing`), in every mode but the Overview, whose page has both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Say {
    /// The number and what fails.
    Both,
    /// What fails only.
    Failing,
    /// Neither.
    Nothing,
}

impl Say {
    pub fn number(self) -> bool {
        self == Say::Both
    }

    pub fn failing(self) -> bool {
        self != Say::Nothing
    }
}

/// What the bar says in `mode`: Review has the tab's number and says only what fails; Walkthrough has both; the Overview says neither (the page's Request section and Checks do).
pub fn say(mode: crate::Mode) -> Say {
    match mode {
        crate::Mode::Review => Say::Failing,
        crate::Mode::Walkthrough => Say::Both,
        crate::Mode::Overview => Say::Nothing,
    }
}
