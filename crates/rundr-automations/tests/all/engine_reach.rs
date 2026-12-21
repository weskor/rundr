//! What Task C added to the engine, end to end with fakes: replay of a `forge` watch from its saved cursor (ported from OpenCode's `automation-event.test.ts`: "replaying from the last committed
//! event", "each from its last committed cursor", "pause, restart, resume", "checkpoints an accepted handoff across a pause", "pause cancels a prompt still preparing", "does not checkpoint a rejected
//! handoff"), a fresh agent in a new tab (named after the automation, a new one each run, capped, given up on when it never comes up), a message the person skips or asks for now.

use crate::common;

use common::*;
use rundr_automations::deliver::{First, Reach, View};
use rundr_automations::gate::{Cause, Why};
use rundr_automations::model::{Delivered, Info, Outcome, Request, Source, Status};
use rundr_automations::report::Rest;
use rundr_automations::sources::forge::translate;
use rundr_automations::workspace::Workspace;
use rundr_explain::forge::events::{Event as Forge, Job};
use rundr_explain::forge::watch::Watched;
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

/// "When a check fails, send its name": a prompt to the workspace's agent, on send mode.
fn on_failed(h: &mut Harness, w: &Workspace) -> String {
    make(h, w, json!({ "name": "fix it", "mode": "enter", "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "prompt", "prompt": "Fix {job}." } }))
}

fn job(name: &str) -> Job {
    Job { name: name.into(), stage: Some("test".into()) }
}

/// The failing jobs of a read, each in the `test` stage.
fn failing<'a>(names: &[&'a str]) -> Vec<(&'a str, &'static str)> {
    names.iter().map(|n| (*n, "test")).collect()
}

/// What the app does with a poll that found news: the events the watcher raised, then the full read.
fn poll(h: &mut Harness, w: &Workspace, read: Watched, events: Vec<Forge>) {
    let made = translate(&read, &events, h.now);
    if !made.is_empty() {
        h.forge(w, made);
    }
    h.read(w, read);
}

fn restart(h: &mut Harness, w: &Workspace) {
    h.restart();
    h.workspaces(std::slice::from_ref(w));
}

/// What a typed message is about: the job of its data block (`"job":"lint"`), else the login (`"login":"bo"`). The instruction is the person's words, then the event as untrusted data.
fn about(text: &str) -> String {
    for key in ["\"job\":\"", "\"login\":\""] {
        if let Some(i) = text.find(key) {
            let rest = &text[i + key.len()..];
            return rest[..rest.find('"').unwrap_or(rest.len())].to_owned();
        }
    }
    text.to_owned()
}

fn texts(h: &Harness) -> Vec<String> {
    h.typed.iter().map(|t| about(&t.text)).collect()
}

fn replayed(h: &Harness, w: &Workspace) -> Vec<bool> {
    h.engine.history(&w.key).iter().map(|r| r.replayed).collect()
}

// ---- replay ----------------------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_restart_replays_from_the_last_committed_state_and_only_what_was_not_seen() {
    let (mut h, a) = setup();
    let id = on_failed(&mut h, &a);
    h.read(&a, watched("h1", &[], &[], None));
    poll(&mut h, &a, watched("h1", &failing(&["lint"]), &[], None), vec![Forge::ChecksFailed { jobs: vec![job("lint")] }]);
    assert_eq!(texts(&h), ["lint"]);
    assert_eq!(info(&h, &a, &id).run_count, 1);
    // rundr is closed; meanwhile e2e failed too. The start reads the request: lint is what it was (seen), e2e is news.
    h.advance(120);
    restart(&mut h, &a);
    h.advance(120);
    h.read(&a, watched("h1", &failing(&["lint", "e2e"]), &[], None));
    assert_eq!(texts(&h), ["lint", "e2e"], "only the job that was not seen is delivered");
    assert_eq!(info(&h, &a, &id).run_count, 2);
    assert_eq!(replayed(&h, &a), [false, true], "the history says which one was replayed");
    // Another start over the same request: nothing is new, nothing is delivered again.
    h.advance(120);
    restart(&mut h, &a);
    h.read(&a, watched("h1", &failing(&["lint", "e2e"]), &[], None));
    assert_eq!(h.typed.len(), 2);
    assert_eq!(info(&h, &a, &id).run_count, 2);
}

