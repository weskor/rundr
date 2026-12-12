//! The phases of the form of the terminal in view, as one machine (docs/architecture.md, "Explicit state machines"): what a person may do with the controls of what an agent showed.
//!
//! * **Filling**: the controls are live. A press or a submit builds the answer and sends it.
//! * **Settling**: a showing that arrived under a panel in view (it replaced another, or is the first, or the first after a clear): drawn live like Filling, but for [`DWELL_MS`] after it arrived a press or a submit does nothing, so a key still held
//!   or a pointer that stayed where the old controls were answers nothing the person has not read. The times come in with the events; the machine reads no clock.
//! * **Sent**: the answer is out and the engine has not said yes or no: the controls are busy (a second press sends nothing).
//! * **Refused**: the engine did not take it; its words are shown in the panel and the controls are live again.
//! * **Answered** and **Ended**: what the snapshot then says (`Entry::answer`, `Entry::ended`): the controls are done until the agent shows something new, which starts a form again.
//!
//! Pure: the answer is built, sent and its refusal read by the owner ([`crate::send`]).

use crate::Ms;

/// How long a showing that replaced another takes no press and no submit.
pub const DWELL_MS: Ms = 400;

/// The dwell that ends at `from` is over at `now`. A `now` more than a whole dwell before `from` is a clock that was set back: the dwell is over, or it would never end.
fn dwelled(now: Ms, from: Ms) -> bool {
    now >= from || now + DWELL_MS < from
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Filling,
    /// Replaced another showing; presses and submits are taken from this instant (ms) on.
    Settling(Ms),
    Sent,
    Refused(String),
    Answered,
    Ended,
}

impl State {
    /// The controls are drawn as live (a press or a submit may send, from the moment [`State::takes`] says).
    pub fn is_live(&self) -> bool {
        matches!(self, State::Filling | State::Settling(_) | State::Refused(_))
    }

    /// A press or a submit at `now` is taken.
    pub fn takes(&self, now: Ms) -> bool {
        match self {
            State::Filling | State::Refused(_) => true,
            State::Settling(from) => dwelled(now, *from),
            State::Sent | State::Answered | State::Ended => false,
        }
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
    /// The person pressed or submitted at `now` and an answer was built from the form.
    Send { now: Ms },
    /// The engine said no to the answer, in these words (or could not be reached).
    Refused(String),
    /// What the snapshot says of the showing now: it has an answer the spec can have, the terminal has ended.
    Snapshot { answered: bool, ended: bool },
    /// The agent showed something new (another number) at `now` while the panel was in view: the form starts again, and takes nothing for [`DWELL_MS`].
    Replaced { now: Ms },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The answer goes to the engine.
    SendAnswer,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (next, effects) = match (&*state, event) {
        (State::Filling | State::Refused(_), Event::Send { .. }) => (State::Sent, vec![Effect::SendAnswer]),
        (State::Settling(from), Event::Send { now }) if dwelled(now, *from) => (State::Sent, vec![Effect::SendAnswer]),
        // Too soon after the showing came, busy, or done: nothing is sent.
        (State::Settling(_) | State::Sent | State::Answered | State::Ended, Event::Send { .. }) => return Vec::new(),
        (State::Sent, Event::Refused(why)) => (State::Refused(why), Vec::new()),
        // A word of the engine about an answer that is no longer out (a late one) changes nothing.
        (_, Event::Refused(_)) => return Vec::new(),
        (_, Event::Replaced { now }) => (State::Settling(now + DWELL_MS), Vec::new()),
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
