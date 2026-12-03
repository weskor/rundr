//! Scenes of a send of the person's own that was **not typed** (`requests::send`, `views::send_refused`): the question to the agent, as it goes through the delivery machine, into a terminal whose report or
//! screen says it must not be typed into. Each is Review with Claude Code in the second tab, the question asked for while the agent was at its empty input line, then what the terminal is or shows
//! changed, both looks taken (the second 400 ms after the first, at a clock moved by hand), and the dialog that says what rundr sees open over it.
//!
//! * `send-refused-asking`: the agent reports `idle` but its screen shows a permission dialog (a numbered list of options): copy only, a digit would have answered it.
//! * `send-refused-blocked`: the agent reports `blocked` (a permission): copy only.
//! * `send-refused-draft`: text is already on the input line: copy only, nothing is appended.
//! * `send-refused-unknown`: a Claude Code that stopped reporting a status: "Type anyway" is offered, and the sentence of what to do about it.
//! * `send-refused-shell`: the program that was an agent is a shell now: "This terminal is not a known agent", "Type anyway" offered.

use rune::Tx;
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
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    listing(s, records(json!({ "address": "t2", "argv": ["claude"], "title": "herdr-core", "state": "live", "status": { "state": "idle", "app": "claude-code" } })));
    s.changes.insert("sp1".into(), ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed::default()), None));
    idle_agent(s, "p2", "t2");
    let agent = s.ask_agents("sp1").into_iter().next().expect("the scene's agent");
    prepare(s);
    s.send_to_agent("sp1", &agent, QUESTION.to_owned(), "question copied", Vec::new(), &mut Tx::default());
    // The clock moves on by hand until the machine has had both looks.
    let begin = rundr_feature_automations_ui::autos_now(s);
    for turn in 1..=4 {
        s.activity_clock.pin((begin + turn * 500) as u64);
        s.poll_sends(&mut Tx::default());
    }
}

pub fn asking(s: &mut Rundr) {
    refused(s, |s| agent::install(s, "t2", SceneAgent::asking()));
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

pub fn draft(s: &mut Rundr) {
    refused(s, |s| agent::install(s, "t2", SceneAgent::with_draft("also rename the queue")));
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
    use crate::change::{ChangeView, fixture, rows::Row, select::Selection};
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
    v.selection = Some(Selection { f: 0, h: 0, anchor: 4, head: 5 });
    if let Some(at) = v.rows.iter().position(|r| *r == (Row::Line { f: 0, h: 0, i: 5 })) {
        v.cursor = at;
    }
    v.ask = v.ask_review().ok().map(Ask::Prompt);
    s.changes.insert("sp1".into(), v);
    s.change_ask_edit = rune::TextEdit::new("Why is the section trimmed here and not where it is read?");
    s.change_ask_edit.focused = true;
}

/// Review with a question waiting for an agent to go to: the space has two (Claude Code on `t1`, Codex on `t2`), so "Which agent?" is open over it, the most recent
/// first, nothing typed yet.
pub fn change_ask_agents(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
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

