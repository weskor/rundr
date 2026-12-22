//! What a question or a text for an agent is about and where it goes, the model of "Ask the agent" and "Send notes to the agent" (the rules of what is typed, when and how are
//! `deliver`'s; the window's side, which knows the terminals, is `app/src/requests/ask.rs`): the lines a question is about ([`About`]), the terminals of a space that run an agent
//! ([`Agent`]) and which of them a text goes to ([`Choice`], [`choose`]), the text that waits while the person picks one ([`Pending`]) and what of asking is on screen ([`Ask`]).

use rundr_explain::model::Sha;

/// Which side of the diff a range's numbers are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    New,
    Old,
}

impl Side {
    pub(crate) fn words(self) -> &'static str {
        match self {
            Side::New => "new",
            Side::Old => "old",
        }
    }
}

/// What a question is about: lines `start` to `end` of `path` as numbered on `side`, in what the view shows (`source`: "all changes",
/// "commit 1a2b3c4" or "uncommitted").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    pub path: String,
    pub start: u32,
    pub end: u32,
    pub side: Side,
    pub source: String,
}

impl About {
    /// Where the question is, as a send record keeps it.
    pub fn place_of(&self) -> crate::sendrec::Place {
        crate::sendrec::Place { path: self.path.clone(), side: if self.side == Side::Old { crate::sendrec::Side::Old } else { crate::sendrec::Side::New }, start: self.start, end: self.end, note: None }
    }

    /// `path:12-14`, or `path:12` for one line.
    pub fn place(&self) -> String {
        place_text(&self.path, Some((self.start, self.end)))
    }

    /// `[rundr] path:12-14 (new side, all changes)`: the reference the agent opens the lines by.
    pub fn reference(&self) -> String {
        format!("[rundr] {} ({} side, {})", place_text(&crate::text::clean(&self.path, 100), Some((self.start, self.end))), self.side.words(), crate::text::clean(&self.source, 60))
    }

    /// What is typed (or copied) for `question`: `[rundr] path:12-14 (new side, all changes): why?`, one line of plain text cut at
    /// [`crate::text::MESSAGE_MAX`]. With no question it ends in `: ` for the person to go on from.
    pub fn message(&self, question: &str) -> String {
        question_text(&self.reference(), question)
    }
}

/// A terminal of a space that runs an agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    /// The slot the terminal is typed through (its pane's key).
    pub key: String,
    pub address: String,
    /// The program's name ("Claude Code") and its shipped icon.
    pub name: String,
    pub icon: Option<String>,
    pub tint: bool,
    /// The tab it is in, and what that tab is called.
    pub tab: String,
    pub tab_title: String,
    /// The person said "Always use this agent for this workspace": its core record carries the label `rundr.main=1`.
    pub main: bool,
    /// The agent is working and the engine that holds the person's queue runs: a send goes "when it's idle" unless the person says now (see [`Payload::now`]).
    pub queueable: bool,
}

/// What the agents of a space make of a question.
#[derive(Debug, PartialEq, Eq)]
pub enum Choice {
    /// Exactly one terminal, or the one the person chose for good.
    One(Agent),
    /// Several: the person says which, the most recently focused first.
    Many(Vec<Agent>),
    /// The space runs no agent.
    None,
}

/// Which of `agents` (most recently focused first) the question goes to.
/// herdr-core sends to any terminal, shown or not: all of them count. One the person made the workspace's own ([`Agent::main`]) is the one, without asking.
pub fn choose(mut agents: Vec<Agent>) -> Choice {
    if let Some(at) = agents.iter().position(|a| a.main) {
        return Choice::One(agents.remove(at));
    }
    match agents.len() {
        0 => Choice::None,
        1 => Choice::One(agents.remove(0)),
        _ => Choice::Many(agents),
    }
}

/// The one of `agents` a text goes to where no one is asked: the workspace's own, else the most recently focused.
pub fn first(agents: Vec<Agent>) -> Option<Agent> {
    match choose(agents) {
        Choice::None => None,
        Choice::One(agent) => Some(agent),
        Choice::Many(agents) => agents.into_iter().next(),
    }
}

