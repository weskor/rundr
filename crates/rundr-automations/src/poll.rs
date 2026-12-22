//! How often a request is looked at, and how a failing look backs off: the pace the merge request watcher keeps, shared by the window's own watcher (the sidebar's request line) and the engine's
//! (`forge` automations), from t3code's watch (MIT, T3 Tools Inc.: `PullRequestWatchReactor.ts`, `SourceControlRateLimit`). The health of one space's polls is [`crate::phase`].

use std::time::Duration;

use rundr_explain::forge::ForgeError;
use rundr_explain::model::Forge;

/// How often a space with an open request is polled, and one without.
pub const OPEN_EVERY: Duration = Duration::from_secs(90);
pub const QUIET_EVERY: Duration = Duration::from_secs(300);
/// How long after its head commit moved a branch without an open request is still looked at as often as one with a request: a push is usually followed by the request, and by its first failure
/// minutes later, before a person or an agent pushes again.
pub const FRESH_FOR: Duration = Duration::from_secs(10 * 60);
/// The longest wait after failures.
pub const BACKOFF_MAX: Duration = Duration::from_secs(15 * 60);
/// Polls running at once: so forge calls in flight (a poll makes its calls one after another).
pub const MOST_RUNNING: usize = 2;
/// Hard failures of a request's reads in a row after which it is not watched until a refresh (t3code's `READ_FAILURE_LIMIT`). A rate limit is no failure, and neither are the network being down and a
/// timeout: those can outlast any limit and heal by themselves.
pub const GIVE_UP_AFTER: u32 = 8;
/// A full read even when the fingerprint did not move (t3code: fingerprints miss edits of comments among the older ones).
pub const FULL_EVERY: Duration = Duration::from_secs(30 * 60);
/// A rate limit pauses the host for this long, doubling with each one in a row, to [`PAUSE_MAX`] (t3code's `SourceControlRateLimit`).
pub const PAUSE_FIRST: Duration = Duration::from_secs(30);
pub const PAUSE_MAX: Duration = Duration::from_secs(15 * 60);

/// How long the `attempt`th rate limit in a row pauses a host: 30 s, doubled each time, to 15 minutes.
pub fn pause_for(attempt: u32) -> Duration {
    PAUSE_FIRST.saturating_mul(1u32 << attempt.saturating_sub(1).min(10)).min(PAUSE_MAX)
}

/// The wait after a look that found no open request: [`OPEN_EVERY`] while the branch's head commit moved less than [`FRESH_FOR`] ago (`since_moved`; none: it has not moved since it was first seen),
/// else [`QUIET_EVERY`]. A back-off ([`backoff`]) and a rate limit's pause are not shortened by it: they set the wait themselves.
pub fn quiet_wait(since_moved: Option<Duration>) -> Duration {
    if since_moved.is_some_and(|s| s < FRESH_FOR) { OPEN_EVERY } else { QUIET_EVERY }
}

/// The wait after `failures` failures in a row: the interval for the space's state, doubled for each, to at most [`BACKOFF_MAX`].
pub fn backoff(failures: u32, open: bool) -> Duration {
    let base = if open { OPEN_EVERY } else { QUIET_EVERY };
    base.saturating_mul(1u32 << failures.min(10)).min(BACKOFF_MAX)
}

/// A forge, or one host of it, that is not asked again until a refresh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stop {
    pub forge: Forge,
    /// None: the whole forge (its CLI is not installed); some: `glab` has no login for that host.
    pub host: Option<String>,
}

impl Stop {
    pub fn of(error: &ForgeError) -> Option<Stop> {
        match error {
            ForgeError::MissingCli(forge) => Some(Stop { forge: *forge, host: None }),
            ForgeError::NotLoggedIn(forge, host) => Some(Stop { forge: *forge, host: Some(host.to_ascii_lowercase()) }),
            _ => None,
        }
    }

    pub fn covers(&self, forge: Forge, host: Option<&str>) -> bool {
        self.forge == forge && (self.host.is_none() || self.host.as_deref() == host.map(str::to_ascii_lowercase).as_deref())
    }
}
