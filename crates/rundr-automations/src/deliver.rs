//! Delivery, one state machine per workspace: what an automation asks to be said to an agent (or shown, or started) waits for its moment here. **herdr-core does the sending**
//! (`terminal.send`: it waits for the person's draft, holds keys pressed during the delivery, refuses a blocked program, and with `if: "idle"` a program that is not at rest); this machine
//! decides *whether to call it* and what to do with its answer, under the rules the old "Tell the agent" had that are rundr's own:
//!
//! * **At most one message a minute per workspace** ([`MIN_GAP`]), for the terminal and for a fresh agent alike; a notification is not a message to an agent and is not held.
//! * **Only to an agent the core says is at rest** (`idle` or `done`: [`crate::report`]). The host's [`Reach`] says, from the core's record, whether the terminal is an agent at rest and by which word
//!   ([`crate::report::judge`]); anything else (working, a question or permission, an error, no report at all, a word rundr does not know, a machine that is away) is a reason it waits, and nothing is
//!   sent. `idle` goes with `if: "idle"` and never with `force` ([`Effect::Send`]), so a state that changed between the record and the call is the core's refusal, mapped to the same reasons. The core has no
//!   `if` for `done`: that goes without one (a blocked program is refused by the core anyway), and an answer whose status is not `done` or `idle` is a message that went into a changed state: recorded
//!   as it is, with a warning, and never sent again ([`Delivered::changed`]).
//! * **One extra guard** ([`crate::screen`]): the terminal's visible screen is read ([`Effect::Read`], `terminal.read`) and a screen that asks something a sent line could answer (a choice, a
//!   confirmation, a password, a pager, an editor) makes it wait. That is all the screen is used for.
//! * **Text is one plain line** ([`typed_text`]): the core pastes what it is given and takes nothing out of it but the paste end, so every control character, line break and escape is removed here, from
//!   every part of it (the instruction, an event's fields, a script's `send.prompt`, what a forge says).
//! * **Messages join**: what waits for the same terminal when its moment comes is sent as one message (legacy one-liners of one request are worded as before: `a; b`).
//! * **Hold for me sends nothing** (`enter: false`): the message is handed to the engine to be *held* for the person ([`Effect::Hold`], [`crate::held`]); it is accepted (the run is committed) as held.
//! * **Nothing is dropped.** A message that cannot be sent (the terminal's machine is not connected, the core is not, there is no agent, the agent is not at rest, the core refused) waits, and says why
//!   (`not available on vps: the connection dropped`); the run machine pauses the automation with that reason after [`crate::run::UNDELIVERABLE_AFTER`]. A call that failed is tried again after
//!   [`RETRY_AFTER`], a refusal after [`SCREEN_RETRY`]. A workspace that is not in front is not one of those reasons.
//! * A fresh agent in a new tab ([`Dest::Fresh`]): with Enter it is started with `terminal.run` (a template and the task where the core has one for the program: the core sends the first message once
//!   the agent is ready; else the program alone), and a first message that the core did not send goes the way any message does, to that terminal, once it is at rest. There is no guess here about how
//!   long an agent takes to start: a message that nobody can take is the run machine's ten minutes. Without Enter the agent is started bare and its message is held for the person. At most
//!   [`View::fresh_cap`] such tabs are open in a workspace: past that the run is skipped, with the reason.
//!
//! A person's own send is **not** this machine: see [`crate::explicit`].
//!
//! No I/O: the driver answers [`Effect::Read`] with [`Event::Screen`], [`Effect::Send`] with [`Event::Sent`] and [`Effect::Spawn`] with [`Event::Started`].

use crate::gate::{Cause, Why};
use crate::legacy;
use crate::model::{Delivered, Ms};
use crate::prompt::{PROMPT_MAX, flatten};
use crate::report::Rest;
use crate::screen;
use crate::text::clean;

