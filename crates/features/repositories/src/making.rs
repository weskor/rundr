//! The checkout being made for a request: one at a time, so a second press of Review (on this one or another) starts nothing.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    /// Request `number` of the repository `repo` is fetched and checked out.
    Making { repo: String, number: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Pressed { repo: String, number: u64 },
    /// It is there, or could not be made.
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Make,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (&*state, event) {
        (State::Idle, Event::Pressed { repo, number }) => {
            *state = State::Making { repo, number };
            vec![Effect::Make]
        }
        (State::Making { .. }, Event::Ended) => {
            *state = State::Idle;
            Vec::new()
        }
        _ => Vec::new(),
    }
}
