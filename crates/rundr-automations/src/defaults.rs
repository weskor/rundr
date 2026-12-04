//! The automations rundr ships. They are global (`scope: all`, every workspace gets its own state), all **created paused**: nothing starts acting on upgrade. Each is a plain prompt (or
//! a notification): the words are the person's to edit. None can post to a forge (no automation action can); the agent can, with its own tools, which is outside rundr.

use serde_json::json;

use crate::definition::args;
use crate::model::{Action, Definition, Mode, Ms, Scope, Source, Status, Target, Times, Trigger};

/// One default, by its stable key.
pub struct Default {
    pub key: &'static str,
    pub name: &'static str,
    pub server: &'static str,
    pub event: &'static str,
    pub args: Vec<(&'static str, serde_json::Value)>,
    pub prompt: &'static str,
    pub notify: bool,
    /// A script that asks the person (`ui.pick`, `ui.input`): the automation runs when they run it (trigger "When I run it") and sends what the script returns. Documentation by example.
    pub by_hand: Option<&'static str>,
}

pub fn all() -> Vec<Default> {
    vec![
        Default {
            key: "pipeline-failed",
            name: "Pipeline failed \u{2192} fix it",
            server: "forge",
            event: "checks.failed",
            args: vec![],
            prompt: "Request {request}: a pipeline job failed: {job} in stage {stage}. Its log tail is {log_tail}. Find the cause and fix it on this branch. rundr never merges, approves, replies or resolves for you.",
            notify: false,
            by_hand: None,
        },
        Default {
            key: "reviewer-commented",
            name: "Reviewer commented \u{2192} address it",
            server: "forge",
            event: "comment.created",
            args: vec![],
            prompt: "Request {request}: {login} commented. The thread: {thread}. Address it on this branch. What to reply on the forge is for the person to say.",
            notify: false,
            by_hand: None,
        },
        Default {
            key: "changes-requested",
            name: "Changes requested \u{2192} address the review",
            server: "forge",
            event: "review.changed",
            args: vec![("state", json!("changes_requested"))],
            prompt: "Request {request}: {login} asked for changes. Read the review in the Changes view's Overview and address it on this branch. Changed since you last stopped: {files} (see {since_source}).",
            notify: false,
            by_hand: None,
        },
        Default { key: "approved", name: "Approved \u{2192} notify", server: "forge", event: "review.changed", args: vec![("state", json!("approved"))], prompt: "{login} approved request {request}", notify: true, by_hand: None },
        Default {
            key: "conflicts",
            name: "Conflicts \u{2192} rebase on target",
            server: "forge",
            event: "conflicts",
            args: vec![],
            prompt: "Request {request} now conflicts with its target {target}. Rebase this branch on {target} and resolve the conflicts. Do not force-push unless the person asks.",
            notify: false,
            by_hand: None,
        },
        Default { key: "target-moved", name: "Target branch moved \u{2192} notify", server: "git", event: "target.moved", args: vec![], prompt: "{target} has new commits", notify: true, by_hand: None },
        Default { key: "agent-stopped", name: "Agent stopped \u{2192} notify", server: "agent", event: "stopped", args: vec![], prompt: "{name} stopped ({status})", notify: true, by_hand: None },
        Default {
            key: "send-to-agent",
            name: "Send to agent\u{2026}",
            server: "",
            event: "",
            args: vec![],
            prompt: "",
            notify: false,
            by_hand: Some("// Run it from the palette: it asks for the words, then sends them to this workspace's agent.\nconst text = await ui.input({ title: \"Send to the agent\", placeholder: \"What should it do?\" });\nif (!text) return;\nreturn { send: { prompt: text } };"),
        },
        Default {
            key: "summarise-since",
            name: "Summarise since yesterday",
            server: "",
            event: "",
            args: vec![],
            prompt: "",
            notify: false,
            by_hand: Some("// Run it from the palette: it asks for a time range, then asks the agent for a summary.\nconst range = await ui.pick({\n  title: \"Summarise what changed\",\n  placeholder: \"Since when?\",\n  items: [\n    { id: \"yesterday\", title: \"Since yesterday\" },\n    { id: \"week\", title: \"In the last week\", subtitle: \"seven days\" },\n    { id: \"branch\", title: \"On this branch\", subtitle: \"since it left its target\" },\n  ],\n});\nif (!range) return;\nconst since = { yesterday: \"yesterday\", week: \"seven days ago\", branch: \"this branch left its target\" }[range];\nreturn { send: { prompt: `Summarise what changed in this workspace since ${since}, in a few lines.` } };"),
        },
    ]
}

/// The definition of a default. Paused, global, `wait` mode (the by-hand ones send), no named target (the workspace's own agent) or a notification.
pub fn definition(d: &Default, now: Ms) -> Definition {
    let to = d.notify.then_some(Target::Notify { notify: true });
    let (trigger, action, mode) = match d.by_hand {
        // Sent by a person's own run, and what they asked for: delivered when the agent is idle, never forced.
        Some(code) => (Trigger::Manual, Action::Code { code: code.to_owned(), args: None, to: None }, Mode::Send),
        None => (Trigger::Event { server: d.server.to_owned(), event: d.event.to_owned(), args: args(&d.args) }, Action::Prompt { prompt: d.prompt.to_owned(), to }, Mode::Hold),
    };
    Definition {
        id: format!("aut_default-{}", d.key),
        name: d.name.to_owned(),
        trigger,
        action,
        expires: None,
        expires_at: None,
        scope: Scope::All,
        directory: None,
        session_id: None,
        tz: "UTC".to_owned(),
        mode,
        catch_up: true,
        max_runs: None,
        wait_turn: false,
        tell_parent: false,
        status: Status::Paused,
        source: Source::Default { key: d.key.to_owned() },
        approval: None,
        shell_approved: None,
        time: Times { created: now, updated: now },
    }
}