/// No more than one message for a workspace in this time.
pub const MIN_GAP: Ms = 60_000;
/// A call that failed (a send, a start, a read) is tried again after this.
pub const RETRY_AFTER: Ms = 30_000;
/// A look at a screen that has not been answered after this long is given up on (and tried again later).
pub const READ_WITHIN: Ms = 20_000;
/// After a refusal (the screen, the core) nothing is tried again before this.
pub const SCREEN_RETRY: Ms = 5_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Dest {
    /// An agent terminal of the workspace: the one named (`strict`: no other will do; else the workspace's own stands in when it is not running), else the workspace's own.
    Agent { preferred: Option<String>, strict: bool },
    /// A fresh agent of this program in a new tab (`tell_parent`: the core tells the workspace's agent when it finishes).
    Fresh { program: String, tell_parent: bool },
    /// Nobody: a notification and a history entry.
    Notify { title: String, bad: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub ticket: u64,
    pub text: String,
    /// A legacy one-liner: the request's reference and the clause. Offers for one request join as `[rundr] !565: a; b. See Overview.`
    pub clause: Option<(String, String)>,
    /// Send it (`terminal.send`); false: hold it for the person.
    pub enter: bool,
    pub dest: Dest,
    /// Wait for the turn it starts to end, and record how (`terminal.wait`).
    pub wait_turn: bool,
}

/// One agent terminal of the workspace, and whether it can be sent to now: `Ok` by which word it is at rest, or `Err` why not, from the core's record ([`crate::report::judge`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    pub address: String,
    /// The program's name ("Claude Code"), for the words of a reason.
    pub name: String,
    pub ready: Result<Rest, Why>,
}

/// What the host sees of the workspace's terminals.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub agents: Vec<Reach>,
    /// The agent a message with no named terminal goes to: the one labelled `rundr.main`, else the focused one, else the only one.
    pub default: Option<String>,
    /// How many tabs started for a fresh agent by automations are open in the workspace, and how many may be (none: no limit).
    pub fresh_open: usize,
    /// The turn each agent's core record is on, by address: what tells that the turn a message started has ended (the person's queue sends the next message only then).
    pub turns: std::collections::BTreeMap<String, u64>,
    pub fresh_cap: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// When a message was last sent or an agent started for this workspace.
    pub told: Option<Ms>,
    /// After a call that failed, or a refusal: nothing is tried again before this time.
    pub retry_at: Option<Ms>,
}

/// A message on its way: where, which offers make it, what is sent, and what waits behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Flight {
    pub terminal: String,
    /// The program's name, for the words of a reason.
    pub name: String,
    /// The word that put the terminal at rest when it was looked at: what the call to the core asks of it.
    pub at: Rest,
    pub group: Vec<Offer>,
    pub rest: Vec<Offer>,
    /// What goes in: one plain line.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Nothing waits.
    Open(Memory),
    /// Offers wait for their moment; `why` is what holds the first of them (none: they were just offered and nothing has looked at them).
    Holding { memory: Memory, offers: Vec<Offer>, why: Option<Why> },
    /// A message is about to be sent: its terminal's screen was asked for at `since`.
    Checking { memory: Memory, flight: Flight, since: Ms },
    /// `terminal.send` is in flight; the offers behind it wait.
    Sending { memory: Memory, flight: Flight },
    /// A fresh agent is being started (`terminal.run` is in flight).
    Spawning { memory: Memory, offer: Offer, rest: Vec<Offer> },
    /// A fresh agent was started and its message is not in yet: it goes to that terminal once the terminal is at rest, by the same rules.
    Following { memory: Memory, offer: Offer, address: String, rest: Vec<Offer>, why: Option<Why> },
}

/// What the core did when a fresh agent was started: its terminal, and whether the first message went in.
#[derive(Clone, Debug, PartialEq)]
pub struct Spawned {
    pub address: String,
    pub first: First,
}

