//! A **send record**: what a person's own send to an agent (a question about lines, notes, a note's Send) became, kept so that the note knows what the agent did with it. One record per send, in the
//! working tree's store beside its snapshots ([`crate::sendstore`]); one explicit state machine per record (the rule in `docs/architecture.md`).
//!
//! ```text
//! Queued ──Delivered──▶ Working ──Terminal(turn moved on, idle/done/error)──▶ Answered { end }
//!    │         │  └─────▶ NotStarted                    │  ▲
//! Sent ────────┘                      Terminal(blocked)─┘  └─Terminal(working again, same turn)── NeedsYou
//!   │
//!   └─Cannot─▶ Unknown      any open state ──Ended──▶ Gone      a sent one ──Again──▶ Superseded
//! ```
//!
//! **What "answered" is.** Only the core's own record of the terminal ends a turn: herdr-core's `turn` goes up each time the program's status leaves `working`, and a send's answer says the turn the
//! text went in on. A record is `Working` on the turn the core gave it, and is `Answered` when the terminal's record is on a **later turn** and says how it rests (`idle`, `done`, `error`); a terminal
//! that is blocked asks for the person (`NeedsYou`). A status word alone never answers: an agent that says `idle` on the same turn has not shown the turn ending (after [`GRACE`] of that the record is
//! `Unknown`: "rundr cannot tell"). A send the core watched and did not see start (`started` false) is `NotStarted`; one to a program that reports no status (`started` null) is `Unknown`. Nothing here reads the terminal's screen or what the agent said.
//!
//! No I/O, no clock of its own: `now` is in the events. The driver (the window, and the engine for a queued message it delivers) answers the effects.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::Ms;

/// How long a terminal may rest on the same turn as a started send before the record says it cannot tell.
pub const GRACE: Ms = 20_000;

/// How a turn ended, by the word the core's record had then.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum End {
    Idle,
    Done,
    Error,
    /// The core's record is on a later turn and no longer says how the turn ended (the window was not looking, and the agent is working again or no longer reports).
    Unknown,
}

impl End {
    pub fn word(self) -> &'static str {
        match self {
            End::Idle => "idle",
            End::Done => "done",
            End::Error => "error",
            End::Unknown => "ended",
        }
    }
}

/// Where a send is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum State {
    /// Held in the terminal's queue until the agent is at rest ([`crate::held`]); not sent.
    Queued,
    /// Handed to the core; its answer is not in.
    Sent,
    /// The core said the agent started on it, on this turn.
    Working { turn: u64, since: Ms },
    /// The turn ended and the agent is blocked: it asks for the person in its terminal.
    NeedsYou { turn: u64 },
    /// The core's turn ended: how, and when.
    Answered { end: End, at: Ms },
    /// The core did not see it start (its window passed, or the program reports nothing): rundr cannot tell.
    NotStarted,
    /// The terminal ended.
    Gone,
    /// The same notes were sent again.
    Superseded,
    /// The core cannot say (it could not be asked, or its record no longer shows the turn).
    Unknown,
}

impl State {
    /// Still going: the person may be waiting on it.
    pub fn is_open(&self) -> bool {
        matches!(self, State::Queued | State::Sent | State::Working { .. } | State::NeedsYou { .. })
    }

