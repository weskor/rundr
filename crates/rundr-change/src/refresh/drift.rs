//! Where a view stands with the repository's range, as one explicit state machine (the rule in `docs/architecture.md`): current, a look at the repository out, or a
//! refresh loading. See [`super`] for what noticing and refreshing mean.
//!
//! It was `Range { newer: Option<Newer>, checking: bool, refreshing: bool }`: eight combinations, of which "refreshing without a newer range" and "checking while
//! refreshing" mean nothing, and one that did harm. A look that was out when the refresh began was dropped on its answer (the view's load had moved on), so its `checking`
//! was never cleared; when the refresh then failed, nothing was out and `checking` still said so, and the view never looked at the repository again. Here a refresh *replaces*
//! a look ([`State::Refreshing`] has no look in it), and a look that comes back after that is an event that state ignores.
//!
//! The machine decides; the driver ([`Rundr::begin_check_newer`], [`Rundr::change_newer_checked`], [`Rundr::begin_refresh`], [`Rundr::change_refreshed`]) runs what it asks
//! for and keeps the load id that says which answer is the current one.

use super::Newer;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Nothing out. `newer`: the range the repository has now, when it is not the pinned one.
    Settled { newer: Option<Newer> },
    /// A look at the repository is out.
    Checking { newer: Option<Newer> },
    /// A refresh to the `newer` range is loading. The view stays usable meanwhile.
    Refreshing { newer: Newer },
}

impl Default for State {
    fn default() -> Self {
        State::Settled { newer: None }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The repository moved, or the view is shown: resolve its range again.
    Look,
    /// The look came back with a range that is not the pinned one.
    Found(Newer),
    /// The look came back with the pinned range.
    Unchanged,
    /// The look could not resolve a range (the repository may be in the middle of a rebase).
    LookFailed,
    /// `change.refresh`: take the newer range.
    Refresh,
    /// The refresh loaded: the view has the new range.
    Refreshed,
    /// The refresh could not load: the view keeps the range it has, and the notice stays.
    RefreshFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Resolve the worktree's range on a worker.
    Resolve,
    /// Load the newer range on a worker.
    Load,
    /// There is nothing to refresh to, or a refresh is out already.
    Declined,
}

impl State {
    /// A view that knows of a newer range and has nothing out.
    pub fn behind(newer: Newer) -> State {
        State::Settled { newer: Some(newer) }
    }

    /// The newer range the notice is about.
    pub fn newer(&self) -> Option<&Newer> {
        match self {
            State::Settled { newer } | State::Checking { newer } => newer.as_ref(),
            State::Refreshing { newer } => Some(newer),
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn is_checking(&self) -> bool {
        matches!(self, State::Checking { .. })
    }

    pub fn is_refreshing(&self) -> bool {
        matches!(self, State::Refreshing { .. })
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (std::mem::take(state), event) {
        (State::Settled { newer }, Event::Look) => {
            *state = State::Checking { newer };
            vec![Effect::Resolve]
        }
        (State::Checking { newer: Some(newer) } | State::Settled { newer: Some(newer) }, Event::Refresh) => {
            *state = State::Refreshing { newer };
            vec![Effect::Load]
        }
        (previous @ (State::Checking { newer: None } | State::Settled { newer: None } | State::Refreshing { .. }), Event::Refresh) => {
            *state = previous;
            vec![Effect::Declined]
        }
        (State::Checking { .. }, Event::Found(newer)) => {
            *state = State::Settled { newer: Some(newer) };
            Vec::new()
        }
        (State::Checking { .. }, Event::Unchanged) => {
            *state = State::Settled { newer: None };
            Vec::new()
        }
        (State::Checking { newer }, Event::LookFailed) => {
            *state = State::Settled { newer };
            Vec::new()
        }
        (State::Refreshing { .. }, Event::Refreshed) => {
            *state = State::Settled { newer: None };
            Vec::new()
        }
        (State::Refreshing { newer }, Event::RefreshFailed) => {
            *state = State::Settled { newer: Some(newer) };
            Vec::new()
        }
        // Every pair that is left changes nothing: a look while one is out or a refresh loads, an answer to a look that is not out (a refresh replaced it) or to a refresh that
        // is not loading.
        (previous, _) => {
            *state = previous;
            Vec::new()
        }
    }
}

#[cfg(test)]
#[path = "drift_tests.rs"]
mod tests;
