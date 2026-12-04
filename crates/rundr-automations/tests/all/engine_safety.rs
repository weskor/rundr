//! Sending on the person's behalf, end to end with fakes: an unattended send goes only to an agent the core says is idle (never a blocked, busy, never-reporting or non-agent terminal), never past a
//! screen that asks, Hold for me sends nothing and holds the message until the person sends it, and nothing in any field can submit or carry a control character.

use crate::common;

use common::*;
use rundr_automations::deliver::{Reach, View};
use rundr_automations::engine::{Act, HeldAction, Input};
use rundr_automations::gate::{Ask, Cause, Why};
use rundr_automations::model::{Info, Request, Source};
use rundr_automations::report::Rest;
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

/// The harm to rule out: a message sent into an agent that is not at rest. Whatever the record rundr has says, nothing is sent while the core's word is not `idle`; and a word that changed between the
/// record and the call is the core's refusal (`if: "idle"`), which waits the same way.
#[test]
fn an_unattended_send_goes_only_to_an_agent_the_core_says_is_idle() {
    // What rundr's record says (the view) refuses before any call: blocked, working, never reported, an error. (`done` is at rest too: see the next test.)
    for (what, why) in [
        ("blocked", Why::new(Cause::Asks(Ask::Permission), "Claude Code is asking for permission")),
        ("working", Why::new(Cause::Working, "Claude Code is working")),
        ("silent", Why::new(Cause::Unknown, "Claude Code has not reported a status, so rundr cannot tell that it is at its input line")),
        ("error", Why::new(Cause::Asks(Ask::Failed), "Claude Code reported an error and may be waiting for you")),
    ] {
        let (mut h, a, id) = setup("enter", "Fix {job}.");
        h.views.insert(a.key.clone(), View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), ready: Err(why.clone()) }], default: Some("t1".into()), ..View::default() });
        fail(&mut h, &a, "e1");
        assert!(h.typed.is_empty(), "{what}: nothing is sent");
        assert_eq!(info(&h, &a, &id).waiting.as_deref(), Some(why.words.as_str()), "{what}");
    }
    // No agent terminal at all (a plain shell is not one).
    let (mut h, a, id) = setup("enter", "Fix {job}.");
    h.views.insert(a.key.clone(), View::default());
    fail(&mut h, &a, "e1");
    assert!(h.typed.is_empty());
    assert_eq!(info(&h, &a, &id).waiting.as_deref(), Some("no agent terminal in this workspace"));
    // The record says idle and the core says otherwise by the time of the call: its refusal is a wait, and nothing went in.
    for word in ["working", "blocked", "done"] {
        let (mut h, a, id) = setup("enter", "Fix {job}.");
        h.term(&a, "t1").word = word.into();
        fail(&mut h, &a, "e1");
        assert!(h.typed.is_empty(), "{word}");
        assert!(info(&h, &a, &id).waiting.is_some(), "{word}: it waits, and says why");
        // When the agent is idle again, the message goes (after the retry).
        h.term(&a, "t1").word = "idle".into();
        h.advance(6);
        assert_eq!(h.typed.len(), 1, "{word}");
    }
}