/// What became of a fresh agent's first message.
#[derive(Clone, Debug, PartialEq)]
pub enum First {
    /// The core sent it (a template run): how it went in.
    Sent(Delivered),
    /// The core had a template and did not send it: why.
    NotSent(String),
    /// No template: the program was started alone.
    None,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Offer { offer: Offer, now: Ms },
    /// The host looks: what its terminals are now. Also the answer to [`Effect::Wake`].
    Look { now: Ms, view: View },
    /// The answer to [`Effect::Read`]: the terminal's visible screen as text, or why it could not be read.
    Screen { now: Ms, terminal: String, result: Result<String, String> },
    /// The answer to [`Effect::Send`]: how the text went in, or why it did not.
    Sent { now: Ms, result: Result<Delivered, Why> },
    /// The answer to [`Effect::Spawn`].
    Started { now: Ms, result: Result<Spawned, String> },
    /// An automation took its message back (paused, deleted).
    Withdraw { ticket: u64 },
    /// The workspace is gone.
    Leave,
    /// The person asked for it now (a message waiting for its minute or its retry goes at the next look; the checks still apply).
    Hurry,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Read the terminal's visible screen (`terminal.read`, which touches nothing) and answer with [`Event::Screen`].
    Read { terminal: String },
    /// `terminal.send` `text` to `terminal`, never with `force`, for these tickets; answer with [`Event::Sent`]. `at`: `idle` goes with `if: "idle"`, `done` with no `if` (the core has none for it).
    Send { terminal: String, text: String, tickets: Vec<u64>, at: Rest },
    /// Start a fresh agent of `program` in a new tab of the workspace and answer with [`Event::Started`]. `task`: its first message (the run sends it); none: start it bare (Hold for me).
    Spawn { ticket: u64, program: String, tell_parent: bool, task: Option<String> },
    /// Hold this message for the person, for `terminal` (Hold for me): nothing is sent.
    Hold { ticket: u64, terminal: String, text: String, clause: Option<(String, String)> },
    /// Show a notification.
    Notify { ticket: u64, title: String, text: String, bad: bool },
    /// The message of `ticket` was handed over (sent, started, held): what to say of it, and what the core said when it went in.
    Accepted { ticket: u64, summary: String, delivered: Option<Delivered> },
    /// `ticket` waits, and why.
    Waiting { ticket: u64, why: Why },
    /// Look again at this time.
    Wake(Ms),
    /// `ticket` is passed over, with the reason: the run is recorded as skipped and its event is consumed.
    Skipped { ticket: u64, why: String },
}

impl State {
    pub fn new() -> State {
        State::Open(Memory::default())
    }

    /// Whether anything waits or is in flight.
    pub fn busy(&self) -> bool {
        !matches!(self, State::Open(_))
    }

    /// Why the first waiting offer waits, for the list's last-output line.
    pub fn why(&self) -> Option<&str> {
        match self {
            State::Holding { why: Some(why), .. } | State::Following { why: Some(why), .. } => Some(&why.words),
            _ => None,
        }
    }

    /// The tickets that wait or are in flight.
    pub fn tickets(&self) -> Vec<u64> {
        match self {
            State::Open(_) => Vec::new(),
            State::Holding { offers, .. } => offers.iter().map(|o| o.ticket).collect(),
            State::Checking { flight, .. } | State::Sending { flight, .. } => flight.group.iter().chain(&flight.rest).map(|o| o.ticket).collect(),
            State::Spawning { offer, rest, .. } | State::Following { offer, rest, .. } => std::iter::once(offer).chain(rest).map(|o| o.ticket).collect(),
        }
    }
}

impl Default for State {
    fn default() -> Self {
        State::new()
    }
}

/// What several messages for one terminal say as one: legacy one-liners of one request are worded as before (`a; b`), anything else is joined by a space and cut at [`PROMPT_MAX`]. Each part is
/// `(clause, text)`.
pub fn join<'a>(parts: impl IntoIterator<Item = (Option<&'a (String, String)>, &'a str)>) -> String {
    let parts: Vec<(Option<&(String, String)>, &str)> = parts.into_iter().collect();
    let same_request = parts.first().and_then(|(c, _)| c.map(|(r, _)| r.clone())).filter(|r| parts.iter().all(|(c, _)| c.is_some_and(|(r2, _)| r2 == r)));
    match same_request {
        Some(reference) => legacy::message(&reference, &parts.iter().filter_map(|(c, _)| c.map(|(_, clause)| clause.clone())).collect::<Vec<_>>()),
        None => {
            let mut text = parts.iter().map(|(_, t)| flatten(t)).collect::<Vec<_>>().join(" ");
            if text.len() > PROMPT_MAX {
                let mut end = PROMPT_MAX;
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                text.truncate(end);
            }
            text
        }
    }
}

