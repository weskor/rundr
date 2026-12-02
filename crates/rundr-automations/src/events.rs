//! rundr's own sources, presented as OpenCode presents an MCP server's events: a **server** with named events, each with the arguments it takes and the shape of its
//! payload (`data`). `rundr automation events [server]` lists them, as OpenCode's `watch_mcp_event` without an event name lists what a server offers. The shape leaves room
//! for real MCP event servers later; no MCP client is built.
//!
//! * `forge`: `checks.failed`, `checks.passed`, `checks.finished`, `comment.created`, `review.changed` (`state`: `approved` or `changes_requested`), `conflicts`, `request.ended`;
//! * `agent`: `stopped`, `needs_input`, `idle` (`minutes`);
//! * `git`: `target.moved`, `behind` (`by`), `tree.dirty`, `tree.clean`.
//!
//! `event: "*"` (**rundr**) takes every event of a server: what the old "Tell the agent" switch did for the forge's.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::model::{Event, Ms, Trigger};

pub const SERVERS: [&str; 3] = ["forge", "agent", "git"];

/// One kind of event a server offers.
pub struct EventType {
    pub server: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// `(name, what it is, required)`.
    pub args: &'static [(&'static str, &'static str, bool)],
}

pub const CATALOGUE: &[EventType] = &[
    EventType { server: "forge", name: "checks.failed", description: "Checks of the workspace's merge request started failing (the jobs that were not failing before).", args: &[] },
    EventType { server: "forge", name: "checks.passed", description: "Every check passed: none failing, none running, at least one passed.", args: &[] },
    EventType { server: "forge", name: "checks.finished", description: "The checks that were still running when one failed have all finished, after a failure that was told.", args: &[] },
    EventType { server: "forge", name: "comment.created", description: "Someone else commented on the request (the account's own comments are left out).", args: &[] },
    EventType { server: "forge", name: "review.changed", description: "Someone else reviewed: approved, asked for changes, or reviewed without either.", args: &[("state", "approved, changes_requested or commented: only reviews in this state", false)] },
    EventType { server: "forge", name: "conflicts", description: "The branch started to conflict with its target.", args: &[] },
    EventType { server: "forge", name: "request.ended", description: "The request was merged or closed.", args: &[] },
    EventType { server: "agent", name: "stopped", description: "An agent of the workspace stopped working (working to waiting, done or blocked).", args: &[] },
    EventType { server: "agent", name: "needs_input", description: "An agent of the workspace is blocked and needs the person.", args: &[] },
    EventType { server: "agent", name: "idle", description: "An agent of the workspace has been idle for N minutes.", args: &[("minutes", "how many minutes of idleness", true)] },
    EventType { server: "git", name: "target.moved", description: "New commits on the branch the workspace's branch merges into (the request's target, else the default branch).", args: &[] },
    EventType { server: "git", name: "behind", description: "The branch fell behind its target by N commits (told once, when it crosses N).", args: &[("by", "how many commits behind", true)] },
    EventType { server: "git", name: "tree.dirty", description: "The working tree has uncommitted changes (tracked files; untracked files do not count, as in the sidebar).", args: &[] },
    EventType { server: "git", name: "tree.clean", description: "The working tree became clean.", args: &[] },
];

/// The payload (`data`) of an event: field names and what they hold. Every text in it is the forge's or the user's and untrusted.
pub fn payload_schema(server: &str, name: &str) -> Value {
    let request = json!({ "request": "the request's reference, `!565` or `#12`", "number": "integer", "title": "string", "branch": "string", "target": "string, the branch it merges into", "head": "string, the head commit", "forge": "gitlab or github" });
    let mut fields = match (server, name) {
        ("forge", _) => request,
        ("agent", _) => json!({ "address": "the agent terminal's address", "name": "the agent's program", "status": "idle, done or blocked" }),
        _ => json!({ "target": "the target branch, `origin/main`", "head": "the workspace's head commit" }),
    };
    let extra: &[(&str, &str)] = match (server, name) {
        ("forge", "checks.failed") => &[("jobs", "[{ name, stage, url? }]"), ("job", "the first failing job's name"), ("stage", "its stage (GitLab) or workflow (GitHub)"), ("count", "integer")],
        ("forge", "checks.passed") => &[("count", "integer, checks that passed")],
        ("forge", "checks.finished") => &[("passed", "integer"), ("failing", "[{ name, stage, url? }]")],
        ("forge", "comment.created") => &[("logins", "[string]"), ("login", "the first commenter"), ("count", "integer"), ("comments", "[{ id, login, file?, line?, thread?, body? }]: `body` only for logins on the allowlist")],
        ("forge", "review.changed") => &[("login", "the reviewer"), ("state", "approved, changes_requested or commented")],
        ("forge", "request.ended") => &[("merged", "boolean")],
        ("agent", "idle") => &[("minutes", "whole minutes idle"), ("previous", "the minutes at the last look")],
        ("agent", "stopped") => &[("worked", "seconds it was working, when known")],
        ("git", "target.moved") => &[("from", "the target's old commit"), ("to", "its new commit"), ("commits", "how many commits it moved by, when known")],
        ("git", "behind") => &[("behind", "commits behind"), ("previous", "commits behind at the last look")],
        ("git", "tree.dirty") => &[("files", "how many tracked files differ")],
        _ => &[],
    };
    if let Some(map) = fields.as_object_mut() {
        for (k, v) in extra {
            map.insert((*k).to_owned(), Value::String((*v).to_owned()));
        }
    }
    fields
}

