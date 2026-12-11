//! One terminal's content in the Agent panel, as a machine (docs/architecture.md, "Explicit state machines").
//!
//! * **empty**: the terminal shows nothing.
//! * **shown**: a spec is up. A new one replaces it; an answer to it (to this showing: its `seq`) is taken once.
//! * **answered**: the person answered; the controls are done until the agent shows something new. A second answer is refused, whoever sends it.
//! * **ended**: the terminal is gone from the core. What it showed stays to be read, with the answer if there was one, and takes no answer.
//!
//! `Clear` empties any of them (the agent's `--clear`, the person closing the content). Pure: the owner of the table numbers each showing and reads the clock.

use crate::Ms;
use crate::answer::Answer;
use crate::spec::Checked;

/// One showing: the spec, when it was shown, and the number that tells it from the one before (an answer names the showing it answers).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub seq: u64,
    pub at: Ms,
    pub spec: Checked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Empty,
    Shown(Shown),
    Answered(Shown, Answer),
    Ended(Shown, Option<Answer>),
}

impl State {
    /// The state's word, for a table and a log line.
    pub fn word(&self) -> &'static str {
        match self {
            State::Empty => "empty",
            State::Shown(_) => "shown",
            State::Answered(..) => "answered",
            State::Ended(..) => "ended",
        }
    }

    /// What is up, in any state that has something.
    pub fn shown(&self) -> Option<&Shown> {
        match self {
            State::Empty => None,
            State::Shown(shown) | State::Answered(shown, _) | State::Ended(shown, _) => Some(shown),
        }
    }

    pub fn answer(&self) -> Option<&Answer> {
        match self {
            State::Answered(_, answer) => Some(answer),
            State::Ended(_, answer) => answer.as_ref(),
            State::Empty | State::Shown(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The agent shows a spec (checked by the caller: a [`Checked`] is the proof).
    Show(Shown),
    /// The person answers the showing numbered `seq`.
    Answer { seq: u64, answer: Answer },
    /// The agent or the person takes the content away.
    Clear,
    /// The terminal is gone from the core.
    Gone,
}

/// Why an answer was not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Nothing is shown.
    Nothing,
    /// The answer is to a showing that has been replaced.
    Replaced,
    /// It was answered already.
    Answered,
    /// The terminal has ended.
    Ended,
    /// The answer is not one the spec can have ([`Answer::check`]'s words).
    Invalid(String),
}

impl Refusal {
    /// The refusal in words a person or an agent reads.
    pub fn words(&self) -> String {
        match self {
            Refusal::Nothing => "nothing is shown".to_owned(),
            Refusal::Replaced => "what this answers has been replaced by something newer".to_owned(),
            Refusal::Answered => "it has been answered already".to_owned(),
            Refusal::Ended => "the terminal that showed it has ended".to_owned(),
            Refusal::Invalid(what) => what.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The content changed: the owner writes its snapshot.
    Changed,
    /// The answer was not taken.
    Refused(Refusal),
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let refused = |why: Refusal| vec![Effect::Refused(why)];
    let (to, effects) = match (&*state, event) {
        (_, Event::Show(shown)) => (State::Shown(shown), vec![Effect::Changed]),
        (State::Empty, Event::Answer { .. }) => return refused(Refusal::Nothing),
        (State::Answered(..), Event::Answer { .. }) => return refused(Refusal::Answered),
        (State::Ended(..), Event::Answer { .. }) => return refused(Refusal::Ended),
        (State::Shown(shown), Event::Answer { seq, answer }) => {
            if seq != shown.seq {
                return refused(Refusal::Replaced);
            }
            if let Err(what) = answer.check(&shown.spec) {
                return refused(Refusal::Invalid(what));
            }
            (State::Answered(shown.clone(), answer), vec![Effect::Changed])
        }
        (State::Empty, Event::Clear | Event::Gone) | (State::Ended(..), Event::Gone) => return Vec::new(),
        (_, Event::Clear) => (State::Empty, vec![Effect::Changed]),
        (State::Shown(shown), Event::Gone) => (State::Ended(shown.clone(), None), vec![Effect::Changed]),
        (State::Answered(shown, answer), Event::Gone) => (State::Ended(shown.clone(), Some(answer.clone())), vec![Effect::Changed]),
    };
    *state = to;
    effects
}