/// What is sent for a message: one line of plain text. Whatever the fields of a template, a script's `send.prompt` or a forge put in it, no escape sequence, no control character (a line break, a
/// tab, Ctrl-C, the escape that would end a paste) and no invisible formatting character gets this far: [`clean`] removes them all. The core pastes what it is given as it is.
pub fn typed_text(text: &str) -> String {
    clean(&flatten(text), PROMPT_MAX)
}

/// What is sent for `group`: the offers joined, as one plain line.
fn message(group: &[Offer]) -> String {
    typed_text(&join(group.iter().map(|o| (o.clause.as_ref(), o.text.as_str()))))
}

/// The message is not sent and waits again: what was on its way (and what waited behind it) is back in the queue with `why`. `retry`: nothing is tried again before then.
fn hold_again(memory: Memory, flight: Flight, why: Why, now: Ms, retry: Ms) -> (State, Vec<Effect>) {
    let mut memory = memory;
    let mut offers = flight.group;
    offers.extend(flight.rest);
    let mut effects: Vec<Effect> = offers.iter().map(|o| Effect::Waiting { ticket: o.ticket, why: why.clone() }).collect();
    memory.retry_at = Some(now + retry);
    effects.push(Effect::Wake(now + retry));
    (State::Holding { memory, offers, why: Some(why) }, effects)
}

/// What is left once a send is over: nothing, or the offers that waited behind it, after the minute.
fn closed(memory: Memory, rest: Vec<Offer>, now: Ms) -> (State, Vec<Effect>) {
    if rest.is_empty() {
        (State::Open(memory), Vec::new())
    } else {
        (State::Holding { memory, offers: rest, why: Some(Why::new(Cause::Gap, "sent less than a minute ago")) }, vec![Effect::Wake(now + MIN_GAP)])
    }
}

/// The message is handed over (`summary`, and what the core said): the minute starts, and what waited behind it waits for it.
fn done(memory: Memory, flight: Flight, now: Ms, summary: &str, delivered: Option<Delivered>) -> (State, Vec<Effect>) {
    let mut memory = memory;
    memory.told = Some(now);
    let mut effects: Vec<Effect> = flight.group.iter().map(|o| Effect::Accepted { ticket: o.ticket, summary: summary.to_owned(), delivered: delivered.clone() }).collect();
    let (next, more) = closed(memory, flight.rest, now);
    effects.extend(more);
    (next, effects)
}

/// The message was empty once it was made plain text: it is passed over.
fn skipped_empty(memory: Memory, flight: Flight) -> (State, Vec<Effect>) {
    let effects = flight.group.iter().map(|o| Effect::Skipped { ticket: o.ticket, why: "the message was empty once it was made plain text".to_owned() }).collect();
    if flight.rest.is_empty() { (State::Open(memory), effects) } else { (State::Holding { memory, offers: flight.rest, why: None }, effects) }
}

/// The group is looked at: its terminal's screen is asked for.
fn checking(memory: Memory, flight: Flight, now: Ms) -> (State, Vec<Effect>) {
    let text = message(&flight.group);
    if text.is_empty() {
        return skipped_empty(memory, flight);
    }
    let effects = vec![Effect::Read { terminal: flight.terminal.clone() }];
    (State::Checking { memory, flight: Flight { text, ..flight }, since: now }, effects)
}