/// An agent whose turn ended says `done` and waits for the next prompt: an automation must not wait for ever on it. The core has no `if` for `done`, so the call has none, and the answer is the defence:
/// a message that went into an agent that had turned `working` (or blocked: the core refuses that itself) after the look is never sent again and the history says so with a warning.
#[test]
fn an_agent_that_says_done_is_at_rest_and_a_send_into_one_that_changed_is_recorded_with_a_warning_and_never_repeated() {
    let done = |h: &mut Harness, a: &Workspace| h.views.insert(a.key.clone(), View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), ready: Ok(Rest::Done) }], default: Some("t1".into()), ..View::default() });
    // At rest: sent, once, without `if` (the harness answers a call with none whatever the word is), and the history holds what the core said.
    let (mut h, a, id) = setup("enter", "Fix {job}.");
    done(&mut h, &a);
    h.term(&a, "t1").word = "done".into();
    fail(&mut h, &a, "e1");
    assert_eq!(h.typed.len(), 1);
    assert_eq!(h.typed[0].at, Rest::Done);
    let history = h.engine.history(&a.key);
    let delivered = history.last().and_then(|r| r.delivered.clone()).expect("what the core said");
    assert_eq!((delivered.status.as_deref(), delivered.changed), (Some("done"), false));
    assert!(info(&h, &a, &id).last_output.as_deref().is_some_and(|o| o.starts_with("Sent")));
    // Between the look and the send the agent turned working (or reported an error): it went in, and it is recorded as that, once.
    for word in ["working", "error"] {
        let (mut h, a, id) = setup("enter", "Fix {job}.");
        done(&mut h, &a);
        h.term(&a, "t1").word = word.into();
        fail(&mut h, &a, "e1");
        h.advance(3600);
        assert_eq!(h.typed.len(), 1, "{word}: it went in, and is not sent again");
        let delivered = h.engine.history(&a.key).last().and_then(|r| r.delivered.clone()).expect("what the core said");
        assert_eq!((delivered.status.as_deref(), delivered.changed), (Some(word), true), "{word}");
        let said = info(&h, &a, &id).last_output.unwrap_or_default();
        assert!(said.starts_with("Sent into a changed state: Claude Code was done when rundr looked"), "{word}: {said}");
        assert_eq!(info(&h, &a, &id).run_count, 1, "{word}: the run is committed");
    }
    // Blocked in between: the core itself refuses (with or without `if`); nothing went in, the message waits and is sent when the agent is at rest again.
    let (mut h, a, id) = setup("enter", "Fix {job}.");
    done(&mut h, &a);
    h.term(&a, "t1").word = "blocked".into();
    fail(&mut h, &a, "e1");
    assert!(h.typed.is_empty());
    assert!(info(&h, &a, &id).waiting.is_some());
    h.term(&a, "t1").word = "done".into();
    h.advance(6);
    assert_eq!(h.typed.len(), 1);
}