    /// The core's record of the terminal is what moves it on.
    pub fn follows_turn(&self) -> bool {
        matches!(self, State::Sent | State::Working { .. } | State::NeedsYou { .. })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The core answered the send: the status the text went in on, whether the agent started, and the turn.
    Delivered { status: Option<String>, started: Option<bool>, turn: u64, at: Ms },
    /// What the core's record of the terminal says now: the status word (none: it never reported), the turn it is on, and when the status last changed.
    Terminal { status: Option<String>, turn: u64, at: Ms },
    /// The terminal is gone.
    Ended,
    /// The core could not say (a window that was closed opened again and the core is not there, or does not know the terminal's turn).
    Cannot,
    /// The same notes were sent again.
    Again,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The record changed: it is written and the lists redraw.
    Changed,
    /// The turn ended: the person is told where they are not looking, and what changed since is counted.
    Answered,
    /// The agent is blocked: the person is needed in the terminal.
    NeedsYou,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (next, effects) = advance(std::mem::replace(state, State::Unknown), event);
    *state = next;
    effects
}

fn changed(state: State) -> (State, Vec<Effect>) {
    (state, vec![Effect::Changed])
}

/// What the turn's end is, from the word the core's record has on a turn later than the send's.
fn ended(status: Option<&str>, turn: u64, at: Ms) -> (State, Vec<Effect>) {
    match status {
        Some("idle") => (State::Answered { end: End::Idle, at }, vec![Effect::Changed, Effect::Answered]),
        Some("done") => (State::Answered { end: End::Done, at }, vec![Effect::Changed, Effect::Answered]),
        Some("error") => (State::Answered { end: End::Error, at }, vec![Effect::Changed, Effect::Answered]),
        Some("blocked") => (State::NeedsYou { turn }, vec![Effect::Changed, Effect::NeedsYou]),
        // `working` (another turn began), or no word: the turn ended, and how is not known.
        _ => (State::Answered { end: End::Unknown, at }, vec![Effect::Changed, Effect::Answered]),
    }
}

fn delivered(started: Option<bool>, turn: u64, at: Ms) -> (State, Vec<Effect>) {
    match started {
        Some(true) => changed(State::Working { turn, since: at }),
        // The core watched for the agent to go `working` and it did not: not started (the program may be slow, or have taken the text for something else).
        Some(false) => changed(State::NotStarted),
        // The program does not report a status at all: the core cannot say, and neither can rundr.
        None => changed(State::Unknown),
    }
}

fn advance(state: State, event: Event) -> (State, Vec<Effect>) {
    match (state, event) {
        (State::Queued | State::Sent, Event::Delivered { started, turn, at, .. }) => delivered(started, turn, at),
        (State::Working { turn, since }, Event::Terminal { status, turn: now_turn, at }) => {
            let word = status.as_deref();
            if now_turn > turn {
                ended(word, now_turn, at)
            } else if now_turn < turn {
                changed(State::Unknown)
            } else if word == Some("blocked") {
                (State::NeedsYou { turn }, vec![Effect::Changed, Effect::NeedsYou])
            } else if matches!(word, Some("idle" | "done" | "error")) && at >= since + GRACE {
                // At rest on the very turn it started, for longer than the core takes to say it started: the record does not show the turn ending.
                changed(State::Unknown)
            } else {
                (State::Working { turn, since }, Vec::new())
            }
        }
        (State::NeedsYou { turn }, Event::Terminal { status, turn: now_turn, at }) => {
            let word = status.as_deref();
            if now_turn > turn {
                ended(word, now_turn, at)
            } else if now_turn < turn {
                changed(State::Unknown)
            } else if word == Some("working") {
                changed(State::Working { turn, since: at })
            } else {
                (State::NeedsYou { turn }, Vec::new())
            }
        }
        (State::Queued | State::Sent | State::Working { .. } | State::NeedsYou { .. } | State::NotStarted | State::Unknown, Event::Ended) => changed(State::Gone),
        (State::Sent | State::Working { .. } | State::NeedsYou { .. }, Event::Cannot) => changed(State::Unknown),
        (State::Sent | State::Working { .. } | State::NeedsYou { .. } | State::NotStarted, Event::Again) => changed(State::Superseded),
        (other, _) => (other, Vec::new()),
    }
}

// ---- the record -----------------------------------------------------------------------------------------------------------------------------------

/// What was sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A question about lines (`[rundr] path:12-14 (new side, all changes): why?`).
    Ask,
    /// Review notes (one or several).
    Notes,
}

/// Which side of the diff a place's numbers are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    New,
    Old,
}

/// Where in the change a question or a note is: the numbers the diff shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Place {
    pub path: String,
    pub side: Side,
    pub start: u32,
    pub end: u32,
    /// The note, when it is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Place {
    /// `src/a.rs:12-14`, or `src/a.rs:12` for one line.
    pub fn words(&self) -> String {
        if self.start == 0 {
            self.path.clone()
        } else if self.start == self.end {
            format!("{}:{}", self.path, self.start)
        } else {
            format!("{}:{}-{}", self.path, self.start, self.end)
        }
    }
}

