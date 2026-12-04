//! The health of one space's polls, as a machine: how failures count, when the wait grows, and when a request is given up on. It was three fields of the watcher's slot (`failures`,
//! `hard_failures`, `given_up`) that had to agree; it is one `State` now (docs/architecture.md, "Explicit state machines"). Pure: no clock, no I/O.
//!
//! * A poll that lands makes the space **Healthy**.
//! * A failure that is the network's or a timeout (**Soft**) backs the next poll off; one that is the forge's own answer (**Hard**: a missing CLI, a refused login, a bad reply) does too and also
//!   counts towards giving up: [`GIVE_UP_AFTER`] in a row and the request is **GivenUp** until a refresh. A rate limit is neither: the host's pause says when to ask again (`poll::pause_for`).
//! * A refresh makes it Healthy; the space moving to another branch forgets the hard failures (another request, another chance).

use std::time::Duration;

use crate::poll::{GIVE_UP_AFTER, backoff};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Healthy,
    /// Failures in a row of any kind but a rate limit (what the back-off grows with) and the ones among them that count towards giving up.
    Failing { failures: u32, hard: u32 },
    /// Not polled until a refresh.
    GivenUp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A poll landed.
    Landed,
    /// A poll failed because the network was down or the call timed out.
    Soft,
    /// A poll failed for a reason that will not mend by itself.
    Hard,
    /// The person asked for every space to be looked at again.
    Refresh,
    /// The space is on another branch now.
    Elsewhere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The next poll waits this long (`requests::backoff` for the space's state is applied to `failures`).
    Backoff { failures: u32 },
    /// Eight hard failures in a row: stop asking.
    GiveUp,
}

impl State {
    pub fn is_given_up(&self) -> bool {
        matches!(self, State::GivenUp)
    }

    pub fn failures(&self) -> u32 {
        match self {
            State::Failing { failures, .. } => *failures,
            _ => 0,
        }
    }

    pub fn hard(&self) -> u32 {
        match self {
            State::Failing { hard, .. } => *hard,
            _ => 0,
        }
    }
}

/// How long to wait for `effect`, for a space that has (`open`) a request or not.
pub fn wait(effect: Effect, open: bool) -> Option<Duration> {
    match effect {
        Effect::Backoff { failures } => Some(backoff(failures, open)),
        Effect::GiveUp => None,
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (*state, event) {
        (State::GivenUp, Event::Refresh | Event::Elsewhere) => {
            *state = State::Healthy;
            Vec::new()
        }
        // Given up on: what was already in flight says nothing more.
        (State::GivenUp, _) => Vec::new(),
        (_, Event::Landed | Event::Refresh) => {
            *state = State::Healthy;
            Vec::new()
        }
        (State::Failing { failures, .. }, Event::Elsewhere) => {
            *state = State::Failing { failures, hard: 0 };
            Vec::new()
        }
        (State::Healthy, Event::Elsewhere) => Vec::new(),
        (now, Event::Soft | Event::Hard) => {
            let hard = now.hard() + u32::from(event == Event::Hard);
            let failures = now.failures() + 1;
            if hard >= GIVE_UP_AFTER {
                *state = State::GivenUp;
                return vec![Effect::Backoff { failures }, Effect::GiveUp];
            }
            *state = State::Failing { failures, hard };
            vec![Effect::Backoff { failures }]
        }
    }
}
