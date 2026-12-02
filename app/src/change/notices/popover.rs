//! The notices popover of the Changes view (`notices`) as an explicit state machine (the rule in `docs/architecture.md`): it is open **for a space**, or closed.
//!
//! It was a `bool` on the window, `change_notices_open`, read together with "does the front view have notices". That allowed a flag that was true with nothing to show:
//! when the last notice went (a refresh answered, the range moved) the popover vanished but the flag stayed, so the next notice, minutes later, opened it by itself;
//! `space r` meanwhile closed what was not open; and a flag raised in one space was still raised when another space's view came to the front.
//! Here the poll tells the machine what is there ([`Event::Seen`]) and the machine closes itself the moment what it is open for is gone.

/// The popover: closed, or open for the space whose notices it lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Closed,
    Open { space: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A chip or `space r`: the popover of `space`, which has notices, opens.
    Open { space: String },
    /// Its Escape, the press outside it, its buttons, a change of mode or of source, and leaving the view.
    Close,
    /// What the poll sees: the space whose view is in front (if any) and whether it has notices now.
    Seen { front: Option<String>, any: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// What the window draws changed.
    Redraw,
}

impl State {
    pub fn is_open(&self) -> bool {
        matches!(self, State::Open { .. })
    }

    /// Open for `space`.
    pub fn is_open_for(&self, space: &str) -> bool {
        matches!(self, State::Open { space: s } if s == space)
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (&*state, event) {
        (State::Closed, Event::Open { space }) => {
            *state = State::Open { space };
            vec![Effect::Redraw]
        }
        // Opening again for the space it is open for changes nothing; for another, it moves there.
        (State::Open { space: now }, Event::Open { space }) => {
            if *now == space {
                return Vec::new();
            }
            *state = State::Open { space };
            vec![Effect::Redraw]
        }
        (State::Open { .. }, Event::Close) => {
            *state = State::Closed;
            vec![Effect::Redraw]
        }
        (State::Closed, Event::Close) => Vec::new(),
        // The space it is open for is not in front, or has nothing left to say: it closes, and does not wait for the next notice.
        (State::Open { space }, Event::Seen { front, any }) => {
            if front.as_deref() == Some(space.as_str()) && any {
                return Vec::new();
            }
            *state = State::Closed;
            vec![Effect::Redraw]
        }
        (State::Closed, Event::Seen { .. }) => Vec::new(),
    }
}

#[cfg(test)]
#[path = "popover_tests.rs"]
mod tests;
