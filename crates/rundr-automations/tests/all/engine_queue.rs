//! The person's queue, end to end with fakes: a message queued while the agent works is not typed; when the agent is at rest it goes alone with `if: idle` and the one behind it waits for the next rest; a blocked
//! agent or a question on screen types nothing and says nothing was lost; a queued message survives a restart; removing one is recorded.

use crate::common;

use common::*;
use rundr_automations::engine::{HeldAction, Input};
use rundr_automations::held::Origin;
use rundr_automations::workspace::Workspace;

fn queue(h: &mut Harness, a: &Workspace, text: &str) {
    h.feed(Input::Queue { workspace: a.key.clone(), terminal: "t1".into(), now: h.now, text: text.into(), origin: Origin::Note { place: "src/a.rs:12".into() }, record: None });
}

fn setup() -> (Harness, Workspace) {
    let mut h = Harness::new();
    let a = ws("alpha");
    h.workspaces(std::slice::from_ref(&a));
    (h, a)
}

fn look(h: &mut Harness, a: &Workspace, word: &str) {
    h.term(a, "t1").word = word.to_owned();
    let mut view = agent_view();
    view.agents[0].ready = match word {
        "idle" => Ok(rundr_automations::report::Rest::Idle),
        "done" => Ok(rundr_automations::report::Rest::Done),
        other => Err(rundr_automations::gate::Why::new(rundr_automations::gate::Cause::Working, format!("Claude Code is {other}"))),
    };
    h.views.insert(a.key.clone(), view);
    h.advance(2);
}

fn texts(h: &Harness) -> Vec<String> {
    h.held_sent.iter().map(|(_, _, t)| t.clone()).collect()
}

#[test]
fn queued_messages_wait_while_the_agent_works_and_go_one_per_rest_in_order() {
    let (mut h, a) = setup();
    look(&mut h, &a, "working");
    queue(&mut h, &a, "first note");
    queue(&mut h, &a, "second note");
    look(&mut h, &a, "working");
    assert!(texts(&h).is_empty(), "an agent that works is never typed into: {:?}", texts(&h));
    assert_eq!(h.engine.queued_for("t1").map(|v| v.items.len()), Some(2));
    look(&mut h, &a, "idle");
    assert_eq!(texts(&h), ["first note"], "one message, alone");
    // The agent has not begun on it yet (its record still says idle): that is not the turn ending, so the second does not go.
    look(&mut h, &a, "idle");
    look(&mut h, &a, "idle");
    assert_eq!(texts(&h), ["first note"], "the record still says idle: the turn the first started has not ended");
    // The agent starts on it: the second waits for that turn to end.
    look(&mut h, &a, "working");
    look(&mut h, &a, "working");
    assert_eq!(texts(&h), ["first note"]);
    assert_eq!(h.engine.queued_for("t1").map(|v| v.items.iter().map(|i| i.text.clone()).collect::<Vec<_>>()), Some(vec!["second note".to_owned()]));
    look(&mut h, &a, "idle");
    assert_eq!(texts(&h), ["first note", "second note"]);
    assert!(h.engine.queued_for("t1").is_none(), "the queue is empty once everything went in");
}

#[test]
fn a_blocked_agent_or_a_question_on_screen_types_nothing_and_loses_nothing() {
    let (mut h, a) = setup();
    look(&mut h, &a, "blocked");
    queue(&mut h, &a, "a note");
    look(&mut h, &a, "blocked");
    assert!(texts(&h).is_empty() && h.typed.is_empty());
    h.term(&a, "t1").question = true;
    look(&mut h, &a, "idle");
    assert!(texts(&h).is_empty(), "a screen that asks something is not typed into");
    assert_eq!(h.engine.queued_for("t1").map(|v| v.items.len()), Some(1), "still queued");
    h.term(&a, "t1").question = false;
    look(&mut h, &a, "idle");
    assert_eq!(texts(&h), ["a note"]);
}

#[test]
fn a_queued_message_survives_a_restart_in_its_place_and_nothing_is_typed_by_the_restart() {
    let (mut h, a) = setup();
    look(&mut h, &a, "working");
    queue(&mut h, &a, "first note");
    queue(&mut h, &a, "second note");
    let uids: Vec<String> = h.engine.queued_for("t1").map(|v| v.items.iter().map(|i| i.uid.clone()).collect()).unwrap_or_default();
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    let after = h.engine.queued_for("t1").expect("kept");
    assert_eq!(after.items.iter().map(|i| i.uid.clone()).collect::<Vec<_>>(), uids, "the same names, the same order");
    assert!(texts(&h).is_empty() && h.typed.is_empty());
}

#[test]
fn one_queued_message_can_be_sent_now_moved_edited_or_removed_by_its_name() {
    let (mut h, a) = setup();
    look(&mut h, &a, "working");
    for t in ["one", "two", "three"] {
        queue(&mut h, &a, t);
    }
    let uid = |h: &Harness, n: usize| h.engine.queued_for("t1").map(|v| v.items[n].uid.clone()).expect("held");
    let (u1, u2, u3) = (uid(&h, 0), uid(&h, 1), uid(&h, 2));
    let act = |h: &mut Harness, action| h.feed(Input::Held { workspace: a.key.clone(), terminal: "t1".into(), now: h.now, action });
    act(&mut h, HeldAction::Move(u3.clone(), true));
    assert_eq!(h.engine.queued_for("t1").map(|v| v.items.iter().map(|i| i.text.clone()).collect::<Vec<_>>()), Some(vec!["one".to_owned(), "three".into(), "two".into()]));
    act(&mut h, HeldAction::EditOne(u3.clone()));
    act(&mut h, HeldAction::EditDone("three, better".into()));
    act(&mut h, HeldAction::Remove(u1));
    assert_eq!(h.engine.queued_for("t1").map(|v| v.items.iter().map(|i| i.text.clone()).collect::<Vec<_>>()), Some(vec!["three, better".to_owned(), "two".into()]));
    assert!(texts(&h).is_empty(), "editing and removing type nothing");
    // Send now: that one goes even though the agent works (the person asked; never forced), the other stays.
    act(&mut h, HeldAction::SendOne(u2));
    assert_eq!(texts(&h), ["two"]);
    assert_eq!(h.engine.queued_for("t1").map(|v| v.items.len()), Some(1));
    let rows: Vec<String> = h.engine.history(&a.key).iter().map(|r| r.output.clone()).collect();
    assert!(rows.iter().any(|r| r.starts_with("Queued note on src/a.rs:12 removed by you")), "{rows:?}");
}

