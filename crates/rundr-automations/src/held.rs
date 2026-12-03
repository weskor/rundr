//! A message held for the person, as one explicit state machine (the rule in `docs/architecture.md`): what an automation in **wait** mode has to say is not typed into the agent's terminal; it is
//! **held** in rundr, shown where the person will see it (the pane's header, the workspace's row, a toast, the Automations page) with **Send**, **Edit** and **Discard**. One instance per terminal
//! that has messages held for it, in the order they came.
//!
//! ```text
//! Held ──Send──▶ Sending ──delivered──▶ Sent            (final: recorded; what came in meanwhile is held again)
//!   │  ▲            └──refused──────▶ Failed ──Send/Edit/Discard──▶ …   (kept: the person decides)
//!   │  └─EditCancel── Editing ◀──Edit── Held / Failed
//!   │                    └──EditDone(text)──▶ Sending
//!   ├──Discard──▶ Discarded                              (final: recorded)
//!   └──Tick (the time it is held for has passed)──▶ Expired   (final: recorded)
//! ```
//!
//! **Send** is `terminal.send` (the core waits for the person's draft, and refuses a blocked program: never forced, so a refusal is a [`State::Failed`] that says why); several held messages for one
//! terminal are sent **together as one** (the joining automations have always had: [`crate::deliver::join`]). **Edit** puts the text of all of them in a dialog first; what it gives back is sent as one
//! message. A message that is held longer than its time (default 24 h, a setting) is **expired** and recorded as such. Nothing is typed in any of these states but the one the person asked for.
//!
//! No I/O: the driver (the engine) answers [`Effect::Deliver`] with [`Event::Delivered`] or [`Event::Refused`], and ticks it with the time.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{Delivered, Ms};

/// How long a message is held before it expires, unless the Settings say otherwise.
pub const EXPIRES_DEFAULT_HOURS: u64 = 24;

/// One message held for the person.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Item {
    /// Who made it: the automation's id and name.
    pub automation: String,
    pub name: String,
    pub text: String,
    /// A legacy one-liner (reference, clause) for the joining of messages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clause: Option<(String, String)>,
    /// When it was held, and when it expires.
    pub at: Ms,
    pub expires: Ms,
    /// Ticket of the run it came from; not kept across a restart.
    #[serde(skip)]
    pub id: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Waiting for the person.
    Held { items: Vec<Item> },
    /// The person is editing the joined text in a dialog; what comes meanwhile waits in `queued`.
    Editing { items: Vec<Item>, queued: Vec<Item> },
    /// `terminal.send` is in flight with `text`.
    Sending { items: Vec<Item>, text: String, queued: Vec<Item> },
    /// It went in. What came meanwhile (`queued`) is held again.
    Sent { items: Vec<Item>, delivered: Delivered, queued: Vec<Item> },
    Discarded { items: Vec<Item> },
    Expired { items: Vec<Item> },
    /// It could not be sent (the core's refusal, in words); it is kept, and the person decides.
    Failed { items: Vec<Item>, why: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Another message for this terminal.
    Add { item: Item },
    /// The person chose Edit.
    Edit,
    /// The dialog's text, to be sent as one message.
    EditDone { text: String },
    /// The dialog was closed without sending.
    EditCancel,
    /// The person chose Send.
    Send,
    /// `terminal.send` went in.
    Delivered { delivered: Delivered },
    /// `terminal.send` was refused or failed.
    Refused { why: String },
    /// The person chose Discard.
    Discard,
    /// Time passes: what has been held past its time expires.
    Tick { now: Ms },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Send `text` to the terminal: the one call, for these messages.
    Deliver { text: String },
    /// The messages' outcome is final: record it.
    Settled { items: Vec<Item>, outcome: Outcome },
    /// The messages could not be sent: record why (they stay held).
    Failed { items: Vec<Item>, why: String },
    /// What the lists and marks show changed.
    Changed,
    /// Tick again at this time (the next expiry).
    Wake(Ms),
}

/// How a held message ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Sent(Delivered),
    Discarded,
    Expired,
}

impl State {
    /// A hold for one message.
    pub fn new(item: Item) -> State {
        State::Held { items: vec![item] }
    }

    /// The messages the person still has to deal with, in order (none once it is over).
    pub fn items(&self) -> &[Item] {
        match self {
            State::Held { items } | State::Editing { items, .. } | State::Sending { items, .. } | State::Failed { items, .. } => items,
            State::Sent { .. } | State::Discarded { .. } | State::Expired { .. } => &[],
        }
    }

    /// What was held meanwhile: messages that came while the first were being edited or sent.
    pub fn queued(&self) -> &[Item] {
        match self {
            State::Editing { queued, .. } | State::Sending { queued, .. } | State::Sent { queued, .. } => queued,
            _ => &[],
        }
    }

    /// Whether nothing more will happen to it: the driver drops it (after it holds again what was queued).
    pub fn is_over(&self) -> bool {
        matches!(self, State::Sent { .. } | State::Discarded { .. } | State::Expired { .. })
    }

