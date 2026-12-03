//! The look at the working tree as one explicit state machine (the rule in `docs/architecture.md`): either nothing is out, or a look is, asked for one load of the range.
//!
//! It was `probing: bool`, set when a look began and cleared by its answer. The answer is dropped when the view's load has moved on (a refresh takes another range, and the
//! view's load id with it), so a look that was out at that moment never cleared the flag: the view waited for an answer nobody would take, and never looked at the tree again.
//! Here the load a look was asked for is in the state, and a view whose load moved on lets the look go ([`Event::Moved`]).
//!
//! The other half of what the view knows of the tree, whether what it shows is what the disk has, is [`super::fresh`]'s: the two do not depend on each other.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    /// A look is out, asked for the range's load `load_id`.
    Looking { load_id: u64 },
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn looking(&self) -> bool {
        matches!(self, State::Looking { .. })
    }

    /// Hears `event`; what it asks for.
    pub fn send(&mut self, event: Event) -> Vec<Effect> {
        step(self, event)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The poll wants a look for the range's load `load_id`.
    Ask { load_id: u64 },
    /// The look for `load_id` came back (whatever it said).
    Answered { load_id: u64 },
    /// The view's load is now `load_id`: a look that was asked for another one will not be answered to anyone.
    Moved { load_id: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Look at the tree on a worker.
    Look,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (*state, event) {
        (State::Idle, Event::Ask { load_id }) => {
            *state = State::Looking { load_id };
            vec![Effect::Look]
        }
        (State::Looking { load_id: out }, Event::Answered { load_id }) if out == load_id => {
            *state = State::Idle;
            Vec::new()
        }
        (State::Looking { load_id: out }, Event::Moved { load_id }) if out != load_id => {
            *state = State::Idle;
            Vec::new()
        }
        // Every pair that is left changes nothing: a second ask while one is out (one look at a time), an answer for a load that is not the one asked for,
        // an answer or a move with nothing out.
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[path = "look_tests.rs"]
mod tests;