fn summary_of(offer: &Offer) -> String {
    match &offer.dest {
        Dest::Agent { .. } => if offer.enter { "Sent" } else { "Held for you" }.to_owned(),
        Dest::Fresh { program, .. } => format!("Started {program}"),
        Dest::Notify { .. } => "Notified".to_owned(),
    }
}

/// What the core said when a message went in, in a few words for the history line.
fn sent_words(delivered: &Delivered) -> String {
    match delivered.started {
        Some(true) => "Sent; the agent started working".to_owned(),
        Some(false) => "Sent; the agent did not start working".to_owned(),
        None => "Sent".to_owned(),
    }
}

/// Decides what can go now: offers that can be handed over leave as effects, the rest wait. `memory` is the workspace's; `previous` what the first of them waited for; `now` the time; `view` what the host sees.
fn settle(memory: Memory, offers: Vec<Offer>, previous: Option<Why>, now: Ms, view: &View) -> (State, Vec<Effect>) {
    if let Some(until) = memory.retry_at.filter(|t| now < *t) {
        // A call failed, or was refused, a moment ago: nothing is tried again before its time.
        return (State::Holding { memory, offers, why: previous }, vec![Effect::Wake(until)]);
    }
    let mut memory = memory;
    memory.retry_at = None;
    let mut effects = Vec::new();
    let mut waiting: Vec<Offer> = Vec::new();
    let mut wake: Option<Ms> = None;
    let mut first_why: Option<Why> = None;
    let mut in_flight: Option<State> = None;
    let hold = |wake: &mut Option<Ms>, at: Option<Ms>| {
        if let Some(at) = at {
            *wake = Some(wake.map_or(at, |w| w.min(at)));
        }
    };
    let mut offers = offers.into_iter().peekable();
    let mut pending: Vec<Offer> = Vec::new();
    while let Some(offer) = offers.next() {
        match &offer.dest {
            Dest::Notify { title, bad } => {
                effects.push(Effect::Notify { ticket: offer.ticket, title: title.clone(), text: flatten(&offer.text), bad: *bad });
                effects.push(Effect::Accepted { ticket: offer.ticket, summary: "Notified".to_owned(), delivered: None });
            }
            _ if in_flight.is_some() => pending.push(offer),
            Dest::Fresh { program, tell_parent } => {
                if let Some(cap) = view.fresh_cap.filter(|cap| view.fresh_open >= *cap) {
                    effects.push(Effect::Skipped { ticket: offer.ticket, why: format!("{} agents started by automations are still open in this workspace (the limit is {cap}): close one, or raise the limit in Settings", view.fresh_open) });
                } else if offer.enter && memory.told.is_some_and(|t| now - t < MIN_GAP) {
                    first_why.get_or_insert_with(|| Why::new(Cause::Gap, "sent less than a minute ago"));
                    hold(&mut wake, memory.told.map(|t| t + MIN_GAP));
                    waiting.push(offer);
                } else {
                    effects.push(Effect::Spawn { ticket: offer.ticket, program: program.clone(), tell_parent: *tell_parent, task: offer.enter.then(|| typed_text(&offer.text)) });
                    in_flight = Some(State::Spawning { memory: memory.clone(), offer: offer.clone(), rest: Vec::new() });
                    // The rest of the queue waits behind it.
                }
            }
            Dest::Agent { preferred, strict } => {
                let find = |a: &String| view.agents.iter().find(|r| &r.address == a).map(|r| (r.address.clone(), r.name.clone(), r.ready.clone()));
                let own = || view.default.as_ref().and_then(find);
                let terminal = match preferred {
                    Some(p) => find(p).or_else(|| if *strict { None } else { own() }),
                    None => own(),
                };
                let Some((address, name, ready)) = terminal else {
                    first_why.get_or_insert_with(|| match preferred {
                        Some(p) if *strict => Why::new(Cause::Away, format!("the agent terminal {p} is not running")),
                        _ => Why::new(Cause::Away, "no agent terminal in this workspace"),
                    });
                    waiting.push(offer);
                    continue;
                };
                if !offer.enter {
                    // Hold for me: nothing is sent. The message is held for the person, for this terminal, whatever it is doing.
                    effects.push(Effect::Hold { ticket: offer.ticket, terminal: address, text: offer.text.clone(), clause: offer.clause.clone() });
                    effects.push(Effect::Accepted { ticket: offer.ticket, summary: "Held for you".to_owned(), delivered: None });
                    continue;
                }
                let at = match ready {
                    Ok(at) => at,
                    Err(reason) => {
                        first_why.get_or_insert(reason);
                        waiting.push(offer);
                        continue;
                    }
                };
                if memory.told.is_some_and(|t| now - t < MIN_GAP) {
                    first_why.get_or_insert_with(|| Why::new(Cause::Gap, "sent less than a minute ago"));
                    hold(&mut wake, memory.told.map(|t| t + MIN_GAP));
                    waiting.push(offer);
                    continue;
                }
                // Everything else that waits for the same terminal joins this message.
                let mut group = vec![offer];
                let rest: Vec<Offer> = offers.by_ref().collect();
                let mut remaining = Vec::new();
                for other in rest {
                    let same = match &other.dest {
                        Dest::Agent { preferred: p, strict } if other.enter => match p {
                            Some(p) if view.agents.iter().any(|r| &r.address == p) => *p == address,
                            Some(_) if *strict => false,
                            _ => view.default.as_ref() == Some(&address),
                        },
                        _ => false,
                    };
                    if same { group.push(other) } else { remaining.push(other) }
                }
                offers = remaining.into_iter().peekable();
                let (next, more) = checking(memory.clone(), Flight { terminal: address, name, at, group, rest: Vec::new(), text: String::new() }, now);
                effects.extend(more);
                // (A group whose message was empty once made plain text was passed over: nothing is in flight.)
                if matches!(next, State::Checking { .. }) {
                    in_flight = Some(next);
                }
            }
        }
    }
    let mut rest: Vec<Offer> = waiting;
    rest.extend(pending);
    for offer in &rest {
        let why = first_why.clone().unwrap_or_else(|| Why::new(Cause::Retry, "waiting"));
        if previous.as_ref() != Some(&why) {
            effects.push(Effect::Waiting { ticket: offer.ticket, why });
        }
    }
    if let Some(at) = wake {
        effects.push(Effect::Wake(at));
    }
    match in_flight {
        Some(State::Checking { memory: m, mut flight, since }) => {
            flight.rest = rest;
            (State::Checking { memory: m, flight, since }, effects)
        }
        Some(State::Spawning { memory: m, offer, .. }) => (State::Spawning { memory: m, offer, rest }, effects),
        // Offers that were all skipped empty, or sent nothing but notifications and holds.
        Some(other) => (other, effects),
        None if rest.is_empty() => (State::Open(memory), effects),
        None => (State::Holding { memory, offers: rest, why: Some(first_why.unwrap_or_else(|| Why::new(Cause::Retry, "waiting"))) }, effects),
    }
}

