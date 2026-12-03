//! The engine with fakes, for what OpenCode's `Automation` tests pin (ported from `packages/core/test/automation.test.ts`, MIT) and what rundr added: timers (at, every, expiry, downtime, catch-up),
//! scripts (state, done, send, quiet, failures), who may create what (an agent's arrive paused; a shell command is gated twice).

use crate::common;

use common::*;
use rundr_automations::model::{Info, Outcome, Paused, Request, Settings, Source, Status};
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

fn setup() -> (Harness, Workspace) {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    (h, a)
}

fn texts(h: &Harness) -> Vec<&str> {
    h.notified.iter().map(|n| n.2.as_str()).collect()
}

fn notify_prompt(name: &str, trigger: Value, text: &str) -> Value {
    json!({ "name": name, "trigger": trigger, "action": { "type": "prompt", "prompt": text, "to": { "notify": true } } })
}

// ---- timers --------------------------------------------------------------------------------------------------------------------------------------

#[test]
fn at_runs_once_when_its_time_comes_and_is_done() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, notify_prompt("stand-up", json!({ "type": "at", "at": "in 20 minutes" }), "stand up"));
    assert_eq!(info(&h, &a, &id).status, Status::Active);
    assert!(info(&h, &a, &id).next_due_at.is_some());
    h.advance(19 * 60);
    assert!(h.notified.is_empty(), "not yet");
    h.advance(2 * 60);
    assert_eq!(texts(&h), ["stand up"]);
    assert_eq!(info(&h, &a, &id).status, Status::Done);
    h.advance(3600);
    assert_eq!(h.notified.len(), 1, "once");
    assert_eq!(info(&h, &a, &id).run_count, 1);
}

#[test]
fn every_runs_each_interval_and_max_runs_finishes_it() {
    let (mut h, a) = setup();
    let mut v = notify_prompt("hourly", json!({ "type": "every", "every": "1 hour" }), "tick");
    v["maxRuns"] = json!(2);
    let id = make(&mut h, &a, v);
    h.advance(3600);
    h.advance(3600);
    assert_eq!(h.notified.len(), 2);
    assert_eq!(info(&h, &a, &id).status, Status::Done, "after its second run");
    h.advance(3600);
    assert_eq!(h.notified.len(), 2);
}

#[test]
fn a_slot_that_comes_after_expires_never_runs_and_the_automation_is_done() {
    let (mut h, a) = setup();
    let mut v = notify_prompt("short-lived", json!({ "type": "every", "every": "1 hour" }), "tick");
    v["expires"] = json!("in 90 minutes");
    let id = make(&mut h, &a, v);
    h.advance(3600);
    assert_eq!(h.notified.len(), 1);
    h.advance(3600);
    assert_eq!(h.notified.len(), 1, "the slot at 2 hours is after expires");
    assert_eq!(info(&h, &a, &id).status, Status::Done);
}

#[test]
fn after_downtime_a_missed_slot_runs_once_late_and_the_next_keeps_its_phase() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, notify_prompt("hourly", json!({ "type": "every", "every": "1 hour" }), "tick"));
    // The app is closed for three and a half hours.
    h.now += 3 * 3600 * 1000 + 1800 * 1000;
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    h.at(h.now);
    assert_eq!(h.notified.len(), 1, "one run for the hours missed, not three");
    let i = info(&h, &a, &id);
    assert_eq!(i.last_outcome, Some(Outcome::Late));
    assert_eq!(i.next_due_at.as_deref(), Some(rundr_automations::model::iso(T0 + 4 * 3600 * 1000).as_str()), "the next slot is still on the hour it was created on");
}

#[test]
fn a_missed_slot_is_skipped_where_the_automation_does_not_catch_up() {
    let (mut h, a) = setup();
    let mut v = notify_prompt("hourly", json!({ "type": "every", "every": "1 hour" }), "tick");
    v["catchUp"] = json!(false);
    let id = make(&mut h, &a, v);
    h.now += 3 * 3600 * 1000 + 1800 * 1000;
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    h.at(h.now);
    assert!(h.notified.is_empty());
    assert_eq!(info(&h, &a, &id).last_outcome, Some(Outcome::Skipped));
}

#[test]
fn a_delivery_that_fails_is_tried_again_and_the_slot_is_not_lost() {
    let (mut h, a) = setup();
    h.views.insert(a.key.clone(), agent_view());
    let id = make(&mut h, &a, json!({ "name": "remind", "mode": "enter", "trigger": { "type": "at", "at": "in 1 minute" }, "action": { "type": "prompt", "prompt": "remember the milk" } }));
    h.type_fails = Some("the terminal went away".into());
    h.advance(61);
    assert!(h.typed.is_empty());
    assert_ne!(info(&h, &a, &id).status, Status::Done, "not done: nothing was sent");
    h.type_fails = None;
    h.advance(60);
    assert_eq!(h.last_text(), Some("remember the milk"));
    assert_eq!(info(&h, &a, &id).status, Status::Done);
}

// ---- scripts -------------------------------------------------------------------------------------------------------------------------------------

fn code(name: &str, trigger: Value, source: &str) -> Value {
    json!({ "name": name, "trigger": trigger, "action": { "type": "code", "code": source, "to": { "notify": true } } })
}

