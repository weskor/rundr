//! The run loop of one automation in one workspace, as one explicit state machine: a trigger (an event, or a timer's slot) **begins** a run; the host **prepares** it on a worker (the
//! confined script, or the prompt template with the context it fetches read-only); what the run wants to say is **offered** to the workspace's delivery machine ([`crate::deliver`]);
//! when delivery **accepts** it (typed, started, notified) the run is **committed**: the script's state, the run count, the cursor and the last output are saved together, and only then.
//!
//! OpenCode's rules (`packages/core/src/automation.ts`, `runAction`/`complete`), kept: a failed or undeliverable send commits neither state nor cursor; a script that fails, returns something
//! malformed or breaks a limit is a **failed run** (recorded, its event consumed, its state kept, nothing sent, never retried silently) and, as Wes asked, after [`FAILURES_PAUSE`] in a row the
//! automation **pauses** with the reason; an oversized prompt is **skipped**; a message that cannot be delivered is **never dropped**: it waits, says why, and after
//! [`UNDELIVERABLE_AFTER`] the automation pauses with the reason and keeps the event, which runs again when the person resumes it.
//!
//! Not exactly-once: the commit follows the typing, so a crash between them types the message again on the next start (see `DONE.md`).

use serde_json::Value;

use crate::deliver::Dest;
use crate::gate::Why;
use crate::model::{Action, Delivered, Event as Auto, Mode, Ms, Outcome, Target};
use crate::time::MINUTE;

/// Failed runs in a row after which the automation pauses with the reason.
pub const FAILURES_PAUSE: u32 = 3;
/// How many event ids a workspace's automation remembers having handled.
pub const HANDLED_KEPT: usize = 64;
/// A message that could not be delivered for this long pauses the automation, with the reason and the event kept.
pub const UNDELIVERABLE_AFTER: Ms = 10 * MINUTE;
/// What of a message is kept in the history, in characters.
pub const HISTORY_TEXT_MAX: usize = 2000;

/// Who started a run. Only a person may be asked a question by a script ([`crate::asking`]): an unattended run does not pop a dialog at 3 a.m.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Starter {
    /// Its trigger: a timer's slot, an event.
    #[default]
    Trigger,
    /// A person in a window (Run now, the palette's "Run: <name>").
    Person,
    /// The command line: a process that may be an agent's, not known to be a person.
    Cli,
}

/// Everything a run starts from: the automation as this workspace sees it (overrides applied) and what it remembers.
#[derive(Clone, Debug, PartialEq)]
pub struct Begin {
    pub id: String,
    pub name: String,
    /// The event (an event trigger); none for a timer's slot.
    pub event: Option<Auto>,
    /// The timer slot this run is for, and whether it is late.
    pub slot: Option<Ms>,
    pub late: bool,
    pub action: Action,
    pub mode: Mode,
    pub to: Option<Target>,
    /// The terminal that created it: the default recipient while it runs.
    pub creator: Option<String>,
    pub state: Option<Value>,
    pub runs: u64,
    pub failures: u32,
    /// For a shell action: `Ok` when the Settings switch is on and the person approved this exact command; else why not.
    pub shell: Result<(), String>,
    /// After the message went in, wait for the turn it started to end and record how ([`crate::model::Request::wait_turn`]).
    pub wait_turn: bool,
    /// A fresh agent tells the workspace's agent when it finishes ([`crate::model::Request::tell_parent`]).
    pub tell_parent: bool,
    /// Who started it: only a person may be asked a question by its script.
    pub by: Starter,
}

impl Begin {
    /// The id the cursor and the dedupe use: the event's, or the timer slot's.
    pub fn key(&self) -> String {
        match (&self.event, self.slot) {
            (Some(e), _) => e.id.clone(),
            (None, Some(slot)) => format!("slot/{slot}"),
            (None, None) => format!("run/{}", self.runs + 1),
        }
    }

    fn outcome(&self) -> Outcome {
        if self.late { Outcome::Late } else { Outcome::Fired }
    }
}

