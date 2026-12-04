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
//! **The person's own queue** is the same store and machine. A note, a question or a message the person sends **when the agent is idle** is an [`Item`] whose [`Origin`] is theirs: it is not held for
//! a decision but goes by itself, **one message at a time, in order**, when the core's record puts the agent at rest ([`Event::Rest`]) and the screen asks nothing ([`Event::Screen`]); the next waits for
//! that turn to end. An automation's wait-mode message in the same queue still waits for the person and does not hold it up. The person can edit one message ([`Event::Edit`] with its id: what the dialog
//! gives back replaces it and it stays queued), send one now ([`Event::SendOne`]), remove one, and move one up or down ([`Event::Move`]); expiry is the same. Nothing is typed in a state that is not asked for:
//! only [`State::Sending`] types, and it is entered by the person's Send or by an agent at rest (and an agent that is blocked, working or asks something is never typed into by the queue).
//!
//! No I/O: the driver (the engine) answers [`Effect::Deliver`] with [`Event::Delivered`] or [`Event::Refused`], [`Effect::Read`] with [`Event::Screen`], and ticks it with the time.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{Delivered, Ms};
use crate::report::Rest;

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
    /// Who made it: an automation (it waits for the person) or the person (it goes by itself when the agent is idle).
    #[serde(default)]
    pub origin: Origin,
    /// A name of its own that is kept: what the window's Edit, Send now, Remove and Move name it by (the `id` above is the engine's, and does not survive a restart or reach a window).
    #[serde(default)]
    pub uid: String,
    /// The send record of a note or a question ([`crate::sendrec`]): its id, in the working tree's store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
}

/// Where a held message came from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum Origin {
    /// An automation in wait mode ([`Item::automation`], [`Item::name`]).
    #[default]
    Automation,
    /// The person's note on `place` (`src/a.rs:12`).
    Note { place: String },
    /// The person's question about `place`.
    Ask { place: String },
    /// Anything else the person queued.
    Message,
}

impl Origin {
    /// The person's: it goes by itself when the agent is idle.
    pub fn queues(&self) -> bool {
        !matches!(self, Origin::Automation)
    }
}