/// An offer arrives: it waits behind what is in flight, or for its moment.
fn offered(state: &mut State, offer: Offer) {
    match state {
        State::Open(memory) => *state = State::Holding { memory: std::mem::take(memory), offers: vec![offer], why: None },
        // Not looked at again until the host looks: it knows the terminals.
        State::Holding { offers, .. } => offers.push(offer),
        State::Checking { flight, .. } | State::Sending { flight, .. } => flight.rest.push(offer),
        State::Spawning { rest, .. } | State::Following { rest, .. } => rest.push(offer),
    }
}

/// An automation took `ticket` back.
fn withdrawn(state: &mut State, ticket: u64) {
    let taken = std::mem::take(state);
    *state = match taken {
        State::Open(m) => State::Open(m),
        State::Holding { memory, mut offers, why } => {
            offers.retain(|o| o.ticket != ticket);
            if offers.is_empty() { State::Open(memory) } else { State::Holding { memory, offers, why } }
        }
        State::Checking { memory, mut flight, since } => {
            flight.group.retain(|o| o.ticket != ticket);
            flight.rest.retain(|o| o.ticket != ticket);
            if flight.group.is_empty() {
                // Nothing is left of what was being looked at: the look that is in flight is answered into nothing.
                if flight.rest.is_empty() { State::Open(memory) } else { State::Holding { memory, offers: flight.rest, why: None } }
            } else {
                State::Checking { memory, flight, since }
            }
        }
        // A send that is in flight cannot be taken back: it is the core's now. What waits behind it can.
        State::Sending { memory, mut flight } => {
            flight.rest.retain(|o| o.ticket != ticket);
            State::Sending { memory, flight }
        }
        State::Spawning { memory, offer, mut rest } => {
            rest.retain(|o| o.ticket != ticket);
            State::Spawning { memory, offer, rest }
        }
        State::Following { memory, offer, address, mut rest, why } => {
            rest.retain(|o| o.ticket != ticket);
            if ticket == offer.ticket {
                // Its automation was paused or deleted while the agent came up: the message is not sent to it.
                if rest.is_empty() { State::Open(memory) } else { State::Holding { memory, offers: rest, why: None } }
            } else {
                State::Following { memory, offer, address, rest, why }
            }
        }
    };
}

