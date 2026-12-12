//! One `rundr show --wait`, as a machine (docs/architecture.md, "Explicit state machines"): what each look at the engine's answer means for the one who waits.
//!
//! * **locating**: the wait was given neither a spec nor a showing number, so it waits for what the terminal shows *now*; the first look says which showing that is.
//! * **waiting**: it waits for the showing numbered `seq` (the one it just made, the one it was told, or the one the first look found), and for no other: another number, pending or answered, is the end of it.
//! * **done**: it has its outcome; nothing after it changes it.
//!
//! A look that finds the showing answered ends the wait with the answer (asked again, the same answer: the table keeps it). A look that finds something else (nothing, the end of the terminal, another
//! showing) ends it with the word for that, and the timeout ends it with "not answered yet", or, when the last look was never answered, with "the engine did not answer". Pure: the loop that asks and sleeps is the command's.

use crate::answer::Answer;
use crate::panels::Wait;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Locating,
    Waiting { seq: u64 },
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// What the engine says the terminal shows.
    Saw(Wait),
    /// The time given for the wait has passed, and the last look at the engine was answered.
    TimedOut,
    /// The time given for the wait has passed, and the last look at the engine got no answer: nothing is known of what the person did.
    TimedOutUnheard,
}

/// How a wait ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The person answered the showing waited for.
    Answered(Answer),
    /// The time passed with no answer: the person may answer later, and the wait is asked again, for `showing` when it is known.
    NoAnswerYet { showing: Option<u64> },
    /// Nothing is shown in the terminal (a wait without a spec, and nothing to wait for).
    Nothing,
    /// What was waited for was taken away.
    Cleared,
    /// The terminal ended before it was answered.
    Ended,
    /// Something newer replaced what was waited for.
    Replaced,
    /// The time passed and the engine did not answer the last look: not "the person has not answered", since nothing was learned, for `showing` when it is known.
    NotHeard { showing: Option<u64> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Finish(Outcome),
}

impl State {
    /// A wait for the showing `seq`, just made by the one who waits.
    pub fn for_showing(seq: u64) -> State {
        State::Waiting { seq }
    }

    pub fn word(&self) -> &'static str {
        match self {
            State::Locating => "locating",
            State::Waiting { .. } => "waiting",
            State::Done => "done",
        }
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let finish = |outcome: Outcome| (State::Done, vec![Effect::Finish(outcome)]);
    let (to, effects) = match (&*state, event) {
        (State::Done, _) => return Vec::new(),
        (State::Locating, Event::TimedOut) => finish(Outcome::NoAnswerYet { showing: None }),
        (State::Waiting { seq }, Event::TimedOut) => finish(Outcome::NoAnswerYet { showing: Some(*seq) }),
        (State::Locating, Event::TimedOutUnheard) => finish(Outcome::NotHeard { showing: None }),
        (State::Waiting { seq }, Event::TimedOutUnheard) => finish(Outcome::NotHeard { showing: Some(*seq) }),
        (State::Locating, Event::Saw(Wait::Nothing)) => finish(Outcome::Nothing),
        (State::Locating, Event::Saw(Wait::Pending { seq })) => (State::Waiting { seq }, Vec::new()),
        (State::Locating, Event::Saw(Wait::Answered { answer, .. })) => finish(Outcome::Answered(answer)),
        (State::Waiting { .. }, Event::Saw(Wait::Nothing)) => finish(Outcome::Cleared),
        (State::Waiting { seq }, Event::Saw(Wait::Pending { seq: now })) => {
            if now == *seq {
                return Vec::new();
            }
            finish(Outcome::Replaced)
        }
        (State::Waiting { seq }, Event::Saw(Wait::Answered { seq: now, answer })) => {
            if now == *seq {
                finish(Outcome::Answered(answer))
            } else {
                finish(Outcome::Replaced)
            }
        }
        (_, Event::Saw(Wait::Ended)) => finish(Outcome::Ended),
    };
    *state = to;
    effects
}
