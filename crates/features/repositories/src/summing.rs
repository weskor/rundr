//! The model asked for the summaries: one call at a time, that can be stopped.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Asking,
    /// Told to stop; the call has not ended yet.
    Stopping,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The header's button: Summarise, or Stop.
    Pressed,
    /// The call ended, however it did.
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Ask,
    Stop,
}

pub fn step(state: &mut State, event: Event) -> Option<Effect> {
    let (next, effect) = match (*state, event) {
        (State::Idle, Event::Pressed) => (State::Asking, Some(Effect::Ask)),
        (State::Asking, Event::Pressed) => (State::Stopping, Some(Effect::Stop)),
        (State::Asking | State::Stopping, Event::Ended) => (State::Idle, None),
        (State::Idle, Event::Ended) | (State::Stopping, Event::Pressed) => return None,
    };
    *state = next;
    effect
}
