//! A claim asked again is one claim, whichever engine made it: the request id is kept on the claim, so a new engine (which has none of the first one's tokens) ends the first claim quietly and makes the
//! one the caller gets. And what the snapshot leaves out.

use crate::{ANSWER_LOST, Actor, Board, Command, Event, Reply, TaskState};

const NOW: i64 = 1_000_000;

fn board_with_two_tasks() -> Board {
    let mut b = Board::new();
    let me = Actor::person("wes");
    for text in ["one", "two"] {
        b.apply(Command::TaskCreate { channel: "work".into(), text: text.into(), labels: Default::default(), needs: vec![], assign: None, client_id: None }, &me, NOW).unwrap();
    }
    b
}

fn ready() -> Command {
    Command::ClaimReady { channel: "work".into(), labels: Default::default(), from: vec![Actor::person("wes").id], lease_ms: None, token: String::new() }
}

fn with_token(mut c: Command, token: &str) -> Command {
    if let Command::Claim { token: t, .. } | Command::ClaimReady { token: t, .. } = &mut c {
        *t = token.to_owned();
    }
    c
}

#[test]
fn a_claim_asked_again_with_a_new_token_by_the_same_request_ends_the_first_quietly_and_takes_no_second_task() {
    let agent = Actor::agent("wes", "claude-t1", Some("t1".into()));
    for command in [ready(), Command::Claim { id: "1".into(), lease_ms: None, token: String::new() }] {
        let mut b = board_with_two_tasks();
        let (first, events) = b.plan_for(with_token(command.clone(), "first"), &agent, Some("r-1"), NOW).unwrap();
        assert!(matches!(first, Reply::Claim { .. }));
        b.fold(&events);
        // The first engine's answer was lost and the engine is another one: it has no token for r-1, so it makes a fresh one.
        let (again, events) = b.plan_for(with_token(command.clone(), "second"), &agent, Some("r-1"), NOW + 1_000).unwrap();
        let Reply::Claim { task, claim, .. } = again else { panic!("a claim") };
        assert_eq!((task.id.as_str(), claim.token.as_str(), claim.epoch), ("1", "second", 2));
        assert!(matches!(&events[0], Event::TaskExpired { reason: Some(r), .. } if r == ANSWER_LOST), "{events:?}");
        b.fold(&events);
        let snapshot = b.snapshot(NOW + 2_000);
        let states: Vec<TaskState> = snapshot.tasks.iter().map(|t| t.state).collect();
        assert_eq!(states, [TaskState::Claimed, TaskState::Ready], "one task is held, not two");
        // The token it got settles it, and the first one does not.
        let settle = |token: &str| Command::Complete { id: "1".into(), epoch: 2, token: token.into(), result: None };
        assert_eq!(b.plan_for(settle("first"), &agent, None, NOW + 3_000).unwrap_err().code, "claim_lost");
        assert!(b.plan_for(settle("second"), &agent, None, NOW + 3_000).is_ok());
    }
}

#[test]
fn another_actors_claim_or_another_request_is_never_taken_for_a_retry() {
    let (agent, other) = (Actor::agent("wes", "claude-t1", None), Actor::agent("wes", "claude-t2", None));
    let mut b = board_with_two_tasks();
    let (_, events) = b.plan_for(with_token(ready(), "a"), &agent, Some("r-1"), NOW).unwrap();
    b.fold(&events);
    let (reply, _) = b.plan_for(with_token(ready(), "b"), &other, Some("r-1"), NOW).unwrap();
    assert!(matches!(reply, Reply::Claim { task, .. } if task.id == "3"), "a request id is an actor's own");
    let (reply, _) = b.plan_for(with_token(ready(), "c"), &agent, Some("r-2"), NOW).unwrap();
    assert!(matches!(reply, Reply::Claim { task, .. } if task.id == "3"), "another request is another claim");
}

#[test]
fn the_snapshot_leaves_out_tasks_finished_over_30_days_ago_and_counts_them() {
    let me = Actor::person("wes");
    let mut b = board_with_two_tasks();
    let mut at = NOW;
    for id in ["1", "3"] {
        let (r, _) = b.apply(Command::Claim { id: id.into(), lease_ms: None, token: format!("t{id}") }, &me, at).unwrap();
        let Reply::Claim { claim, .. } = r else { panic!() };
        b.apply(Command::Complete { id: id.into(), epoch: claim.epoch, token: format!("t{id}"), result: None }, &me, at).unwrap();
        at += 40 * 24 * 3_600_000; // the second finishes 40 days after the first
    }
    let now = at - 40 * 24 * 3_600_000 + 10 * 24 * 3_600_000; // 10 days after the second
    let s = b.snapshot(now);
    assert_eq!((s.tasks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), s.omitted), (vec!["3"], 1));
    assert!(b.thread("1").is_some_and(|t| t.task.is_some_and(|t| t.state == TaskState::Completed)), "the log still answers it");
}