#[test]
fn a_request_that_appears_after_an_empty_look_is_news_from_its_first_read_and_told_once() {
    let (mut h, a) = setup();
    let id = on_failed(&mut h, &a);
    h.empty(&a);
    // The poller tells it live (the failure of the first read), and the full read follows: the cursor, listening, takes it without telling it again.
    poll(&mut h, &a, watched("h1", &failing(&["lint"]), &[], None), vec![Forge::ChecksFailed { jobs: vec![job("lint")] }]);
    assert_eq!(texts(&h), ["lint"]);
    assert_eq!(replayed(&h, &a), [false]);
    h.advance(90);
    h.read(&a, watched("h1", &failing(&["lint"]), &[], None));
    assert_eq!(h.typed.len(), 1);
    assert_eq!(info(&h, &a, &id).run_count, 1);
}

#[test]
fn a_cursor_that_read_no_request_replays_what_failed_in_the_request_that_appeared_while_rundr_was_closed() {
    let (mut h, a) = setup();
    on_failed(&mut h, &a);
    h.empty(&a);
    h.advance(120);
    restart(&mut h, &a);
    h.advance(120);
    // The poller of the new run has no memory (its first read is a baseline, no live event); the cursor knew the branch had none, so the failure is replayed once.
    h.read(&a, watched("h1", &failing(&["lint"]), &[], None));
    assert_eq!(texts(&h), ["lint"]);
    assert_eq!(replayed(&h, &a), [true]);
    h.advance(120);
    restart(&mut h, &a);
    h.read(&a, watched("h1", &failing(&["lint"]), &[], None));
    assert_eq!(h.typed.len(), 1, "not again after another start");
}

#[test]
fn a_request_met_with_no_cursor_is_a_baseline_and_an_empty_look_does_not_reset_a_cursor_that_has_a_request() {
    let (mut h, a) = setup();
    on_failed(&mut h, &a);
    // No cursor and no empty look: the first read is a baseline, whatever is failing in it.
    h.read(&a, watched("h1", &failing(&["lint"]), &[], None));
    assert!(h.typed.is_empty());
    // An empty look (the request was closed and not replaced) leaves the cursor of that request alone: the same failure is not news when it is read again.
    h.empty(&a);
    h.read(&a, watched("h1", &failing(&["lint"]), &[], None));
    assert!(h.typed.is_empty());
}

#[test]
fn four_restarts_each_replay_from_the_cursor_the_one_before_committed() {
    let (mut h, a) = setup();
    let id = on_failed(&mut h, &a);
    h.read(&a, watched("h1", &[], &[], None));
    let mut names: Vec<String> = Vec::new();
    for run in 1..=4 {
        h.advance(120);
        restart(&mut h, &a);
        names.push(format!("job{run}"));
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        h.read(&a, watched("h1", &failing(&refs), &[], None));
        assert_eq!(h.typed.len(), run, "run {run}: one new message");
        assert_eq!(h.last_text().map(about), Some(format!("job{run}")));
        assert_eq!(info(&h, &a, &id).run_count, run as u64);
        }
}

#[test]
fn what_happens_while_it_is_paused_is_replayed_once_when_it_is_resumed_and_not_again_after_a_restart() {
    let (mut h, a) = setup();
    let id = on_failed(&mut h, &a);
    h.read(&a, watched("h1", &[], &[], None));
    let out = h.engine.pause(&id, None, h.now).unwrap();
    h.run(out);
    h.advance(5);
    h.read(&a, watched("h1", &failing(&["lint"]), &[], None));
    assert!(h.typed.is_empty(), "paused: nothing is delivered");
    h.advance(70);
    let out = h.engine.resume(&id, None, h.now).unwrap();
    h.run(out);
    assert_eq!(texts(&h), ["lint"], "resumed: the failing check is still true and was not seen");
    let out = h.engine.resume(&id, None, h.now).unwrap();
    h.run(out);
    h.read(&a, watched("h1", &failing(&["lint"]), &[], None));
    assert_eq!(h.typed.len(), 1, "once");
    h.advance(120);
    restart(&mut h, &a);
    h.read(&a, watched("h1", &failing(&["lint"]), &[], None));
    assert_eq!(h.typed.len(), 1, "and not again after a restart");
    assert_eq!(replayed(&h, &a), [true]);
    let out = h.engine.delete(&id, h.now).unwrap();
    h.run(out);
    h.read(&a, watched("h1", &failing(&["lint", "e2e"]), &[], None));
    assert_eq!(h.typed.len(), 1, "deleted: nothing");
}