    /// The person can still choose Send, Edit or Discard.
    pub fn is_open(&self) -> bool {
        matches!(self, State::Held { .. } | State::Failed { .. })
    }

    /// Why the last send failed, while it is a failure.
    pub fn failure(&self) -> Option<&str> {
        match self {
            State::Failed { why, .. } => Some(why),
            _ => None,
        }
    }

    /// The earliest time something here expires.
    pub fn next_expiry(&self) -> Option<Ms> {
        match self {
            State::Held { items } | State::Failed { items, .. } => items.iter().map(|i| i.expires).min(),
            _ => None,
        }
    }
}

/// The text of messages sent as one: the joining of automations' messages ([`crate::deliver::join`]), made one plain line.
pub fn text_of(items: &[Item]) -> String {
    crate::deliver::typed_text(&crate::deliver::join(items.iter().map(|i| (i.clause.as_ref(), i.text.as_str()))))
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let taken = std::mem::replace(state, State::Held { items: Vec::new() });
    let (next, effects) = advance(taken, event);
    *state = next;
    effects
}

fn sending(items: Vec<Item>, queued: Vec<Item>, text: String) -> (State, Vec<Effect>) {
    (State::Sending { items, text: text.clone(), queued }, vec![Effect::Deliver { text }, Effect::Changed])
}

fn advance(state: State, event: Event) -> (State, Vec<Effect>) {
    match (state, event) {
        // More for the same terminal: in order, behind what is there.
        (State::Held { mut items }, Event::Add { item }) => {
            items.push(item);
            (State::Held { items }, vec![Effect::Changed])
        }
        (State::Failed { mut items, why }, Event::Add { item }) => {
            items.push(item);
            (State::Failed { items, why }, vec![Effect::Changed])
        }
        (State::Editing { items, mut queued }, Event::Add { item }) => {
            queued.push(item);
            (State::Editing { items, queued }, Vec::new())
        }
        (State::Sending { items, text, mut queued }, Event::Add { item }) => {
            queued.push(item);
            (State::Sending { items, text, queued }, Vec::new())
        }
        (State::Held { items } | State::Failed { items, .. }, Event::Edit) => (State::Editing { items, queued: Vec::new() }, vec![Effect::Changed]),
        (State::Held { items } | State::Failed { items, .. }, Event::Send) => {
            let text = text_of(&items);
            if text.is_empty() {
                // Nothing that could be sent is left once it is made plain text: it goes the way a discarded one does.
                return (State::Discarded { items: items.clone() }, vec![Effect::Settled { items, outcome: Outcome::Discarded }, Effect::Changed]);
            }
            sending(items, Vec::new(), text)
        }
        (State::Editing { items, queued }, Event::EditDone { text }) => {
            let text = crate::deliver::typed_text(&text);
            if text.is_empty() {
                // The dialog was emptied: nothing is sent, and the messages stay held.
                let mut items = items;
                items.extend(queued);
                return (State::Held { items }, vec![Effect::Changed]);
            }
            sending(items, queued, text)
        }
        (State::Editing { mut items, queued }, Event::EditCancel) => {
            items.extend(queued);
            (State::Held { items }, vec![Effect::Changed])
        }
        (State::Held { items } | State::Failed { items, .. }, Event::Discard) => (State::Discarded { items: items.clone() }, vec![Effect::Settled { items, outcome: Outcome::Discarded }, Effect::Changed]),
        (State::Sending { items, queued, .. }, Event::Delivered { delivered }) => {
            (State::Sent { items: items.clone(), delivered: delivered.clone(), queued }, vec![Effect::Settled { items, outcome: Outcome::Sent(delivered) }, Effect::Changed])
        }
        (State::Sending { mut items, queued, .. }, Event::Refused { why }) => {
            items.extend(queued);
            (State::Failed { items: items.clone(), why: why.clone() }, vec![Effect::Failed { items, why }, Effect::Changed])
        }
        (State::Held { items }, Event::Tick { now }) => expire(items, now, |items| State::Held { items }),
        (State::Failed { items, why }, Event::Tick { now }) => expire(items, now, move |items| State::Failed { items, why }),
        (other, _) => (other, Vec::new()),
    }
}

/// What a tick does to messages held: those past their time expire (recorded), the rest are held on, and the next expiry is waited for.
fn expire(items: Vec<Item>, now: Ms, keep: impl FnOnce(Vec<Item>) -> State) -> (State, Vec<Effect>) {
    let (gone, kept): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|i| i.expires <= now);
    if gone.is_empty() {
        let next = keep(kept);
        let wake = next.next_expiry().map(Effect::Wake).into_iter().collect();
        return (next, wake);
    }
    let mut effects = vec![Effect::Settled { items: gone.clone(), outcome: Outcome::Expired }, Effect::Changed];
    if kept.is_empty() {
        return (State::Expired { items: gone }, effects);
    }
    let next = keep(kept);
    effects.extend(next.next_expiry().map(Effect::Wake));
    (next, effects)
}