/// What a text waits for while the person picks the terminal it goes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub text: String,
    /// The question was not empty: where the setting says so, Enter follows.
    pub question: bool,
    pub agents: Vec<Agent>,
    /// The agent the keys are on.
    pub active: usize,
    /// What the text is made of, for what is done once it is sent: the notes to stamp, and the send record to start.
    pub payload: Payload,
    /// "Always use this agent for this workspace" is ticked: the agent picked gets the core label `rundr.main=1`, and later sends go there without asking.
    pub always: bool,
}

impl Pending {
    /// `j` or `k`: the next or the previous agent; the list stops at its ends.
    pub fn toggle_always(&mut self) {
        self.always = !self.always;
    }

    pub fn moved(&mut self, down: bool) {
        self.active = if down { (self.active + 1).min(self.agents.len().saturating_sub(1)) } else { self.active.saturating_sub(1) };
    }
}

/// The prompt's input.
pub const ASK_INPUT: &str = "change-ask-input";
/// The key of agent `n` in the list of agents to ask.
pub fn agent_key(n: usize) -> String {
    format!("ask-agent-{n}")
}

/// The list of agents the keys move in.
pub const PICKER: &str = "ask-agents";

/// What of asking is on screen: the prompt for lines, or the choice of agent for a text that is ready.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Prompt(About),
    Pick(Pending),
}

/// What a text for an agent is made of, for what is done once it went: the notes to stamp (`told`), and what the send is about (`seed`: where in the change, and the diff's ids), from which the send's
/// record is made ([`crate::sendrec`]). Both empty for a text that is neither a note nor about lines (Rewind's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Payload {
    pub told: Vec<Told>,
    pub seed: Option<crate::sendrec::Seed>,
    /// The person chose "Send now" for an agent that is working: it is typed now, not queued.
    pub now: bool,
}

impl Payload {
    /// A question about lines.
    pub fn asked(seed: crate::sendrec::Seed) -> Payload {
        Payload { told: Vec::new(), seed: Some(seed), now: false }
    }

    /// Where the message came from, for the queue's list ("note on src/a.rs:12", "question about src/a.rs:12-14").
    pub fn origin(&self) -> crate::held::Origin {
        use crate::held::Origin;
        let Some(seed) = &self.seed else { return Origin::Message };
        let place = match seed.places.as_slice() {
            [] => return Origin::Message,
            [one] => place_text(&one.path, Some((one.start, one.end))),
            [first, rest @ ..] => format!("{} and {} more", place_text(&first.path, Some((first.start, first.end))), rest.len()),
        };
        match seed.kind {
            crate::sendrec::Kind::Ask => Origin::Ask { place },
            crate::sendrec::Kind::Notes => Origin::Note { place },
        }
    }
}

/// The agent a send goes to when it is working and the engine would hold the message for it: the buttons then say "Send when it's idle" and "Send now".
pub fn queueing(agents: Vec<Agent>) -> Option<Agent> {
    match choose(agents) {
        Choice::One(agent) if agent.queueable => Some(agent),
        _ => None,
    }
}

/// The primary button's words for a send that goes "when it's idle", and the secondary's.
pub const WHEN_IDLE: &str = "Send when it\u{2019}s idle";
pub const SEND_NOW: &str = "Send now";

/// A note to stamp once it was typed: its id, and the commit whose session holds it (none: the shown view's own).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub id: String,
    pub commit: Option<Sha>,
}

/// What is typed (or copied) for `question` of the step `reference` names: `[rundr] step 3 "<title>" (<path>:<lines>): <question>`, one line of plain
/// text, cut at the feature's [`crate::text::MESSAGE_MAX`]. With no question it ends in `: ` for the person to go on from.
pub fn question_text(reference: &str, question: &str) -> String {
    let question = crate::text::clean(question, 160);
    if question.is_empty() {
        return format!("{}: ", crate::text::clean(reference, crate::text::MESSAGE_MAX - 2));
    }
    crate::text::clean(&format!("{reference}: {question}"), crate::text::MESSAGE_MAX)
}

/// `path:12-18`, `path:12` or the path alone.
pub fn place_text(path: &str, lines: Option<(u32, u32)>) -> String {
    match lines {
        Some((a, b)) if a != b => format!("{path}:{a}-{b}"),
        Some((a, _)) => format!("{path}:{a}"),
        None => path.to_owned(),
    }
}