#[test]
fn an_accepted_message_is_checkpointed_across_a_pause_and_not_replayed_on_resume() {
    let (mut h, a) = setup();
    let id = on_failed(&mut h, &a);
    h.read(&a, watched("h1", &[], &[], None));
    poll(&mut h, &a, watched("h1", &failing(&["lint"]), &[], None), vec![Forge::ChecksFailed { jobs: vec![job("lint")] }]);
    assert_eq!(h.typed.len(), 1);
    let out = h.engine.pause(&id, None, h.now).unwrap();
    h.run(out);
    h.advance(70);
    let out = h.engine.resume(&id, None, h.now).unwrap();
    h.run(out);
    assert_eq!(h.typed.len(), 1, "what was accepted is not delivered again");
    assert_eq!(info(&h, &a, &id).run_count, 1);
}

#[test]
fn a_message_that_was_waiting_when_it_was_paused_is_not_lost_and_not_delivered_while_paused() {
    let (mut h, a) = setup();
    let id = on_failed(&mut h, &a);
    h.read(&a, watched("h1", &[], &[], None));
    h.views.insert(a.key.clone(), View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), ready: Err(Why::new(Cause::Away, "not available on vps: the connection dropped")) }], default: Some("t1".into()), ..View::default() });
    poll(&mut h, &a, watched("h1", &failing(&["lint"]), &[], None), vec![Forge::ChecksFailed { jobs: vec![job("lint")] }]);
    assert!(h.typed.is_empty());
    assert_eq!(info(&h, &a, &id).waiting.as_deref(), Some("not available on vps: the connection dropped"));
    let out = h.engine.pause(&id, None, h.now).unwrap();
    h.run(out);
    h.views.insert(a.key.clone(), agent_view());
    h.advance(70);
    assert!(h.typed.is_empty(), "paused: not delivered, though the terminal can be reached now");
    let out = h.engine.resume(&id, None, h.now).unwrap();
    h.run(out);
    assert_eq!(texts(&h), ["lint"], "the pause let it go without accepting it: the cursor went back and the resume replays it, once");
    assert_eq!(replayed(&h, &a), [true]);
}

#[test]
fn a_message_that_could_not_be_typed_does_not_move_the_cursor_and_is_replayed_after_a_restart() {
    let (mut h, a) = setup();
    let id = on_failed(&mut h, &a);
    h.read(&a, watched("h1", &[], &[], None));
    h.type_fails = Some("the terminal went away".into());
    poll(&mut h, &a, watched("h1", &failing(&["lint"]), &[], None), vec![Forge::ChecksFailed { jobs: vec![job("lint")] }]);
    assert!(h.typed.is_empty());
    assert_eq!(info(&h, &a, &id).run_count, 0, "a failed send commits nothing");
    // rundr stops before the message could be typed.
    h.type_fails = None;
    h.advance(120);
    restart(&mut h, &a);
    h.read(&a, watched("h1", &failing(&["lint"]), &[], None));
    assert_eq!(texts(&h), ["lint"], "the event was not accepted, so the restart replays it");
    assert_eq!(info(&h, &a, &id).run_count, 1);
}

#[test]
fn a_new_automation_does_not_act_on_what_was_already_there() {
    let (mut h, a) = setup();
    h.read(&a, watched("h1", &failing(&["lint"]), &[], None));
    let id = on_failed(&mut h, &a);
    h.read(&a, watched("h1", &failing(&["lint"]), &[], None));
    assert!(h.typed.is_empty(), "no cursor yet: it fills one in");
    h.read(&a, watched("h1", &failing(&["lint", "e2e"]), &[], None));
    assert_eq!(info(&h, &a, &id).run_count, 0, "live news comes through the watcher's own events, not the replay");
    assert!(h.typed.is_empty());
}

#[test]
fn comments_that_came_while_it_was_away_are_replayed_while_something_is_unresolved_and_not_when_everything_is() {
    for (unresolved, delivered) in [(Some(2), 1), (None, 1), (Some(0), 0)] {
        let (mut h, a) = setup();
        let id = make(&mut h, &a, json!({ "name": "comments", "mode": "enter", "trigger": { "type": "event", "server": "forge", "event": "comment.created" }, "action": { "type": "prompt", "prompt": "Comment from {login}." } }));
        h.read(&a, watched("h1", &[], &[("n1", "ana")], None));
        let out = h.engine.pause(&id, None, h.now).unwrap();
        h.run(out);
        h.advance(5);
        h.read(&a, watched("h1", &[], &[("n1", "ana"), ("n2", "bo")], unresolved));
        h.advance(70);
        let out = h.engine.resume(&id, None, h.now).unwrap();
        h.run(out);
        assert_eq!(h.typed.len(), delivered, "unresolved {unresolved:?}: {:?}", texts(&h));
        if delivered == 1 {
            assert_eq!(h.last_text().map(about).as_deref(), Some("bo"));
        }
    }
}

