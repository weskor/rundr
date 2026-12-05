//! Whether the Board page is in front, as one explicit state machine (the rule in `docs/architecture.md`): **Closed** (the panes, Settings or another page are) or **Open**. [`step`] reads no clock
//! and does no I/O: the page turns what a person did into an [`Event`] and carries out the [`Effect`]s that come back.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Closed,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The page was opened (the footer's row, the palette, a key).
    Open,
    /// Escape, the back button, or any place the person goes to.
    Leave,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// A page that was not in front starts fresh: the first task selected, the finished ones folded.
    Fresh,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (*state, event) {
        (State::Closed, Event::Open) => {
            *state = State::Open;
            vec![Effect::Fresh]
        }
        (State::Open, Event::Leave) => {
            *state = State::Closed;
            Vec::new()
        }
        (State::Closed, Event::Leave) | (State::Open, Event::Open) => Vec::new(),
    }
}