/// The same harm from the other side: a prompt whose field the event has no value for never reaches the agent with a placeholder. The run is `failed` with the reason, in both modes: nothing is sent, nothing
/// is held.
#[test]
fn a_run_whose_template_cannot_be_filled_fails_with_the_reason_and_sends_and_holds_nothing() {
    for mode in ["enter", "wait"] {
        let (mut h, a, id) = setup(mode, "{login} broke {job}.");
        // A failed check has a job and no login.
        fail(&mut h, &a, "e1");
        assert!(h.typed.is_empty() && h.held(&a).is_empty() && h.held_sent.is_empty(), "{mode}: nothing is sent or held");
        let i = info(&h, &a, &id);
        assert_eq!(i.last_outcome, Some(rundr_automations::model::Outcome::Failed), "{mode}");
        assert_eq!(i.last_output.as_deref(), Some("could not fill {login}: this event has no value for it, so nothing was sent"), "{mode}");
        let history = h.engine.history(&a.key);
        assert!(history.last().is_some_and(|r| r.sent.is_none() && r.output.starts_with("could not fill {login}")), "{mode}: {history:?}");
    }
    // A prompt with an empty or unknown field cannot be saved at all.
    for bad in ["fix {}", "fix {Job}", "fix {nope}"] {
        let w = ws("beta");
        let mut h = Harness::new();
        h.workspaces(std::slice::from_ref(&w));
        let made = h.engine.create(request(json!({ "name": "bad", "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "prompt", "prompt": bad } })), Source::User, Some(&w.directory), &w.name, false, h.now);
        assert!(made.is_err(), "{bad} was saved");
    }
}

/// Every unattended send is a call as `rundr-<ticket>` (so the turn it starts can be waited for), to the terminal the message is for, once.
#[test]
fn a_message_is_sent_once_to_the_agent_as_one_call() {
    let (mut h, a, id) = setup("enter", "Fix {job}.");
    fail(&mut h, &a, "e1");
    assert_eq!(h.typed.len(), 1);
    assert_eq!(h.typed[0].terminal, "t1");
    assert!(h.typed[0].text.starts_with("Fix [job]. External forge event"), "{}", h.typed[0].text);
    assert!(h.typed[0].caller.starts_with("rundr-"));
    assert!(h.acted.iter().any(|(_, _, act)| matches!(act, Act::Sent { terminal, .. } if terminal == "t1")));
    let i = info(&h, &a, &id);
    assert!(i.last_output.as_deref().is_some_and(|o| o.starts_with("Sent")), "{:?}", i.last_output);
    let history = h.engine.history(&a.key);
    let delivered = history.last().and_then(|r| r.delivered.clone()).expect("what the core said is in the history");
    assert_eq!((delivered.status.as_deref(), delivered.started), (Some("idle"), Some(true)));
}

#[test]
fn a_screen_that_asks_something_stops_the_message_even_when_the_agent_reports_idle() {
    let (mut h, a, id) = setup("enter", "Fix {job}.");
    h.term(&a, "t1").question = true;
    fail(&mut h, &a, "e1");
    assert!(h.typed.is_empty());
    assert_eq!(info(&h, &a, &id).waiting.as_deref(), Some("Claude Code is asking you to choose"));
    // The question is answered; the next look (after a few seconds) sends.
    h.term(&a, "t1").question = false;
    h.advance(6);
    assert_eq!(h.typed.len(), 1);
}

#[test]
fn a_screen_that_cannot_be_read_waits_with_the_reason_and_is_tried_again() {
    let (mut h, a, id) = setup("enter", "Fix {job}.");
    h.term(&a, "t1").unreadable = Some("the terminal went away".into());
    fail(&mut h, &a, "e1");
    assert!(h.typed.is_empty());
    assert_eq!(info(&h, &a, &id).waiting.as_deref(), Some("could not read Claude Code's screen: the terminal went away"));
    h.term(&a, "t1").unreadable = None;
    h.advance(6);
    assert_eq!(h.typed.len(), 1);
}

/// A failed call commits nothing: the event is kept and delivered when the call works, as OpenCode's does for a send that did not go in.
#[test]
fn a_call_that_failed_commits_nothing_and_is_tried_again() {
    let (mut h, a, id) = setup("enter", "Fix {job}.");
    h.type_fails = Some("no reply from core".into());
    fail(&mut h, &a, "e1");
    assert!(h.typed.is_empty());
    assert_eq!(info(&h, &a, &id).run_count, 0, "nothing was committed");
    assert!(h.engine.history(&a.key).is_empty());
    h.type_fails = None;
    h.advance(31);
    assert_eq!(h.typed.len(), 1);
    assert_eq!(info(&h, &a, &id).run_count, 1);
}

/// Hold for me sends nothing, reads nothing and holds the message for the terminal it would have gone to, until the person says Send.
#[test]
fn wait_mode_sends_nothing_until_the_person_sends_it() {
    let (mut h, a, id) = setup("wait", "Fix {job}.");
    fail(&mut h, &a, "e1");
    assert!(h.typed.is_empty(), "nothing is sent");
    assert_eq!(h.held(&a).iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["t1"]);
    let held_text = h.held(&a)[0].1.clone();
    assert!(held_text.starts_with("Fix [job]. External forge event"), "{held_text}");
    assert!(h.acted.iter().any(|(_, _, act)| matches!(act, Act::Held { terminal, .. } if terminal == "t1")));
    let i = info(&h, &a, &id);
    assert_eq!(i.run_count, 1, "the run is committed as held");
    assert!(i.last_output.as_deref().is_some_and(|o| o.starts_with("Held for you")), "{:?}", i.last_output);
    // The clock passing sends nothing either.
    h.advance(3600);
    assert!(h.typed.is_empty() && h.held_sent.is_empty());
    // Send: one call, no `if`, for what is held.
    h.feed(Input::Held { workspace: a.key.clone(), terminal: "t1".into(), now: h.now, action: HeldAction::Send });
    let out_len = h.held_sent.len();
    assert_eq!(out_len, 1);
    assert_eq!(h.held_sent[0].2, held_text);
    assert!(h.held(&a).is_empty(), "it was sent: nothing is held any more");
}

/// What a person's Send runs into is the core's: a blocked program refuses, the messages stay held and the person is told why; never forced.
#[test]
fn a_held_message_for_a_blocked_agent_stays_held_when_sent() {
    let (mut h, a, _) = setup("wait", "Fix {job}.");
    fail(&mut h, &a, "e1");
    h.term(&a, "t1").word = "blocked".into();
    h.feed(Input::Held { workspace: a.key.clone(), terminal: "t1".into(), now: h.now, action: HeldAction::Send });
    assert!(h.held_sent.is_empty());
    let held = h.engine.held_for("t1").expect("still held");
    assert_eq!(held.failure.as_deref(), Some("Claude Code is blocked"));
    h.term(&a, "t1").word = "idle".into();
    h.feed(Input::Held { workspace: a.key.clone(), terminal: "t1".into(), now: h.now, action: HeldAction::Send });
    assert_eq!(h.held_sent.len(), 1);
}

/// The message and where it went: the mark and the history say which terminal got it; the other agent of the workspace is untouched.
#[test]
fn only_the_terminal_that_received_the_message_is_named() {
    for mode in ["wait", "enter"] {
        let (mut h, a, _) = setup(mode, "Fix {job}.");
        h.views.insert(
            a.key.clone(),
            View {
                agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), ready: Ok(Rest::Idle) }, Reach { address: "t2".into(), name: "Codex".into(), ready: Ok(Rest::Idle) }],
                default: Some("t2".into()),
                ..View::default()
            },
        );
        fail(&mut h, &a, "e1");
        let named: Vec<&str> = h.acted.iter().filter_map(|(_, _, act)| match act {
            Act::Sent { terminal, .. } | Act::Held { terminal, .. } => Some(terminal.as_str()),
            _ => None,
        }).collect();
        assert_eq!(named, ["t2"], "{mode}");
        assert!(h.typed.iter().all(|t| t.terminal == "t2"), "{mode}");
        assert_eq!(h.held(&a).iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), if mode == "wait" { vec!["t2"] } else { Vec::new() });
    }
}

