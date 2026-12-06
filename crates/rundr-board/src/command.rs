//! What crosses the socket: a `Command` in, a `Reply` or a `Refusal` out, and the views a reply and a snapshot are made of.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::actor::Actor;
use crate::event::{Id, Ms};
use crate::machine::TaskState;

/// A write. The claim's token comes from the caller (the transport makes 128 random bits): the crate has no random source. Leases are in milliseconds, 30 s to 1 h, 15 min when left out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    Post {
        channel: String,
        text: String,
        #[serde(default)]
        labels: BTreeMap<String, String>,
        #[serde(default)]
        client_id: Option<String>,
    },
    Reply {
        id: Id,
        text: String,
        #[serde(default)]
        client_id: Option<String>,
    },
    /// Set and remove labels on a message; `expect` holds the write on the labels' present values (`null`: none), else `label_conflict`.
    Label {
        id: Id,
        #[serde(default)]
        set: BTreeMap<String, String>,
        #[serde(default)]
        remove: Vec<String>,
        #[serde(default)]
        expect: BTreeMap<String, Option<String>>,
    },
    /// A new thread, as a task owned by the caller; `assign` is the id of the agent it is kept for (`local:user:wes+fixer`).
    TaskCreate {
        channel: String,
        text: String,
        #[serde(default)]
        labels: BTreeMap<String, String>,
        #[serde(default)]
        needs: Vec<Id>,
        #[serde(default)]
        assign: Option<String>,
        #[serde(default)]
        client_id: Option<String>,
    },
    /// A thread that is there, as a task.
    TaskOf {
        id: Id,
        #[serde(default)]
        needs: Vec<Id>,
        #[serde(default)]
        assign: Option<String>,
    },
    Claim {
        id: Id,
        #[serde(default)]
        lease_ms: Option<Ms>,
        token: String,
    },
    /// The oldest ready task in `channel` (a channel, or `prefix/` for everything under it) that has every label and whose text may instruct the caller (`offer::instructs`): one the caller made, one whose
    /// owner `from` names by its whole id, or one a person let through when `from` names that person; of those, one assigned to the caller first, and never one assigned to another.
    ClaimReady {
        channel: String,
        #[serde(default)]
        labels: BTreeMap<String, String>,
        #[serde(default)]
        from: Vec<String>,
        #[serde(default)]
        lease_ms: Option<Ms>,
        token: String,
    },
    Renew {
        id: Id,
        epoch: u64,
        token: String,
        #[serde(default)]
        lease_ms: Option<Ms>,
    },
    Release {
        id: Id,
        epoch: u64,
        token: String,
    },
    Complete {
        id: Id,
        epoch: u64,
        token: String,
        #[serde(default)]
        result: Option<String>,
    },
    Fail {
        id: Id,
        epoch: u64,
        token: String,
        reason: String,
    },
    /// A claimed task is held through its claim (`epoch` and `token`); an unclaimed one by its owner.
    Block {
        id: Id,
        reason: String,
        #[serde(default)]
        kind: Option<String>,
        #[serde(default)]
        epoch: Option<u64>,
        #[serde(default)]
        token: Option<String>,
    },
    Unblock {
        id: Id,
    },
    Reopen {
        id: Id,
    },
    /// To the agent with this actor id (`local:user:wes+fixer`), or `null` for the pool.
    Assign {
        id: Id,
        #[serde(default)]
        to: Option<String>,
    },
    /// What the task waits for now, in place of what it waited for.
    Needs {
        id: Id,
        needs: Vec<Id>,
    },
    Cancel {
        id: Id,
        reason: String,
    },
    /// Let a task an agent made through, so other agents may claim it with `--from <the person>`: its owner's person, as themselves (`task_not_owned` for anyone else, a profile included). Said twice, it changes nothing.
    Approve {
        id: Id,
    },
    /// The engine's: the holder's terminal is still working, so the lease runs from now. Fenced by the epoch, no token; any actor but an engine gets `task_not_owned`.
    Extend {
        id: Id,
        epoch: u64,
        #[serde(default)]
        lease_ms: Option<Ms>,
    },
    /// The engine's: the holder's terminal is gone, so the claim is over at once, written as an expiry with `reason`. Fenced by the epoch, no token.
    End {
        id: Id,
        epoch: u64,
        reason: String,
    },
}

/// A claim, answered once: the only time its token is seen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    pub epoch: u64,
    pub token: String,
    pub until: Ms,
}