#[test]
fn agent_and_git_events_are_not_replayed() {
    let (mut h, a) = setup();
    let id = make(&mut h, &a, json!({ "name": "stopped", "trigger": { "type": "event", "server": "agent", "event": "stopped" }, "action": { "type": "prompt", "prompt": "It stopped." } }));
    let out = h.engine.pause(&id, None, h.now).unwrap();
    h.run(out);
    h.advance(5);
    let out = h.engine.resume(&id, None, h.now).unwrap();
    h.run(out);
    assert!(h.typed.is_empty(), "an agent that stopped while it was paused is not told on resume: those events are edges, with no state to compare");
}

// ---- a fresh agent ------------------------------------------------------------------------------------------------------------------------------

fn fresh(h: &mut Harness, w: &Workspace, mode: &str) -> String {
    make(h, w, json!({ "name": "pipeline helper", "mode": mode, "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "prompt", "prompt": "Fix {job}.", "to": { "subagent": "claude" } } }))
}

fn fail(h: &mut Harness, w: &Workspace, job: &str) {
    h.forge(w, vec![failed_event(job, "test", job)]);
}

#[test]
fn a_fresh_agent_is_started_in_a_tab_named_after_the_automation_each_run_and_its_run_records_where() {
    let (mut h, a) = setup();
    // The core had a template for it and sent the first message itself.
    h.first = First::Sent(Delivered { status: Some("idle".into()), started: Some(true), turn: 0, changed: false, uncertain: false });
    let id = fresh(&mut h, &a, "enter");
    fail(&mut h, &a, "lint");
    let first = h.spawned[0].2.clone().expect("the prompt is the task the core sends as its first message");
    assert!(first.starts_with("Fix [job]. ") && about(&first) == "lint", "with Enter: the prompt is its task: {first}");
    assert_eq!((h.spawned.len(), h.spawned[0].0.as_str(), h.spawned[0].1.as_str()), (1, a.key.as_str(), "claude"));
    assert_eq!(h.spawned_as, [("pipeline helper".to_owned(), id.clone())], "the tab is named after the automation");
    let runs = h.engine.history(&a.key);
    assert_eq!((runs[0].to.as_deref(), runs[0].outcome), (Some("t101"), Outcome::Fired), "the run records the terminal's address");
    h.advance(61);
    fail(&mut h, &a, "e2e");
    assert_eq!(h.spawned.len(), 2, "a new agent each run");
    assert_eq!(h.engine.history(&a.key)[1].to.as_deref(), Some("t102"));
    assert_eq!(info(&h, &a, &id).run_count, 2);
}

#[test]
fn a_fresh_agent_in_wait_mode_is_started_bare_and_the_prompt_is_held_for_its_terminal() {
    let (mut h, a) = setup();
    fresh(&mut h, &a, "wait");
    fail(&mut h, &a, "lint");
    assert_eq!(h.spawned, [(a.key.clone(), "claude".to_owned(), None)], "started bare: the core is asked to send nothing");
    assert!(h.typed.is_empty(), "nothing is sent");
    let held = h.engine.held_in(&a.key);
    assert_eq!(held.len(), 1);
    assert_eq!((held[0].terminal.as_str(), about(&held[0].text).as_str()), ("t101", "lint"), "held for the new terminal");
    assert_eq!(h.engine.history(&a.key)[0].to.as_deref(), Some("t101"));
}

/// The program was started alone (no template for it): its message goes the way any message does, once the core says the terminal is idle. No guess is made about how long it takes.
#[test]
fn a_fresh_agent_without_a_template_gets_its_first_message_once_the_core_says_it_is_idle() {
    let (mut h, a) = setup();
    fresh(&mut h, &a, "enter");
    fail(&mut h, &a, "lint");
    assert_eq!(h.spawned.len(), 1);
    assert!(h.typed.is_empty(), "not yet: it has not reported");
    h.advance(10);
    assert!(h.typed.is_empty());
    h.views.insert(a.key.clone(), View { agents: vec![Reach { address: "t101".into(), name: "Claude Code".into(), ready: Ok(Rest::Idle) }], default: Some("t101".into()), ..View::default() });
    h.advance(1);
    assert_eq!(h.typed.len(), 1);
    assert_eq!((h.typed[0].terminal.as_str(), about(&h.typed[0].text).as_str()), ("t101", "lint"), "sent to the new terminal, once");
    assert_eq!(h.engine.history(&a.key)[0].to.as_deref(), Some("t101"));
}

#[test]
fn past_the_cap_of_open_tabs_a_run_is_skipped_with_the_reason_and_its_event_is_consumed() {
    let (mut h, a) = setup();
    let id = fresh(&mut h, &a, "enter");
    h.views.insert(a.key.clone(), View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), ready: Ok(Rest::Idle) }], default: Some("t1".into()), fresh_open: 3, fresh_cap: Some(3), ..View::default() });
    fail(&mut h, &a, "lint");
    assert!(h.spawned.is_empty(), "no fourth tab");
    let i = info(&h, &a, &id);
    assert_eq!((i.last_outcome, i.run_count), (Some(Outcome::Skipped), 0));
    assert!(i.last_output.as_deref().is_some_and(|o| o.contains("3 agents started by automations are still open") && o.contains("the limit is 3")), "{:?}", i.last_output);
    assert_eq!(h.engine.history(&a.key)[0].outcome, Outcome::Skipped);
    // Closing one makes room: the next event starts an agent (the skipped one is not started late).
    h.views.insert(a.key.clone(), View { fresh_open: 2, fresh_cap: Some(3), ..agent_view() });
    h.advance(61);
    fail(&mut h, &a, "e2e");
    assert_eq!(h.spawned.len(), 1);
    assert_eq!(h.spawned[0].2.as_deref().map(about).as_deref(), Some("e2e"));
}