/// A look at the screen came back while the message was being looked at.
fn looked(memory: Memory, flight: Flight, now: Ms, result: Result<String, String>) -> (State, Vec<Effect>) {
    let who = flight.name.clone();
    let screen = match result {
        Ok(screen) => screen,
        Err(why) => return hold_again(memory, flight, Why::new(Cause::Retry, format!("could not read {who}'s screen: {why}")), now, SCREEN_RETRY),
    };
    if let Some(refusal) = screen::guard(&screen) {
        return hold_again(memory, flight, Why::new(refusal.cause(), refusal.words(&who)), now, SCREEN_RETRY);
    }
    let effects = vec![Effect::Send { terminal: flight.terminal.clone(), text: flight.text.clone(), tickets: flight.group.iter().map(|o| o.ticket).collect(), at: flight.at }];
    (State::Sending { memory, flight }, effects)
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match event {
        Event::Offer { offer, .. } => {
            offered(state, offer);
            Vec::new()
        }
        Event::Withdraw { ticket } => {
            withdrawn(state, ticket);
            Vec::new()
        }
        Event::Leave => {
            *state = State::Open(Memory::default());
            Vec::new()
        }
        event => {
            let taken = std::mem::replace(state, State::Open(Memory::default()));
            let (next, effects) = advance(taken, event);
            *state = next;
            effects
        }
    }
}