/// What the core answered when the text went in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Core {
    pub status: Option<String>,
    pub started: Option<bool>,
    pub turn: u64,
}

/// What a caller says a send is about, before there is a terminal or a core answer: the record is made of it ([`Record::of`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seed {
    pub kind: Kind,
    /// What the notes or the question are about, as the message says it ("all changes", "commit 1a2b3c4", "uncommitted").
    pub source: String,
    /// The ids of the change's diff when it was sent: the range's base and head (a snapshot's id, for a view of changes since one).
    pub base: String,
    pub head: String,
    pub places: Vec<Place>,
}

/// One send, as kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Record {
    pub id: String,
    /// The workspace's key ([`crate::workspace::Workspace::key`]).
    pub workspace: String,
    pub kind: Kind,
    /// What was typed (or is to be): plain text, cut at [`TEXT_MAX`].
    pub text: String,
    pub source: String,
    pub base: String,
    pub head: String,
    pub places: Vec<Place>,
    pub terminal: String,
    /// The program's name ("Claude Code"), for the words.
    pub agent: String,
    /// When it was sent, or queued.
    pub at: Ms,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<Core>,
    /// The tree just before it was sent: a snapshot ([`rundr_explain::snapshot::Kind::Send`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    pub state: State,
    /// How many files changed since the send, counted when the turn ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<u32>,
    /// Which of its places (by index) were on lines that changed since the send, counted with `changed`: the code under that note is not what it was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub touched: Vec<u32>,
    /// The person has seen the answer (looked at the note's status, or the changes since).
    #[serde(default)]
    pub seen: bool,
}

/// The longest text a record keeps.
pub const TEXT_MAX: usize = 600;

static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Record {
    /// A record of a send, in `state` ([`State::Queued`] for a message that waits, else [`State::Sent`]).
    #[allow(clippy::too_many_arguments)]
    pub fn of(seed: Seed, workspace: &str, text: &str, terminal: &str, agent: &str, at: Ms, snapshot: Option<String>, state: State) -> Record {
        let id = format!("{at:x}-{:04x}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) & 0xffff);
        Record { id, workspace: workspace.to_owned(), kind: seed.kind, text: crate::text::clean(text, TEXT_MAX), source: seed.source, base: seed.base, head: seed.head, places: seed.places, terminal: terminal.to_owned(), agent: agent.to_owned(), at, core: None, snapshot, state, changed: None, touched: Vec::new(), seen: false }
    }

    /// The notes this record carries, sorted: what "the same notes were sent again" compares.
    pub fn notes(&self) -> Vec<&str> {
        let mut notes: Vec<&str> = self.places.iter().filter_map(|p| p.note.as_deref()).collect();
        notes.sort_unstable();
        notes
    }

    /// Whether the code under note `id` is not what it was when the note was sent: the lines it was on changed since (counted when the turn ended).
    pub fn note_touched(&self, id: &str) -> bool {
        self.places.iter().enumerate().any(|(i, p)| p.note.as_deref() == Some(id) && self.touched.contains(&(i as u32)))
    }

    /// The agent has answered and the person has not looked yet.
    pub fn unseen_answer(&self) -> bool {
        matches!(self.state, State::Answered { .. } | State::NeedsYou { .. }) && !self.seen
    }

    /// Gives the record's machine `event`; what the core said is kept beside it.
    pub fn feed(&mut self, event: Event) -> Vec<Effect> {
        if let Event::Delivered { status, started, turn, .. } = &event {
            self.core = Some(Core { status: status.clone(), started: *started, turn: *turn });
        }
        let was = std::mem::discriminant(&self.state);
        let effects = step(&mut self.state, event);
        if std::mem::discriminant(&self.state) != was {
            // A new phase is news the person has not seen.
            self.seen = false;
        }
        effects
    }
}
