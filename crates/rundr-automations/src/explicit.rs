//! A person's own send as one explicit state machine: ask the agent about a selection, send notes, Rewind's "Send", "Deliver now" on a held message are things the person asked for, so **they are
//! not held to an automation's rules** (no minute between messages, no screen guard, no `if`): they are one call to `terminal.send`, and herdr-core does the rest (it waits for the person's own
//! draft, holds their keys, refuses a blocked program). rundr adds two things, both about what the core cannot know:
//!
//! * **The core's record first.** A terminal that never reported a status, or that is not an agent, is not sent to without the person's say-so: a dialog ("Send anyway", Copy instead, Cancel) is
//!   asked first, and what the person confirms is then the same call. (A send to such a terminal is typed by the core with no status to go by.)
//! * **A refusal is the person's to see.** `blocked` (the program is asking something: typing would answer it) sends nothing and a dialog says so, with Copy instead and Cancel. **`force` is never
//!   set**, by this machine or by anything that drives it: [`Effect::Send`] has no such field.
//!
//! ```text
//! Idle ──Start (agent, reported)──────────────▶ Sending ──delivered──▶ Idle   (Done)
//!   │ └─Start (never reported, not an agent)──▶ Confirming ──Anyway──▶ Sending
//!   │                                              └──Copy / Cancel / Dismiss──▶ Idle
//!   └─Start (machine away)──▶ Idle (Failed)    Sending ──blocked──▶ Refused ──Copy / Cancel / Dismiss──▶ Idle
//!                                               Sending ──other refusal or failure──▶ Idle (Failed)
//! ```
//!
//! One instance per send (the window keeps them by ticket). No I/O: the driver answers [`Effect::Send`] with [`Event::Sent`].

use crate::gate::{self, Cause, Options, Why};
use crate::model::Delivered;

/// A send on its way: where it goes and what it says.
#[derive(Clone, Debug, PartialEq)]
pub struct Send {
    pub ticket: u64,
    pub terminal: String,
    /// The program's name, for the words of a dialog.
    pub name: String,
    pub text: String,
}

/// What the person answered to a dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Copy the text instead.
    Copy,
    /// Send it anyway (accepted only where [`gate::options`] allows it for what was asked).
    Anyway,
    Cancel,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    /// The core has no status for the terminal, or it is not a known agent: the person is asked whether to send anyway.
    Confirming { send: Send, why: Why },
    /// `terminal.send` is in flight.
    Sending { send: Send },
    /// The core refused: the program is blocked. The person sees why; nothing was sent.
    Refused { send: Send, why: Why },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The person asked to send. `record`: what the core's record says of the terminal (`Err`: never reported, not an agent, or away).
    Start { send: Send, record: Result<(), Why> },
    Answer(Answer),
    /// The answer of `terminal.send`.
    Sent { result: Result<Delivered, Why> },
    /// The dialog was closed (Escape, its cross, a press outside it): a cancel.
    Dismiss,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// `terminal.send` `text` to `terminal`: with no `if`, never `force`. Answer with [`Event::Sent`].
    Send { ticket: u64, terminal: String, text: String },
    /// Ask the person (a dialog): what rundr sees and what they may answer ([`gate::options`]).
    Ask { ticket: u64, why: Why, options: Options },
    /// The text goes to the clipboard.
    Copy { ticket: u64, text: String },
    /// It went in.
    Done { ticket: u64, delivered: Delivered },
    /// It was not sent, and cannot be (the machine is away, the terminal is gone, the core failed): say why and offer the text.
    Failed { ticket: u64, why: Why, text: String },
    /// The person gave up.
    Cancelled { ticket: u64 },
}

/// What is sent for a person's text: as given (the caller made it plain, and a space at its end may be on purpose), without any control character.
pub fn plain_text(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let taken = std::mem::replace(state, State::Idle);
    let (next, effects) = advance(taken, event);
    *state = next;
    effects
}

fn sending(send: Send) -> (State, Vec<Effect>) {
    let text = plain_text(&send.text);
    if text.is_empty() {
        let why = Why::new(Cause::Retry, "there was nothing to send once it was made plain text");
        return (State::Idle, vec![Effect::Failed { ticket: send.ticket, why, text: send.text }]);
    }
    let effects = vec![Effect::Send { ticket: send.ticket, terminal: send.terminal.clone(), text }];
    (State::Sending { send }, effects)
}

fn advance(state: State, event: Event) -> (State, Vec<Effect>) {
    match (state, event) {
        (State::Idle, Event::Start { send, record }) => match record {
            Ok(()) => sending(send),
            Err(why) if gate::options(why.cause).anyway => {
                let effects = vec![Effect::Ask { ticket: send.ticket, why: why.clone(), options: gate::options(why.cause) }];
                (State::Confirming { send, why }, effects)
            }
            Err(why) => (State::Idle, vec![Effect::Failed { ticket: send.ticket, why, text: send.text }]),
        },
        (State::Confirming { send, .. }, Event::Answer(Answer::Anyway)) => sending(send),
        (State::Confirming { send, .. } | State::Refused { send, .. }, Event::Answer(Answer::Copy)) => (State::Idle, vec![Effect::Copy { ticket: send.ticket, text: send.text }]),
        (State::Confirming { send, .. } | State::Refused { send, .. }, Event::Answer(Answer::Cancel) | Event::Dismiss) => (State::Idle, vec![Effect::Cancelled { ticket: send.ticket }]),
        (State::Sending { send }, Event::Sent { result }) => match result {
            Ok(delivered) => (State::Idle, vec![Effect::Done { ticket: send.ticket, delivered }]),
            // The program is asking something: nothing was sent, and the person is told. Never forced.
            Err(why) if matches!(why.cause, Cause::Asks(_)) => {
                let effects = vec![Effect::Ask { ticket: send.ticket, why: why.clone(), options: gate::options(why.cause) }];
                (State::Refused { send, why }, effects)
            }
            Err(why) => (State::Idle, vec![Effect::Failed { ticket: send.ticket, why, text: send.text }]),
        },
        // An answer the dialog never offers (send anyway for a refused send), or an event for a state that has no use for it: nothing happens, and the question stays.
        (other, _) => (other, Vec::new()),
    }
}

impl State {
    /// The send a dialog is open for.
    pub fn asked(&self) -> Option<(&Send, &Why)> {
        match self {
            State::Confirming { send, why } | State::Refused { send, why } => Some((send, why)),
            _ => None,
        }
    }

    pub fn is_idle(&self) -> bool {
        matches!(self, State::Idle)
    }
}