/// What `rundr automation events [server]` prints: the servers, or one server's events with their arguments and payloads.
pub fn discover(server: Option<&str>) -> Result<Value, String> {
    match server {
        None => Ok(json!({ "servers": SERVERS.iter().map(|s| json!({ "server": s, "events": CATALOGUE.iter().filter(|e| e.server == *s).map(|e| e.name).collect::<Vec<_>>() })).collect::<Vec<_>>() })),
        Some(s) if SERVERS.contains(&s) => Ok(json!({
            "server": s,
            "events": CATALOGUE.iter().filter(|e| e.server == s).map(|e| json!({
                "event": e.name,
                "description": e.description,
                "args": e.args.iter().map(|(n, d, r)| json!({ "name": n, "description": d, "required": r })).collect::<Vec<_>>(),
                "payloadSchema": payload_schema(e.server, e.name),
            })).collect::<Vec<_>>(),
        })),
        Some(s) => Err(format!("rundr has no event source {s:?}; its servers are {}", SERVERS.join(", "))),
    }
}

/// The kinds a trigger's `event` names: one, `*` (every kind of the server) or **rundr**'s list of several kinds of one server separated by commas (`checks.failed,conflicts`), which the
/// Automations page writes when more than one kind is ticked.
pub fn kinds(event: &str) -> Vec<&str> {
    event.split(',').map(str::trim).filter(|k| !k.is_empty()).collect()
}

