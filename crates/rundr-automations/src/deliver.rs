//! Delivery, one state machine per workspace: what an automation asks to be said to an agent (or shown, or started) waits for its moment here, under the rules the old "Tell the agent"
//! had (`app/src/requests/tell.rs`, now moved here) and a few more.
//!
//! * **At most one message a minute per workspace** ([`MIN_GAP`]), for the terminal and for a fresh agent alike; a notification is not a message to an agent and is not held.
//! * **Never while the person typed in that terminal in the last ten seconds** ([`QUIET_FOR`]).
//! * **Messages join**: what waits for the same terminal when its moment comes is typed as one message (legacy one-liners of one request are worded as before: `a; b`), the Enter
//!   pressed only if every one of them asked for it.
//! * **Nothing is dropped.** A message that cannot be typed (the terminal's machine is not connected, the core is not, there is no agent, the agent waits for your answer, the person keeps
//!   typing) waits, and says why (`not available on vps: the connection dropped`); the run machine pauses the automation with that reason after [`crate::run::UNDELIVERABLE_AFTER`].
//!   A typing that fails is tried again after [`RETRY_AFTER`]. A workspace that is not in front is not one of those reasons: the host types into a terminal it does not show.
//! * A fresh agent in a new tab: with Enter, it is started with the prompt as its first message; without, it is started bare and the text is typed (no Enter) once its terminal is an agent
//!   ([`READY_AFTER`] is how long that may take: then the run is given up and the automation pauses, with the reason). At most [`View::fresh_cap`] such tabs are open in a workspace: past
//!   that the run is skipped, with the reason.
//!
//! No I/O: the driver answers [`Effect::Type`] with [`Event::Sent`] and [`Effect::Spawn`] with [`Event::Started`].

use std::collections::BTreeMap;

use crate::legacy;
use crate::model::Ms;
use crate::prompt::{PROMPT_MAX, flatten};

/// No more than one message for a workspace in this time.
pub const MIN_GAP: Ms = 60_000;
/// A terminal the person typed in less than this ago is left alone.
pub const QUIET_FOR: Ms = 10_000;
/// A typing or a start that failed is tried again after this.
pub const RETRY_AFTER: Ms = 30_000;
/// A fresh agent that has not reported itself as an agent this long after it was started is given up on.
pub const READY_AFTER: Ms = 90_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Dest {
    /// An agent terminal of the workspace: the one named (`strict`: no other will do; else the workspace's own stands in when it is not running), else the workspace's own.
    Agent { preferred: Option<String>, strict: bool },
    /// A fresh agent of this program in a new tab.
    Fresh { program: String },
    /// Nobody: a notification and a history entry.
    Notify { title: String, bad: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub ticket: u64,
    pub text: String,
    /// A legacy one-liner: the request's reference and the clause. Offers for one request join as `[rundr] !565: a; b. See Overview.`
    pub clause: Option<(String, String)>,
    pub enter: bool,
    pub dest: Dest,
}

/// One agent terminal of the workspace, and whether it can be typed into now (`blocked`: why not).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    pub address: String,
    pub blocked: Option<String>,
}