/// What a script (or a template) wants said.
#[derive(Clone, Debug, PartialEq)]
pub struct Outgoing {
    pub text: String,
    /// A legacy one-liner (reference, clause), for the joining of messages.
    pub clause: Option<(String, String)>,
    /// A script's `send.to.subagent`: a fresh agent of this program.
    pub subagent: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prepared {
    pub send: Option<Outgoing>,
    pub state: Option<Value>,
    pub done: bool,
    /// The program's `console.log` lines.
    pub logs: Option<String>,
}

/// Why a prepared run did not come out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fail {
    /// The run failed (a script's error, a limit, a malformed result, or a prompt that cannot be filled from its event): `words` are shown as the last output, and nothing is sent.
    Failed { words: String },
    /// Nothing to send, on purpose (an oversized prompt): the event is passed.
    Skip { words: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub state: Option<Value>,
    pub done: bool,
    pub logs: Option<String>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    /// On a worker: the script runs, or the prompt is rendered with its context.
    Preparing { begin: Begin, ticket: u64 },
    /// The script is waiting for a person's answer (`ui.pick`, `ui.input`); the worker is blocked in it, and the run's wall time stops.
    Asking { begin: Begin, ticket: u64, title: String },
    /// Offered to delivery; `why` is the last thing it said about the wait.
    Delivering { begin: Begin, ticket: u64, plan: Plan, since: Ms, why: Option<Why> },
    /// The shell command runs.
    Shelling { begin: Begin, ticket: u64 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Begin { begin: Box<Begin>, ticket: u64, now: Ms },
    Prepared { ticket: u64, now: Ms, result: Result<Prepared, Fail> },
    /// The script asked a person (the question is `title`) and waits.
    Asked { ticket: u64, title: String },
    /// The question was answered, cancelled or gave up: the script runs on.
    Answered { ticket: u64 },
    /// Delivery handed the message over: sent (what the core said then: `delivered`), started, or held for the person (`held`).
    Accepted { ticket: u64, now: Ms, summary: String, delivered: Option<Delivered>, held: bool },
    /// Delivery says why the message waits.
    Waiting { ticket: u64, why: Why },
    Shelled { ticket: u64, now: Ms, exit: Option<i32>, output: String },
    /// Time passes.
    Tick { now: Ms },
    /// The automation was paused or deleted, or its workspace left: whatever is in flight is let go.
    Cancel,
    /// Delivery passed the message over (a fresh agent over the limit: nothing to take back), or the person did (`withdraw`: delivery is told to let go of it): the run ends as **skipped**
    /// with the reason, its event consumed, and nothing is saved but that.
    Skipped { ticket: u64, why: String, withdraw: bool },
}

/// What a run keeps once its action was accepted.
#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub key: String,
    pub state: Option<Value>,
    pub done: bool,
    pub outcome: Outcome,
    pub output: String,
    pub sent: Option<String>,
    pub exit: Option<i32>,
    /// What the core said when the message went in, and whether it was held for the person instead (nothing was sent).
    pub delivered: Option<Delivered>,
    pub held: bool,
}

/// A run that ended without a commit: failed or skipped, its event consumed.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub key: String,
    pub outcome: Outcome,
    pub output: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Prepare { ticket: u64, begin: Box<Begin> },
    /// Offer a message to the workspace's delivery.
    Offer { ticket: u64, text: String, clause: Option<(String, String)>, enter: bool, dest: Dest, wait_turn: bool },
    /// Take it back.
    Withdraw { ticket: u64 },
    RunShell { ticket: u64, command: String },
    /// Save the run: state, count, cursor and last output, together.
    Commit(Commit),
    /// Record a failed or skipped run: the event is consumed, the state and count are not touched. `failed` counts towards the pause.
    Record { record: Record, failed: bool },
    /// Pause with this reason. `keep`: the event stays, to run again on resume.
    Pause { reason: String, keep: bool },
    /// What the list shows as the last output while the run waits; empty: nothing to say now.
    Note(String),
}

