//! What Task C added to the engine, end to end with fakes: replay of a `forge` watch from its saved cursor (ported from OpenCode's `automation-event.test.ts`: "replaying from the last committed
//! event", "each from its last committed cursor", "pause, restart, resume", "checkpoints an accepted handoff across a pause", "pause cancels a prompt still preparing", "does not checkpoint a rejected
//! handoff"), a fresh agent in a new tab (named after the automation, a new one each run, capped, given up on when it never comes up), a message the person skips or asks for now.

mod common;

use common::*;
use rundr_automations::deliver::{Reach, View};
use rundr_automations::gate::{Cause, Why};
use rundr_automations::model::{Info, Outcome, Request, Source, Status};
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

/// "When a check fails, type its name": a prompt to the workspace's agent, waiting for the person.
fn on_failed(h: &mut Harness, w: &Workspace) -> String {
    make(h, w, json!({ "name": "fix it", "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "prompt", "prompt": "Fix {job}." } }))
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
    h.person_submits();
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
        h.person_submits();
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
    h.views.insert(a.key.clone(), View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), blocked: Some(Why::new(Cause::Away, "not available on vps: the connection dropped")) }], default: Some("t1".into()), ..View::default() });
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
        let id = make(&mut h, &a, json!({ "name": "comments", "trigger": { "type": "event", "server": "forge", "event": "comment.created" }, "action": { "type": "prompt", "prompt": "Comment from {login}." } }));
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
    let id = fresh(&mut h, &a, "enter");
    fail(&mut h, &a, "lint");
    let first = h.spawned[0].2.clone().expect("the prompt is its first message");
    assert!(first.starts_with("Fix [job]. ") && about(&first) == "lint", "with Enter: the prompt is its first message: {first}");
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
fn a_fresh_agent_without_enter_is_typed_the_prompt_only_once_it_is_an_agent() {
    let (mut h, a) = setup();
    fresh(&mut h, &a, "wait");
    fail(&mut h, &a, "lint");
    assert_eq!(h.spawned, [(a.key.clone(), "claude".to_owned(), None)], "started bare");
    assert!(h.typed.is_empty(), "not yet: it has not come up");
    h.advance(10);
    assert!(h.typed.is_empty());
    h.views.insert(a.key.clone(), View { agents: vec![Reach { address: "t101".into(), name: "Claude Code".into(), blocked: None }], default: Some("t101".into()), ready: vec!["t101".into()], ..View::default() });
    h.advance(1);
    assert_eq!(h.typed.len(), 1);
    assert_eq!((h.typed[0].terminal.as_str(), about(&h.typed[0].text).as_str(), h.typed[0].enter), ("t101", "lint", false), "typed into the new terminal, no Enter");
    assert_eq!(h.engine.history(&a.key)[0].to.as_deref(), Some("t101"));
}

#[test]
fn past_the_cap_of_open_tabs_a_run_is_skipped_with_the_reason_and_its_event_is_consumed() {
    let (mut h, a) = setup();
    let id = fresh(&mut h, &a, "enter");
    h.views.insert(a.key.clone(), View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), blocked: None }], default: Some("t1".into()), fresh_open: 3, fresh_cap: Some(3), ..View::default() });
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
fn a_fresh_agent_that_never_comes_up_pauses_the_automation_with_the_reason_and_keeps_the_event() {
    let (mut h, a) = setup();
    let id = fresh(&mut h, &a, "wait");
    fail(&mut h, &a, "lint");
    assert_eq!(h.spawned.len(), 1);
    h.advance(80);
    assert_eq!(info(&h, &a, &id).status, Status::Active, "not yet: it may still be starting");
    h.advance(20);
    let i = info(&h, &a, &id);
    assert_eq!(i.status, Status::Paused);
    let reason = match &i.paused {
        Some(rundr_automations::model::Paused::Reason { reason }) => reason.clone(),
        other => panic!("paused with a reason: {other:?}"),
    };
    assert!(reason.contains("did not report itself as an agent within 90 seconds of starting in t101"), "{reason}");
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
    assert_eq!(info(&h, &a, &id).waiting.as_deref(), Some("told less than a minute ago"));
    // Deliver now: it does not wait for the minute.
    h.person_submits();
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

/// A message that waits carries the cause it waits for ([`rundr_automations::engine::Engine::waiting_why`]), and the cause says what the row offers: "Deliver now" only where trying again right now
/// could work, "Show terminal" where something on the terminal is in the way, and neither where nothing can be done from there.
#[test]
fn a_message_that_waits_carries_the_cause_it_waits_for_and_each_cause_offers_what_could_help() {
    let blocked = |cause| {
        let mut view = agent_view();
        view.agents[0].blocked = Some(Why::new(cause, "words"));
        view
    };
    // (what is the matter, whether "Deliver now" is offered, whether "Show terminal" is)
    for (case, deliver_now, show_terminal) in [("question", false, true), ("draft", false, true), ("unknown", false, true), ("away", false, false), ("retry", true, false), ("gap", true, false)] {
        let (mut h, a) = setup();
        let id = on_failed(&mut h, &a);
        match case {
            "question" => h.term(&a, "t1").question = true,
            "draft" => h.term(&a, "t1").input = "half a thought".into(),
            "unknown" => {
                h.views.insert(a.key.clone(), blocked(Cause::Unknown));
            }
            "away" => {
                h.views.insert(a.key.clone(), blocked(Cause::Away));
            }
            "retry" => h.type_fails = Some("the terminal went away".into()),
            _ => {}
        }
        fail(&mut h, &a, "lint");
        if case == "gap" {
            h.advance(5);
            fail(&mut h, &a, "e2e");
        }
        let why = h.engine.waiting_why(&a.key, &id).unwrap_or_else(|| panic!("{case}: the message waits"));
        let expected = match case {
            "question" => matches!(why.cause, Cause::Asks(_)),
            "draft" => why.cause == Cause::TextOnLine,
            "unknown" => why.cause == Cause::Unknown,
            "away" => why.cause == Cause::Away,
            "retry" => why.cause == Cause::Retry,
            _ => why.cause == Cause::Gap,
        };
        assert!(expected, "{case}: {why:?}");
        let offers = why.cause.offers();
        assert_eq!((offers.deliver_now, offers.show_terminal), (deliver_now, show_terminal), "{case}: {why:?}");
        assert_eq!(info(&h, &a, &id).waiting.as_deref(), Some(why.words.as_str()), "{case}: the words the list row's text is made of are the cause's own");
    }
}
