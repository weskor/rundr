//! Git events, as a state machine per workspace, computed from the freshness data the app already polls (the folder look, `FolderInfo`, and the target read the Changes view's chip does):
//! **target.moved** (new commits on the branch this one merges into), **behind** (the branch is behind its target by some commits: told with the count and the count before, so
//! "by N" is told once, when it crosses N), **tree.dirty** and **tree.clean** (tracked files changed or not).
//!
//! The first look only fills in. A look with another target (the request now aims elsewhere, the default branch was renamed) starts over silently: it is not a move.

use serde_json::json;

use crate::model::{Event as Auto, Ms};

/// What the app knows of a workspace's repository now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    pub head: String,
    pub branch: String,
    /// The branch this one merges into (`origin/main`) and its commit; none where git could not say.
    pub target: Option<String>,
    pub target_sha: Option<String>,
    /// How many commits the target has that HEAD lacks.
    pub behind: Option<u32>,
    /// How many tracked files differ from HEAD (the sidebar's status does not look for untracked ones).
    pub dirty: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Unseen,
    Seen { target: Option<String>, target_sha: Option<String>, behind: Option<u32>, dirty: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Look { now: Ms, facts: Facts },
    /// The workspace is gone or its repository cannot be read: what was known is forgotten.
    Forget,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Emit(Auto),
}

fn emit(name: &str, id: String, now: Ms, data: serde_json::Value) -> Effect {
    Effect::Emit(Auto { id: format!("git/{name}/{id}"), server: "git".into(), event: name.into(), time: now, data })
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (now, facts) = match event {
        Event::Forget => {
            *state = State::Unseen;
            return Vec::new();
        }
        Event::Look { now, facts } => (now, facts),
    };
    let seen = State::Seen { target: facts.target.clone(), target_sha: facts.target_sha.clone(), behind: facts.behind, dirty: facts.dirty > 0 };
    let before = std::mem::replace(state, seen);
    let State::Seen { target, target_sha, behind, dirty } = before else { return Vec::new() };
    let mut effects = Vec::new();
    let t = facts.target.clone().unwrap_or_default();
    if target == facts.target {
        if let (Some(from), Some(to)) = (&target_sha, &facts.target_sha)
            && from != to
        {
            effects.push(emit("target.moved", format!("{t}/{to}"), now, json!({ "target": t, "head": facts.head, "from": from, "to": to })));
        }
        if let (Some(was), Some(is)) = (behind, facts.behind)
            && was != is
        {
            let sha = facts.target_sha.clone().unwrap_or_default();
            effects.push(emit("behind", format!("{t}/{sha}/{is}"), now, json!({ "target": t, "head": facts.head, "behind": is, "previous": was })));
        }
    }
    let now_dirty = facts.dirty > 0;
    if dirty != now_dirty {
        let name = if now_dirty { "tree.dirty" } else { "tree.clean" };
        effects.push(emit(name, format!("{}/{now}", facts.head), now, json!({ "target": t, "head": facts.head, "files": facts.dirty })));
    }
    effects
}