/// What a state does with a look or an answer (the events that are not about the queue).
fn advance(state: State, event: Event) -> (State, Vec<Effect>) {
    match (state, event) {
        // The moment is the host's to find: it looks at the terminals (it was asked to by the driver) and the offers are settled on that look.
        (State::Holding { memory, offers, why }, Event::Look { now, view }) => settle(memory, offers, why, now, &view),
        (State::Checking { memory, flight, since }, Event::Look { now, .. }) if now - since >= READ_WITHIN => {
            let why = Why::new(Cause::Retry, format!("could not read {}'s screen: it did not answer", flight.name));
            hold_again(memory, flight, why, now, SCREEN_RETRY)
        }
        (State::Following { memory, offer, address, rest, why }, Event::Look { now, view }) => match view.agents.iter().find(|r| r.address == address) {
            // Not listed yet: the terminal is still coming up.
            None => (State::Following { memory, offer, address, rest, why }, Vec::new()),
            Some(reach) => match reach.ready.clone() {
                Err(blocked) => {
                    let effects = if why.as_ref() == Some(&blocked) { Vec::new() } else { vec![Effect::Waiting { ticket: offer.ticket, why: blocked.clone() }] };
                    (State::Following { memory, offer, address, rest, why: Some(blocked) }, effects)
                }
                Ok(at) => {
                    let flight = Flight { terminal: address, name: reach.name.clone(), at, group: vec![offer], rest, text: String::new() };
                    checking(memory, flight, now)
                }
            },
        },
        (State::Checking { memory, flight, .. }, Event::Screen { now, terminal, result }) if terminal == flight.terminal => looked(memory, flight, now, result),
        (State::Sending { memory, flight }, Event::Sent { now, result }) => match result {
            Ok(mut delivered) => {
                if flight.at.kept_in(delivered.status.as_deref()) {
                    let summary = sent_words(&delivered);
                    return done(memory, flight, now, &summary, Some(delivered));
                }
                // Sent without `if` to an agent the record said was `done`, and the core says it was something else when the text went in. It is in; it is recorded as it is and never sent again.
                delivered.changed = true;
                let summary = format!("Sent into a changed state: {} was done when rundr looked, and {} when the text went in. It is not sent again", flight.name, delivered.status.as_deref().unwrap_or("had no status"));
                done(memory, flight, now, &summary, Some(delivered))
            }
            // The core refused (blocked, not at rest, gone, away): the same reasons as before the call, and the same waiting. A call that failed is tried again later than a refusal.
            Err(why) => {
                let after = if why.cause == Cause::Retry { RETRY_AFTER } else { SCREEN_RETRY };
                hold_again(memory, flight, why, now, after)
            }
        },
        (State::Spawning { memory, offer, rest }, Event::Started { now, result }) => match result {
            Ok(spawned) => started(memory, offer, rest, spawned, now),
            Err(reason) => {
                let program = match &offer.dest {
                    Dest::Fresh { program, .. } => program.as_str(),
                    _ => "an agent",
                };
                let why = Why::new(Cause::Retry, format!("could not start {program}: {reason}"));
                let effects = vec![Effect::Waiting { ticket: offer.ticket, why: why.clone() }, Effect::Wake(now + RETRY_AFTER)];
                let mut offers = vec![offer];
                offers.extend(rest);
                let mut memory = memory;
                memory.retry_at = Some(now + RETRY_AFTER);
                (State::Holding { memory, offers, why: Some(why) }, effects)
            }
        },
        (State::Holding { mut memory, offers, why }, Event::Hurry) => {
            // The person asked for it: the minute between messages and the wait after a failure or a refusal do not hold it any more (the checks still apply).
            memory.told = None;
            memory.retry_at = None;
            (State::Holding { memory, offers, why }, Vec::new())
        }
        (other, _) => (other, Vec::new()),
    }
}

/// A fresh agent was started: what the core did with its first message decides what is left to do.
fn started(memory: Memory, offer: Offer, rest: Vec<Offer>, spawned: Spawned, now: Ms) -> (State, Vec<Effect>) {
    let mut memory = memory;
    memory.told = Some(now);
    let Spawned { address, first } = spawned;
    if !offer.enter {
        // Hold for me: the agent is up and bare; its message is held for the person.
        let mut effects = vec![Effect::Hold { ticket: offer.ticket, terminal: address, text: offer.text.clone(), clause: offer.clause.clone() }, Effect::Accepted { ticket: offer.ticket, summary: summary_of(&offer), delivered: None }];
        if rest.is_empty() {
            return (State::Open(memory), effects);
        }
        effects.push(Effect::Wake(now + MIN_GAP));
        return (State::Holding { memory, offers: rest, why: None }, effects);
    }
    match first {
        First::Sent(delivered) => {
            let mut effects = vec![Effect::Accepted { ticket: offer.ticket, summary: format!("{}; its first message went in", summary_of(&offer)), delivered: Some(delivered) }];
            if rest.is_empty() {
                (State::Open(memory), effects)
            } else {
                effects.push(Effect::Wake(now + MIN_GAP));
                (State::Holding { memory, offers: rest, why: Some(Why::new(Cause::Gap, "sent less than a minute ago")) }, effects)
            }
        }
        // Not sent (or no template): the message goes to that terminal the way any message does, once it is at rest.
        First::NotSent(_) | First::None => (State::Following { memory, offer, address, rest, why: None }, vec![Effect::Wake(now)]),
    }
}