/// What a task write did, as the CLI's line says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Created,
    Released,
    Completed,
    Failed,
    Blocked,
    Unblocked,
    Reopened,
    Approved,
    Assigned,
    Unassigned,
    Canceled,
    /// `needs` set what the task waits for.
    Set,
    /// The engine gave the claim a lease from now.
    Extended,
    /// The engine ended the claim.
    Ended,
    /// The write found the task as it asked for: nothing was written.
    Unchanged,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
pub enum Reply {
    /// A post, a reply or a label write: the message as it is now.
    Message { message: Message },
    Task { task: TaskRow, outcome: Outcome },
    /// A claim, or a renewal (which echoes the caller's own token): `lease_ms` is what the board gave.
    Claim { task: TaskRow, claim: Claim, lease_ms: Ms },
}

/// A refusal: nothing changed. `code` is one of the names below, `words` one plain sentence that says the way out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    pub code: String,
    pub words: String,
}

/// The refusals' names (Vercel Board's). `not_a_task`, `already_a_task`, `task_waiting` and `task_blocked` are theirs too.
pub const CODES: &[&str] = &[
    "task_claimed",
    "claim_lost",
    "claim_not_held",
    "task_finished",
    "task_not_owned",
    "task_assigned",
    "invalid_needs",
    "reserved_label",
    "label_conflict",
    "message_not_found",
    "nothing_ready",
    "duplicate_id",
    "invalid_request",
    "not_a_task",
    "already_a_task",
    "task_waiting",
    "task_blocked",
];

impl Refusal {
    pub fn new(code: &str, words: impl Into<String>) -> Refusal {
        debug_assert!(CODES.contains(&code), "{code} is not a refusal's name");
        Refusal { code: code.to_owned(), words: words.into() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: Id,
    pub channel: String,
    /// The root of the thread the message is in (its own id for a root).
    pub thread: Id,
    pub by: Actor,
    pub text: String,
    /// Its labels; a task's root also has the board's `board.task`.
    pub labels: BTreeMap<String, String>,
    pub at: Ms,
    pub version: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    pub kind: Option<String>,
    pub reason: String,
}

/// One task, as a list reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRow {
    pub id: Id,
    #[serde(default)]
    pub channel: String,
    /// The first line of the root's text.
    #[serde(default)]
    pub title: String,
    pub state: TaskState,
    pub owner: Actor,
    #[serde(default)]
    pub assigned: Option<Actor>,
    /// Who holds the claim, while one is live.
    #[serde(default)]
    pub holder: Option<Actor>,
    /// When the live claim's lease ends.
    #[serde(default)]
    pub until: Option<Ms>,
    #[serde(default)]
    pub needs: Vec<Id>,
    /// What it needs that has not completed.
    #[serde(default)]
    pub waiting_on: Vec<Id>,
    #[serde(default)]
    pub hold: Option<Hold>,
    /// The result of a completed task, the reason of a failed or canceled one.
    #[serde(default)]
    pub outcome: Option<String>,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    #[serde(default)]
    pub created_at: Ms,
    #[serde(default)]
    pub changed_at: Ms,
    /// When the live claim was made, while the task is claimed: its renewals and every other change leave it. None for a task that is not claimed, and in a snapshot that did not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed_at: Option<Ms>,
    #[serde(default)]
    pub last_post_at: Ms,
    #[serde(default)]
    pub replies: u32,
    /// How many claims the task has had: a claim file of a lower epoch is of a claim that is over.
    #[serde(default)]
    pub epoch: u64,
    /// An agent made it a task or wrote its text, nobody let it through, and it is not kept for the agent that made it a task: it waits for the person (`rundr board tasks approve <id>`), and no
    /// agent's `claim --ready` offers it.
    #[serde(default)]
    pub proposed: bool,
    /// Who wrote its text, when that is not its owner (a task made of someone else's message). None for an older snapshot, which says nothing of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_by: Option<Actor>,
}

/// What a window reads from a file: every task, oldest first, as of `at`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub cursor: String,
    #[serde(default)]
    pub at: Ms,
    #[serde(default)]
    pub tasks: Vec<TaskRow>,
    /// How many tasks finished more than 30 days before `at` the list leaves out (the log keeps them).
    #[serde(default)]
    pub omitted: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    pub root: Message,
    /// Oldest first.
    pub replies: Vec<Message>,
    pub task: Option<TaskRow>,
}