/// Whether `server`/`event` is something a trigger may name, with its `args`: what OpenCode's `AutomationEvent.check` does ("fails unless the server offers this event with these arguments").
/// `event` may be a list of kinds (see [`kinds`]): each must be offered, an argument must belong to at least one of them, and every argument a listed kind needs must be there.
pub fn check(server: &str, event: &str, args: Option<&BTreeMap<String, Value>>) -> Result<(), String> {
    if !SERVERS.contains(&server) {
        return Err(format!("rundr has no event source {server:?}; its servers are {}", SERVERS.join(", ")));
    }
    let offered: Vec<&EventType> = CATALOGUE.iter().filter(|e| e.server == server).collect();
    let empty = BTreeMap::new();
    let args = args.unwrap_or(&empty);
    let names = kinds(event);
    if names.is_empty() {
        return Err(format!("{server}: name at least one event; it offers {}", offered.iter().map(|e| e.name).collect::<Vec<_>>().join(", ")));
    }
    if names.contains(&"*") {
        if names.len() > 1 {
            return Err("event \"*\" is every event: it cannot be listed with others".into());
        }
        return if args.is_empty() { Ok(()) } else { Err("event \"*\" takes no arguments".into()) };
    }
    let mut listed: Vec<&EventType> = Vec::new();
    for name in &names {
        let Some(kind) = offered.iter().find(|e| e.name == *name) else {
            return Err(format!("{server} offers no event {name:?}; it offers {}", offered.iter().map(|e| e.name).collect::<Vec<_>>().join(", ")));
        };
        if listed.iter().any(|k| k.name == kind.name) {
            return Err(format!("{server} {name}: listed twice"));
        }
        listed.push(kind);
    }
    for key in args.keys() {
        if !listed.iter().any(|k| k.args.iter().any(|(n, _, _)| n == key)) {
            return Err(format!("{server} {event} takes no argument {key:?}"));
        }
    }
    for kind in &listed {
        for (name, _, required) in kind.args {
            if *required && !args.contains_key(*name) {
                return Err(format!("{server} {} needs the argument {name:?}", kind.name));
            }
        }
    }
    for kind in &listed {
        match (server, kind.name) {
            ("agent", "idle") | ("git", "behind") => {
                let key = if kind.name == "idle" { "minutes" } else { "by" };
                if !args.get(key).and_then(Value::as_u64).is_some_and(|n| n > 0 && n <= 100_000) {
                    return Err(format!("{server} {}: {key} must be a positive whole number", kind.name));
                }
            }
            ("forge", "review.changed") => {
                if let Some(state) = args.get("state")
                    && !matches!(state.as_str(), Some("approved" | "changes_requested" | "commented"))
                {
                    return Err("forge review.changed: state is approved, changes_requested or commented".into());
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Whether `event` is what `trigger` waits for. Not an event trigger: never.
pub fn matches(trigger: &Trigger, event: &Event) -> bool {
    let Trigger::Event { server, event: name, args } = trigger else { return false };
    let names = kinds(name);
    let every = names.contains(&"*");
    if *server != event.server || (!every && !names.contains(&event.event.as_str())) {
        return false;
    }
    let number = |key: &str| event.data.get(key).and_then(Value::as_u64);
    let arg = |key: &str| args.as_ref().and_then(|a| a.get(key));
    match (event.server.as_str(), event.event.as_str()) {
        ("forge", "review.changed") => match arg("state").and_then(Value::as_str) {
            Some(want) => event.data.get("state").and_then(Value::as_str) == Some(want),
            None => true,
        },
        // Told when the idle time crosses the minutes asked for, not at each minute after.
        ("agent", "idle") if !every => match (arg("minutes").and_then(Value::as_u64), number("minutes")) {
            (Some(want), Some(now)) => now >= want && number("previous").is_none_or(|p| p < want),
            _ => false,
        },
        ("git", "behind") if !every => match (arg("by").and_then(Value::as_u64), number("behind")) {
            (Some(want), Some(now)) => now >= want && number("previous").is_none_or(|p| p < want),
            _ => false,
        },
        _ => true,
    }
}

/// A sample event of one kind, for the Test panel and "Run now": fixed values, plainly an example (the request `!12`, the login `alice`), the shape of the kind's [`payload_schema`].
/// `args` are the trigger's, so a sample of `agent idle` for 5 minutes is five minutes idle. `None`: no such kind.
pub fn sample(server: &str, name: &str, args: Option<&BTreeMap<String, Value>>, now: Ms) -> Option<Event> {
    CATALOGUE.iter().find(|e| e.server == server && e.name == name)?;
    let arg = |key: &str, fallback: u64| args.and_then(|a| a.get(key)).and_then(Value::as_u64).unwrap_or(fallback);
    let request = json!({ "request": "!12", "number": 12, "title": "Add retries to the uploader", "branch": "feature/retries", "target": "origin/main", "head": "a1b2c3d4e5f6", "forge": "gitlab", "labels": ["backend"] });
    let mut data = match server {
        "forge" => request,
        "agent" => json!({ "address": "local/3", "name": "claude", "status": "idle" }),
        _ => json!({ "target": "origin/main", "head": "a1b2c3d4e5f6" }),
    };
    let extra = match (server, name) {
        ("forge", "checks.failed") => json!({ "jobs": [{ "name": "test", "stage": "test", "url": "https://gitlab.example/acme/app/-/jobs/101" }], "job": "test", "stage": "test", "count": 1, "clause": "check failed: \"test\" (stage test)" }),
        ("forge", "checks.passed") => json!({ "count": 6, "clause": "checks passed" }),
        ("forge", "checks.finished") => json!({ "passed": 5, "failing": [{ "name": "test", "stage": "test" }], "count": 1, "clause": "checks finished" }),
        ("forge", "comment.created") => json!({ "logins": ["alice"], "login": "alice", "count": 1, "comments": [{ "id": "n1", "login": "alice" }], "clause": "new comment from alice" }),
        ("forge", "review.changed") => {
            let state = args.and_then(|a| a.get("state")).and_then(Value::as_str).unwrap_or("changes_requested");
            json!({ "login": "alice", "state": state, "clause": format!("review from alice: {state}") })
        }
        ("forge", "conflicts") => json!({ "clause": "conflicts with the target" }),
        ("forge", "request.ended") => json!({ "merged": true, "clause": "merged" }),
        ("agent", "idle") => {
            let minutes = arg("minutes", 10);
            json!({ "minutes": minutes, "previous": minutes.saturating_sub(1) })
        }
        ("agent", "stopped") => json!({ "worked": 95 }),
        ("git", "target.moved") => json!({ "from": "0a1b2c3d4e5f", "to": "a1b2c3d4e5f6", "commits": 3 }),
        ("git", "behind") => {
            let by = arg("by", 3);
            json!({ "behind": by, "previous": by.saturating_sub(1) })
        }
        ("git", "tree.dirty") => json!({ "files": 2 }),
        _ => json!({}),
    };
    if let (Some(map), Some(more)) = (data.as_object_mut(), extra.as_object()) {
        map.extend(more.clone());
    }
    Some(Event { id: format!("sample/{server}/{name}"), server: server.to_owned(), event: name.to_owned(), time: now, data })
}

/// One sample event for every kind the sources offer, in the catalogue's order.
pub fn samples(now: Ms) -> Vec<Event> {
    CATALOGUE.iter().filter_map(|e| sample(e.server, e.name, None, now)).collect()
}

/// The sample of what `trigger` waits for (for `event: "*"`, the server's first kind; for a list, the first of it): none for a timer.
pub fn sample_for(trigger: &Trigger, now: Ms) -> Option<Event> {
    let Trigger::Event { server, event, args } = trigger else { return None };
    let name = match kinds(event).first().copied() {
        Some("*") | None => CATALOGUE.iter().find(|e| e.server == server)?.name,
        Some(first) => first,
    };
    sample(server, name, args.as_ref(), now)
}