/// What the host sees of the workspace's terminals.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub agents: Vec<Reach>,
    /// The agent a message with no named terminal goes to: the focused one, else the only one.
    pub default: Option<String>,
    /// Fresh agents' terminals that are agents now.
    pub ready: Vec<String>,
    /// How many tabs started for a fresh agent by automations are open in the workspace, and how many may be (none: no limit).
    pub fresh_open: usize,
    pub fresh_cap: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// When a message was last typed or an agent started for this workspace.
    pub told: Option<Ms>,
    /// When the person last typed in each terminal (what the ten-second rule looks at; old entries are forgotten).
    pub typed: BTreeMap<String, Ms>,
    /// When the person last typed in any terminal of the workspace: what `awayFor(minutes)` reads.
    pub last_typed: Option<Ms>,
    /// After a typing or a start that failed: nothing is tried again before this time.
    pub retry_at: Option<Ms>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Nothing waits.
    Open(Memory),
    /// Offers wait for their moment; `why` is what holds the first of them.
    Holding { memory: Memory, offers: Vec<Offer>, why: String },
    /// A message was handed to the host, which has not answered; `rest` waits behind it.
    Typing { memory: Memory, sent: Vec<Offer>, rest: Vec<Offer> },
    /// A fresh agent was started without its message ([`Dest::Fresh`] without Enter): the text is typed when its terminal is an agent. `since`: when it was started.
    Starting { memory: Memory, offer: Offer, address: String, since: Ms, rest: Vec<Offer> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Offer { offer: Offer, now: Ms },
    /// The host looks: what its terminals are now. Also the answer to [`Effect::Wake`].
    Look { now: Ms, view: View },
    /// The person typed in `terminal`.
    PersonTyped { terminal: String, now: Ms },
    /// The answer to [`Effect::Type`].
    Sent { now: Ms, result: Result<(), String> },
    /// The answer to [`Effect::Spawn`]: the new terminal's address.
    Started { now: Ms, result: Result<String, String> },
    /// An automation took its message back (paused, deleted).
    Withdraw { ticket: u64 },
    /// The workspace is gone.
    Leave,
    /// The person asked for it now (a message waiting for its minute or its retry goes at the next look).
    Hurry,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Type `bytes` (plain text, and a carriage return only when every message asked for Enter) into `terminal`, for these tickets.
    Type { terminal: String, bytes: Vec<u8>, tickets: Vec<u64> },
    /// Start `program` in a new tab of the workspace. `first`: its first message (the prompt, when Enter was asked for).
    Spawn { ticket: u64, program: String, first: Option<String> },
    /// Show a notification.
    Notify { ticket: u64, title: String, text: String, bad: bool },
    /// The message of `ticket` was handed over: what to say of it.
    Accepted { ticket: u64, summary: String },
    /// `ticket` waits, and why.
    Waiting { ticket: u64, why: String },
    /// Look again at this time.
    Wake(Ms),
    /// `ticket` is passed over, with the reason: the run is recorded as skipped and its event is consumed.
    Skipped { ticket: u64, why: String },
    /// `ticket` was given up on (the fresh agent never came up): the run pauses with the reason and keeps its event.
    GaveUp { ticket: u64, why: String },
}

impl State {
    pub fn new() -> State {
        State::Open(Memory::default())
    }

    fn memory(&self) -> &Memory {
        match self {
            State::Open(m) | State::Holding { memory: m, .. } | State::Typing { memory: m, .. } | State::Starting { memory: m, .. } => m,
        }
    }

    fn memory_mut(&mut self) -> &mut Memory {
        match self {
            State::Open(m) | State::Holding { memory: m, .. } | State::Typing { memory: m, .. } | State::Starting { memory: m, .. } => m,
        }
    }

    /// Whether anything waits or is in flight.
    pub fn busy(&self) -> bool {
        !matches!(self, State::Open(_))
    }

    /// Why the first waiting offer waits, for the list's last-output line.
    pub fn why(&self) -> Option<&str> {
        match self {
            State::Holding { why, .. } => Some(why),
            _ => None,
        }
    }

    /// The tickets that wait or are in flight.
    pub fn tickets(&self) -> Vec<u64> {
        match self {
            State::Open(_) => Vec::new(),
            State::Holding { offers, .. } => offers.iter().map(|o| o.ticket).collect(),
            State::Typing { sent, rest, .. } => sent.iter().chain(rest).map(|o| o.ticket).collect(),
            State::Starting { offer, rest, .. } => std::iter::once(offer).chain(rest).map(|o| o.ticket).collect(),
        }
    }
}

impl Default for State {
    fn default() -> Self {
        State::new()
    }
}

fn joined(group: &[Offer]) -> (String, bool) {
    let enter = group.iter().all(|o| o.enter);
    let same_request = group[0].clause.as_ref().map(|(r, _)| r.clone()).filter(|r| group.iter().all(|o| o.clause.as_ref().is_some_and(|(r2, _)| r2 == r)));
    let text = match same_request {
        Some(reference) => legacy::message(&reference, &group.iter().filter_map(|o| o.clause.as_ref().map(|(_, c)| c.clone())).collect::<Vec<_>>()),
        None => {
            let mut text = group.iter().map(|o| flatten(&o.text)).collect::<Vec<_>>().join(" ");
            if text.len() > PROMPT_MAX {
                let mut end = PROMPT_MAX;
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                text.truncate(end);
            }
            text
        }
    };
    (text, enter)
}

