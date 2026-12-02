//! Agent events, as a state machine per agent: **stopped** (working, then waiting, done or blocked), **needs_input** (blocked: it needs the person) and **idle** (waiting for N minutes,
//! told when the idle time crosses a whole minute: the automation's own `minutes` is matched against it, see [`crate::events::matches`]).
//!
//! The first look at an agent only fills in what it is doing: an agent that has been idle for two hours when rundr starts raises no `idle`. The words are the agent tracker's
//! (`app/src/agents.rs`): `working`, `blocked`, `done`, `idle`.

use serde_json::json;

use crate::model::{Event as Auto, Ms};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Not looked at yet.
    Unseen,
    Working,
    /// Waiting for the person: idle or done, since `since`; `minutes` whole minutes of it already told.
    Waiting { since: Ms, minutes: u64 },
    /// Blocked: needs the person, since `since`.
    Blocked { since: Ms },
}

/// What a look at an agent saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub address: String,
    pub name: String,
    /// `working`, `blocked`, `done` or `idle`.
    pub status: String,
    /// When the agent's status last changed (the tracker's stamp).
    pub since: Ms,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Look { now: Ms, seen: Seen },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Emit(Auto),
}

fn emit(name: &str, id_at: Ms, now: Ms, s: &Seen, extra: serde_json::Value) -> Effect {
    let mut data = json!({ "address": s.address, "name": s.name, "status": s.status });
    if let (Some(map), Some(more)) = (data.as_object_mut(), extra.as_object()) {
        map.extend(more.clone());
    }
    Effect::Emit(Auto { id: format!("agent/{name}/{}/{id_at}", s.address), server: "agent".into(), event: name.into(), time: now, data })
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let Event::Look { now, seen } = event;
    let waiting = matches!(seen.status.as_str(), "idle" | "done");
    let blocked = seen.status == "blocked";
    let working = seen.status == "working";
    if !(waiting || blocked || working) {
        return Vec::new();
    }
    let minutes = |since: Ms| (now - since).max(0) as u64 / 60_000;
    let (next, effects) = match (&*state, working, blocked) {
        (State::Unseen, true, _) => (State::Working, Vec::new()),
        (State::Unseen, _, true) => (State::Blocked { since: seen.since }, Vec::new()),
        (State::Unseen, _, _) => (State::Waiting { since: seen.since, minutes: minutes(seen.since) }, Vec::new()),
        (State::Working, true, _) => return Vec::new(),
        (State::Working, _, true) => (State::Blocked { since: seen.since }, vec![emit("stopped", seen.since, now, &seen, json!({})), emit("needs_input", seen.since, now, &seen, json!({}))]),
        (State::Working, _, _) => (State::Waiting { since: seen.since, minutes: minutes(seen.since) }, vec![emit("stopped", seen.since, now, &seen, json!({}))]),
        (State::Waiting { .. } | State::Blocked { .. }, true, _) => (State::Working, Vec::new()),
        (State::Blocked { .. }, _, true) => return Vec::new(),
        (State::Blocked { .. }, _, _) => (State::Waiting { since: seen.since, minutes: minutes(seen.since) }, Vec::new()),
        (State::Waiting { .. }, _, true) => (State::Blocked { since: seen.since }, vec![emit("needs_input", seen.since, now, &seen, json!({}))]),
        (State::Waiting { since, minutes: told }, _, _) => {
            let n = minutes(*since);
            if n > *told {
                (State::Waiting { since: *since, minutes: n }, vec![emit("idle", *since, now, &seen, json!({ "minutes": n, "previous": told }))])
            } else {
                return Vec::new();
            }
        }
    };
    *state = next;
    effects
}
