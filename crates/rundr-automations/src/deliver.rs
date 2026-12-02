//! Delivery, one state machine per workspace: what an automation asks to be said to an agent (or shown, or started) waits for its moment here, under the rules the old "Tell the agent"
//! had (`app/src/requests/tell.rs`, now moved here) and the ones that make typing safe.
//!
//! * **At most one message a minute per workspace** ([`MIN_GAP`]), for the terminal and for a fresh agent alike; a notification is not a message to an agent and is not held.
//! * **Never while the person typed in that terminal in the last ten seconds** ([`QUIET_FOR`]).
//! * **Only at the agent's normal input line, known from two independent things.** The host's [`Reach`] says whether the agent's own report ([`crate::report`]) puts it at its input line:
//!   `idle` or `done`, not older than its terminal's output; anything else (working, a question or permission, no report, an unknown word, a stale one) is a reason it waits. And the terminal's
//!   **screen** is read ([`Effect::Read`]) and judged by [`crate::screen::check`]: a choice or confirmation prompt, a password, a pager, an editor, another full-screen program, an agent mid-turn, or
//!   no known input line is a reason it waits, whatever the report says. The screen is read twice, [`SETTLE`] apart, and must not have changed.
//! * **Never over what is already on the input line** (the person's draft, or an earlier message): it waits, with the reason, in both modes.
//! * **Text goes in as a paste** when the program enabled bracketed paste, so a line break in it can never submit; the text itself is one line of plain text with every control character removed.
//! * **Enter is a step of its own**, pressed only after the screen, read again, shows the text on the input line and still allows typing. If it cannot be confirmed the text is left where it is and the
//!   run says "Typed, not sent: could not confirm".
//! * **Messages join**: what waits for the same terminal when its moment comes is typed as one message (legacy one-liners of one request are worded as before: `a; b`), the Enter
//!   pressed only if every one of them asked for it.
//! * **Nothing is dropped.** A message that cannot be typed (the terminal's machine is not connected, the core is not, there is no agent, the agent is not at its input line, the person keeps
//!   typing) waits, and says why (`not available on vps: the connection dropped`); the run machine pauses the automation with that reason after [`crate::run::UNDELIVERABLE_AFTER`].
//!   A typing that fails is tried again after [`RETRY_AFTER`], a screen that said no is read again after [`SCREEN_RETRY`]. A workspace that is not in front is not one of those reasons: the host
//!   types into a terminal it does not show.
//! * A fresh agent in a new tab: with Enter, it is started with the prompt as its first message (an argument, nothing typed); without, it is started bare and the text is typed (no Enter) once its
//!   terminal is an agent ([`READY_AFTER`] is how long that may take: then the run is given up and the automation pauses, with the reason), by the same checks as any other message. At most
//!   [`View::fresh_cap`] such tabs are open in a workspace: past that the run is skipped, with the reason.
//! * **A person's own send is this machine too** ([`Dest::Explicit`], [`crate::gate::Origin::Explicit`]): ask the agent about a selection or a step, send notes, the Rewind "Send". It is judged by the
//!   same report and the same screen ([`crate::gate::judge`]) and the same two looks, and when they pass it is typed as an automation's is (never with Enter). When they do not **nothing is typed**:
//!   the machine is in [`State::Asking`] and says what it sees ([`Effect::Refused`]); the answer ([`Event::Answer`]) is copy, cancel, or, only where [`crate::gate::options`] allows it for that
//!   cause (rundr cannot tell what the terminal is doing, or it is not a known agent), type anyway. What differs from an automation is data ([`crate::gate::rules`]): no minute between messages, a
//!   working agent is typed to, a refusal asks instead of waiting, and the text keeps its trailing space.
//!
//! No I/O: the driver answers [`Effect::Read`] with [`Event::Screen`], [`Effect::Type`] and [`Effect::Press`] with [`Event::Sent`] and [`Effect::Spawn`] with [`Event::Started`].

use std::collections::BTreeMap;

use crate::gate::{self, Cause, Options, Origin, Pass, Why};
use crate::legacy;
use crate::model::Ms;
use crate::prompt::{PROMPT_MAX, flatten};
use crate::screen::{self, Landed, Screen};
use crate::text::clean;