#[test]
fn a_script_keeps_its_state_between_runs_sends_a_prompt_and_ends_with_done() {
    let (mut h, a) = setup();
    let source = "const n = (input.state && input.state.n) || 0; return { state: { n: n + 1 }, send: { prompt: 'run ' + (n + 1) }, done: n >= 2 };";
    let id = make(&mut h, &a, code("counter", json!({ "type": "every", "every": "1 minute" }), source));
    for _ in 0..3 {
        h.advance(60);
    }
    assert_eq!(texts(&h), ["run 1", "run 2", "run 3"]);
    let i = info(&h, &a, &id);
    assert_eq!((i.status, i.state), (Status::Done, Some(json!({ "n": 3 }))));
}

#[test]
fn a_script_that_returns_nothing_is_quiet_and_one_that_returns_something_unknown_fails_with_the_reason() {
    let (mut h, a) = setup();
    let quiet = make(&mut h, &a, code("quiet", json!({ "type": "every", "every": "1 minute" }), "return;"));
    let odd = make(&mut h, &a, code("odd", json!({ "type": "every", "every": "1 minute" }), "return { prompt: 'x' };"));
    h.advance(60);
    assert!(h.notified.is_empty());
    assert_eq!(info(&h, &a, &quiet).last_outcome, Some(Outcome::Fired));
    let i = info(&h, &a, &odd);
    assert_eq!(i.last_outcome, Some(Outcome::Failed));
    assert!(i.last_output.as_deref().is_some_and(|t| t.contains("prompt")), "{:?}", i.last_output);
}

#[test]
fn a_script_that_fails_three_times_in_a_row_pauses_the_automation_with_the_reason() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, code("boom", json!({ "type": "every", "every": "1 minute" }), "throw new Error('boom');"));
    h.advance(60);
    h.advance(60);
    assert_eq!(info(&h, &a, &id).status, Status::Active, "two failures are not enough");
    h.advance(60);
    let i = info(&h, &a, &id);
    assert_eq!(i.status, Status::Paused);
    assert!(matches!(&i.paused, Some(Paused::Reason { reason }) if reason.contains("3 failed runs") && reason.contains("boom")), "{:?}", i.paused);
    let before = h.engine.history(&a.key).len();
    h.advance(600);
    assert_eq!(h.engine.history(&a.key).len(), before, "paused: it does not run again");
}

#[test]
fn a_script_runs_with_the_event_it_was_woken_by_and_can_decline_it() {
    let (mut h, a) = setup();
    let source = "if (input.event.data.job !== 'lint') return; return { send: { prompt: 'lint failed on ' + input.event.data.request } };";
    make(&mut h, &a, json!({ "name": "only lint", "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "code", "code": source, "to": { "notify": true } } }));
    h.forge(&a, vec![failed_event("test", "test", "1")]);
    assert!(h.notified.is_empty(), "declined: nothing sent");
    h.forge(&a, vec![failed_event("lint", "test", "2")]);
    assert_eq!(texts(&h), ["lint failed on !565"]);
}

// ---- who may create what -------------------------------------------------------------------------------------------------------------------------

#[test]
fn an_agents_automation_arrives_paused_with_a_banner_and_only_the_window_resumes_it() {
    let (mut h, a) = setup();
    let by = Source::Agent { terminal: "t1".into(), name: "Claude Code".into() };
    let created = h.engine.create(request(notify_prompt("agent made", json!({ "type": "at", "at": "in 1 minute" }), "hello")), by, Some(&a.directory), &a.name, false, h.now).expect("created");
    h.run(created.outputs);
    let id = created.definition.id;
    let i = info(&h, &a, &id);
    assert_eq!(i.status, Status::Paused);
    assert_eq!(i.approval.as_ref().map(|b| b.words()).as_deref(), Some("created by Claude Code (t1) in alpha: review and resume"));
    h.advance(120);
    assert!(h.notified.is_empty(), "paused: nothing runs");
    let out = h.engine.resume(&id, None, h.now).expect("resumed");
    h.run(out);
    assert_eq!(info(&h, &a, &id).status, Status::Active);
    assert!(info(&h, &a, &id).approval.is_none());
}

#[test]
fn a_shell_command_runs_only_with_the_settings_switch_on_and_after_the_person_approved_that_command() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, json!({ "name": "build", "trigger": { "type": "every", "every": "1 minute" }, "action": { "type": "shell", "command": "make test" } }));
    h.advance(60);
    assert!(h.shells.is_empty(), "the switch is off");
    assert_eq!(info(&h, &a, &id).last_outcome, Some(Outcome::Disabled));
    h.engine.set_settings(Settings { allow_shell: true, ..Settings::default() }).expect("settings");
    h.advance(60);
    assert!(h.shells.is_empty(), "the command is not approved yet");
    h.engine.approve_shell(&id, h.now).expect("approved");
    h.advance(60);
    assert_eq!(h.shells, [(a.directory.clone(), "make test".to_owned())]);
    assert_eq!(info(&h, &a, &id).last_outcome, Some(Outcome::Fired));
}

#[test]
fn an_edited_shell_command_needs_approval_again() {
    let (mut h, a) = setup();
    h.engine.set_settings(Settings { allow_shell: true, ..Settings::default() }).expect("settings");
    let id = make(&mut h, &a, json!({ "name": "build", "trigger": { "type": "every", "every": "1 minute" }, "action": { "type": "shell", "command": "make test" } }));
    h.engine.approve_shell(&id, h.now).expect("approved");
    h.advance(60);
    assert_eq!(h.shells.len(), 1);
    let updated = h.engine.update(&id, request(json!({ "name": "build", "trigger": { "type": "every", "every": "1 minute" }, "action": { "type": "shell", "command": "make deploy" } })), Source::User, &a.name, h.now).expect("updated");
    h.run(updated.outputs);
    h.advance(60);
    assert_eq!(h.shells.len(), 1, "make deploy was never approved");
}
