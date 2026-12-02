//! The "simple conditions" builder: the common filters as a list the person picks, which **generates the script text**. There is one mechanism: the script. The helpers it calls are
//! the library of [`crate::helpers`], available to every script; the generated text is the person's to edit afterwards (the builder never rewrites it).

use serde::{Deserialize, Serialize};

/// One simple condition. All of them must hold for the prompt to be sent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Condition {
    /// A failing job's name contains the text (any case).
    JobMatches { pattern: String },
    /// Who commented or reviewed is on the list of logins.
    AuthorIn { logins: Vec<String> },
    /// Who commented or reviewed is not on the list.
    AuthorNotIn { logins: Vec<String> },
    /// The request has this label.
    LabelPresent { label: String },
    /// Nobody typed in the workspace's agent terminal for this many minutes.
    AwayFor { minutes: u32 },
    /// At most this many prompts in an hour.
    AtMostPerHour { runs: u32 },
}

fn js(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned())
}

/// The script for `conditions` that sends `prompt` (the instruction; the event follows it as untrusted data) when they all hold.
pub fn script(conditions: &[Condition], prompt: &str) -> String {
    let mut lines = vec!["// Simple conditions, written by rundr: edit it as you like.".to_owned()];
    let mut rate = None;
    for c in conditions {
        match c {
            Condition::JobMatches { pattern } => lines.push(format!("if (!jobMatches({})) return;", js(pattern))),
            Condition::AuthorIn { logins } => lines.push(format!("if (!authorIn({})) return;", serde_json::to_string(logins).unwrap_or_else(|_| "[]".into()))),
            Condition::AuthorNotIn { logins } => lines.push(format!("if (!authorNotIn({})) return;", serde_json::to_string(logins).unwrap_or_else(|_| "[]".into()))),
            Condition::LabelPresent { label } => lines.push(format!("if (!labelPresent({})) return;", js(label))),
            Condition::AwayFor { minutes } => lines.push(format!("if (!awayFor({minutes})) return;")),
            Condition::AtMostPerHour { runs } => rate = Some(*runs),
        }
    }
    match rate {
        Some(runs) => {
            lines.push(format!("const gate = atMostPerHour({runs});"));
            lines.push("if (!gate.ok) return { state: gate.state };".to_owned());
            lines.push(format!("return {{ state: gate.state, send: {{ prompt: eventBlock({}) }} }};", js(prompt)));
        }
        None => lines.push(format!("return {{ send: {{ prompt: eventBlock({}) }} }};", js(prompt))),
    }
    lines.join("\n")
}
