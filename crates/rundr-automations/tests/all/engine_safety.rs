//! Typing on the person's behalf, end to end with fakes: only at an empty input line, never over a draft, never into a question, Enter only after the text was seen on the input line, a paste where the
//! program asked for one, and nothing in any field that can submit.

use crate::common;

use common::*;
use rundr_automations::deliver::{Reach, View};
use rundr_automations::engine::Act;
use rundr_automations::model::{Info, Outcome, Request, Source};
use rundr_automations::workspace::Workspace;
use serde_json::{Value, json};

fn request(v: Value) -> Request {
    serde_json::from_value(v).expect("a request")
}

fn make(h: &mut Harness, w: &Workspace, v: Value) -> String {
    let created = h.engine.create(request(v), Source::User, Some(&w.directory), &w.name, false, h.now).expect("created");
    h.run(created.outputs);
    created.definition.id
}

fn info(h: &Harness, w: &Workspace, id: &str) -> Info {
    h.engine.list(&w.key).into_iter().find(|i| i.id == id).expect("listed")
}

fn setup(mode: &str, prompt: &str) -> (Harness, Workspace, String) {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    let id = make(&mut h, &a, json!({ "name": "fix it", "mode": mode, "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "prompt", "prompt": prompt } }));
    (h, a, id)
}

fn fail(h: &mut Harness, a: &Workspace, n: &str) {
    h.forge(a, vec![failed_event("lint", "test", n)]);
}

#[test]
fn text_already_on_the_input_line_is_not_appended_to_or_sent_in_either_mode() {
    for mode in ["wait", "enter"] {
        let (mut h, a, id) = setup(mode, "Fix {job}.");
        h.term(&a, "t1").input = "half a thought".into();
        fail(&mut h, &a, "e1");
        assert!(h.typed.is_empty(), "{mode}: nothing is typed over a draft");
        assert_eq!(info(&h, &a, &id).waiting.as_deref(), Some("there is text on Claude Code's input line already"), "{mode}");
        assert_eq!(h.term(&a, "t1").input, "half a thought", "{mode}: and Enter is not pressed on it");
        // Nothing is read again for a few seconds; when the person has sent or cleared the line, the message goes.
        h.person_submits();
        h.advance(6);
        assert_eq!(h.typed.len(), 1, "{mode}");
        assert_eq!(h.typed[0].enter, mode == "enter", "{mode}");
    }
}

#[test]
fn a_screen_that_asks_something_stops_the_message_even_when_the_agent_reports_idle() {
    for mode in ["wait", "enter"] {
        let (mut h, a, id) = setup(mode, "Fix {job}.");
        h.term(&a, "t1").question = true;
        fail(&mut h, &a, "e1");
        assert!(h.typed.is_empty());
        assert_eq!(info(&h, &a, &id).waiting.as_deref(), Some("Claude Code is asking you to choose"), "{mode}");
        // The question is answered; the next look (after a few seconds) types.
        h.term(&a, "t1").question = false;
        h.advance(6);
        assert_eq!(h.typed.len(), 1, "{mode}");
    }
}

#[test]
fn a_screen_that_cannot_be_read_waits_with_the_reason_and_is_tried_again() {
    let (mut h, a, id) = setup("wait", "Fix {job}.");
    h.term(&a, "t1").unreadable = Some("the terminal went away".into());
    fail(&mut h, &a, "e1");
    assert!(h.typed.is_empty());
    assert_eq!(info(&h, &a, &id).waiting.as_deref(), Some("could not read Claude Code's screen: the terminal went away"));
    h.term(&a, "t1").unreadable = None;
    h.advance(6);
    assert_eq!(h.typed.len(), 1);
}

#[test]
fn enter_is_pressed_once_the_text_is_seen_on_the_input_line() {
    let (mut h, a, id) = setup("enter", "Fix {job}.");
    fail(&mut h, &a, "e1");
    assert_eq!(h.typed.len(), 1);
    assert!(h.typed[0].enter, "Enter followed the text");
    assert_eq!(h.term(&a, "t1").input, "", "and sent it");
    assert!(h.acted.iter().any(|(_, _, act)| matches!(act, Act::Typed { enter: true, terminal, .. } if terminal == "t1")));
    assert_eq!(info(&h, &a, &id).last_output.as_deref().map(|o| o.starts_with("Typed and sent")), Some(true), "{:?}", info(&h, &a, &id).last_output);
}

#[test]
fn enter_is_not_pressed_when_the_text_cannot_be_confirmed_and_the_run_says_so() {
    let (mut h, a, id) = setup("enter", "Fix {job}.");
    h.term(&a, "t1").swallow = true;
    fail(&mut h, &a, "e1");
    assert_eq!(h.typed.len(), 1, "the text went in");
    assert!(!h.typed[0].enter, "but Enter did not follow it");
    let i = info(&h, &a, &id);
    assert_eq!(i.last_outcome, Some(Outcome::Fired));
    assert!(i.last_output.as_deref().is_some_and(|o| o.starts_with("Typed, not sent: could not confirm")), "{:?}", i.last_output);
    // The mark on the pane says the line waits for the person: Enter was not pressed.
    assert!(h.acted.iter().any(|(_, _, act)| matches!(act, Act::Typed { enter: false, .. })));
}

#[test]
fn wait_mode_types_no_enter() {
    let (mut h, a, _) = setup("wait", "Fix {job}.");
    fail(&mut h, &a, "e1");
    assert_eq!(h.typed.len(), 1);
    assert!(!h.typed[0].enter);
    assert!(h.term(&a, "t1").input.starts_with("Fix [job]."), "{:?}", h.term(&a, "t1").input);
}

#[test]
fn text_is_a_paste_when_the_program_asked_for_bracketed_paste_and_plain_when_not() {
    for paste in [true, false] {
        let (mut h, a, _) = setup("enter", "Fix {job}.");
        h.term(&a, "t1").paste = paste;
        fail(&mut h, &a, "e1");
        assert_eq!(h.typed.len(), 1);
        assert_eq!(h.typed[0].pasted, paste);
        assert!(h.typed[0].enter);
    }
}

/// The mark and the history say which terminal received the text; the other agent of the workspace is untouched.
#[test]
fn only_the_terminal_that_received_the_text_is_marked() {
    let (mut h, a, _) = setup("wait", "Fix {job}.");
    h.views.insert(
        a.key.clone(),
        View {
            agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), blocked: None }, Reach { address: "t2".into(), name: "Codex".into(), blocked: None }],
            default: Some("t2".into()),
            ..View::default()
        },
    );
    fail(&mut h, &a, "e1");
    assert_eq!(h.typed.len(), 1);
    assert_eq!(h.typed[0].terminal, "t2");
    let marked: Vec<&str> = h.acted.iter().filter_map(|(_, _, act)| if let Act::Typed { terminal, .. } = act { Some(terminal.as_str()) } else { None }).collect();
    assert_eq!(marked, ["t2"]);
    assert_eq!(h.term(&a, "t1").input, "", "nothing in the other terminal");
}

