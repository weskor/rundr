//! The board's log: one line of JSON each, in the order they happened. Everything read is a fold of it. An event's id is its position in the log (the first is 1), written in decimal and
//! opaque to everyone else; a task's id is its root message's.
//!
//! The task events are theirs (Vercel Board's `task.*`), less what only a server needs. A claim's token is in no event: `token_hash` is its SHA-256. A type this build does not know reads as `Unknown`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::actor::Actor;

pub type Id = String;
/// Wall-clock milliseconds, as the engine's.
pub type Ms = i64;

/// What a client's `id` (idempotency key) landed with: the same key with another `digest` is `duplicate_id`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Client {
    pub id: String,
    pub digest: String,
}

pub const MESSAGE_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Event {
    /// A root (`thread` none) or a reply in the thread of a root.
    #[serde(rename = "message")]
    Message {
        at: Ms,
        channel: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thread: Option<Id>,
        by: Actor,
        text: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        labels: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client: Option<Client>,
        version: u32,
    },
    #[serde(rename = "labels.changed")]
    Labels {
        at: Ms,
        id: Id,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        set: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        remove: Vec<String>,
        by: Actor,
    },
    /// The thread at `id` is a task; `by` owns it.
    #[serde(rename = "task.created")]
    TaskCreated {
        at: Ms,
        id: Id,
        #[serde(default)]
        needs: Vec<Id>,
        #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
        assigned: Option<Actor>,
        by: Actor,
    },
    #[serde(rename = "task.assigned")]
    TaskAssigned {
        at: Ms,
        id: Id,
        #[serde(rename = "for")]
        assigned: Option<Actor>,
        by: Actor,
    },
    /// A person let a task an agent made through: other agents may claim it with `--from <the person>`. A fact of the task, not a state; an older build reads it as `Unknown`.
    #[serde(rename = "task.approved")]
    TaskApproved { at: Ms, id: Id, by: Actor },
    #[serde(rename = "task.needs_changed")]
    TaskNeedsChanged { at: Ms, id: Id, needs: Vec<Id>, by: Actor },
    /// Every prerequisite has completed.
    #[serde(rename = "task.ready")]
    TaskReady { at: Ms, id: Id },
    #[serde(rename = "task.claimed")]
    TaskClaimed {
        at: Ms,
        id: Id,
        epoch: u64,
        until: Ms,
        token_hash: String,
        by: Actor,
        /// The request id the claim was asked with (the command line's, kept through its retries): a claim asked again is found by it, in any engine's life.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
    #[serde(rename = "task.renewed")]
    TaskRenewed { at: Ms, id: Id, epoch: u64, until: Ms, by: Actor },
    #[serde(rename = "task.released")]
    TaskReleased { at: Ms, id: Id, epoch: u64, by: Actor },
    /// The lease ran out; written by the next write or `tick` that saw it.
    /// The claim is over: its lease ran out, or the engine knows the holder's terminal is gone (`reason` says so).
    #[serde(rename = "task.expired")]
    TaskExpired {
        at: Ms,
        id: Id,
        epoch: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    #[serde(rename = "task.completed")]
    TaskCompleted {
        at: Ms,
        id: Id,
        epoch: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<String>,
        by: Actor,
    },
    #[serde(rename = "task.failed")]
    TaskFailed { at: Ms, id: Id, epoch: u64, reason: String, by: Actor },
    #[serde(rename = "task.blocked")]
    TaskBlocked {
        at: Ms,
        id: Id,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
        reason: String,
        by: Actor,
    },
    #[serde(rename = "task.unblocked")]
    TaskUnblocked { at: Ms, id: Id, by: Actor },
    #[serde(rename = "task.canceled")]
    TaskCanceled { at: Ms, id: Id, reason: String, by: Actor },
    #[serde(rename = "task.reopened")]
    TaskReopened { at: Ms, id: Id, by: Actor },
    /// An event of a type this build does not know (a log written by a newer one): it keeps its position, so ids stay what they were, and changes nothing.
    #[serde(other)]
    Unknown,
}

impl Event {
    pub fn at(&self) -> Ms {
        match self {
            Event::Message { at, .. }
            | Event::Labels { at, .. }
            | Event::TaskCreated { at, .. }
            | Event::TaskAssigned { at, .. }
            | Event::TaskNeedsChanged { at, .. }
            | Event::TaskReady { at, .. }
            | Event::TaskClaimed { at, .. }
            | Event::TaskRenewed { at, .. }
            | Event::TaskReleased { at, .. }
            | Event::TaskExpired { at, .. }
            | Event::TaskCompleted { at, .. }
            | Event::TaskFailed { at, .. }
            | Event::TaskBlocked { at, .. }
            | Event::TaskUnblocked { at, .. }
            | Event::TaskCanceled { at, .. }
            | Event::TaskReopened { at, .. }
            | Event::TaskApproved { at, .. } => *at,
            Event::Unknown => 0,
        }
    }

    /// The task a task event is about (a message's own id is its position, which the event does not hold).
    pub fn task(&self) -> Option<&Id> {
        match self {
            Event::Message { .. } | Event::Labels { .. } | Event::Unknown => None,
            Event::TaskCreated { id, .. }
            | Event::TaskAssigned { id, .. }
            | Event::TaskNeedsChanged { id, .. }
            | Event::TaskReady { id, .. }
            | Event::TaskClaimed { id, .. }
            | Event::TaskRenewed { id, .. }
            | Event::TaskReleased { id, .. }
            | Event::TaskExpired { id, .. }
            | Event::TaskCompleted { id, .. }
            | Event::TaskFailed { id, .. }
            | Event::TaskBlocked { id, .. }
            | Event::TaskUnblocked { id, .. }
            | Event::TaskCanceled { id, .. }
            | Event::TaskReopened { id, .. }
            | Event::TaskApproved { id, .. } => Some(id),
        }
    }
}