/// A queued message open in the Edit dialog is not what a Send or a Discard of the held messages would touch: the words say a queued message is being edited, not that "these messages" are.
#[test]
fn a_send_or_discard_while_one_queued_message_is_in_the_dialog_says_which_is() {
    use rundr_automations::engine::{By, Command};
    let (mut h, a) = setup();
    look(&mut h, &a, "working");
    queue(&mut h, &a, "one");
    let uid = h.engine.queued_for("t1").map(|v| v.items[0].uid.clone()).expect("held");
    h.feed(Input::Held { workspace: a.key.clone(), terminal: "t1".into(), now: h.now, action: HeldAction::EditOne(uid) });
    for (action, nothing) in [(HeldAction::SendAsked(String::new()), "nothing was sent"), (HeldAction::DiscardAsked(String::new()), "nothing was discarded")] {
        let why = h.engine.command(By::Window, Command::Held { workspace: a.key.clone(), terminal: "t1".into(), action }, h.now).expect_err("the dialog is open");
        assert!(why.starts_with("A queued message is open in the Edit dialog") && why.contains(nothing), "{why}");
        assert!(!why.contains("These messages"), "{why}");
    }
    assert!(texts(&h).is_empty(), "nothing was sent");
}

/// The dialog of one queued message that is not on screen is opened again by Edit on that message; an Edit of another message, or of the held ones, would put the other's text in its place, and is refused.
#[test]
fn only_an_edit_of_the_queued_message_the_dialog_holds_opens_it_again() {
    use rundr_automations::engine::{By, Command};
    let (mut h, a) = setup();
    look(&mut h, &a, "working");
    queue(&mut h, &a, "one");
    queue(&mut h, &a, "two");
    let uids: Vec<String> = h.engine.queued_for("t1").map(|v| v.items.iter().map(|i| i.uid.clone()).collect()).unwrap_or_default();
    h.feed(Input::Held { workspace: a.key.clone(), terminal: "t1".into(), now: h.now, action: HeldAction::EditOne(uids[0].clone()) });
    let press = |h: &mut Harness, action: HeldAction| h.engine.command(By::Window, Command::Held { workspace: a.key.clone(), terminal: "t1".into(), action }, h.now);
    press(&mut h, HeldAction::EditOne(uids[0].clone())).expect("the message the dialog holds");
    for other in [HeldAction::EditOne(uids[1].clone()), HeldAction::Edit] {
        let why = press(&mut h, other).expect_err("another message than the dialog's");
        assert!(why.starts_with("Other messages are open in the Edit dialog") && why.contains("nothing was opened"), "{why}");
    }
    assert_eq!(h.engine.queued_for("t1").map(|v| v.items.len()), Some(2), "both are still queued");
    assert!(texts(&h).is_empty(), "nothing was typed");
}

fn look_at_turn(h: &mut Harness, a: &Workspace, word: &str, turn: u64) {
    h.term(a, "t1").word = word.to_owned();
    let mut view = agent_view();
    view.agents[0].ready = match word {
        "idle" => Ok(rundr_automations::report::Rest::Idle),
        other => Err(rundr_automations::gate::Why::new(rundr_automations::gate::Cause::Working, format!("Claude Code is {other}"))),
    };
    view.turns.insert("t1".into(), turn);
    h.views.insert(a.key.clone(), view);
    h.advance(2);
}

/// The gate that holds the next queued message back until the turn of the one that went in has ended is kept with the journal: an engine restarted between the two does not send both on one rest.
#[test]
fn the_second_queued_message_does_not_go_on_the_same_turn_after_the_engine_restarts() {
    let (mut h, a) = setup();
    look_at_turn(&mut h, &a, "working", 0);
    queue(&mut h, &a, "first note");
    queue(&mut h, &a, "second note");
    look_at_turn(&mut h, &a, "idle", 0);
    assert_eq!(texts(&h), ["first note"], "the first goes alone, on turn 1 as the core answered");
    h.restart();
    h.workspaces(std::slice::from_ref(&a));
    assert_eq!(h.engine.queued_for("t1").map(|v| v.items.len()), Some(1), "the second is still queued after the restart");
    // The record still says idle on the turn the first went in on (the agent has not begun, or the restart was quick): the same rest.
    look_at_turn(&mut h, &a, "idle", 1);
    look_at_turn(&mut h, &a, "idle", 1);
    assert_eq!(texts(&h), ["first note"], "a new engine does not send the second on the turn the first went in on");
    // The core's turn moved on and the agent rests: now it goes.
    look_at_turn(&mut h, &a, "idle", 2);
    assert_eq!(texts(&h), ["first note", "second note"]);
}