/// A line break, Enter, Ctrl-C or an escape in any field that reaches the terminal (the person's own text, a script's `send.prompt`, a job's name, a login) is not typed. The fake terminal panics on
/// a control byte, and Enter is only ever a separate press that is made after the text was seen on the line.
#[test]
fn no_template_script_or_forge_text_can_put_a_submit_or_any_control_character_into_the_terminal() {
    let hostile = "evil\r\nname\u{1b}[201~\u{3}\u{4}\u{15}\u{7f}\u{8}\t\u{2028}";
    // The person's own text with line breaks; a job whose name is hostile.
    let (mut h, a, _) = setup("wait", "Fix {job}.\rThen press enter.\nAnd again.\r\n");
    h.forge(&a, vec![forge_event("checks.failed", "x1", base(json!({ "jobs": [{ "name": hostile, "stage": "test" }], "job": hostile, "stage": "test", "count": 1, "clause": format!("check failed: \"{hostile}\" (stage test)") })))]);
    assert_eq!(h.typed.len(), 1);
    assert!(!h.typed[0].enter && !h.typed[0].text.contains(['\r', '\n']), "{:?}", h.typed[0].text);
    // A script's send.prompt with every kind of line break and control character.
    let mut h2 = Harness::new();
    let b = ws("beta");
    h2.workspaces(std::slice::from_ref(&b));
    let script = r"return { send: { prompt: 'first\rsecond\nthird\u001b[201~\u0003\u0015 end' } };";
    make(&mut h2, &b, json!({ "name": "script", "mode": "enter", "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "code", "code": script } }));
    h2.forge(&b, vec![failed_event("lint", "test", "s1")]);
    assert_eq!(h2.typed.len(), 1, "typed once");
    let text = &h2.typed[0].text;
    assert!(!text.chars().any(char::is_control), "{text:?}");
    assert!(text.starts_with("first second third"), "{text:?}");
    assert!(h2.typed[0].enter, "Enter only because the run asked for it and the text was seen on the line");
}
