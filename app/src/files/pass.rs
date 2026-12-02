//! When the Files pane looks at the disk again (`fresh`), as one explicit state machine (the rule in `docs/architecture.md`): at most one pass at a time, one every
//! [`POLL`](super::POLL) seconds, and one at once when the pane is shown, the window focused or a tab come back to ([`Event::Soon`]).
//!
//! It was three fields, `due`, `last` and `running`, and the combination "due while running" meant "once more when this one lands" without saying so. [`State`] says it:
//! **Idle** (the last pass began at `last`), **Due** (one is wanted now) and **Running** (`again`: another was asked for meanwhile). The machine returns what to do
//! ([`Effect`]) and asks for no frame: an idle pane has no clock of its own beyond the one wake it sets for the next pass, so a window that is not drawing is not asked to.

use super::POLL;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    /// Nothing out; the last pass began at `last` on the window's clock (0 before the first).
    Idle { last: f64 },
    /// A pass is wanted at the next turn of the poll.
    Due { last: f64 },
    /// A pass is out, begun at `last`; `again`: a look was asked for meanwhile, so one more follows when it lands.
    Running { last: f64, again: bool },
}

impl Default for State {
    fn default() -> Self {
        State::Idle { last: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A look is wanted soon: the pane was shown, the window focused, a tab came back, `files.refresh` was run.
    Soon,
    /// The window's poll came round, `now` on its clock, while the pane is in front and the window active.
    Turn { now: f64 },
    /// The pass came back.
    Landed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// Begin a pass now (it came to `now`: its start is the machine's `last`).
    Look,
    /// The poll comes round again in this many seconds.
    WakeIn(f64),
}

impl State {
    /// When the last pass began.
    #[cfg(test)]
    pub fn last(&self) -> f64 {
        match self {
            State::Idle { last } | State::Due { last } | State::Running { last, .. } => *last,
        }
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (*state, event) {
        (State::Idle { last }, Event::Soon) => {
            *state = State::Due { last };
            Vec::new()
        }
        (State::Running { last, .. }, Event::Soon) => {
            *state = State::Running { last, again: true };
            Vec::new()
        }
        (State::Due { .. }, Event::Turn { now }) => {
            *state = State::Running { last: now, again: false };
            vec![Effect::Look, Effect::WakeIn(POLL)]
        }
        (State::Idle { last }, Event::Turn { now }) => {
            if now - last < POLL {
                return vec![Effect::WakeIn((POLL - (now - last)).max(0.05))];
            }
            *state = State::Running { last: now, again: false };
            vec![Effect::Look, Effect::WakeIn(POLL)]
        }
        (State::Running { last, again }, Event::Landed) => {
            *state = if again { State::Due { last } } else { State::Idle { last } };
            Vec::new()
        }
        // Every pair that is left changes nothing: a look asked for when one is already due or going to follow, a turn while a pass is out (its landing is what comes next).
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[path = "pass_tests.rs"]
mod tests;
