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
//!                                               Sending ──2 s──▶ Waiting ──GiveUp / 75 s──▶ Unsure     (a late answer still lands)
//! ```
//!
//! **A send that takes long is the core's holding it** (it waits for the person's own draft, up to 60 s): after [`WAITING_AFTER`] the pane says "Waiting for you to finish typing in the terminal…" with
//! Cancel. Cancel, or [`SEND_WITHIN`] without an answer, is **unsure**: the window stops waiting, but `terminal.send` has no message id and the core may still type it, so there is **no "Try again"**: the
//! person is told "It may have been sent: check the terminal" with a button that shows it, and the answer, if it comes, still lands (a delivery is recorded, a refusal is shown).
//!
//! One instance per send (the window keeps them by ticket). No I/O: the driver answers [`Effect::Send`] with [`Event::Sent`]; time is in the events.

use crate::gate::{self, Cause, Options, Why};
use crate::model::Delivered;

/// How long a send waits before the pane says the core is holding it for the person's draft, in seconds.
pub const WAITING_AFTER: f64 = 2.0;

/// How long the window waits for the core's answer to a send before it says "it may have been sent", in seconds: the core's own draft wait (60 s) and a margin.
pub const SEND_WITHIN: f64 = 75.0;

/// What the person is told when the window stopped waiting for a send.
pub const MAY_HAVE_BEEN_SENT: &str = "It may have been sent: check the terminal";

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
    /// `terminal.send` is in flight, since `since` (seconds on the window's clock).
    Sending { send: Send, since: f64 },
    /// It has been in flight [`WAITING_AFTER`]: the core is holding it for the person's draft. The pane says so, with Cancel.
    Waiting { send: Send, since: f64 },
    /// The window stopped waiting (Cancel, or [`SEND_WITHIN`]): the core may still type it. No retry is offered; the answer, if it comes, still lands.
    Unsure { send: Send },
    /// The core refused: the program is blocked. The person sees why; nothing was sent.
    Refused { send: Send, why: Why },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The person asked to send at `now`. `record`: what the core's record says of the terminal (`Err`: never reported, not an agent, or away).
    Start { send: Send, record: Result<(), Why>, now: f64 },
    /// The person answered a dialog at `now`.
    Answer { answer: Answer, now: f64 },
    /// The answer of `terminal.send`.
    Sent { result: Result<Delivered, Why> },
    /// The dialog was closed (Escape, its cross, a press outside it): a cancel.
    Dismiss,
    /// The clock.
    Tick { now: f64 },
    /// Cancel on the pane's "Waiting for you to finish typing…": the window stops waiting.
    GiveUp,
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
    /// The window stopped waiting and does not know: say it may have been sent (`gave_up`: the person cancelled the wait; else it took too long).
    Unsure { ticket: u64, gave_up: bool },
    /// Ask for a turn at this time (seconds on the window's clock).
    WakeAt(f64),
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

fn sending(send: Send, now: f64) -> (State, Vec<Effect>) {
    let text = plain_text(&send.text);
    if text.is_empty() {
        let why = Why::new(Cause::Retry, "there was nothing to send once it was made plain text");
        return (State::Idle, vec![Effect::Failed { ticket: send.ticket, why, text: send.text }]);
    }
    let effects = vec![Effect::Send { ticket: send.ticket, terminal: send.terminal.clone(), text }, Effect::WakeAt(now + WAITING_AFTER)];
    (State::Sending { send, since: now }, effects)
}

fn advance(state: State, event: Event) -> (State, Vec<Effect>) {
    match (state, event) {
        (State::Idle, Event::Start { send, record, now }) => match record {
            Ok(()) => sending(send, now),
            Err(why) if gate::options(why.cause).anyway => {
                let effects = vec![Effect::Ask { ticket: send.ticket, why: why.clone(), options: gate::options(why.cause) }];
                (State::Confirming { send, why }, effects)
            }
            Err(why) => (State::Idle, vec![Effect::Failed { ticket: send.ticket, why, text: send.text }]),
        },
        (State::Confirming { send, .. }, Event::Answer { answer: Answer::Anyway, now }) => sending(send, now),
        (State::Confirming { send, .. } | State::Refused { send, .. }, Event::Answer { answer: Answer::Copy, .. }) => (State::Idle, vec![Effect::Copy { ticket: send.ticket, text: send.text }]),
        (State::Confirming { send, .. } | State::Refused { send, .. }, Event::Answer { answer: Answer::Cancel, .. } | Event::Dismiss) => (State::Idle, vec![Effect::Cancelled { ticket: send.ticket }]),
        // The core holds the send for the person's draft: the pane says so; the window stops waiting for it after a while, or when the person says (it may still be typed: no retry is offered).
        (State::Sending { send, since }, Event::Tick { now }) if now + 1e-9 >= since + SEND_WITHIN => (State::Unsure { send: send.clone() }, vec![Effect::Unsure { ticket: send.ticket, gave_up: false }]),
        (State::Sending { send, since }, Event::Tick { now }) if now + 1e-9 >= since + WAITING_AFTER => (State::Waiting { send, since }, vec![Effect::WakeAt(since + SEND_WITHIN)]),
        (State::Waiting { send, since }, Event::Tick { now }) if now + 1e-9 >= since + SEND_WITHIN => (State::Unsure { send: send.clone() }, vec![Effect::Unsure { ticket: send.ticket, gave_up: false }]),
        (State::Waiting { send, .. }, Event::GiveUp) => (State::Unsure { send: send.clone() }, vec![Effect::Unsure { ticket: send.ticket, gave_up: true }]),
        (State::Sending { send, .. } | State::Waiting { send, .. } | State::Unsure { send }, Event::Sent { result }) => match result {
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
    /// Whether the core is holding the send for the person's draft: the pane says so, with Cancel.
    pub fn is_waiting(&self) -> bool {
        matches!(self, State::Waiting { .. })
    }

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
