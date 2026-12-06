//! Messages held for the person (Hold for me) and the turn an automation waits for, end to end with fakes: a hold survives a restart, expires, is discarded or sent and each is in the history; a send
//! that was in flight when rundr closed is a failure that says so; a one-shot automation that waits for its turn is done when the turn has ended.

use crate::common;

use common::*;
use rundr_automations::engine::{HeldAction, Input};
use rundr_automations::model::{Outcome, Request, Settings, Source, Status};
use rundr_automations::workspace::Workspace;
use serde_json::{Value, json};

fn make(h: &mut Harness, w: &Workspace, v: Value) -> String {
    let request: Request = serde_json::from_value(v).expect("a request");
    let created = h.engine.create(request, Source::User, Some(&w.directory), &w.name, false, h.now).expect("created");
    h.run(created.outputs);
    created.definition.id
}

fn on_failed(mode: &str, extra: Value) -> Value {
    let mut v = json!({ "name": "fix it", "mode": mode, "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "prompt", "prompt": "Fix {job}." } });
    if let (Some(m), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        m.extend(e.clone());
    }
    v
}

fn setup(mode: &str) -> (Harness, Workspace, String) {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    let id = make(&mut h, &a, on_failed(mode, json!({})));
    (h, a, id)
}

fn act(h: &mut Harness, a: &Workspace, action: HeldAction) {
    h.feed(Input::Held { workspace: a.key.clone(), terminal: "t1".into(), now: h.now, action });
}

fn outputs(h: &Harness, a: &Workspace) -> Vec<String> {
    h.engine.history(&a.key).iter().map(|r| r.output.clone()).collect()
}

#[test]
fn what_is_held_survives_a_restart_and_is_still_the_persons_to_send_edit_or_discard() {
    let (mut h, a, _) = setup("wait");
    h.forge(&a, vec![failed_event("lint", "test", "e1")]);
    h.forge(&a, vec![failed_event("unit", "test", "e2")]);
    let before = h.engine.held_in(&a.key);
    assert_eq!((before.len(), before[0].items.len()), (1, 2));
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    let after = h.engine.held_in(&a.key);
    assert_eq!(after.len(), 1, "the file kept it");
    assert_eq!(after[0].items.iter().map(|i| i.text.clone()).collect::<Vec<_>>(), before[0].items.iter().map(|i| i.text.clone()).collect::<Vec<_>>(), "in the same order");
    assert!(h.typed.is_empty() && h.held_sent.is_empty(), "a restart sends nothing");
    // Edit: the dialog's text goes in place of them, as one message.
    act(&mut h, &a, HeldAction::Edit);
    assert_eq!(h.engine.held_for("t1").map(|v| v.phase), Some(rundr_automations::engine::HeldPhase::Editing));
    act(&mut h, &a, HeldAction::EditDone("Look at lint only".into()));
    assert_eq!(h.held_sent, [(a.key.clone(), "t1".to_owned(), "Look at lint only".to_owned())]);
    assert!(h.engine.held_in(&a.key).is_empty());
    assert!(outputs(&h, &a).last().is_some_and(|o| o.starts_with("Held message sent by you")), "{:?}", outputs(&h, &a));
}

#[test]
fn discarding_drops_the_messages_and_the_history_says_so() {
    let (mut h, a, _) = setup("wait");
    h.forge(&a, vec![failed_event("lint", "test", "e1")]);
    act(&mut h, &a, HeldAction::Discard);
    assert!(h.engine.held_in(&a.key).is_empty() && h.held_sent.is_empty());
    let last = h.engine.history(&a.key).pop().expect("a row");
    assert!(last.held && last.output == "Held message discarded by you", "{last:?}");
    assert_eq!(last.outcome, Outcome::Skipped);
}

/// The Discard confirm names what was held when it asked: a message that arrived between the question and the yes is not discarded unseen, and the engine says so.
#[test]
fn a_message_that_arrives_between_the_question_and_the_yes_is_not_discarded() {
    use rundr_automations::engine::{By, Command, stamp};
    let (mut h, a, _) = setup("wait");
    h.forge(&a, vec![failed_event("lint", "test", "e1")]);
    let asked = stamp(&h.engine.held_of(&a.key, "t1").expect("held").items);
    h.forge(&a, vec![failed_event("unit", "test", "e2")]);
    let yes = |asked: &str| Command::Held { workspace: a.key.clone(), terminal: "t1".into(), action: HeldAction::DiscardAsked(asked.to_owned()) };
    let why = h.engine.command(By::Window, yes(&asked), h.now).expect_err("what is held is not what was asked about");
    assert!(why.contains("changed since you were asked"), "{why}");
    assert_eq!(h.engine.held_in(&a.key)[0].items.len(), 2, "nothing was discarded");
    let now_asked = stamp(&h.engine.held_of(&a.key, "t1").expect("held").items);
    let (_, outs) = h.engine.command(By::Window, yes(&now_asked), h.now).expect("what was asked about is discarded");
    h.run(outs);
    assert!(h.engine.held_in(&a.key).is_empty());
}

/// Send and Edit carry what the strip showed, as Discard does: a second automation's message that arrived after the strip was drawn is not sent unseen, nor opened as if it were what was seen.
#[test]
fn a_message_that_arrives_between_the_strip_and_the_press_is_not_sent_or_opened_unseen() {
    use rundr_automations::engine::{By, Command, HeldPhase, stamp};
    let (mut h, a, _) = setup("wait");
    h.forge(&a, vec![failed_event("lint", "test", "e1")]);
    let shown = stamp(&h.engine.held_of(&a.key, "t1").expect("held").items);
    h.forge(&a, vec![failed_event("unit", "test", "e2")]);
    let press = |action: HeldAction| Command::Held { workspace: a.key.clone(), terminal: "t1".into(), action };
    for (action, words) in [(HeldAction::SendAsked(shown.clone()), "so nothing was sent"), (HeldAction::EditAsked(shown.clone()), "so nothing was opened"), (HeldAction::SendAsked(String::new()), "so nothing was sent")] {
        let why = h.engine.command(By::Window, press(action), h.now).expect_err("what is held is not what was shown");
        assert!(why.contains("changed since you were shown it") && why.contains(words), "{why}");
        assert_eq!(h.engine.held_in(&a.key)[0].items.len(), 2, "both are still held");
        assert_eq!(h.engine.held_for("t1").map(|v| v.phase), Some(HeldPhase::Waiting));
        assert!(h.held_sent.is_empty() && h.typed.is_empty(), "nothing was sent");
    }
    // The same press, asked of what is held now (the strip drawn again), is done.
    let now_shown = stamp(&h.engine.held_of(&a.key, "t1").expect("held").items);
    let (_, outs) = h.engine.command(By::Window, press(HeldAction::EditAsked(now_shown.clone())), h.now).expect("what was shown is opened");
    h.run(outs);
    assert_eq!(h.engine.held_for("t1").map(|v| v.phase), Some(HeldPhase::Editing));
}

/// While the Edit dialog is open, a message that arrives waits behind it, so the window's copy shows more than the engine's stamp holds: a Send or a Discard from the palette or a key says the messages are being edited,
/// not that they "changed since you were shown them", and nothing is sent or dropped.
#[test]
fn a_send_or_discard_while_the_edit_dialog_is_open_says_so_and_does_nothing() {
    use rundr_automations::engine::{By, Command, HeldPhase, stamp};
    let (mut h, a, _) = setup("wait");
    h.forge(&a, vec![failed_event("lint", "test", "e1")]);
    act(&mut h, &a, HeldAction::Edit);
    h.forge(&a, vec![failed_event("unit", "test", "e2")]);
    // The engine's own view is what the dialog opened with; the window's copy (`saved_holds`: held and queued together) has the message that arrived too, so its stamp is longer.
    let engine_stamp = stamp(&h.engine.held_for("t1").expect("held").items);
    let shown = format!("{engine_stamp}|9:unit:0:0");
    let press = |action: HeldAction| Command::Held { workspace: a.key.clone(), terminal: "t1".into(), action };
    for (action, words) in [(HeldAction::SendAsked(shown.clone()), "so nothing was sent"), (HeldAction::DiscardAsked(shown.clone()), "so nothing was discarded"), (HeldAction::SendAsked(engine_stamp.clone()), "so nothing was sent")] {
        let why = h.engine.command(By::Window, press(action), h.now).expect_err("the dialog is open");
        assert!(why.contains("open in the Edit dialog") && why.contains(words) && !why.contains("changed since"), "{why}");
        // A dialog that is gone (its window closed with it open) leaves the hold here: the words say how to get it back, not to close what is not there.
        assert!(why.contains("choose Edit to open it again") && !why.contains("Close the dialog"), "{why}");
        assert_eq!(h.engine.held_for("t1").map(|v| (v.phase, v.items.len())), Some((HeldPhase::Editing, 1)), "still being edited, still held");
        assert!(h.held_sent.is_empty() && h.typed.is_empty(), "nothing was sent");
    }
}

/// An Edit of what the dialog holds is the way back to a dialog that is not on screen (the hold is as it was, and the window opens the dialog on what is held). An Edit of anything else is not: it would open a
/// dialog whose Send replaces what another dialog holds.
#[test]
fn an_edit_of_what_the_dialog_holds_is_taken_and_an_edit_of_anything_else_is_refused() {
    use rundr_automations::engine::{By, Command, HeldPhase, stamp};
    let (mut h, a, _) = setup("wait");
    h.forge(&a, vec![failed_event("lint", "test", "e1")]);
    act(&mut h, &a, HeldAction::Edit);
    let press = |h: &mut Harness, action: HeldAction| h.engine.command(By::Window, Command::Held { workspace: a.key.clone(), terminal: "t1".into(), action }, h.now);
    let shown = stamp(&h.engine.held_for("t1").expect("held").items);
    for action in [HeldAction::Edit, HeldAction::EditAsked(shown)] {
        press(&mut h, action).expect("the hold is being edited: Edit is the way back to its dialog");
        assert_eq!(h.engine.held_for("t1").map(|v| (v.phase, v.items.len())), Some((HeldPhase::Editing, 1)), "as it was");
    }
    let why = press(&mut h, HeldAction::EditOne("nobody".into())).expect_err("no queued message is open in the dialog");
    assert!(why.starts_with("Other messages are open in the Edit dialog") && why.contains("nothing was opened"), "{why}");
    assert!(h.held_sent.is_empty() && h.typed.is_empty(), "nothing was sent");
}

#[test]
fn a_message_held_past_its_time_expires_and_is_recorded_as_expired_and_never_sent() {
    let (mut h, a, _) = setup("wait");
    let short = h.engine.settings().clone();
    h.engine.apply_settings(Settings { held_hours: 2, ..short }, h.now).unwrap();
    h.forge(&a, vec![failed_event("lint", "test", "e1")]);
    h.advance(3600);
    assert_eq!(h.engine.held_in(&a.key).len(), 1, "an hour on: still held");
    h.advance(3601);
    assert!(h.engine.held_in(&a.key).is_empty());
    let last = h.engine.history(&a.key).pop().expect("a row");
    assert_eq!((last.outcome, last.held), (Outcome::Expired, true));
    assert!(last.output.starts_with("Held message expired after 2 hours"), "{}", last.output);
    assert!(h.typed.is_empty() && h.held_sent.is_empty(), "never sent");
}

/// A send that was in flight when rundr was closed may or may not have gone in: it is kept as a failure that says so, not sent again.
#[test]
fn a_send_that_was_in_flight_when_rundr_closed_is_kept_as_a_failure_and_not_sent_again() {
    let (mut h, a, _) = setup("wait");
    h.forge(&a, vec![failed_event("lint", "test", "e1")]);
    // The core is still waiting for the person's draft when rundr is closed.
    h.send_unanswered = true;
    act(&mut h, &a, HeldAction::Send);
    assert_eq!(h.engine.held_for("t1").map(|v| v.phase), Some(rundr_automations::engine::HeldPhase::Sending));
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    let held = h.engine.held_for("t1").expect("kept");
    assert_eq!(held.phase, rundr_automations::engine::HeldPhase::Failed);
    assert!(held.failure.as_deref().is_some_and(|f| f.contains("look at the terminal before sending it again")));
    assert!(h.held_sent.is_empty());
}

#[test]
fn an_automation_that_waits_for_the_turn_records_how_it_ended_and_a_one_shot_is_done_when_it_has() {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    let id = make(&mut h, &a, on_failed("enter", json!({ "waitTurn": true, "maxRuns": 1 })));
    h.turn_end = rundr_automations::model::TurnEnd { ended: false, reason: "timeout".into(), status: Some("working".into()), turn: 0 };
    h.forge(&a, vec![failed_event("lint", "test", "e1")]);
    assert_eq!(h.typed.len(), 1);
    assert_eq!(h.waited.len(), 1, "one wait, as the same caller that sent");
    assert_eq!(h.waited[0].2, h.typed[0].caller);
    let rows = h.engine.history(&a.key);
    let end = rows.iter().find_map(|r| r.turn_end.clone()).expect("how the turn ended is a row of the history");
    assert!(!end.ended && end.reason == "timeout", "{end:?}: the fact, with no retry");
    assert_eq!(h.engine.list(&a.key).iter().find(|i| i.id == id).map(|i| i.status), Some(Status::Done), "one run, and its turn is over: done");
}