#[test]
fn a_fresh_agent_that_never_reports_pauses_the_automation_after_ten_minutes_with_the_reason_and_keeps_the_event() {
    let (mut h, a) = setup();
    let id = fresh(&mut h, &a, "enter");
    fail(&mut h, &a, "lint");
    assert_eq!(h.spawned.len(), 1);
    h.views.insert(a.key.clone(), View { agents: vec![Reach { address: "t101".into(), name: "Claude Code".into(), ready: Err(Why::new(Cause::Unknown, "Claude Code has not reported a status, so rundr cannot tell that it is at its input line")) }], default: Some("t101".into()), ..View::default() });
    h.advance(599);
    assert_eq!(info(&h, &a, &id).status, Status::Active, "not yet: nothing is guessed about how long it takes to start");
    h.advance(1);
    let i = info(&h, &a, &id);
    assert_eq!(i.status, Status::Paused);
    let reason = match &i.paused {
        Some(rundr_automations::model::Paused::Reason { reason }) => reason.clone(),
        other => panic!("paused with a reason: {other:?}"),
    };
    assert!(reason.starts_with("could not be delivered for 10 minutes: Claude Code has not reported a status"), "{reason}");
    assert!(h.typed.is_empty());
    // The event is kept: resumed, it starts another agent for it.
    let out = h.engine.resume(&id, Some(&a.key), h.now).unwrap();
    h.run(out);
    assert_eq!(h.spawned.len(), 2, "run again on resume");
}

// ---- what the person can do about a message that waits --------------------------------------------------------------------------------------------

#[test]
fn skip_this_event_passes_over_a_message_that_waits_and_deliver_now_asks_for_one_that_waits_for_its_minute() {
    let (mut h, a) = setup();
    let id = on_failed(&mut h, &a);
    fail(&mut h, &a, "lint");
    assert_eq!(h.typed.len(), 1);
    // A second message, a few seconds later, waits for the minute between messages.
    h.advance(5);
    fail(&mut h, &a, "e2e");
    assert_eq!(h.typed.len(), 1);
    assert_eq!(info(&h, &a, &id).waiting.as_deref(), Some("sent less than a minute ago"));
    // Deliver now: it does not wait for the minute.
    let outs = h.engine.deliver_now(&a.key, h.now);
    h.run(outs);
    assert_eq!(texts(&h), ["lint", "e2e"]);
    // Another one waits, and the person skips it.
    h.advance(5);
    fail(&mut h, &a, "unit");
    assert_eq!(h.typed.len(), 2);
    let out = h.engine.skip_waiting(&id, &a.key, h.now).expect("something waits");
    h.run(out);
    let i = info(&h, &a, &id);
    assert_eq!((i.last_outcome, i.waiting), (Some(Outcome::Skipped), None));
    assert!(i.last_output.as_deref().is_some_and(|o| o.starts_with("skipped by you")), "{:?}", i.last_output);
    h.advance(120);
    assert_eq!(h.typed.len(), 2, "a skipped event is never delivered later");
    assert!(h.engine.skip_waiting(&id, &a.key, h.now).is_err(), "nothing waits any more");
}

