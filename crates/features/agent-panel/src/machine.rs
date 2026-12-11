//! The phases of the form of the terminal in view, as one machine (docs/architecture.md, "Explicit state machines"): what a person may do with the controls of what an agent showed.
//!
//! * **Filling**: the controls are live. A press or a submit builds the answer and sends it.
//! * **Sent**: the answer is out and the engine has not said yes or no: the controls are busy (a second press sends nothing).
//! * **Refused**: the engine did not take it; its words are shown in the panel and the controls are live again.
//! * **Answered** and **Ended**: what the snapshot then says (`Entry::answer`, `Entry::ended`): the controls are done until the agent shows something new, which starts a form again.
//!
//! Pure: the answer is built, sent and its refusal read by the owner ([`crate::send`]).

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Filling,
    Sent,
    Refused(String),
    Answered,
    Ended,
}

impl State {
    /// A press or a submit may send.
    pub fn is_live(&self) -> bool {
        matches!(self, State::Filling | State::Refused(_))
    }

    /// The engine's words for the answer it did not take.
    pub fn refusal(&self) -> Option<&str> {
        match self {
            State::Refused(why) => Some(why),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The person pressed or submitted and an answer was built from the form.
    Send,
    /// The engine said no to the answer, in these words (or could not be reached).
    Refused(String),
    /// What the snapshot says of the showing now: it has an answer the spec can have, the terminal has ended.
    Snapshot { answered: bool, ended: bool },
    /// The agent showed something new (another number): the form starts again.
    Shown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The answer goes to the engine.
    SendAnswer,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (next, effects) = match (&*state, event) {
        (State::Filling | State::Refused(_), Event::Send) => (State::Sent, vec![Effect::SendAnswer]),
        // Busy, or done: nothing is sent.
        (State::Sent | State::Answered | State::Ended, Event::Send) => return Vec::new(),
        (State::Sent, Event::Refused(why)) => (State::Refused(why), Vec::new()),
        // A word of the engine about an answer that is no longer out (a late one) changes nothing.
        (_, Event::Refused(_)) => return Vec::new(),
        (_, Event::Shown) => (State::Filling, Vec::new()),
        (State::Ended, Event::Snapshot { .. }) => return Vec::new(),
        (_, Event::Snapshot { ended: true, .. }) => (State::Ended, Vec::new()),
        (State::Answered, Event::Snapshot { .. }) => return Vec::new(),
        (_, Event::Snapshot { answered: true, .. }) => (State::Answered, Vec::new()),
        (_, Event::Snapshot { .. }) => return Vec::new(),
    };
    *state = next;
    effects
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
