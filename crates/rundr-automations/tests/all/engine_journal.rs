//! No message is sent twice because an engine stopped, and nothing is flooded after a long stop. herdr-core's `terminal.send` has no message id, so the engine writes down, before the call, that the call is
//! about to be made; an engine that stops between the call and its commit leaves that entry, and the next one settles it as "may have been sent" and never sends it again.

use crate::common;

use common::*;
use rundr_automations::engine::{Engine, RECOVERED};
use rundr_automations::model::{Outcome, Request, Source, Status};
use rundr_automations::store::Store;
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

fn on_checks() -> Value {
    json!({ "name": "fix it", "mode": "enter", "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "prompt", "prompt": "Job {job} failed in {stage}" } })
}

fn state(h: &Harness, w: &Workspace) -> rundr_automations::model::WorkspaceState {
    Store::at_home(h.dir.path()).load_state(&w.key, &w.name).expect("the state file")
}

/// The call was made, the engine stopped before it heard back: at the next start the event is consumed, the history says it may have been sent, and it is not sent again, however the event comes back.
#[test]
fn a_send_whose_answer_was_lost_with_the_engine_is_settled_as_may_have_been_sent_and_never_sent_again() {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    let id = make(&mut h, &a, on_checks());
    h.lose_next_send = true;
    h.forge(&a, vec![failed_event("test", "test", "e1")]);
    h.advance(1);
    assert_eq!(h.lose_sends.len(), 1, "the call was made: {:?}", h.lose_sends);
    assert_eq!(h.typed.len(), 0, "and never answered");
    let journal = state(&h, &a).inflight;
    assert_eq!(journal.len(), 1, "it was written down before the call: {journal:?}");
    assert_eq!((journal[0].automation.as_str(), journal[0].terminal.as_deref()), (id.as_str(), Some("t1")));
    // The engine is gone. A new one over the same files.
    h.lose_next_send = false;
    h.restart();
    h.now += 5_000;
    h.workspaces(std::slice::from_ref(&a));
    h.advance(120);
    assert!(h.typed.is_empty(), "the new engine did not send it again: {:?}", h.typed);
    let rows = h.engine.history(&a.key);
    let row = rows.iter().find(|r| r.output == RECOVERED).expect("a row that says it may have been sent");
    assert_eq!((row.outcome, row.delivered.as_ref().map(|d| d.uncertain), row.to.as_deref()), (Outcome::Fired, Some(true), Some("t1")));
    assert!(row.sent.as_deref().is_some_and(|t| t.contains("Job [job] failed")), "and what was being sent: {:?}", row.sent);
    let after = state(&h, &a);
    assert!(after.inflight.is_empty(), "the journal is settled");
    assert_eq!(after.automations[&id].run_count, 1);
    // The same event coming back (a replay of the request's state) is the same event: handled, not run.
    h.forge(&a, vec![failed_event("test", "test", "e1")]);
    h.advance(3_600);
    assert!(h.typed.is_empty(), "still not sent: {:?}", h.typed);
    // A different event is a different event.
    h.forge(&a, vec![failed_event("lint", "test", "e2")]);
    h.advance(120);
    assert_eq!(h.typed.len(), 1, "a new event is sent as usual");
}

/// A timer's slot the engine died in is used up: the restarted engine does not run it again as a late catch-up, and the next slot keeps the phase.
#[test]
fn a_timers_slot_whose_send_was_lost_with_the_engine_is_not_run_again_and_the_phase_is_kept() {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    let id = make(&mut h, &a, json!({ "name": "hourly", "mode": "enter", "trigger": { "type": "every", "every": "1 hour" }, "action": { "type": "prompt", "prompt": "Check the build." } }));
    let first = h.now + 3_600_000;
    h.lose_next_send = true;
    h.at(first);
    h.advance(1);
    assert_eq!(h.lose_sends.len(), 1, "the slot fired and its call was made");
    h.lose_next_send = false;
    h.restart();
    h.now = first + 5 * 60_000;
    h.workspaces(std::slice::from_ref(&a));
    h.advance(600);
    assert!(h.typed.is_empty(), "the slot that was being sent is not run again: {:?}", h.typed);
    let rt = &state(&h, &a).automations[&id];
    assert_eq!(rt.next_due_at, Some(first + 3_600_000), "the next slot is the one after it: the phase is kept");
    assert_eq!(rt.status, Status::Active);
    h.at(first + 3_600_000);
    h.advance(1);
    assert_eq!(h.typed.len(), 1, "and it runs at its next slot");
}

/// A one-shot (`at`) whose send was lost is done: it does not run late again.
#[test]
fn a_one_shot_whose_send_was_lost_with_the_engine_is_done() {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    let id = make(&mut h, &a, json!({ "name": "once", "mode": "enter", "trigger": { "type": "at", "at": "in 10 minutes" }, "action": { "type": "prompt", "prompt": "Once." } }));
    h.lose_next_send = true;
    h.at(h.now + 11 * 60_000);
    h.advance(1);
    assert_eq!(h.lose_sends.len(), 1);
    h.lose_next_send = false;
    h.restart();
    h.now += 60_000;
    h.workspaces(std::slice::from_ref(&a));
    h.advance(600);
    assert!(h.typed.is_empty(), "an `at` that was being sent is not sent again");
    assert_eq!(state(&h, &a).automations[&id].status, Status::Done);
    let _: Option<&Engine> = None;
}

/// A hand edit of a state file with a journal for an automation that is gone does nothing: the entry is dropped, not turned into a run.
#[test]
fn a_journal_entry_for_an_automation_that_no_longer_exists_is_dropped() {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    let id = make(&mut h, &a, on_checks());
    h.lose_next_send = true;
    h.forge(&a, vec![failed_event("test", "test", "e1")]);
    h.advance(1);
    h.lose_next_send = false;
    h.engine.delete(&id, h.now).expect("deleted");
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    assert!(h.engine.history(&a.key).iter().all(|r| r.output != RECOVERED));
    assert!(state(&h, &a).inflight.is_empty());
}

/// What was missed while the engine was down is not a flood: a replay whose request has been quiet for more than six hours is **recorded** in the history and not sent; a shorter downtime still
/// delivers what is still true.
#[test]
fn a_replay_older_than_the_stated_age_is_recorded_not_sent_and_a_recent_one_is_delivered() {
    for (hours_ago, sent) in [(12i64, false), (2, true)] {
        let mut h = Harness::new();
        let a = ws("alpha");
        h.workspaces(std::slice::from_ref(&a));
        make(&mut h, &a, on_checks());
        // It listened: the request was green.
        h.read(&a, watched("h1", &[], &[], None));
        // Down for a while; a job failed meanwhile.
        h.restart();
        h.now += 14 * 3_600_000;
        h.workspaces(std::slice::from_ref(&a));
        let mut read = watched("h1", &[("test", "test")], &[], None);
        read.details.updated_at = Some((h.now / 1000) - hours_ago * 3600);
        h.read(&a, read);
        h.advance(120);
        assert_eq!(!h.typed.is_empty(), sent, "{hours_ago} h old: sent = {sent}: {:?}", h.typed);
        if !sent {
            let row = h.engine.history(&a.key).into_iter().find(|r| r.output.starts_with("Recorded, not sent")).expect("a row that says it was recorded and not sent");
            assert_eq!((row.outcome, row.replayed), (Outcome::Skipped, true));
            assert!(row.output.contains("12 hours ago") && row.output.contains("6 hours"), "{}", row.output);
        }
    }
}
