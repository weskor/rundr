//! The divider between the terminals and the panel as one explicit state machine: OpenCode's `ResizeHandle` gesture (`features/panels/src/resize.rs`: a press records the pane's size and what the
//! session stored, a move sizes the pane, a cancelled release puts the stored width back) with one difference: a double press resets the width (OpenCode's handle ignores it).

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    /// Dragging, from the size the terminals had as the press came and what the space stored then.
    Dragging { from: f32, was: Option<f32> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A press on the divider: the terminals' laid-out width, the width the space stored, and which click of a run it is.
    Down { size: f32, stored: Option<f32>, clicks: u32 },
    /// The pointer moved `by` points to the right of where it was pressed.
    Move { by: f32 },
    Up { cancelled: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// The terminals take this width, before the owner holds it to its limits.
    Size(f32),
    /// Put back what the space stored as the drag began.
    Restore(Option<f32>),
    /// Back to the default width.
    Reset,
}

impl State {
    pub fn dragging(self) -> bool {
        self != State::Idle
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (next, effects) = match (*state, event) {
        (State::Idle, Event::Down { clicks: 2.., .. }) => (State::Idle, vec![Effect::Reset]),
        (State::Idle, Event::Down { size, stored, .. }) => (State::Dragging { from: size, was: stored }, Vec::new()),
        (State::Dragging { from, was }, Event::Move { by }) => (State::Dragging { from, was }, vec![Effect::Size(from + by)]),
        (State::Dragging { was, .. }, Event::Up { cancelled: true }) => (State::Idle, vec![Effect::Restore(was)]),
        (State::Dragging { .. }, Event::Up { cancelled: false }) => (State::Idle, Vec::new()),
        (s, _) => (s, Vec::new()),
    };
    *state = next;
    effects
}

#[cfg(test)]
#[path = "resize_tests.rs"]
mod tests;