/// Where a run's message goes: the fresh agent a script names, else the automation's own target, else the creating terminal (or the workspace's agent).
pub fn dest_of(begin: &Begin, subagent: Option<&String>) -> Dest {
    if let Some(program) = subagent {
        return Dest::Fresh { program: program.clone(), tell_parent: begin.tell_parent };
    }
    match &begin.to {
        Some(Target::Session { session }) => Dest::Agent { preferred: Some(session.clone()), strict: true },
        Some(Target::Subagent { subagent }) => Dest::Fresh { program: subagent.clone(), tell_parent: begin.tell_parent },
        Some(Target::Notify { .. }) => Dest::Notify { title: begin.name.clone(), bad: false },
        None => Dest::Agent { preferred: begin.creator.clone(), strict: false },
    }
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let taken = std::mem::replace(state, State::Idle);
    let (next, effects) = match (taken, event) {
        (State::Idle, Event::Begin { begin, ticket, .. }) => match &begin.action {
            Action::Shell { command } => match begin.shell.clone() {
                Ok(()) => {
                    let command = command.clone();
                    (State::Shelling { begin: *begin, ticket }, vec![Effect::RunShell { ticket, command }])
                }
                Err(reason) => {
                    let record = Record { key: begin.key(), outcome: Outcome::Disabled, output: reason };
                    (State::Idle, vec![Effect::Record { record, failed: false }])
                }
            },
            _ => (State::Preparing { begin: (*begin).clone(), ticket }, vec![Effect::Prepare { ticket, begin }]),
        },
        (State::Preparing { begin, ticket }, Event::Asked { ticket: t, title }) if t == ticket => {
            let note = format!("Waiting for your answer: {title}");
            (State::Asking { begin, ticket, title }, vec![Effect::Note(note)])
        }
        (State::Asking { begin, ticket, .. }, Event::Answered { ticket: t }) if t == ticket => (State::Preparing { begin, ticket }, vec![Effect::Note(String::new())]),
        (State::Preparing { begin, ticket } | State::Asking { begin, ticket, .. }, Event::Prepared { ticket: t, now, result }) if t == ticket => match result {
            Err(Fail::Skip { words }) => (State::Idle, vec![Effect::Record { record: Record { key: begin.key(), outcome: Outcome::Skipped, output: words }, failed: false }]),
            Err(Fail::Failed { words }) => {
                let mut effects = vec![Effect::Record { record: Record { key: begin.key(), outcome: Outcome::Failed, output: words.clone() }, failed: true }];
                if begin.failures + 1 >= FAILURES_PAUSE {
                    effects.push(Effect::Pause { reason: format!("paused after {FAILURES_PAUSE} failed runs in a row: {}", first_line(&words)), keep: false });
                }
                (State::Idle, effects)
            }
            Ok(prepared) => match prepared.send {
                None => {
                    let output = prepared.logs.clone().map(|l| format!("nothing sent\n{l}")).unwrap_or_else(|| "nothing sent".to_owned());
                    let commit = Commit { key: begin.key(), state: prepared.state, done: prepared.done, outcome: begin.outcome(), output, sent: None, exit: None, delivered: None, held: false };
                    (State::Idle, vec![Effect::Commit(commit)])
                }
                Some(out) => {
                    let dest = dest_of(&begin, out.subagent.as_ref());
                    let enter = begin.mode == Mode::Send && !matches!(dest, Dest::Notify { .. });
                    let plan = Plan { state: prepared.state, done: prepared.done, logs: prepared.logs, text: out.text.clone() };
                    let effects = vec![Effect::Offer { ticket, text: out.text, clause: out.clause, enter, dest, wait_turn: begin.wait_turn }];
                    (State::Delivering { begin, ticket, plan, since: now, why: None }, effects)
                }
            },
        },
        (State::Delivering { begin, ticket, plan, .. }, Event::Accepted { ticket: t, summary, delivered, held, .. }) if t == ticket => {
            let output = match &plan.logs {
                Some(l) => crate::script::bounded(&format!("{summary}\n{l}")),
                None => summary,
            };
            let commit = Commit { key: begin.key(), state: plan.state, done: plan.done, outcome: begin.outcome(), output, sent: Some(plan.text), exit: None, delivered, held };
            (State::Idle, vec![Effect::Commit(commit)])
        }
        (State::Delivering { begin, ticket, plan, since, why }, Event::Waiting { ticket: t, why: now_why }) if t == ticket => {
            let effects = if why.as_ref() == Some(&now_why) { Vec::new() } else { vec![Effect::Note(format!("Waiting: {}", now_why.words))] };
            (State::Delivering { begin, ticket, plan, since, why: Some(now_why) }, effects)
        }
        (State::Delivering { begin, ticket, plan, since, why }, Event::Tick { now }) => {
            if now - since >= UNDELIVERABLE_AFTER {
                let reason = format!("could not be delivered for {} minutes: {}", UNDELIVERABLE_AFTER / MINUTE, why.as_ref().map_or("nothing took it", |w| w.words.as_str()));
                (State::Idle, vec![Effect::Withdraw { ticket }, Effect::Pause { reason, keep: true }])
            } else {
                (State::Delivering { begin, ticket, plan, since, why }, Vec::new())
            }
        }
        (State::Delivering { ticket, .. }, Event::Cancel) => (State::Idle, vec![Effect::Withdraw { ticket }]),
        (State::Delivering { begin, ticket, .. }, Event::Skipped { ticket: t, why, withdraw }) if t == ticket => {
            let mut effects = Vec::new();
            if withdraw {
                effects.push(Effect::Withdraw { ticket });
            }
            effects.push(Effect::Record { record: Record { key: begin.key(), outcome: Outcome::Skipped, output: why }, failed: false });
            (State::Idle, effects)
        }
        (State::Shelling { begin, ticket }, Event::Shelled { ticket: t, exit, output, .. }) if t == ticket => {
            let ok = exit == Some(0);
            let text = format!("Exit code: {}\n{output}", exit.map_or("unknown".to_owned(), |c| c.to_string()));
            let commit = Commit { key: begin.key(), state: None, done: false, outcome: if ok { begin.outcome() } else { Outcome::Failed }, output: crate::script::bounded(&text), sent: None, exit, delivered: None, held: false };
            (State::Idle, vec![Effect::Commit(commit)])
        }
        (_, Event::Cancel) => (State::Idle, Vec::new()),
        (other, _) => (other, Vec::new()),
    };
    *state = next;
    effects
}

impl State {
    pub fn is_idle(&self) -> bool {
        matches!(self, State::Idle)
    }

    /// The ticket of the run in flight.
    pub fn ticket(&self) -> Option<u64> {
        match self {
            State::Idle => None,
            State::Preparing { ticket, .. } | State::Asking { ticket, .. } | State::Delivering { ticket, .. } | State::Shelling { ticket, .. } => Some(*ticket),
        }
    }

    /// The event the run in flight is for, kept when it is paused with the reason.
    pub fn begin(&self) -> Option<&Begin> {
        match self {
            State::Idle => None,
            State::Preparing { begin, .. } | State::Asking { begin, .. } | State::Delivering { begin, .. } | State::Shelling { begin, .. } => Some(begin),
        }
    }
}