/// No more than one message for a workspace in this time.
pub const MIN_GAP: Ms = 60_000;
/// A terminal the person typed in less than this ago is left alone.
pub const QUIET_FOR: Ms = 10_000;
/// A typing or a start that failed is tried again after this.
pub const RETRY_AFTER: Ms = 30_000;
/// A fresh agent that has not reported itself as an agent this long after it was started is given up on.
pub const READY_AFTER: Ms = 90_000;
/// The two looks at a screen before typing are this far apart: it must not have changed between them.
pub const SETTLE: Ms = 400;
/// A look at a screen that has not been answered after this long is given up on (and tried again later).
pub const READ_WITHIN: Ms = 20_000;
/// After a screen said no (or could not be read) nothing is read again before this.
pub const SCREEN_RETRY: Ms = 5_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Dest {
    /// An agent terminal of the workspace: the one named (`strict`: no other will do; else the workspace's own stands in when it is not running), else the workspace's own.
    Agent { preferred: Option<String>, strict: bool },
    /// A fresh agent of this program in a new tab.
    Fresh { program: String },
    /// Nobody: a notification and a history entry.
    Notify { title: String, bad: bool },
    /// A person's own send to this terminal (the one they chose): [`Origin::Explicit`].
    Explicit { terminal: String },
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

impl Offer {
    /// Who asked for it: a person's own send is [`Dest::Explicit`], everything else is an automation's.
    pub fn origin(&self) -> Origin {
        match self.dest {
            Dest::Explicit { .. } => Origin::Explicit,
            Dest::Agent { .. } | Dest::Fresh { .. } | Dest::Notify { .. } => Origin::Automation,
        }
    }
}

/// One agent terminal of the workspace, and whether it can be typed into now (`blocked`: why not, from its report: [`crate::report::unready`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    pub address: String,
    /// The program's name ("Claude Code"), for the words of a reason.
    pub name: String,
    pub blocked: Option<Why>,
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
    /// After a typing or a start that failed, or a screen that said no: nothing is tried again before this time.
    pub retry_at: Option<Ms>,
}

/// The terminal a message is on its way to.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub terminal: String,
    /// The program's name, for the words of a reason.
    pub name: String,
    /// Why the agent's own report does not put it at its input line, as the host last saw it (a person's send weighs this with the screen; an automation's does not get this far while it is set).
    pub report: Option<Why>,
}

impl Flight {
    /// Who asked for what is on its way.
    pub fn origin(&self) -> Origin {
        self.group[0].origin()
    }
}

/// A message on its way: where, which offers make it, and what waits behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Flight {
    pub target: Target,
    pub group: Vec<Offer>,
    pub rest: Vec<Offer>,
}

/// What was typed: the text (one line of plain text), whether Enter is to follow it, whether it went in as a bracketed paste.
#[derive(Clone, Debug, PartialEq)]
pub struct Typed {
    pub text: String,
    pub enter: bool,
    pub pasted: bool,
}

/// Where the looks at the screen before typing are.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The first look was asked for at `since`.
    Reading { since: Ms },
    /// The first look showed an empty input line (`first`); the second is due at `until`.
    Settling { first: Screen, until: Ms },
    /// The second look was asked for at `since`: it must show what the first did.
    Rereading { first: Screen, since: Ms },
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Nothing waits.
    Open(Memory),
    /// Offers wait for their moment; `why` is what holds the first of them (none: they were just offered and nothing has looked at them).
    Holding { memory: Memory, offers: Vec<Offer>, why: Option<Why> },
    /// A message is about to be typed: its terminal's screen is being looked at.
    Checking { memory: Memory, flight: Flight, step: Step },
    /// A person's own send was not typed, and they are asked what to do ([`gate::options`] says what they may answer). `why` is what rundr sees; `paste`: the program had bracketed paste on at the last look.
    Asking { memory: Memory, flight: Flight, why: Why, paste: bool },
    /// The text was handed to the host, which has not answered; the offers behind it wait.
    Typing { memory: Memory, flight: Flight, typed: Typed },
    /// The text is typed and Enter is to follow: the screen was asked for, to see that the text is on the input line.
    Confirming { memory: Memory, flight: Flight, typed: Typed, since: Ms },
    /// Enter was handed to the host, which has not answered.
    Pressing { memory: Memory, flight: Flight, typed: Typed },
    /// A fresh agent was started without its message ([`Dest::Fresh`] without Enter): the text is typed when its terminal is an agent. `since`: when it was started.
    Starting { memory: Memory, offer: Offer, address: String, since: Ms, rest: Vec<Offer> },
}

