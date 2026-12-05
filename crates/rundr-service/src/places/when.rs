//! When the places are read again, as one explicit state machine (the rule in `docs/architecture.md`): at once when the set of (task, folder) changes, otherwise every [`EVERY`]
//! milliseconds while at least one such task exists, never while a read is out (one at a time), and never for an empty set that was already read (an idle board costs nothing).
//!
//! **Start** (nothing read yet: the first look reads even an empty set, so a `places.json` of an earlier engine is replaced), **Idle** (the last read landed at `at`, or began then if that is later, for the set `seen`),
//! **Running** (read number `nth` is out, begun at `at` for `seen`). A read that is out for [`LIMIT`] (or that began after the clock now says: the clock stepped back) is **abandoned**: the machine goes
//! Idle by itself, and the answer of that read, if it ever comes, is dropped (it carries its number; only the current read's is taken). The machine returns what to do ([`Effect`]); the caller runs
//! the read on a worker and answers [`Event::Landed`].

use rundr_board::{Id, Ms};

/// The longest a set of tasks goes without being read again.
pub const EVERY: Ms = 30_000;

/// The longest a read may be out before it is given up. (A read stops itself after a minute; this is for the worker that never answers.)
pub const LIMIT: Ms = 300_000;

/// A task and the folder it works in; the set is sorted and has no repeats.
pub type Key = (Id, String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Start,
    Idle { seen: Vec<Key>, at: Ms, nth: u64 },
    Running { seen: Vec<Key>, at: Ms, nth: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The loop looks at `now`: the tasks that are claimed or blocked and have a folder.
    Look { now: Ms, keys: Vec<Key> },
    /// The answer of read number `nth` came back (a failed one too) at `now`.
    Landed { nth: u64, now: Ms },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Read the places of the set now, as read number `nth`.
    Refresh { nth: u64 },
    /// Look again at this time.
    WakeAt(Ms),
    /// The read that was out is given up.
    Abandon,
    /// The answer that came is the current read's: take it.
    Take,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (&*state, event) {
        (State::Start, Event::Look { now, keys }) => {
            *state = State::Running { seen: keys, at: now, nth: 1 };
            vec![Effect::Refresh { nth: 1 }]
        }
        (State::Idle { seen, at, nth }, Event::Look { now, keys }) => {
            // A clock that stepped back (`now < at`) reads at once, instead of waiting for it to catch up.
            if keys != *seen || (!keys.is_empty() && (now < *at || now - *at >= EVERY)) {
                let nth = nth + 1;
                *state = State::Running { seen: keys, at: now, nth };
                vec![Effect::Refresh { nth }]
            } else if keys.is_empty() {
                Vec::new()
            } else {
                vec![Effect::WakeAt(*at + EVERY)]
            }
        }
        (State::Running { seen, at, nth }, Event::Look { now, keys }) => {
            if now < *at || now - *at >= LIMIT {
                // A read given up for its age waits the usual time; one given up for a clock that stepped back is read again at once.
                *state = State::Idle { seen: seen.clone(), at: if now < *at { *at } else { now }, nth: *nth };
                let mut effects = vec![Effect::Abandon];
                effects.extend(step(state, Event::Look { now, keys }));
                effects
            } else {
                vec![Effect::WakeAt(*at + LIMIT)]
            }
        }
        (State::Running { seen, at, nth }, Event::Landed { nth: from, now }) if from == *nth => {
            // The next read is due [`EVERY`] after this one landed, and never sooner than [`EVERY`] after it began: a read that takes 30 s or more is not followed by another at once.
            *state = State::Idle { seen: seen.clone(), at: now.max(*at), nth: *nth };
            vec![Effect::Take]
        }
        (State::Running { .. }, Event::Landed { .. }) | (State::Start | State::Idle { .. }, Event::Landed { .. }) => Vec::new(),
    }
}