impl Item {
    /// Where it came from, in the words of the queue's list: "note on src/a.rs:12", "question about src/a.rs:12-14", "message", or the automation's name.
    pub fn from_words(&self) -> String {
        match &self.origin {
            Origin::Automation => self.name.clone(),
            Origin::Note { place } => format!("note on {place}"),
            Origin::Ask { place } => format!("question about {place}"),
            Origin::Message => "message".to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Waiting for the person (an automation's message), or for the agent to be at rest (the person's own queue).
    Held { items: Vec<Item> },
    /// The agent was found at rest: the screen of its terminal is being asked for before the queued message `id` goes (the word that put it at rest is what the call asks of it).
    Checking { items: Vec<Item>, id: u64, at: Rest },
    /// The person is editing a text in a dialog: the messages joined (`only`: none) or one message (`only`: its id); what comes meanwhile waits in `queued`.
    Editing { items: Vec<Item>, queued: Vec<Item>, only: Option<u64> },
    /// `terminal.send` is in flight with `text` (`at`: by which word the agent was at rest, for the queue's own delivery; none: the person asked, and no `if` goes with it).
    Sending { items: Vec<Item>, text: String, queued: Vec<Item>, at: Option<Rest> },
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
    /// The person chose Edit: of all the messages joined (`only`: none), or of one queued message.
    Edit { only: Option<u64> },
    /// The dialog's text: sent as one message in place of the joined ones, or, for one message, put in its place (it stays queued).
    EditDone { text: String },
    /// The dialog was closed without changing anything.
    EditCancel,
    /// The person chose Send: the automations' messages held for the terminal go together as one (the person's own queued ones are sent one at a time: [`Event::SendOne`]).
    Send,
    /// The person chose Send now on one message.
    SendOne { id: u64 },
    /// `terminal.send` went in.
    Delivered { delivered: Delivered },
    /// `terminal.send` was refused or failed.
    Refused { why: String },
    /// The person chose Discard (the automations' messages) or Remove (one message).
    Discard,
    Remove { id: u64 },
    /// The person moved one message up or down the queue.
    Move { id: u64, up: bool },
    /// The core's record puts the agent at rest (by this word) and nothing is typing: the next queued message may go once its screen is looked at.
    Rest { at: Rest },
    /// The answer to [`Effect::Read`]: the terminal's screen asks something a sent line could answer (`asks`), or it does not.
    Screen { asks: bool },
    /// Time passes: what has been held past its time expires.
    Tick { now: Ms },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Send `text` to the terminal: the one call, for these messages. `at`: the queue's own delivery, to an agent at rest by this word.
    Deliver { text: String, at: Option<Rest> },
    /// Look at the terminal's screen and answer with [`Event::Screen`].
    Read,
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
            State::Held { items } | State::Checking { items, .. } | State::Editing { items, .. } | State::Sending { items, .. } | State::Failed { items, .. } => items,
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

    /// The queued message that goes next when the agent is at rest: the first of the person's own.
    pub fn next_queued(&self) -> Option<&Item> {
        match self {
            State::Held { items } => items.iter().find(|i| i.origin.queues()),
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

fn sending(items: Vec<Item>, queued: Vec<Item>, text: String, at: Option<Rest>) -> (State, Vec<Effect>) {
    (State::Sending { items, text: text.clone(), queued, at }, vec![Effect::Deliver { text, at }, Effect::Changed])
}

/// One message goes by itself: the rest of the queue waits behind it.
fn one(mut items: Vec<Item>, id: u64, at: Option<Rest>) -> Option<(State, Vec<Effect>)> {
    let place = items.iter().position(|i| i.id == id)?;
    let item = items.remove(place);
    let text = crate::deliver::typed_text(&item.text);
    if text.is_empty() {
        // Nothing that could be sent is left once it is made plain text: it goes the way a removed one does.
        let next = if items.is_empty() { State::Discarded { items: vec![item.clone()] } } else { State::Held { items } };
        return Some((next, vec![Effect::Settled { items: vec![item], outcome: Outcome::Discarded }, Effect::Changed]));
    }
    Some(sending(vec![item], items, text, at))
}

fn advance(state: State, event: Event) -> (State, Vec<Effect>) {
    match (state, event) {
        // More for the same terminal: in order, behind what is there.
        (State::Held { mut items }, Event::Add { item }) => {
            items.push(item);
            (State::Held { items }, vec![Effect::Changed])
        }
        (State::Checking { mut items, id, at }, Event::Add { item }) => {
            items.push(item);
            (State::Checking { items, id, at }, vec![Effect::Changed])
        }
        (State::Failed { mut items, why }, Event::Add { item }) => {
            items.push(item);
            (State::Failed { items, why }, vec![Effect::Changed])
        }
        (State::Editing { items, mut queued, only }, Event::Add { item }) => {
            queued.push(item);
            (State::Editing { items, queued, only }, Vec::new())
        }
        (State::Sending { items, text, mut queued, at }, Event::Add { item }) => {
            queued.push(item);
            (State::Sending { items, text, queued, at }, Vec::new())
        }
        (State::Held { items } | State::Failed { items, .. }, Event::Edit { only }) => {
            // One message that is not here is nothing to edit.
            if only.is_some_and(|id| !items.iter().any(|i| i.id == id)) {
                return (State::Held { items }, Vec::new());
            }
            match only {
                Some(_) => (State::Editing { items, queued: Vec::new(), only }, vec![Effect::Changed]),
                // The joined text is the automations' messages; the person's own queued ones are not in it and wait.
                None => match split(items) {
                    (autos, persons) if autos.is_empty() => (State::Held { items: persons }, Vec::new()),
                    (autos, persons) => (State::Editing { items: autos, queued: persons, only }, vec![Effect::Changed]),
                },
            }
        }
        (State::Held { items } | State::Failed { items, .. }, Event::Send) => match split(items) {
            (autos, persons) if autos.is_empty() => (State::Held { items: persons }, Vec::new()),
            (autos, persons) => {
                let text = text_of(&autos);
                if text.is_empty() {
                    // Nothing that could be sent is left once it is made plain text: it goes the way a discarded one does.
                    let next = if persons.is_empty() { State::Discarded { items: autos.clone() } } else { State::Held { items: persons } };
                    return (next, vec![Effect::Settled { items: autos, outcome: Outcome::Discarded }, Effect::Changed]);
                }
                sending(autos, persons, text, None)
            }
        },
        (State::Held { items } | State::Failed { items, .. }, Event::SendOne { id }) => match one(items.clone(), id, None) {
            Some(next) => next,
            None => (State::Held { items }, Vec::new()),
        },
        (State::Editing { items, queued, only: None }, Event::EditDone { text }) => {
            let text = crate::deliver::typed_text(&text);
            if text.is_empty() {
                // The dialog was emptied: nothing is sent, and the messages stay held.
                let mut items = items;
                items.extend(queued);
                return (State::Held { items }, vec![Effect::Changed]);
            }
            sending(items, queued, text, None)
        }
        (State::Editing { mut items, queued, only: Some(id) }, Event::EditDone { text }) => {
            // One message edited: what the dialog gave is its text now (one plain line), and it stays queued where it was. An emptied dialog changes nothing.
            let text = crate::deliver::typed_text(&text);
            if !text.is_empty() && let Some(item) = items.iter_mut().find(|i| i.id == id) {
                item.text = text;
            }
            items.extend(queued);
            (State::Held { items }, vec![Effect::Changed])
        }
        (State::Editing { mut items, queued, .. }, Event::EditCancel) => {
            items.extend(queued);
            (State::Held { items }, vec![Effect::Changed])
        }
        (State::Held { items } | State::Failed { items, .. }, Event::Discard) => match split(items) {
            (autos, persons) if autos.is_empty() => (State::Held { items: persons }, Vec::new()),
            (autos, persons) => {
                let next = if persons.is_empty() { State::Discarded { items: autos.clone() } } else { State::Held { items: persons } };
                (next, vec![Effect::Settled { items: autos, outcome: Outcome::Discarded }, Effect::Changed])
            }
        },
        (State::Held { mut items }, Event::Remove { id }) => remove(&mut items, id).map_or((State::Held { items: items.clone() }, Vec::new()), |gone| removed(State::Held { items }, gone)),
        (State::Failed { mut items, why }, Event::Remove { id }) => remove(&mut items, id).map_or((State::Failed { items: items.clone(), why: why.clone() }, Vec::new()), |gone| removed(State::Failed { items, why }, gone)),
        (State::Held { mut items }, Event::Move { id, up }) => {
            let moved = shift(&mut items, id, up);
            (State::Held { items }, if moved { vec![Effect::Changed] } else { Vec::new() })
        }
        (State::Failed { mut items, why }, Event::Move { id, up }) => {
            let moved = shift(&mut items, id, up);
            (State::Failed { items, why }, if moved { vec![Effect::Changed] } else { Vec::new() })
        }
        // The agent is at rest: the person's next message may go, once its screen is looked at.
        (State::Held { items }, Event::Rest { at }) => match items.iter().find(|i| i.origin.queues()).map(|i| i.id) {
            Some(id) => (State::Checking { items, id, at }, vec![Effect::Read, Effect::Changed]),
            None => (State::Held { items }, Vec::new()),
        },
        (State::Checking { items, id, at }, Event::Screen { asks }) => {
            if asks {
                // A screen that asks something a sent line could answer: nothing goes; the next look tries again.
                return (State::Held { items }, vec![Effect::Changed]);
            }
            match one(items.clone(), id, Some(at)) {
                Some(next) => next,
                None => (State::Held { items }, Vec::new()),
            }
        }
        (State::Sending { items, queued, .. }, Event::Delivered { delivered }) => {
            (State::Sent { items: items.clone(), delivered: delivered.clone(), queued }, vec![Effect::Settled { items, outcome: Outcome::Sent(delivered) }, Effect::Changed])
        }
        // The queue's own delivery that the core refused (the agent turned blocked or busy between the look and the call): nothing was typed, the message waits for the next look.
        (State::Sending { mut items, queued, at: Some(_), .. }, Event::Refused { .. }) => {
            items.extend(queued);
            (State::Held { items }, vec![Effect::Changed])
        }
        (State::Sending { mut items, queued, at: None, .. }, Event::Refused { why }) => {
            items.extend(queued);
            (State::Failed { items: items.clone(), why: why.clone() }, vec![Effect::Failed { items, why }, Effect::Changed])
        }
        (State::Held { items }, Event::Tick { now }) => expire(items, now, |items| State::Held { items }),
        (State::Failed { items, why }, Event::Tick { now }) => expire(items, now, move |items| State::Failed { items, why }),
        (other, _) => (other, Vec::new()),
    }
}

/// The automations' messages (they wait for the person, and go together) and the person's own (they go one by one when the agent is idle), each in order.
fn split(items: Vec<Item>) -> (Vec<Item>, Vec<Item>) {
    items.into_iter().partition(|i| !i.origin.queues())
}

/// Takes message `id` out of `items`.
fn remove(items: &mut Vec<Item>, id: u64) -> Option<Item> {
    let at = items.iter().position(|i| i.id == id)?;
    Some(items.remove(at))
}

/// A message was removed: recorded as discarded; with none left the hold is over.
fn removed(state: State, gone: Item) -> (State, Vec<Effect>) {
    let effects = vec![Effect::Settled { items: vec![gone.clone()], outcome: Outcome::Discarded }, Effect::Changed];
    match state {
        State::Held { items } | State::Failed { items, .. } if items.is_empty() => (State::Discarded { items: vec![gone] }, effects),
        other => (other, effects),
    }
}

/// Moves message `id` one place up or down among the messages held; false where it cannot (at the end, or not there).
fn shift(items: &mut [Item], id: u64, up: bool) -> bool {
    let Some(at) = items.iter().position(|i| i.id == id) else { return false };
    let to = if up { at.checked_sub(1) } else { Some(at + 1).filter(|n| *n < items.len()) };
    let Some(to) = to else { return false };
    items.swap(at, to);
    true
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