/// A line break, Enter, Ctrl-C or an escape in any field that reaches the terminal (the person's own text, a script's `send.prompt`, a job's name, a login) is not sent: the core pastes what it
/// is given and takes nothing out of it but the paste end, so the text is one plain line before it gets there. The harness panics on a control character in what is sent.
#[test]
fn no_template_script_or_forge_text_can_put_a_submit_or_any_control_character_into_the_terminal() {
    let hostile = "evil\r\nname\u{1b}[201~\u{3}\u{4}\u{15}\u{7f}\u{8}\t\u{2028}";
    for mode in ["enter", "wait"] {
        // The person's own text with line breaks; a job whose name is hostile.
        let (mut h, a, _) = setup(mode, "Fix {job}.\rThen press enter.\nAnd again.\r\n");
        h.forge(&a, vec![forge_event("checks.failed", "x1", base(json!({ "jobs": [{ "name": hostile, "stage": "test" }], "job": hostile, "stage": "test", "count": 1, "clause": format!("check failed: \"{hostile}\" (stage test)") })))]);
        let text = if mode == "enter" {
            assert_eq!(h.typed.len(), 1);
            h.typed[0].text.clone()
        } else {
            let held = h.held(&a);
            assert_eq!(held.len(), 1);
            h.feed(Input::Held { workspace: a.key.clone(), terminal: "t1".into(), now: h.now, action: HeldAction::Send });
            h.held_sent[0].2.clone()
        };
        assert!(!text.chars().any(char::is_control) && !text.contains(['\r', '\n']), "{mode}: {text:?}");
        assert!(text.starts_with("Fix "), "{mode}: {text:?}");
    }
    // A script's send.prompt with every kind of line break and control character.
    let mut h2 = Harness::new();
    let b = ws("beta");
    h2.workspaces(std::slice::from_ref(&b));
    let script = r"return { send: { prompt: 'first\rsecond\nthird\u001b[201~\u0003\u0015 end' } };";
    make(&mut h2, &b, json!({ "name": "script", "mode": "enter", "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "code", "code": script } }));
    h2.forge(&b, vec![failed_event("lint", "test", "s1")]);
    assert_eq!(h2.typed.len(), 1, "sent once");
    let text = &h2.typed[0].text;
    assert!(!text.chars().any(char::is_control), "{text:?}");
    assert!(text.starts_with("first second third"), "{text:?}");
}
