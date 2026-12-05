//! Whether the Board page is in front, and what a narrow page shows, as one explicit state machine (the rule in `docs/architecture.md`): **Closed** (the panes, Settings or another page are), **Open** (the page,
//! its list in front) or **Detail** (the page, the selected task's detail in front: where the page is one column, in place of the list). [`step`] reads no clock and does no I/O: the page turns what a person did
//! into an [`Event`] and carries out the [`Effect`]s that come back.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Closed,
    Open,
    Detail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The page was opened (the footer's row, the palette, a key).
    Open,
    /// Escape, the back button, or any place the person goes to.
    Leave,
    /// A task's row was pressed: its detail shows.
    Pick,
    /// "Back to the list", from the detail.
    Back,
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
        (State::Open | State::Detail, Event::Leave) => {
            *state = State::Closed;
            Vec::new()
        }
        (State::Open | State::Detail, Event::Pick) => {
            *state = State::Detail;
            Vec::new()
        }
        (State::Detail, Event::Back) => {
            *state = State::Open;
            Vec::new()
        }
        (State::Closed, Event::Leave | Event::Pick | Event::Back) | (State::Open | State::Detail, Event::Open) | (State::Open, Event::Back) => Vec::new(),
    }
}
