//! The state of one task, as a machine (docs/architecture.md, "Explicit state machines"): what each fact of the log does to it. The data of a state lives in its variant (the claim, the hold,
//! how it ended); `TaskState` is the same without data, for the wire. Pure: the fold calls `step` for every task event, and what a fact needs besides the state (the epoch, the needs) it keeps itself.
//!
//! * `waiting` becomes `ready` when every task it needs has completed; `ready` is claimed, and a claim ends by release or by its lease running out (back to `ready`), by `complete` or `fail`,
//!   by a hold (`blocked`) or by `cancel`.
//! * `blocked` returns to `ready`, or to `waiting` while a task it needs has not completed. A failed task is reopened to `ready`. `completed` and `canceled` are final.
//! * A fact a task has moved on from changes nothing: the state stays and no effect is asked.

use serde::{Deserialize, Serialize};

use crate::actor::Actor;
use crate::command::Hold;
use crate::event::Ms;

/// A task's state without its data: the word the wire, a snapshot and the `board.task` label use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    Waiting,
    Ready,
    Claimed,
    Blocked,
    Completed,
    Failed,
    Canceled,
}

impl TaskState {
    /// The word of the table and of the `board.task` label.
    pub fn word(self) -> &'static str {
        match self {
            TaskState::Waiting => "waiting",
            TaskState::Ready => "ready",
            TaskState::Claimed => "claimed",
            TaskState::Blocked => "blocked",
            TaskState::Completed => "completed",
            TaskState::Failed => "failed",
            TaskState::Canceled => "canceled",
        }
    }

    /// Completed, failed or canceled: nobody works it now (a failed task can be reopened).
    pub fn is_finished(self) -> bool {
        matches!(self, TaskState::Completed | TaskState::Failed | TaskState::Canceled)
    }

    /// Waiting, ready, claimed or blocked: what `tasks` lists by default.
    pub fn is_open(self) -> bool {
        !self.is_finished()
    }
}

/// The claim a task is held by: its lease and the hash of its token, never the token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimRec {
    pub by: Actor,
    pub until: Ms,
    pub hash: String,
    /// The request id the claim was asked with, when it was asked with one.
    pub request: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Waiting,
    Ready,
    Claimed { claim: ClaimRec },
    Blocked { hold: Hold },
    /// `result`: what the claimant said it did.
    Completed { result: Option<String> },
    Failed { reason: String },
    Canceled { reason: String },
}

impl State {
    pub fn kind(&self) -> TaskState {
        match self {
            State::Waiting => TaskState::Waiting,
            State::Ready => TaskState::Ready,
            State::Claimed { .. } => TaskState::Claimed,
            State::Blocked { .. } => TaskState::Blocked,
            State::Completed { .. } => TaskState::Completed,
            State::Failed { .. } => TaskState::Failed,
            State::Canceled { .. } => TaskState::Canceled,
        }
    }

    /// The live claim, whatever the clock says: `lapsed` says whether it is over.
    pub fn claim(&self) -> Option<&ClaimRec> {
        match self {
            State::Claimed { claim } => Some(claim),
            _ => None,
        }
    }

    /// Claimed, but the lease ran out at `now`: the one place that decides it. A lapsed claim is claimable at once, a reader sees the task `ready`, and `task.expired` is written by
    /// the next write or `Board::due` that sees it.
    pub fn lapsed(&self, now: Ms) -> bool {
        self.claim().is_some_and(|c| c.until <= now)
    }

    /// The result of a completed task, the reason of a failed or canceled one.
    pub fn outcome(&self) -> Option<&str> {
        match self {
            State::Completed { result } => result.as_deref(),
            State::Failed { reason } | State::Canceled { reason } => Some(reason),
            _ => None,
        }
    }

    pub fn hold(&self) -> Option<&Hold> {
        match self {
            State::Blocked { hold } => Some(hold),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Every task it needs has completed.
    Satisfied,
    /// What it needs changed; `waits` says whether a task it needs has not completed.
    Needs { waits: bool },
    Claim { claim: ClaimRec },
    Released,
    Expired,
    Complete { result: Option<String> },
    Fail { reason: String },
    Block { hold: Hold },
    Unblock { waits: bool },
    Reopen,
    Cancel { reason: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The task left `claimed`: its claim is over.
    ClaimEnded,
    /// The task completed: what waited for it may be ready.
    DependentsMayReady,
}

fn waiting_or_ready(waits: bool) -> State {
    if waits { State::Waiting } else { State::Ready }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    use State::*;
    let (to, mut effects) = match (&*state, event) {
        (Waiting, Event::Satisfied) => (Ready, vec![]),
        (Waiting | Ready, Event::Needs { waits }) => (waiting_or_ready(waits), vec![]),
        (Ready, Event::Claim { claim }) => (Claimed { claim }, vec![]),
        (Claimed { .. }, Event::Released | Event::Expired) => (Ready, vec![]),
        (Claimed { .. }, Event::Complete { result }) => (Completed { result }, vec![Effect::DependentsMayReady]),
        (Claimed { .. }, Event::Fail { reason }) => (Failed { reason }, vec![]),
        (Waiting | Ready | Claimed { .. }, Event::Block { hold }) => (Blocked { hold }, vec![]),
        (Blocked { .. }, Event::Unblock { waits }) => (waiting_or_ready(waits), vec![]),
        (Failed { .. }, Event::Reopen) => (Ready, vec![]),
        (Waiting | Ready | Claimed { .. } | Blocked { .. } | Failed { .. }, Event::Cancel { reason }) => (Canceled { reason }, vec![]),
        _ => return vec![],
    };
    if matches!(state, Claimed { .. }) {
        effects.insert(0, Effect::ClaimEnded);
    }
    *state = to;
    effects
}