/// What the person answered to [`State::Asking`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Copy the text instead.
    Copy,
    /// Type it anyway (accepted only where [`gate::options`] allows it for what was refused).
    Anyway,
    Cancel,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Offer { offer: Offer, now: Ms },
    /// The host looks: what its terminals are now. Also the answer to [`Effect::Wake`].
    Look { now: Ms, view: View },
    /// The person typed in `terminal`.
    PersonTyped { terminal: String, now: Ms },
    /// The answer to [`Effect::Read`]: the terminal's screen, or why it could not be read.
    Screen { now: Ms, terminal: String, result: Result<Screen, String> },
    /// The answer to [`Effect::Type`] or [`Effect::Press`].
    Sent { now: Ms, result: Result<(), String> },
    /// The answer to [`Effect::Spawn`]: the new terminal's address.
    Started { now: Ms, result: Result<String, String> },
    /// An automation took its message back (paused, deleted), or the person gave up on theirs.
    Withdraw { ticket: u64 },
    /// The workspace is gone.
    Leave,
    /// The person asked for it now (a message waiting for its minute or its retry goes at the next look; the checks still apply).
    Hurry,
    /// The person's answer to the question `ticket`'s refused send asked.
    Answer { now: Ms, ticket: u64, answer: Answer },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Read the terminal's visible screen, read-only, and answer with [`Event::Screen`].
    Read { terminal: String },
    /// Type `bytes` (the plain text, or the text in a bracketed paste: never a line break, never Enter) into `terminal`, for these tickets. `text` is what was typed.
    Type { terminal: String, bytes: Vec<u8>, text: String, tickets: Vec<u64> },
    /// Press Enter in `terminal` (the one control byte rundr ever types), for these tickets.
    Press { terminal: String, tickets: Vec<u64> },
    /// Start `program` in a new tab of the workspace. `first`: its first message (the prompt, when Enter was asked for).
    Spawn { ticket: u64, program: String, first: Option<String> },
    /// Show a notification.
    Notify { ticket: u64, title: String, text: String, bad: bool },
    /// The message of `ticket` was handed over: what to say of it, and whether Enter was pressed (so the agent acts on it).
    Accepted { ticket: u64, summary: String, pressed: bool },
    /// `ticket` waits, and why.
    Waiting { ticket: u64, why: Why },
    /// A person's send was **not** typed: what rundr sees, and what they may answer ([`Event::Answer`]).
    Refused { ticket: u64, why: Why, options: Options },
    /// The person chose to copy `text` instead of typing it.
    Copy { ticket: u64, text: String },
    /// The person gave up on `ticket`.
    Cancelled { ticket: u64 },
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
            State::Open(m)
            | State::Holding { memory: m, .. }
            | State::Checking { memory: m, .. }
            | State::Asking { memory: m, .. }
            | State::Typing { memory: m, .. }
            | State::Confirming { memory: m, .. }
            | State::Pressing { memory: m, .. }
            | State::Starting { memory: m, .. } => m,
        }
    }

    fn memory_mut(&mut self) -> &mut Memory {
        match self {
            State::Open(m)
            | State::Holding { memory: m, .. }
            | State::Checking { memory: m, .. }
            | State::Asking { memory: m, .. }
            | State::Typing { memory: m, .. }
            | State::Confirming { memory: m, .. }
            | State::Pressing { memory: m, .. }
            | State::Starting { memory: m, .. } => m,
        }
    }

    /// When the person last typed in any terminal of this workspace, as far as the machine heard.
    pub fn last_typed(&self) -> Option<Ms> {
        self.memory().last_typed
    }

    /// Whether anything waits or is in flight.
    pub fn busy(&self) -> bool {
        !matches!(self, State::Open(_))
    }

    /// Why the first waiting offer waits, for the list's last-output line.
    pub fn why(&self) -> Option<&str> {
        match self {
            State::Holding { why: Some(why), .. } => Some(&why.words),
            _ => None,
        }
    }

    /// The tickets that wait or are in flight.
    pub fn tickets(&self) -> Vec<u64> {
        match self {
            State::Open(_) => Vec::new(),
            State::Holding { offers, .. } => offers.iter().map(|o| o.ticket).collect(),
            State::Checking { flight, .. } | State::Asking { flight, .. } | State::Typing { flight, .. } | State::Confirming { flight, .. } | State::Pressing { flight, .. } => flight.group.iter().chain(&flight.rest).map(|o| o.ticket).collect(),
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

/// What is typed for an automation's message: one line of plain text. Whatever the fields of a template, a script's `send.prompt` or a forge put in it, no escape sequence, no control character (a
/// line break, a tab, Ctrl-C, an escape that would end a paste) and no invisible formatting character gets this far: [`clean`] removes them all.
pub fn typed_text(text: &str) -> String {
    clean(&flatten(text), PROMPT_MAX)
}

/// What is typed for a person's own message: the text as given (it was made plain by its caller, and may end in a space on purpose) without any control character.
fn plain_text(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// What is typed for `group`, by who asked ([`gate::Rules::trim`]).
fn message(group: &[Offer]) -> String {
    if gate::rules(group[0].origin()).trim { typed_text(&joined(group).0) } else { plain_text(&group[0].text) }
}

/// The text as a bracketed paste: what a program that asked for mode 2004 takes as pasted, not typed (a line break in it is not Enter). The text has no escape in it.
fn bracketed(text: &str) -> Vec<u8> {
    [b"\x1b[200~".as_slice(), text.as_bytes(), b"\x1b[201~"].concat()
}

/// Why the report alone settles it for `origin`, with no look at the screen: an automation waits for any report that does not put the agent at its input line; a person's send is refused at once
/// only where the report says something asks them ([`gate::needs_screen`]), and a report that only is not there, or is working, is weighed with the screen.
fn final_report(origin: Origin, report: &Option<Why>) -> Option<Why> {
    match origin {
        Origin::Automation => report.clone(),
        Origin::Explicit => report.clone().filter(|why| !gate::needs_screen(why.cause)),
    }
}

/// The message is not typed and waits again, or asks the person (`origin`'s [`gate::Rules::asks`]). `paste`: the program has bracketed paste on, as the last look saw it.
fn refused(memory: Memory, flight: Flight, why: Why, paste: bool, now: Ms) -> (State, Vec<Effect>) {
    if gate::rules(flight.origin()).asks { ask(memory, flight, why, paste) } else { hold_again(memory, flight, why, now, true) }
}

/// The person's send is not typed: they are asked what to do ([`gate::options`]).
fn ask(memory: Memory, flight: Flight, why: Why, paste: bool) -> (State, Vec<Effect>) {
    let options = gate::options(flight.origin(), why.cause);
    let effects = vec![Effect::Refused { ticket: flight.group[0].ticket, why: why.clone(), options }];
    (State::Asking { memory, flight, why, paste }, effects)
}

/// The message waits again: what was on its way (and what waited behind it) is back in the queue with `why`. `retry`: nothing is read again before [`SCREEN_RETRY`].
fn hold_again(memory: Memory, flight: Flight, why: Why, now: Ms, retry: bool) -> (State, Vec<Effect>) {
    let mut memory = memory;
    let mut offers = flight.group;
    offers.extend(flight.rest);
    let mut effects: Vec<Effect> = offers.iter().map(|o| Effect::Waiting { ticket: o.ticket, why: why.clone() }).collect();
    if retry {
        memory.retry_at = Some(now + SCREEN_RETRY);
        effects.push(Effect::Wake(now + SCREEN_RETRY));
    }
    (State::Holding { memory, offers, why: Some(why) }, effects)
}

/// What is left once a send is over: nothing, or the offers that waited behind it, looked at at once when they are a person's and after the minute when they are an automation's.
fn closed(memory: Memory, flight: Flight, now: Ms) -> (State, Vec<Effect>) {
    let minute = gate::rules(flight.group[0].origin()).minute;
    if flight.rest.is_empty() {
        (State::Open(memory), Vec::new())
    } else if minute {
        (State::Holding { memory, offers: flight.rest, why: Some(Why::new(Cause::Gap, "told less than a minute ago")) }, vec![Effect::Wake(now + MIN_GAP)])
    } else {
        (State::Holding { memory, offers: flight.rest, why: None }, vec![Effect::Wake(now)])
    }
}

/// The message is handed over (`summary`, and `pressed`: Enter was pressed): the minute starts (an automation's: a person's own send is not held to it), and what waited behind it waits for it.
fn done(memory: Memory, flight: Flight, now: Ms, summary: &str, pressed: bool) -> (State, Vec<Effect>) {
    let mut memory = memory;
    if gate::rules(flight.group[0].origin()).minute {
        memory.told = Some(now);
    }
    let mut effects: Vec<Effect> = flight.group.iter().map(|o| Effect::Accepted { ticket: o.ticket, summary: summary.to_owned(), pressed }).collect();
    let (next, more) = closed(memory, flight, now);
    effects.extend(more);
    (next, effects)
}

/// The text goes into the terminal: the one place anything is typed, after the evidence said so (or the person said "anyway" where [`gate::options`] allows it).
fn typing(memory: Memory, flight: Flight, text: String, paste: bool) -> (State, Vec<Effect>) {
    let enter = flight.group.iter().all(|o| o.enter);
    let bytes = if paste { bracketed(&text) } else { text.clone().into_bytes() };
    let effects = vec![Effect::Type { terminal: flight.target.terminal.clone(), bytes, text: text.clone(), tickets: flight.group.iter().map(|o| o.ticket).collect() }];
    (State::Typing { memory, flight, typed: Typed { text, enter, pasted: paste } }, effects)
}

/// The message was empty once it was made plain text: it is passed over.
fn skipped_empty(memory: Memory, flight: Flight) -> (State, Vec<Effect>) {
    let effects = flight.group.iter().map(|o| Effect::Skipped { ticket: o.ticket, why: "the message was empty once it was made plain text".to_owned() }).collect();
    if flight.rest.is_empty() { (State::Open(memory), effects) } else { (State::Holding { memory, offers: flight.rest, why: None }, effects) }
}

/// The group is looked at: its terminal's screen is asked for.
fn checking(memory: Memory, flight: Flight, now: Ms) -> (State, Vec<Effect>) {
    let effects = vec![Effect::Read { terminal: flight.target.terminal.clone() }];
    (State::Checking { memory, flight, step: Step::Reading { since: now } }, effects)
}

/// Decides what can go now: offers that can be handed over leave as effects, the rest wait. `memory` is the workspace's; `previous` what the first of them waited for; `now` the time; `view` what the host sees.
fn settle(memory: Memory, offers: Vec<Offer>, previous: Option<Why>, now: Ms, view: &View) -> (State, Vec<Effect>) {
    if let Some(until) = memory.retry_at.filter(|t| now < *t) {
        // A typing, a start or a look at a screen failed a moment ago: nothing is tried again before its time.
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
                effects.push(Effect::Accepted { ticket: offer.ticket, summary: "Notified".to_owned(), pressed: false });
            }
            _ if in_flight.is_some() => pending.push(offer),
            Dest::Fresh { program } => {
                if let Some(cap) = view.fresh_cap.filter(|cap| view.fresh_open >= *cap) {
                    effects.push(Effect::Skipped { ticket: offer.ticket, why: format!("{} agents started by automations are still open in this workspace (the limit is {cap}): close one, or raise the limit in Settings", view.fresh_open) });
                } else if memory.told.is_some_and(|t| now - t < MIN_GAP) {
                    first_why.get_or_insert_with(|| Why::new(Cause::Gap, "told less than a minute ago"));
                    hold(&mut wake, memory.told.map(|t| t + MIN_GAP));
                    waiting.push(offer);
                } else {
                    effects.push(Effect::Spawn { ticket: offer.ticket, program: program.clone(), first: offer.enter.then(|| flatten(&offer.text)) });
                    in_flight = Some(State::Starting { memory: memory.clone(), offer: offer.clone(), address: String::new(), since: now, rest: Vec::new() });
                    // The rest of the queue waits behind it.
                }
            }
            Dest::Explicit { terminal } => {
                // A person's own send: no minute, never joined with another, and a refusal asks them instead of waiting.
                let terminal = terminal.clone();
                let Some(reach) = view.agents.iter().find(|r| r.address == terminal) else {
                    effects.push(Effect::Skipped { ticket: offer.ticket, why: format!("the terminal {terminal} is gone") });
                    continue;
                };
                let flight = Flight { target: Target { terminal: terminal.clone(), name: reach.name.clone(), report: reach.blocked.clone() }, group: vec![offer], rest: Vec::new() };
                let quiet = memory.typed.get(&terminal).is_some_and(|t| now - *t < QUIET_FOR).then(|| Why::new(Cause::Quiet, "you typed in the agent's terminal a moment ago"));
                match quiet.or_else(|| final_report(Origin::Explicit, &flight.target.report)) {
                    Some(why) => {
                        let (next, more) = ask(memory.clone(), flight, why, false);
                        effects.extend(more);
                        in_flight = Some(next);
                    }
                    None => {
                        effects.push(Effect::Read { terminal });
                        in_flight = Some(State::Checking { memory: memory.clone(), flight, step: Step::Reading { since: now } });
                    }
                }
            }
            Dest::Agent { preferred, strict } => {
                let find = |a: &String| view.agents.iter().find(|r| &r.address == a).map(|r| (r.address.clone(), r.name.clone(), r.blocked.clone()));
                let own = || view.default.as_ref().and_then(find);
                let terminal = match preferred {
                    Some(p) => find(p).or_else(|| if *strict { None } else { own() }),
                    None => own(),
                };
                let Some((address, name, blocked)) = terminal else {
                    first_why.get_or_insert_with(|| match preferred {
                        Some(p) if *strict => Why::new(Cause::Away, format!("the agent terminal {p} is not running")),
                        _ => Why::new(Cause::Away, "no agent terminal in this workspace"),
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
                    first_why.get_or_insert_with(|| Why::new(Cause::Gap, "told less than a minute ago"));
                    hold(&mut wake, memory.told.map(|t| t + MIN_GAP));
                    waiting.push(offer);
                    continue;
                }
                if memory.typed.get(&address).is_some_and(|t| now - *t < QUIET_FOR) {
                    first_why.get_or_insert_with(|| Why::new(Cause::Quiet, "you typed in the agent's terminal a moment ago"));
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
                effects.push(Effect::Read { terminal: address.clone() });
                in_flight = Some(State::Checking { memory: memory.clone(), flight: Flight { target: Target { terminal: address, name, report: None }, group, rest: Vec::new() }, step: Step::Reading { since: now } });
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
        Some(State::Checking { memory: m, mut flight, step }) => {
            flight.rest = rest;
            (State::Checking { memory: m, flight, step }, effects)
        }
        Some(State::Asking { memory: m, mut flight, why, paste }) => {
            flight.rest = rest;
            (State::Asking { memory: m, flight, why, paste }, effects)
        }
        Some(State::Starting { memory: m, offer, address, since, .. }) => (State::Starting { memory: m, offer, address, since, rest }, effects),
        _ if rest.is_empty() => {
            memory.typed.retain(|_, t| now - *t < QUIET_FOR * 6);
            (State::Open(memory), effects)
        }
        _ => (State::Holding { memory, offers: rest, why: Some(first_why.unwrap_or_else(|| Why::new(Cause::Retry, "waiting"))) }, effects),
    }
}

/// An offer arrives: it waits behind what is in flight, or for its moment.
fn offered(state: &mut State, offer: Offer) {
    match state {
        State::Open(memory) => *state = State::Holding { memory: std::mem::take(memory), offers: vec![offer], why: None },
        // Not looked at again until the host looks: it knows the terminals.
        State::Holding { offers, .. } => offers.push(offer),
        State::Checking { flight, .. } | State::Asking { flight, .. } | State::Typing { flight, .. } | State::Confirming { flight, .. } | State::Pressing { flight, .. } => flight.rest.push(offer),
        State::Starting { rest, .. } => rest.push(offer),
    }
}

/// An automation took `ticket` back (or the person cancelled their send).
fn withdrawn(state: &mut State, ticket: u64) {
    let taken = std::mem::take(state);
    *state = match taken {
        State::Open(m) => State::Open(m),
        State::Holding { memory, mut offers, why } => {
            offers.retain(|o| o.ticket != ticket);
            if offers.is_empty() { State::Open(memory) } else { State::Holding { memory, offers, why } }
        }
        State::Checking { memory, mut flight, step } => {
            flight.group.retain(|o| o.ticket != ticket);
            flight.rest.retain(|o| o.ticket != ticket);
            if flight.group.is_empty() {
                // Nothing is left of what was being looked at: the look that is in flight is answered into nothing.
                if flight.rest.is_empty() { State::Open(memory) } else { State::Holding { memory, offers: flight.rest, why: None } }
            } else {
                State::Checking { memory, flight, step }
            }
        }
        State::Asking { memory, mut flight, why, paste } => {
            flight.group.retain(|o| o.ticket != ticket);
            flight.rest.retain(|o| o.ticket != ticket);
            if flight.group.is_empty() {
                if flight.rest.is_empty() { State::Open(memory) } else { State::Holding { memory, offers: flight.rest, why: None } }
            } else {
                State::Asking { memory, flight, why, paste }
            }
        }
        State::Typing { memory, mut flight, typed } => {
            flight.rest.retain(|o| o.ticket != ticket);
            State::Typing { memory, flight, typed }
        }
        State::Confirming { memory, mut flight, typed, since } => {
            flight.rest.retain(|o| o.ticket != ticket);
            State::Confirming { memory, flight, typed, since }
        }
        State::Pressing { memory, mut flight, typed } => {
            flight.rest.retain(|o| o.ticket != ticket);
            State::Pressing { memory, flight, typed }
        }
        State::Starting { memory, offer, address, since, mut rest } => {
            rest.retain(|o| o.ticket != ticket);
            if ticket == offer.ticket && !address.is_empty() {
                // Its automation was paused or deleted while the agent came up: the text is not typed into it.
                if rest.is_empty() { State::Open(memory) } else { State::Holding { memory, offers: rest, why: None } }
            } else {
                State::Starting { memory, offer, address, since, rest }
            }
        }
    };
}

/// The person typed in `terminal`: remembered; a message about to be typed there goes back to waiting (a person's own send asks instead), and one already typed there is not sent.
fn person_typed(state: &mut State, terminal: String, now: Ms) -> Vec<Effect> {
    {
        let memory = state.memory_mut();
        memory.typed.insert(terminal.clone(), now);
        memory.last_typed = Some(now);
    }
    let taken = std::mem::take(state);
    let (next, effects) = match taken {
        State::Checking { memory, flight, .. } if flight.target.terminal == terminal => {
            let why = Why::new(Cause::Quiet, "you typed in the agent's terminal a moment ago");
            if gate::rules(flight.origin()).asks { ask(memory, flight, why, false) } else { hold_again(memory, flight, why, now, false) }
        }
        State::Confirming { memory, flight, .. } if flight.target.terminal == terminal => done(memory, flight, now, "Typed, not sent: you typed in the terminal meanwhile", false),
        other => (other, Vec::new()),
    };
    *state = next;
    effects
}

/// A look at the screen came back while the message was being looked at. `first`: what the first look showed, when this is the second.
fn looked(memory: Memory, flight: Flight, first: Option<Screen>, now: Ms, result: Result<Screen, String>) -> (State, Vec<Effect>) {
    let who = flight.target.name.clone();
    let screen = match result {
        Ok(screen) => screen,
        Err(why) => return refused(memory, flight, Why::new(Cause::Retry, format!("could not read {who}'s screen: {why}")), false, now),
    };
    let pass = match gate::judge(flight.origin(), flight.target.report.clone(), &screen, &who) {
        Ok(pass) => pass,
        Err(why) => return refused(memory, flight, why, screen.paste, now),
    };
    match first {
        // An agent that is working has a screen that moves: a person's message to it is typed after this one look.
        None if pass == Pass::AtRest => {
            let until = now + SETTLE;
            return (State::Checking { memory, flight, step: Step::Settling { first: screen, until } }, vec![Effect::Wake(until)]);
        }
        Some(first) if first != screen => return refused(memory, flight, Why::new(Cause::Changing, format!("{who}'s screen is still changing")), screen.paste, now),
        _ => {}
    }
    let text = message(&flight.group);
    if text.is_empty() {
        return skipped_empty(memory, flight);
    }
    typing(memory, flight, text, screen.paste)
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
        Event::PersonTyped { terminal, now } => person_typed(state, terminal, now),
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

/// What a state does with a look, an answer or an urge (the events that are not about the queue or the person).
fn advance(state: State, event: Event) -> (State, Vec<Effect>) {
    match (state, event) {
        // The moment is the host's to find: it looks at the terminals (it was asked to by the driver) and the offers are settled on that look.
        (State::Holding { memory, offers, why }, Event::Look { now, view }) => settle(memory, offers, why, now, &view),
        (State::Checking { memory, mut flight, step }, Event::Look { now, view }) => match step {
            Step::Reading { since } | Step::Rereading { since, .. } if now - since >= READ_WITHIN => {
                let why = Why::new(Cause::Retry, format!("could not read {}'s screen: it did not answer", flight.target.name));
                refused(memory, flight, why, false, now)
            }
            Step::Settling { first, until } if now >= until => {
                // The second look: the agent must still be at its input line by its report, then the screen is read again.
                match view.agents.iter().find(|r| r.address == flight.target.terminal) {
                    None => {
                        let why = Why::new(Cause::Away, format!("the agent terminal {} is not running", flight.target.terminal));
                        refused(memory, flight, why, false, now)
                    }
                    Some(reach) => {
                        flight.target.report = reach.blocked.clone();
                        match final_report(flight.origin(), &flight.target.report) {
                            Some(why) => refused(memory, flight, why, false, now),
                            None => {
                                let effects = vec![Effect::Read { terminal: flight.target.terminal.clone() }];
                                (State::Checking { memory, flight, step: Step::Rereading { first, since: now } }, effects)
                            }
                        }
                    }
                }
            }
            step => (State::Checking { memory, flight, step }, Vec::new()),
        },
        (State::Starting { memory, offer, address, since, rest }, Event::Look { now, view }) => {
            if !address.is_empty() && view.ready.contains(&address) {
                // The agent is up: its message is looked at like any other (and goes in without Enter: this is the "wait for me" start).
                let name = view.agents.iter().find(|r| r.address == address).map_or_else(|| "the agent".to_owned(), |r| r.name.clone());
                checking(memory, Flight { target: Target { terminal: address, name, report: None }, group: vec![offer], rest }, now)
            } else if !address.is_empty() && now - since >= READY_AFTER {
                // It never came up: the run is given up on (it pauses with this reason and keeps its event), and what waited behind it goes on.
                let why = format!("{} did not report itself as an agent within {} seconds of starting in {address}", match &offer.dest {
                    Dest::Fresh { program } => program.as_str(),
                    _ => "the agent",
                }, READY_AFTER / 1000);
                let effects = vec![Effect::GaveUp { ticket: offer.ticket, why }];
                if rest.is_empty() { (State::Open(memory), effects) } else { (State::Holding { memory, offers: rest, why: None }, effects) }
            } else {
                (State::Starting { memory, offer, address, since, rest }, Vec::new())
            }
        }
        (State::Checking { memory, flight, step: Step::Reading { .. } }, Event::Screen { now, terminal, result }) if terminal == flight.target.terminal => looked(memory, flight, None, now, result),
        (State::Checking { memory, flight, step: Step::Rereading { first, .. } }, Event::Screen { now, terminal, result }) if terminal == flight.target.terminal => looked(memory, flight, Some(first), now, result),
        (State::Confirming { memory, flight, typed, .. }, Event::Screen { now, terminal, result }) if terminal == flight.target.terminal => {
            let who = flight.target.name.clone();
            match result {
                Err(why) => done(memory, flight, now, &format!("Typed, not sent: could not confirm ({why})"), false),
                Ok(screen) => match screen::landed(&screen, &typed.text, typed.pasted) {
                    Landed::Yes => {
                        let effects = vec![Effect::Press { terminal: flight.target.terminal.clone(), tickets: flight.group.iter().map(|o| o.ticket).collect() }];
                        (State::Pressing { memory, flight, typed }, effects)
                    }
                    Landed::No => done(memory, flight, now, "Typed, not sent: could not confirm that the text is on the input line", false),
                    Landed::Refused(r) => done(memory, flight, now, &format!("Typed, not sent: {}", r.words(&who)), false),
                },
            }
        }
        (State::Confirming { memory, flight, since, .. }, Event::Look { now, .. }) if now - since >= READ_WITHIN => done(memory, flight, now, "Typed, not sent: could not confirm (its screen did not answer)", false),
        (State::Typing { memory, flight, typed }, Event::Sent { now, result }) => match result {
            Ok(()) if typed.enter => {
                let effects = vec![Effect::Read { terminal: flight.target.terminal.clone() }];
                (State::Confirming { memory, flight, typed, since: now }, effects)
            }
            Ok(()) => done(memory, flight, now, "Typed, waiting for you", false),
            Err(reason) => {
                let why = Why::new(Cause::Retry, format!("could not type: {reason}"));
                let effects: Vec<Effect> = flight.group.iter().map(|o| Effect::Waiting { ticket: o.ticket, why: why.clone() }).collect();
                let mut offers = flight.group;
                offers.extend(flight.rest);
                let mut memory = memory;
                memory.retry_at = Some(now + RETRY_AFTER);
                (State::Holding { memory, offers, why: Some(why) }, [effects, vec![Effect::Wake(now + RETRY_AFTER)]].concat())
            }
        },
        (State::Pressing { memory, flight, .. }, Event::Sent { now, result }) => match result {
            Ok(()) => done(memory, flight, now, "Typed and sent", true),
            Err(reason) => done(memory, flight, now, &format!("Typed, not sent: could not press Enter ({reason})"), false),
        },
        (State::Starting { memory, offer, address, rest, .. }, Event::Started { now, result }) if address.is_empty() => match result {
            Ok(started) if offer.enter => {
                // Started with the prompt as its first message: handed over.
                let mut memory = memory;
                memory.told = Some(now);
                let mut effects = vec![Effect::Accepted { ticket: offer.ticket, summary: summary_of(&offer), pressed: true }];
                if rest.is_empty() {
                    let _ = started;
                    (State::Open(memory), effects)
                } else {
                    effects.push(Effect::Wake(now + MIN_GAP));
                    (State::Holding { memory, offers: rest, why: Some(Why::new(Cause::Gap, "told less than a minute ago")) }, effects)
                }
            }
            Ok(started) => {
                let mut memory = memory;
                memory.told = Some(now);
                (State::Starting { memory, offer, address: started, since: now, rest }, vec![Effect::Wake(now + READY_AFTER)])
            }
            Err(reason) => {
                let why = Why::new(Cause::Retry, format!("could not start {}: {reason}", match &offer.dest {
                    Dest::Fresh { program } => program.as_str(),
                    _ => "an agent",
                }));
                let effects = vec![Effect::Waiting { ticket: offer.ticket, why: why.clone() }, Effect::Wake(now + RETRY_AFTER)];
                let mut offers = vec![offer];
                offers.extend(rest);
                let mut memory = memory;
                memory.retry_at = Some(now + RETRY_AFTER);
                (State::Holding { memory, offers, why: Some(why) }, effects)
            }
        },
        // The person's answer to what a refused send asked: what the cause offers ([`gate::options`]) is all that is accepted.
        (State::Asking { memory, flight, why, paste }, Event::Answer { now, ticket, answer }) if flight.group.iter().any(|o| o.ticket == ticket) => {
            let options = gate::options(flight.origin(), why.cause);
            match answer {
                Answer::Copy if options.copy => {
                    let text = flight.group[0].text.clone();
                    let (next, mut effects) = closed(memory, flight, now);
                    effects.insert(0, Effect::Copy { ticket, text });
                    (next, effects)
                }
                Answer::Anyway if options.anyway => {
                    let text = message(&flight.group);
                    if text.is_empty() {
                        return skipped_empty(memory, flight);
                    }
                    typing(memory, flight, text, paste)
                }
                Answer::Cancel => {
                    let (next, mut effects) = closed(memory, flight, now);
                    effects.insert(0, Effect::Cancelled { ticket });
                    (next, effects)
                }
                // An answer the dialog never offers: nothing happens, and the question stays.
                Answer::Copy | Answer::Anyway => (State::Asking { memory, flight, why, paste }, Vec::new()),
            }
        }
        (State::Holding { mut memory, offers, why }, Event::Hurry) => {
            // The person asked for it: the minute between messages and the wait after a failure or a screen that said no do not hold it any more (what they typed a moment ago still does,
            // and the screen is read again: nothing the person asks for gets past what it shows).
            memory.told = None;
            memory.retry_at = None;
            (State::Holding { memory, offers, why }, Vec::new())
        }
        (other, _) => (other, Vec::new()),
    }
}

fn summary_of(offer: &Offer) -> String {
    match &offer.dest {
        Dest::Agent { .. } | Dest::Explicit { .. } => if offer.enter { "Typed and sent" } else { "Typed, waiting for you" }.to_owned(),
        Dest::Fresh { program } => format!("Started {program}"),
        Dest::Notify { .. } => "Notified".to_owned(),
    }
}