/// Decides what can go now: offers that can be handed over leave as effects, the rest wait. `memory` is the workspace's; `now` the time; `view` what the host sees.
fn settle(memory: Memory, offers: Vec<Offer>, previous_why: &str, now: Ms, view: &View) -> (State, Vec<Effect>) {
    if let Some(until) = memory.retry_at.filter(|t| now < *t) {
        // A typing or a start failed a moment ago: nothing is tried again before its time.
        return (State::Holding { memory, offers, why: previous_why.to_owned() }, vec![Effect::Wake(until)]);
    }
    let mut memory = memory;
    memory.retry_at = None;
    let mut effects = Vec::new();
    let mut waiting: Vec<Offer> = Vec::new();
    let mut wake: Option<Ms> = None;
    let mut first_why: Option<String> = None;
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
                effects.push(Effect::Accepted { ticket: offer.ticket, summary: "Notified".to_owned() });
            }
            _ if in_flight.is_some() => pending.push(offer),
            Dest::Fresh { program } => {
                if let Some(cap) = view.fresh_cap.filter(|cap| view.fresh_open >= *cap) {
                    effects.push(Effect::Skipped { ticket: offer.ticket, why: format!("{} agents started by automations are still open in this workspace (the limit is {cap}): close one, or raise the limit in Settings", view.fresh_open) });
                } else if memory.told.is_some_and(|t| now - t < MIN_GAP) {
                    first_why.get_or_insert_with(|| "told less than a minute ago".to_owned());
                    hold(&mut wake, memory.told.map(|t| t + MIN_GAP));
                    waiting.push(offer);
                } else {
                    effects.push(Effect::Spawn { ticket: offer.ticket, program: program.clone(), first: offer.enter.then(|| flatten(&offer.text)) });
                    in_flight = Some(State::Starting { memory: memory.clone(), offer: offer.clone(), address: String::new(), since: now, rest: Vec::new() });
                    // The rest of the queue waits behind it.
                }
            }
            Dest::Agent { preferred, strict } => {
                let find = |a: &String| view.agents.iter().find(|r| &r.address == a).map(|r| (r.address.clone(), r.blocked.clone()));
                let own = || view.default.as_ref().and_then(find);
                let terminal = match preferred {
                    Some(p) => find(p).or_else(|| if *strict { None } else { own() }),
                    None => own(),
                };
                let Some((address, blocked)) = terminal else {
                    first_why.get_or_insert_with(|| match preferred {
                        Some(p) if *strict => format!("the agent terminal {p} is not running"),
                        _ => "no agent terminal in this workspace".to_owned(),
                    });
                    waiting.push(offer);
                    continue;
                };
                if let Some(reason) = blocked {
                    first_why.get_or_insert(reason);
                    waiting.push(offer);
                    continue;
                }
                if memory.told.is_some_and(|t| now - t < MIN_GAP) {
                    first_why.get_or_insert_with(|| "told less than a minute ago".to_owned());
                    hold(&mut wake, memory.told.map(|t| t + MIN_GAP));
                    waiting.push(offer);
                    continue;
                }
                if memory.typed.get(&address).is_some_and(|t| now - *t < QUIET_FOR) {
                    first_why.get_or_insert_with(|| "you typed in the agent's terminal a moment ago".to_owned());
                    hold(&mut wake, memory.typed.get(&address).map(|t| t + QUIET_FOR));
                    waiting.push(offer);
                    continue;
                }
                // Everything else that waits for the same terminal joins this message.
                let mut group = vec![offer];
                let rest: Vec<Offer> = offers.by_ref().collect();
                let mut remaining = Vec::new();
                for other in rest {
                    let same = match &other.dest {
                        Dest::Agent { preferred: p, strict } => match p {
                            Some(p) if view.agents.iter().any(|r| &r.address == p) => *p == address,
                            Some(_) if *strict => false,
                            _ => view.default.as_ref() == Some(&address),
                        },
                        _ => false,
                    };
                    if same { group.push(other) } else { remaining.push(other) }
                }
                offers = remaining.into_iter().peekable();
                let (text, enter) = joined(&group);
                let mut bytes = text.into_bytes();
                if enter {
                    // A carriage return, which is what the Enter key sends: the only control byte ever typed.
                    bytes.push(b'\r');
                }
                effects.push(Effect::Type { terminal: address, bytes, tickets: group.iter().map(|o| o.ticket).collect() });
                in_flight = Some(State::Typing { memory: memory.clone(), sent: group, rest: Vec::new() });
            }
        }
    }
    let mut rest: Vec<Offer> = waiting;
    rest.extend(pending);
    for offer in &rest {
        let why = first_why.clone().unwrap_or_else(|| "waiting".to_owned());
        if why != previous_why {
            effects.push(Effect::Waiting { ticket: offer.ticket, why });
        }
    }
    if let Some(at) = wake {
        effects.push(Effect::Wake(at));
    }
    match in_flight {
        Some(State::Typing { memory: m, sent, .. }) => (State::Typing { memory: m, sent, rest }, effects),
        Some(State::Starting { memory: m, offer, address, since, .. }) => (State::Starting { memory: m, offer, address, since, rest }, effects),
        _ if rest.is_empty() => {
            memory.typed.retain(|_, t| now - *t < QUIET_FOR * 6);
            (State::Open(memory), effects)
        }
        _ => (State::Holding { memory, offers: rest, why: first_why.unwrap_or_else(|| "waiting".to_owned()) }, effects),
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let taken = std::mem::replace(state, State::Open(Memory::default()));
    let (next, effects) = match (taken, event) {
        // The moment is the host's to find: it looks at the terminals (it was asked to by the driver) and the offer is settled on that look.
        (State::Open(memory), Event::Offer { offer, .. }) => (State::Holding { memory, offers: vec![offer], why: String::new() }, Vec::new()),
        (State::Holding { memory, mut offers, why }, Event::Offer { offer, now }) => {
            offers.push(offer);
            // Not looked at again until the host looks: it knows the terminals.
            let _ = now;
            (State::Holding { memory, offers, why }, Vec::new())
        }
        (State::Typing { memory, sent, mut rest }, Event::Offer { offer, .. }) => {
            rest.push(offer);
            (State::Typing { memory, sent, rest }, Vec::new())
        }
        (State::Starting { memory, offer: started, address, since, mut rest }, Event::Offer { offer, .. }) => {
            rest.push(offer);
            (State::Starting { memory, offer: started, address, since, rest }, Vec::new())
        }
        (State::Holding { memory, offers, why }, Event::Look { now, view }) => settle(memory, offers, &why, now, &view),
        (State::Starting { memory, offer, address, since, rest }, Event::Look { now, view }) => {
            if !address.is_empty() && view.ready.contains(&address) {
                // The agent is up: its message goes in, without Enter (this is the "wait for me" start).
                let bytes = flatten(&offer.text).into_bytes();
                (State::Typing { memory, sent: vec![offer.clone()], rest }, vec![Effect::Type { terminal: address, bytes, tickets: vec![offer.ticket] }])
            } else if !address.is_empty() && now - since >= READY_AFTER {
                // It never came up: the run is given up on (it pauses with this reason and keeps its event), and what waited behind it goes on.
                let why = format!("{} did not report itself as an agent within {} seconds of starting in {address}", match &offer.dest {
                    Dest::Fresh { program } => program.as_str(),
                    _ => "the agent",
                }, READY_AFTER / 1000);
                let effects = vec![Effect::GaveUp { ticket: offer.ticket, why }];
                if rest.is_empty() { (State::Open(memory), effects) } else { (State::Holding { memory, offers: rest, why: String::new() }, effects) }
            } else {
                (State::Starting { memory, offer, address, since, rest }, Vec::new())
            }
        }
        (State::Typing { memory, sent, rest }, Event::Sent { now, result }) => match result {
            Ok(()) => {
                let mut memory = memory;
                memory.told = Some(now);
                let mut effects: Vec<Effect> = sent.iter().map(|o| Effect::Accepted { ticket: o.ticket, summary: summary_of(o, &memory) }).collect();
                if rest.is_empty() {
                    (State::Open(memory), effects)
                } else {
                    effects.push(Effect::Wake(now + MIN_GAP));
                    (State::Holding { memory, offers: rest, why: "told less than a minute ago".to_owned() }, effects)
                }
            }
            Err(reason) => {
                let effects = sent.iter().map(|o| Effect::Waiting { ticket: o.ticket, why: format!("could not type: {reason}") }).collect();
                let mut offers = sent;
                offers.extend(rest);
                let mut memory = memory;
                memory.retry_at = Some(now + RETRY_AFTER);
                (State::Holding { memory, offers, why: format!("could not type: {reason}") }, [effects, vec![Effect::Wake(now + RETRY_AFTER)]].concat())
            }
        },
        (State::Starting { memory, offer, address, rest, .. }, Event::Started { now, result }) if address.is_empty() => match result {
            Ok(started) if offer.enter => {
                // Started with the prompt as its first message: handed over.
                let mut memory = memory;
                memory.told = Some(now);
                let mut effects = vec![Effect::Accepted { ticket: offer.ticket, summary: summary_of(&offer, &memory) }];
                if rest.is_empty() {
                    let _ = started;
                    (State::Open(memory), effects)
                } else {
                    effects.push(Effect::Wake(now + MIN_GAP));
                    (State::Holding { memory, offers: rest, why: "told less than a minute ago".to_owned() }, effects)
                }
            }
            Ok(started) => {
                let mut memory = memory;
                memory.told = Some(now);
                (State::Starting { memory, offer, address: started, since: now, rest }, vec![Effect::Wake(now + READY_AFTER)])
            }
            Err(reason) => {
                let why = format!("could not start {}: {reason}", match &offer.dest {
                    Dest::Fresh { program } => program.as_str(),
                    _ => "an agent",
                });
                let effects = vec![Effect::Waiting { ticket: offer.ticket, why: why.clone() }, Effect::Wake(now + RETRY_AFTER)];
                let mut offers = vec![offer];
                offers.extend(rest);
                let mut memory = memory;
                memory.retry_at = Some(now + RETRY_AFTER);
                (State::Holding { memory, offers, why }, effects)
            }
        },
        (other, Event::PersonTyped { terminal, now }) => {
            let mut other = other;
            let memory = other.memory_mut();
            memory.typed.insert(terminal, now);
            memory.last_typed = Some(now);
            (other, Vec::new())
        }
        (State::Holding { memory, mut offers, why }, Event::Withdraw { ticket }) => {
            offers.retain(|o| o.ticket != ticket);
            if offers.is_empty() { (State::Open(memory), Vec::new()) } else { (State::Holding { memory, offers, why }, Vec::new()) }
        }
        (State::Typing { memory, sent, mut rest }, Event::Withdraw { ticket }) => {
            rest.retain(|o| o.ticket != ticket);
            (State::Typing { memory, sent, rest }, Vec::new())
        }
        (State::Starting { memory, offer, address, since, mut rest }, Event::Withdraw { ticket }) => {
            rest.retain(|o| o.ticket != ticket);
            if ticket == offer.ticket && !address.is_empty() {
                // Its automation was paused or deleted while the agent came up: the text is not typed into it.
                if rest.is_empty() { (State::Open(memory), Vec::new()) } else { (State::Holding { memory, offers: rest, why: String::new() }, Vec::new()) }
            } else {
                (State::Starting { memory, offer, address, since, rest }, Vec::new())
            }
        }
        (State::Holding { mut memory, offers, why }, Event::Hurry) => {
            // The person asked for it: the minute between messages and the wait after a failure do not hold it any more (what they typed a moment ago still does).
            memory.told = None;
            memory.retry_at = None;
            (State::Holding { memory, offers, why }, Vec::new())
        }
        (other, Event::Leave) => {
            let memory = other.memory().clone();
            let _ = memory;
            (State::Open(Memory::default()), Vec::new())
        }
        (other, _) => (other, Vec::new()),
    };
    *state = next;
    effects
}

fn summary_of(offer: &Offer, memory: &Memory) -> String {
    let _ = memory;
    match &offer.dest {
        Dest::Agent { .. } => if offer.enter { "Typed and sent" } else { "Typed, waiting for you" }.to_owned(),
        Dest::Fresh { program } => format!("Started {program}"),
        Dest::Notify { .. } => "Notified".to_owned(),
    }
}
