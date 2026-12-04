//! Scenes of a send of the person's own that was **not sent** (`requests::send`, `views::send_refused`): the question to the agent, as it goes through one call to the core's `terminal.send`, into a
//! terminal whose record says it must not be sent to without asking. Each is Review with Claude Code in the second tab, the question asked for while the agent was idle, then what the terminal
//! is changed, and the dialog that says what rundr sees open over it.
//!
//! * `send-refused-blocked`: the agent reports `blocked` (a permission): copy only, the core would refuse it.
//! * `send-refused-unknown`: a Claude Code that stopped reporting a status: "Type anyway" is offered, and the sentence of what to do about it.
//! * `send-refused-shell`: the program that was an agent is a shell now: "This terminal is not a known agent", "Type anyway" offered.

use rundr_feature_review::traits::*;
use rune::Tx;
use rundr_feature_walkthrough::instructions::InstructionsActs;
use serde_json::json;

use super::agent;
use rundr_automations::scene_agent::SceneAgent;
use super::{change_space, explain_root, idle_agent, listing};
use crate::state::Rundr;

const QUESTION: &str = "[rundr] src/review/parse.rs:10-11 (new side, all changes): Why is the section trimmed here and not where it is read?";

fn records(second: serde_json::Value) -> serde_json::Value {
    json!([
        { "address": "t1", "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" },
        second,
    ])
}

/// Review over `sp1` with Claude Code in its second tab at its empty input line, the question asked for it; `prepare` then changes what the terminal is or shows, and the question is sent.
fn refused(s: &mut Rundr, prepare: impl FnOnce(&mut Rundr)) {
    use crate::change::ChangeView;
    use rundr_change::fixture;
    change_space(s, 3);
    listing(s, records(json!({ "address": "t2", "argv": ["claude"], "title": "herdr-core", "state": "live", "status": { "state": "idle", "app": "claude-code" } })));
    s.changes.insert("sp1".into(), ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed::default()), None));
    idle_agent(s, "p2", "t2");
    let agent = s.ask_agents("sp1").into_iter().next().expect("the scene's agent");
    prepare(s);
    s.send_to_agent("sp1", &agent, QUESTION.to_owned(), "question copied", Default::default(), &mut Tx::default());
}

pub fn blocked(s: &mut Rundr) {
    refused(s, |s| {
        s.model.set_word("t2", Some("blocked".into()), Some("claude-code".into()), true);
        if let Some(record) = s.live.get_mut("t2") {
            record["status"] = json!("blocked");
            record["report"] = json!({ "state": "blocked", "app": "claude-code", "kind": "permission" });
        }
    });
}

pub fn unknown(s: &mut Rundr) {
    refused(s, |s| {
        if let Some(record) = s.live.get_mut("t2") {
            record["status"] = serde_json::Value::Null;
            record["status_ms"] = serde_json::Value::Null;
            record["report"] = serde_json::Value::Null;
            record["reported"] = json!(false);
            record["program"] = json!({ "key": "claude", "name": "Claude Code", "icon": "claude", "tint": true, "shell": false, "agent": false });
        }
    });
}

pub fn shell(s: &mut Rundr) {
    refused(s, |s| {
        listing(s, records(json!({ "address": "t2", "argv": ["/bin/zsh"], "title": "herdr-core", "state": "live", "status": "idle" })));
        agent::install(s, "t2", SceneAgent::plain("~/work/herdr-core main $ "));
    });
}

/// Review with a selection of two lines and the prompt that asks the agent about them open, a question typed in it. The second tab (`tests`, `p2` on
/// `t2`) runs Claude Code, so Enter types the question into it (nothing reaches a core here: the terminal is only a name) and the toast's "Show
/// terminal" selects that tab.
pub fn change_ask(s: &mut Rundr) {
    use crate::change::ChangeView;
    use rundr_change::{fixture, rows::Row, select::Selection};
    use rundr_automations::ask::Ask;
    change_space(s, 3);
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" },
            { "address": "t2", "argv": ["claude"], "title": "herdr-core", "state": "live", "status": { "state": "idle", "app": "claude-code" } },
        ]),
    );
    idle_agent(s, "p2", "t2");
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { reading: fixture::Reading::Partial, ..Default::default() }), None);
    v.writing.selection = Some(Selection { f: 0, h: 0, anchor: 4, head: 5 });
    if let Some(at) = v.body.rows.iter().position(|r| *r == (Row::Line { f: 0, h: 0, i: 5 })) {
        v.nav.cursor = at;
    }
    v.ask = v.ask_review().ok().map(Ask::Prompt);
    s.changes.insert("sp1".into(), v);
    s.changes.review.ask_edit = rune::TextEdit::new("Why is the section trimmed here and not where it is read?");
    s.changes.review.ask_edit.focused = true;
}

/// Review with a question waiting for an agent to go to: the space has two (Claude Code on `t1`, Codex on `t2`), so "Which agent?" is open over it, the most recent
/// first, nothing typed yet.
pub fn change_ask_agents(s: &mut Rundr) {
    use crate::change::ChangeView;
    use rundr_change::fixture;
    change_space(s, 3);
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["claude"], "title": "rundr", "state": "live", "status": { "state": "idle", "app": "claude-code" } },
            { "address": "t2", "argv": ["codex"], "title": "herdr-core", "state": "live", "status": { "state": "idle", "app": "codex" } },
        ]),
    );
    s.changes.insert("sp1".into(), ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { reading: fixture::Reading::Partial, ..Default::default() }), None));
    s.ask_the_agent("sp1", "[rundr] src/review/parse.rs:10-11 (new side, all changes): Why is the section trimmed here?".to_owned(), true, &mut rune::Tx::default());
}

/// "Which agent?": the question was asked in a space that has two agents in the tab in front (Claude Code and omp), the one used last first.
pub fn change_agents(s: &mut Rundr) {
    use rundr_automations::ask::Ask;
    use rundr_automations::ask::{Agent, Pending};
    change_ask(s);
    let agent = |n: usize, name: &str, icon: &str, tab: &str| Agent { key: format!("pane{n}"), address: format!("t{n}"), name: name.to_owned(), icon: Some(icon.to_owned()), tint: false, tab: format!("tab{n}"), tab_title: tab.to_owned(), main: false, queueable: false };
    if let Some(v) = s.changes.get_mut("sp1") {
        v.ask = Some(Ask::Pick(Pending { text: "[rundr] src/review/parse.rs:10-11 (new side, all changes): Why is the section trimmed here?".to_owned(), question: true, agents: vec![agent(2, "Claude Code", "claude", "herdr-core"), agent(3, "omp", "omp", "docs")], active: 0, payload: Default::default(), always: false }));
    }
}

/// The walkthrough instructions dialog, open on the repository's own text.
pub fn change_instructions_dialog(s: &mut Rundr) {
    super::change_instructions(s);
    let _ = s.open_instructions(Some("sp1".to_owned()), &mut rune::Tx::default());
}
