//! What agents showed, as the scenes and the tests draw it, built from fixed values. The instant is [`NOW`]; the terminals are `t1` and `t2`, both in the window's first space.

use std::collections::BTreeMap;

use rundr_show::{Answer, Did, Entry, Given, Snapshot};
use serde_json::{Value, json};

use crate::Ms;

/// 2026-09-14T10:00:00Z: the instant every scene is drawn at.
pub const NOW: Ms = 1_789_380_000_000;
pub const MIN: Ms = 60_000;

pub fn entry(terminal: &str, seq: u64, ago: Ms, spec: Value) -> Entry {
    Entry { terminal: terminal.to_owned(), seq, at: (NOW - ago) as u64, spec, answer: None, ended: false }
}

pub fn snapshot(panels: Vec<Entry>) -> Snapshot {
    Snapshot { panels, ..Snapshot::default() }
}

/// A report that only reads: a heading, a table and a task list in one Markdown.
pub fn report() -> Value {
    json!({
        "root": "page",
        "elements": {
            "page": { "type": "Stack", "props": { "gap": "m" }, "children": ["text"] },
            "text": { "type": "Markdown", "props": { "text": "## Test run\n\nThe run finished in 41 s. Two suites failed; the rest passed.\n\n| Suite | Result | Time |\n|---|---|---|\n| core | pass | 12 s |\n| term | pass | 9 s |\n| app | 2 failed | 20 s |\n\n### Next\n\n- [x] Reproduce the failure\n- [x] Find the commit that broke it\n- [ ] Fix `palette::fuzzy` and rerun\n- [ ] Ask for review\n\nThe log is at [the CI run](https://example.com/runs/4121)." } }
        }
    })
}

/// A report with a flowchart in it between two paragraphs, and a diagram that does not read after them (it is drawn as code with the reason over it).
pub fn diagram() -> Value {
    let text = "## Where the answer goes\n\nA press in the panel travels to the engine and comes back as the snapshot:\n\n```mermaid\nflowchart TD\n  A[Press] --> B{Engine takes it?}\n  B -->|yes| C[Snapshot says answered]\n  B -->|no| D[Refused, controls live again]\n```\n\nThe second diagram has a mistake in it:\n\n```mermaid\nnot a diagram at all\n```";
    json!({
        "root": "page",
        "elements": {
            "page": { "type": "Stack", "props": { "gap": "m" }, "children": ["text"] },
            "text": { "type": "Markdown", "props": { "text": text } }
        }
    })
}

/// A form that asks: Markdown, a Pick with details, an Input, a primary and a default Button.
pub fn form() -> Value {
    json!({
        "root": "page",
        "elements": {
            "page": { "type": "Stack", "props": { "gap": "m" }, "children": ["tests", "which", "note", "go", "stop"] },
            "tests": { "type": "Markdown", "props": { "text": "## Two suites failed\n\nThe `app` suite has 2 failures and the `term` suite 1. Which should I take first?" } },
            "which": { "type": "Pick", "props": { "label": "Which first?", "options": [
                { "value": "app", "label": "app", "detail": "2 failures, both in the palette's fuzzy match" },
                { "value": "term", "label": "term", "detail": "1 failure, a resize race that fails once in ten runs" },
                "neither"
            ] } },
            "note": { "type": "Input", "props": { "label": "Anything to leave out?", "placeholder": "files or tests I should not touch" } },
            "go": { "type": "Button", "props": { "label": "Fix the failures", "tone": "primary" }, "on": { "press": { "action": "answer", "params": { "value": "fix" } } } },
            "stop": { "type": "Button", "props": { "label": "Stop here" } }
        }
    })
}

/// A Pick with `multiple` and no Button: the panel gives it a Send.
pub fn multiple() -> Value {
    json!({
        "root": "which",
        "elements": {
            "which": { "type": "Pick", "props": { "label": "Which suites should I run again?", "multiple": true, "options": [
                { "value": "core", "label": "core", "detail": "12 s" },
                { "value": "term", "label": "term", "detail": "9 s" },
                { "value": "app", "label": "app", "detail": "20 s, the slow one" },
                { "value": "ui", "label": "ui" }
            ] } }
        }
    })
}

/// Several Buttons, a danger one among them, and a several-line Input.
pub fn buttons() -> Value {
    json!({
        "root": "page",
        "elements": {
            "page": { "type": "Stack", "props": { "gap": "s" }, "children": ["text", "why", "a", "b", "c", "d"] },
            "text": { "type": "Markdown", "props": { "text": "I can delete the old toast code now. It is used by nothing but its own tests." } },
            "why": { "type": "Input", "props": { "label": "Why not?", "multiline": true, "placeholder": "I will read this before I touch anything" } },
            "a": { "type": "Button", "props": { "label": "Delete it", "tone": "danger" } },
            "b": { "type": "Button", "props": { "label": "Keep the tests", "tone": "primary" } },
            "c": { "type": "Button", "props": { "label": "Show me the diff first" } },
            "d": { "type": "Button", "props": { "label": "Not now" } }
        }
    })
}

/// A report long enough to scroll in the panel.
pub fn long() -> Value {
    let mut text = String::from("## Review of the migration\n\n");
    for i in 1..=14 {
        text.push_str(&format!("### Step {i}\n\nThe step reads the old table in batches of 500 rows, writes the new one and checks the counts against each other before it moves on. It took {} s on the copy of production and left {} rows behind for the next run.\n\n- [x] counts match\n- [{}] the indexes were rebuilt\n\n", 20 + i * 3, i * 7, if i % 3 == 0 { " " } else { "x" }));
    }
    json!({ "root": "page", "elements": { "page": { "type": "Stack", "children": ["text"] }, "text": { "type": "Markdown", "props": { "text": text } } } })
}

/// The answer the form's primary button gives after a Pick and some typing.
pub fn pressed() -> Answer {
    Answer {
        element: "go".to_owned(),
        event: Did::Press,
        value: Given::One("fix".to_owned()),
        values: BTreeMap::from([("which".to_owned(), Given::One("app".to_owned())), ("note".to_owned(), Given::One("not the slow ones".to_owned()))]),
    }
}
