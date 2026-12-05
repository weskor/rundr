//! The conformance kit's `tasks` row, as a table of cases against `Board`. Every case runs in a `World` that keeps the log the board wrote: a refusal must change nothing, and after each
//! write the fold of that log must equal the live board, all of it (a replay of what was appended is the board). A write is `plan`, then the append, then `fold`: the order an engine keeps.

use std::collections::BTreeMap;

use crate::{Actor, Board, Claim, Command, Event, Id, Outcome, Refusal, Reply, TaskRow, TaskState};

const MIN: i64 = 60_000;

struct World {
    board: Board,
    log: Vec<Event>,
    now: i64,
    tokens: u32,
}

impl World {
    fn new() -> World {
        World { board: Board::new(), log: vec![], now: 1_000_000, tokens: 0 }
    }

    fn check_replay(&self) {
        let replayed = Board::replay(self.log.clone());
        assert!(replayed == self.board, "the fold of the appended events is not the live board:\n{replayed:#?}\n{:#?}", self.board);
    }

    fn run(&mut self, c: Command, by: &Actor) -> Result<Reply, Refusal> {
        let events_before = self.log.len();
        match self.board.plan(c, by, self.now) {
            Ok((reply, events)) => {
                self.log.extend(events.clone());
                self.board.fold(&events);
                self.check_replay();
                Ok(reply)
            }
            Err(e) => {
                assert!(crate::CODES.contains(&e.code.as_str()), "{} is not a refusal's name", e.code);
                assert!(e.words.ends_with('.') && !e.words.contains('\n'), "a refusal's words are one sentence: {:?}", e.words);
                assert_eq!(self.log.len(), events_before);
                Err(e)
            }
        }
    }

    fn ok(&mut self, c: Command, by: &Actor) -> Reply {
        self.run(c, by).unwrap_or_else(|e| panic!("refused: {} {}", e.code, e.words))
    }

    /// The code of a refusal; the command must be refused.
    fn no(&mut self, c: Command, by: &Actor) -> String {
        match self.run(c, by) {
            Err(e) => e.code,
            Ok(r) => panic!("not refused: {r:?}"),
        }
    }

    fn make(&mut self, by: &Actor, text: &str) -> Id {
        self.make_with(by, text, &[], None)
    }

    fn make_with(&mut self, by: &Actor, text: &str, needs: &[&Id], assign: Option<&String>) -> Id {
        let c = Command::TaskCreate { channel: "work".into(), text: text.into(), labels: BTreeMap::new(), needs: needs.iter().map(|s| (*s).clone()).collect(), assign: assign.cloned(), client_id: None };
        match self.ok(c, by) {
            Reply::Task { task, .. } => task.id,
            other => panic!("{other:?}"),
        }
    }

    fn token(&mut self) -> String {
        self.tokens += 1;
        format!("token-{}", self.tokens)
    }

    fn claim(&mut self, by: &Actor, id: &str) -> Claim {
        let token = self.token();
        self.claim_with(by, id, token, None).unwrap_or_else(|e| panic!("refused: {} {}", e.code, e.words))
    }

    fn claim_with(&mut self, by: &Actor, id: &str, token: String, lease_ms: Option<i64>) -> Result<Claim, Refusal> {
        match self.run(Command::Claim { id: id.into(), lease_ms, token }, by)? {
            Reply::Claim { claim, .. } => Ok(claim),
            other => panic!("{other:?}"),
        }
    }

    fn row(&self, id: &str) -> TaskRow {
        self.board.snapshot(self.now).tasks.into_iter().find(|t| t.id == id).expect("a task row")
    }

    fn state(&self, id: &str) -> TaskState {
        self.row(id).state
    }

    fn complete(&mut self, by: &Actor, id: &str, c: &Claim) -> Result<Reply, Refusal> {
        self.run(Command::Complete { id: id.into(), epoch: c.epoch, token: c.token.clone(), result: Some("done".into()) }, by)
    }

    fn cancel(&mut self, by: &Actor, id: &str) -> Result<Reply, Refusal> {
        self.run(Command::Cancel { id: id.into(), reason: "no".into() }, by)
    }

    fn due(&mut self) -> Vec<Event> {
        let events = self.board.due(self.now);
        self.log.extend(events.clone());
        self.board.fold(&events);
        self.check_replay();
        events
    }
}

fn julian() -> Actor {
    Actor::person("julian")
}
fn claude() -> Actor {
    Actor::agent("julian", "claude", Some("term-1".into()))
}
fn fixer() -> Actor {
    Actor::agent("julian", "fixer", None)
}
fn eve() -> Actor {
    Actor::person("eve")
}
fn eves_agent() -> Actor {
    Actor::agent("eve", "claude", None)
}

fn ready_claim(w: &mut World) -> Command {
    let token = w.token();
    Command::ClaimReady { channel: "work".into(), labels: BTreeMap::new(), from: vec![], lease_ms: None, token }
}

fn races_one_claim_lands(w: &mut World) {
    let id = w.make(&julian(), "fix CVE-123");
    let who = [claude(), fixer(), julian()];
    let mut landed = 0;
    let mut codes = vec![];
    for a in &who {
        let t = w.token();
        match w.claim_with(a, &id, t, None) {
            Ok(_) => landed += 1,
            Err(e) => codes.push(e.code),
        }
    }
    assert_eq!(landed, 1);
    assert_eq!(codes, ["task_claimed", "task_claimed"]);
    assert_eq!(w.state(&id), TaskState::Claimed);
}

fn a_claims_writes_are_claim_lost_when_the_claim_is_over(w: &mut World) {
    let (a, b) = (claude(), fixer());
    let id = w.make(&julian(), "one");
    let c = w.claim(&a, &id);
    // the wrong token, and the wrong epoch
    let wrong = Claim { token: "other".into(), ..c.clone() };
    assert_eq!(w.complete(&a, &id, &wrong).unwrap_err().code, "claim_lost");
    let old = Claim { epoch: c.epoch + 1, ..c.clone() };
    assert_eq!(w.complete(&a, &id, &old).unwrap_err().code, "claim_lost");
    assert_eq!(w.state(&id), TaskState::Claimed);
    // after its release: every write of the claim is lost
    w.ok(Command::Release { id: id.clone(), epoch: c.epoch, token: c.token.clone() }, &a);
    assert_eq!(w.state(&id), TaskState::Ready);
    for cmd in [
        Command::Renew { id: id.clone(), epoch: c.epoch, token: c.token.clone(), lease_ms: None },
        Command::Release { id: id.clone(), epoch: c.epoch, token: c.token.clone() },
        Command::Complete { id: id.clone(), epoch: c.epoch, token: c.token.clone(), result: None },
        Command::Fail { id: id.clone(), epoch: c.epoch, token: c.token.clone(), reason: "x".into() },
        Command::Block { id: id.clone(), reason: "x".into(), kind: None, epoch: Some(c.epoch), token: Some(c.token.clone()) },
    ] {
        assert_eq!(w.no(cmd, &a), "claim_lost");
    }
    // once another claim holds the task
    let c2 = w.claim(&b, &id);
    assert_eq!(c2.epoch, c.epoch + 1);
    assert_eq!(w.complete(&a, &id, &c).unwrap_err().code, "claim_lost");
    assert_eq!(w.state(&id), TaskState::Claimed);
    w.complete(&b, &id, &c2).unwrap();
    assert_eq!(w.state(&id), TaskState::Completed);
    assert_eq!(w.row(&id).outcome.as_deref(), Some("done"));
}

fn leases_are_30s_to_1h_and_15_minutes_by_default(w: &mut World) {
    let a = claude();
    let id = w.make(&julian(), "lease");
    let t = w.token();
    assert_eq!(w.claim_with(&a, &id, t.clone(), Some(10_000)).unwrap_err().code, "invalid_request");
    assert_eq!(w.claim_with(&a, &id, t.clone(), Some(61 * MIN)).unwrap_err().code, "invalid_request");
    let c = w.claim_with(&a, &id, t, Some(300_000)).unwrap();
    assert_eq!(c.until, w.now + 5 * MIN);
    // a renewal moves it from now
    w.now += 2 * MIN;
    match w.ok(Command::Renew { id: id.clone(), epoch: c.epoch, token: c.token.clone(), lease_ms: Some(10 * MIN) }, &a) {
        Reply::Claim { claim, lease_ms, .. } => assert_eq!((claim.until, lease_ms), (w.now + 10 * MIN, 10 * MIN)),
        other => panic!("{other:?}"),
    }
    let other = w.make(&julian(), "default");
    let c = w.claim(&a, &other);
    assert_eq!(c.until, w.now + 15 * MIN);
}

fn a_lapsed_lease_is_claimable_at_once_and_expiry_is_written(w: &mut World) {
    let (a, b) = (claude(), fixer());
    let id = w.make(&julian(), "lapse");
    let c = w.claim(&a, &id);
    assert_eq!(w.board.next_due(), Some(c.until));
    w.now = c.until - 1;
    assert_eq!(w.state(&id), TaskState::Claimed);
    assert!(w.due().is_empty());
    w.now = c.until;
    // nothing was armed: the log still says claimed, a reader sees it ready
    assert_eq!(w.state(&id), TaskState::Ready);
    assert_eq!(w.row(&id).holder, None);
    assert_eq!(w.no(Command::Complete { id: id.clone(), epoch: c.epoch, token: c.token.clone(), result: None }, &a), "claim_lost");
    // the next write that sees it writes task.expired, then claims
    let before = w.log.len();
    let c2 = w.claim(&b, &id);
    assert!(matches!(w.log[before], Event::TaskExpired { epoch, .. } if epoch == c.epoch));
    assert!(matches!(w.log[before + 1], Event::TaskClaimed { epoch, .. } if epoch == c2.epoch));
    assert_eq!(w.complete(&a, &id, &c).unwrap_err().code, "claim_lost");
    // and a tick writes it for a lease nobody asked about
    let id2 = w.make(&julian(), "lapse 2");
    let c3 = w.claim(&a, &id2);
    w.now = c3.until + 1;
    let events = w.due();
    assert!(events.iter().any(|e| matches!(e, Event::TaskExpired { .. })), "{events:?}");
    assert_eq!(w.state(&id2), TaskState::Ready);
    assert!(w.due().is_empty());
}

fn a_task_waits_for_what_it_needs(w: &mut World) {
    let (o, a) = (julian(), claude());
    let fix = w.make(&o, "fix");
    let review = w.make_with(&o, "review", &[&fix], None);
    assert_eq!(w.state(&review), TaskState::Waiting);
    assert_eq!(w.row(&review).waiting_on, std::slice::from_ref(&fix));
    assert_eq!(w.no(Command::Claim { id: review.clone(), lease_ms: None, token: "t".into() }, &a), "task_waiting");
    let c = w.claim(&a, &fix);
    let before = w.log.len();
    w.complete(&a, &fix, &c).unwrap();
    assert_eq!(w.state(&review), TaskState::Ready);
    // completing is one append: task.completed, then the task.ready of what waited for it
    assert!(matches!(w.log[before], Event::TaskCompleted { .. }) && matches!(w.log[before + 1], Event::TaskReady { .. }));
    // needing a task that has completed is ready at once
    let late = w.make_with(&o, "late", &[&fix], None);
    assert_eq!(w.state(&late), TaskState::Ready);
}

fn a_failed_or_canceled_prerequisite_readies_nothing(w: &mut World) {
    let (o, a) = (julian(), claude());
    let p = w.make(&o, "prerequisite");
    let dep = w.make_with(&o, "dependent", &[&p], None);
    let c = w.claim(&a, &p);
    w.ok(Command::Fail { id: p.clone(), epoch: c.epoch, token: c.token, reason: "tests fail".into() }, &a);
    assert_eq!((w.state(&p), w.state(&dep)), (TaskState::Failed, TaskState::Waiting));
    // one that needs a failed task waits
    let waits = w.make_with(&o, "waits for failed", &[&p], None);
    assert_eq!(w.state(&waits), TaskState::Waiting);
    // reopen: the dependents keep waiting, until it completes
    w.ok(Command::Reopen { id: p.clone() }, &o);
    assert_eq!((w.state(&p), w.state(&dep)), (TaskState::Ready, TaskState::Waiting));
    let c = w.claim(&a, &p);
    w.complete(&a, &p, &c).unwrap();
    assert_eq!((w.state(&dep), w.state(&waits)), (TaskState::Ready, TaskState::Ready));
    // canceled: dependents stay waiting, and nothing new may need it
    let q = w.make(&o, "to cancel");
    let dq = w.make_with(&o, "needs the canceled", &[&q], None);
    w.cancel(&o, &q).unwrap();
    assert_eq!(w.state(&dq), TaskState::Waiting);
    let c = Command::TaskCreate { channel: "work".into(), text: "x".into(), labels: BTreeMap::new(), needs: vec![q.clone()], assign: None, client_id: None };
    assert_eq!(w.no(c, &o), "invalid_needs");
}

fn needs_change_while_nobody_holds_the_task(w: &mut World) {
    let (o, a) = (julian(), claude());
    let (x, y) = (w.make(&o, "x"), w.make(&o, "y"));
    let t = w.make_with(&o, "t", &[&x], None);
    let needs = |ids: &[&Id]| Command::Needs { id: t.clone(), needs: ids.iter().map(|s| (*s).clone()).collect() };
    // replaced; the same set changes nothing
    assert!(matches!(w.ok(needs(&[&x, &y]), &o), Reply::Task { outcome: Outcome::Set, .. }));
    assert_eq!(w.row(&t).needs, [x.clone(), y.clone()]);
    let before = w.log.len();
    assert!(matches!(w.ok(needs(&[&y, &x]), &o), Reply::Task { outcome: Outcome::Unchanged, .. }));
    assert_eq!(w.log.len(), before);
    // none: ready in the same write
    w.ok(needs(&[]), &o);
    assert_eq!(w.state(&t), TaskState::Ready);
    w.ok(needs(&[&x]), &o);
    assert_eq!(w.state(&t), TaskState::Waiting);
    // a stranger, a cycle, itself
    assert_eq!(w.no(needs(&[]), &eve()), "task_not_owned");
    let loop_back = Command::Needs { id: x.clone(), needs: vec![t.clone()] };
    assert_eq!(w.no(loop_back, &o), "invalid_needs");
    let z = w.make_with(&o, "z", &[&t], None);
    let long_loop = Command::Needs { id: x.clone(), needs: vec![z] };
    assert_eq!(w.no(long_loop, &o), "invalid_needs");
    assert_eq!(w.no(Command::Needs { id: t.clone(), needs: vec![t.clone()] }, &o), "invalid_needs");
    assert_eq!(w.no(Command::Needs { id: t.clone(), needs: vec!["999".into()] }, &o), "invalid_needs");
    // claimed: refused; finished: refused; a hold stays held
    let c = w.claim(&a, &x);
    assert_eq!(w.no(Command::Needs { id: x.clone(), needs: vec![] }, &o), "task_claimed");
    w.complete(&a, &x, &c).unwrap();
    assert_eq!(w.no(Command::Needs { id: x.clone(), needs: vec![] }, &o), "task_finished");
    w.ok(Command::Block { id: y.clone(), reason: "wait".into(), kind: None, epoch: None, token: None }, &o);
    w.ok(Command::Needs { id: y.clone(), needs: vec![] }, &o);
    assert_eq!(w.state(&y), TaskState::Blocked);
    w.ok(Command::Unblock { id: y.clone() }, &o);
    assert_eq!(w.state(&y), TaskState::Ready);
}

fn a_hold_is_for_a_person(w: &mut World) {
    let (o, a) = (julian(), claude());
    let dep_of = w.make(&o, "first");
    let held = w.make_with(&o, "held", &[&dep_of], None);
    let block = |id: &Id| Command::Block { id: id.clone(), reason: "approve the prod deploy?".into(), kind: Some("awaiting_approval".into()), epoch: None, token: None };
    // an unclaimed task is held by its owner, and only by them
    assert_eq!(w.no(block(&held), &eve()), "task_not_owned");
    w.ok(block(&held), &o);
    let row = w.row(&held);
    assert_eq!((row.state, row.hold.map(|h| h.kind)), (TaskState::Blocked, Some(Some("awaiting_approval".into()))));
    assert_eq!(w.no(Command::Claim { id: held.clone(), lease_ms: None, token: "t".into() }, &a), "task_blocked");
    // unblock: back to waiting while a prerequisite has not completed, to ready after
    w.ok(Command::Unblock { id: held.clone() }, &o);
    assert_eq!(w.state(&held), TaskState::Waiting);
    w.ok(block(&held), &o);
    let c = w.claim(&a, &dep_of);
    w.complete(&a, &dep_of, &c).unwrap();
    assert_eq!(w.state(&held), TaskState::Blocked, "a completion does not lift a hold");
    w.ok(Command::Unblock { id: held.clone() }, &o);
    assert_eq!(w.state(&held), TaskState::Ready);
    assert!(matches!(w.ok(Command::Unblock { id: held.clone() }, &o), Reply::Task { outcome: Outcome::Unchanged, .. }));
    // a claimed task is held through its claim, whoever owns it, and the hold ends the claim
    let c = w.claim(&a, &held);
    assert_eq!(w.no(block(&held), &o), "task_claimed");
    assert_eq!(w.no(Command::Block { id: held.clone(), reason: "x".into(), kind: None, epoch: Some(c.epoch), token: Some("wrong".into()) }, &a), "claim_lost");
    w.ok(Command::Block { id: held.clone(), reason: "needs input".into(), kind: Some("needs_input".into()), epoch: Some(c.epoch), token: Some(c.token.clone()) }, &a);
    assert_eq!((w.state(&held), w.row(&held).holder), (TaskState::Blocked, None));
    assert_eq!(w.complete(&a, &held, &c).unwrap_err().code, "claim_lost");
    // `edited` is the board's own
    let other = w.make(&o, "other");
    let edited = Command::Block { id: other, reason: "x".into(), kind: Some("edited".into()), epoch: None, token: None };
    assert_eq!(w.no(edited, &o), "invalid_request");
}

fn assignment_keeps_a_task_for_one_actor(w: &mut World) {
    let (o, a, f) = (julian(), claude(), fixer());
    let id = w.make_with(&o, "deploy", &[], Some(&fixer().id));
    assert_eq!(w.row(&id).assigned.map(|x| x.id), Some(f.id.clone()));
    assert_eq!(w.no(Command::Claim { id: id.clone(), lease_ms: None, token: "t".into() }, &a), "task_assigned");
    let c = w.claim(&f, &id);
    // also after the lease ran out
    w.now = c.until + 1;
    assert_eq!(w.no(Command::Claim { id: id.clone(), lease_ms: None, token: "t".into() }, &a), "task_assigned");
    let c2 = w.claim(&f, &id);
    w.ok(Command::Release { id: id.clone(), epoch: c2.epoch, token: c2.token }, &f);
    // the owner returns it to the pool
    assert_eq!(w.no(Command::Assign { id: id.clone(), to: None }, &eve()), "task_not_owned");
    w.ok(Command::Assign { id: id.clone(), to: None }, &o);
    w.claim(&a, &id);
    // claim --ready takes what is assigned to the caller first, then the pool's
    let (pool, mine) = (w.make(&o, "pool"), w.make_with(&o, "mine", &[], Some(&claude().id)));
    let c = ready_claim(w);
    match w.ok(c, &a) {
        Reply::Claim { task, .. } => assert_eq!(task.id, mine),
        other => panic!("{other:?}"),
    }
    let c = ready_claim(w);
    match w.ok(c, &a) {
        Reply::Claim { task, .. } => assert_eq!(task.id, pool),
        other => panic!("{other:?}"),
    }
    let c = ready_claim(w);
    assert_eq!(w.no(c, &a), "nothing_ready");
}

fn the_owner_changes_a_task_and_nobody_else_does(w: &mut World) {
    let (p, a) = (julian(), claude());
    let by_agent = w.make(&a, "made by claude");
    let by_person = w.make(&p, "made by julian");
    // a person changes what any of their profiles made; a profile only what it made itself
    w.ok(Command::Assign { id: by_agent.clone(), to: Some(fixer().id) }, &p);
    assert_eq!(w.no(Command::Assign { id: by_person.clone(), to: Some(fixer().id) }, &a), "task_not_owned");
    assert_eq!(w.no(Command::Assign { id: by_agent.clone(), to: None }, &fixer()), "task_not_owned");
    for who in [eve(), eves_agent(), Actor::engine()] {
        assert_eq!(w.no(Command::Assign { id: by_person.clone(), to: None }, &who), "task_not_owned");
        assert_eq!(w.no(Command::Cancel { id: by_person.clone(), reason: "x".into() }, &who), "task_not_owned");
        assert_eq!(w.no(Command::Reopen { id: by_person.clone() }, &who), "task_not_owned");
        assert_eq!(w.no(Command::Unblock { id: by_person.clone() }, &who), "task_not_owned");
    }
    // anyone may claim by id (the assignment aside) and work it through the claim
    let c = w.claim(&eve(), &by_person);
    w.complete(&eve(), &by_person, &c).unwrap();
    // cancel ends a claim, and the claimant's next write is lost
    let id = w.make(&p, "claimed then canceled");
    let c = w.claim(&a, &id);
    w.cancel(&p, &id).unwrap();
    assert_eq!(w.state(&id), TaskState::Canceled);
    assert_eq!(w.complete(&a, &id, &c).unwrap_err().code, "claim_lost");
    assert_eq!(w.cancel(&p, &id).unwrap_err().code, "task_finished");
    assert_eq!(w.no(Command::Claim { id, lease_ms: None, token: "t".into() }, &a), "task_finished");
}

fn claim_ready_takes_only_your_own_unless_from_names_the_owner(w: &mut World) {
    let (me, mine_agent) = (julian(), claude());
    let strangers = w.make(&eve(), "a stranger's instructions");
    let c = ready_claim(w);
    assert_eq!(w.no(c, &mine_agent), "nothing_ready");
    // another owner's task by id is a claim by name, not by queue
    let own = w.make(&mine_agent, "made by my agent");
    let c = ready_claim(w);
    match w.ok(c, &me) {
        Reply::Claim { task, .. } => assert_eq!(task.id, own, "a person takes their agents' tasks"),
        other => panic!("{other:?}"),
    }
    let token = w.token();
    let c = Command::ClaimReady { channel: "work".into(), labels: BTreeMap::new(), from: vec![eve().id], lease_ms: None, token };
    match w.ok(c, &mine_agent) {
        Reply::Claim { task, .. } => assert_eq!(task.id, strangers),
        other => panic!("{other:?}"),
    }
    // a prefix, and labels
    let labelled = Command::TaskCreate { channel: "work/web".into(), text: "label".into(), labels: [("step".to_owned(), "fix".to_owned())].into(), needs: vec![], assign: None, client_id: None };
    let id = match w.ok(labelled, &me) {
        Reply::Task { task, .. } => task.id,
        other => panic!("{other:?}"),
    };
    let token = w.token();
    let miss = Command::ClaimReady { channel: "work/".into(), labels: [("step".to_owned(), "review".to_owned())].into(), from: vec![], lease_ms: None, token: token.clone() };
    assert_eq!(w.no(miss, &me), "nothing_ready");
    let hit = Command::ClaimReady { channel: "work/".into(), labels: [("step".to_owned(), "fix".to_owned())].into(), from: vec![], lease_ms: None, token };
    match w.ok(hit, &me) {
        Reply::Claim { task, .. } => assert_eq!(task.id, id),
        other => panic!("{other:?}"),
    }
}

fn labels_under_board_are_the_boards_own(w: &mut World) {
    let o = julian();
    let reserved = BTreeMap::from([("board.task".to_owned(), "completed".to_owned())]);
    assert_eq!(w.no(Command::Post { channel: "work".into(), text: "x".into(), labels: reserved.clone(), client_id: None }, &o), "reserved_label");
    let c = Command::TaskCreate { channel: "work".into(), text: "x".into(), labels: reserved.clone(), needs: vec![], assign: None, client_id: None };
    assert_eq!(w.no(c, &o), "reserved_label");
    let id = w.make(&o, "task");
    assert_eq!(w.no(Command::Label { id: id.clone(), set: reserved, remove: vec![], expect: BTreeMap::new() }, &o), "reserved_label");
    assert_eq!(w.no(Command::Label { id: id.clone(), set: BTreeMap::new(), remove: vec!["board.task".into()], expect: BTreeMap::new() }, &o), "reserved_label");
    // other labels route work; `expect` holds a write on what the label is now, `board.task` among them
    let set = BTreeMap::from([("step".to_owned(), "fix".to_owned())]);
    w.ok(Command::Label { id: id.clone(), set: set.clone(), remove: vec![], expect: BTreeMap::from([("board.task".to_owned(), Some("ready".to_owned()))]) }, &o);
    assert_eq!(w.no(Command::Label { id: id.clone(), set: set.clone(), remove: vec![], expect: BTreeMap::from([("board.task".to_owned(), Some("claimed".to_owned()))]) }, &o), "label_conflict");
    assert_eq!(w.no(Command::Label { id: id.clone(), set, remove: vec![], expect: BTreeMap::from([("board.task".to_owned(), None)]) }, &o), "label_conflict");
    assert_eq!(w.row(&id).labels.get("board.task").map(String::as_str), Some("ready"));
}

fn a_client_id_lands_once(w: &mut World) {
    let o = julian();
    let create = |text: &str, key: &str| Command::TaskCreate { channel: "work".into(), text: text.into(), labels: BTreeMap::new(), needs: vec![], assign: None, client_id: Some(key.into()) };
    let first = w.ok(create("fix", "k1"), &o);
    let before = w.log.len();
    assert_eq!(w.ok(create("fix", "k1"), &o), first, "the same id answers what landed");
    assert_eq!(w.log.len(), before, "and writes nothing");
    assert_eq!(w.no(create("fix it", "k1"), &o), "duplicate_id");
    let Reply::Task { task, .. } = first else { panic!() };
    // a post under the same id is another content; so is a reply
    assert_eq!(w.no(Command::Post { channel: "work".into(), text: "fix".into(), labels: BTreeMap::new(), client_id: Some("k1".into()) }, &o), "duplicate_id");
    let post = |key: &str, text: &str| Command::Post { channel: "chat".into(), text: text.into(), labels: BTreeMap::new(), client_id: Some(key.into()) };
    let p1 = w.ok(post("k2", "hello"), &o);
    assert_eq!(w.ok(post("k2", "hello"), &o), p1);
    assert_eq!(w.no(post("k2", "other"), &o), "duplicate_id");
    let reply = |text: &str| Command::Reply { id: task.id.clone(), text: text.into(), client_id: Some("k3".into()) };
    let r1 = w.ok(reply("working"), &o);
    assert_eq!(w.ok(reply("working"), &o), r1);
    assert_eq!(w.no(reply("done"), &o), "duplicate_id");
    assert_eq!(w.board.thread(&task.id).unwrap().replies.len(), 1);
    // the ids a retry answers stay a replay's too
    assert_eq!(Board::replay(w.log.clone()).thread(&task.id).unwrap().replies.len(), 1);
}

fn a_thread_is_the_task_and_its_work_log(w: &mut World) {
    let (o, a) = (julian(), claude());
    let id = w.make(&o, "first line\nthe rest");
    let reply = w.ok(Command::Reply { id: id.clone(), text: "patched".into(), client_id: None }, &a);
    let Reply::Message { message } = reply else { panic!() };
    // a reply to a reply lands in the same thread
    w.ok(Command::Reply { id: message.id.clone(), text: "ran the tests".into(), client_id: None }, &a);
    let t = w.board.thread(&id).unwrap();
    assert_eq!(t.replies.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["patched", "ran the tests"]);
    assert_eq!(t.root.labels.get("board.task").map(String::as_str), Some("ready"));
    let row = t.task.unwrap();
    assert_eq!((row.title.as_str(), row.replies, row.owner), ("first line", 2, o.clone()));
    assert_eq!(w.board.thread(&message.id).unwrap().root.id, id);
    assert_eq!(w.no(Command::Reply { id: "999".into(), text: "x".into(), client_id: None }, &a), "message_not_found");
    // a plain post is no task; any thread can become one, once, as is
    let post = match w.ok(Command::Post { channel: "chat".into(), text: "an issue".into(), labels: BTreeMap::new(), client_id: None }, &o) {
        Reply::Message { message } => message.id,
        other => panic!("{other:?}"),
    };
    assert_eq!(w.no(Command::Claim { id: post.clone(), lease_ms: None, token: "t".into() }, &a), "not_a_task");
    w.ok(Command::TaskOf { id: post.clone(), needs: vec![], assign: None }, &o);
    assert_eq!(w.board.thread(&post).unwrap().root.text, "an issue");
    assert_eq!(w.no(Command::TaskOf { id: post.clone(), needs: vec![], assign: None }, &o), "already_a_task");
    assert_eq!(w.no(Command::TaskOf { id: message.id, needs: vec![], assign: None }, &o), "invalid_request");
    let chat = match w.ok(Command::Post { channel: "chat".into(), text: "another".into(), labels: BTreeMap::new(), client_id: None }, &o) {
        Reply::Message { message } => message.id,
        other => panic!("{other:?}"),
    };
    assert_eq!(w.no(Command::TaskOf { id: chat.clone(), needs: vec![chat.clone()], assign: None }, &o), "invalid_needs");
}

fn a_retried_claim_answers_the_claim(w: &mut World) {
    let (a, b) = (claude(), fixer());
    let id = w.make(&julian(), "one");
    let c = w.claim(&a, &id);
    let before = w.log.len();
    // the reply was lost: the same token answers the same claim, and writes nothing
    assert_eq!(w.claim_with(&a, &id, c.token.clone(), None).unwrap(), c);
    assert_eq!(w.log.len(), before);
    // the token proves nothing to another actor
    assert_eq!(w.claim_with(&b, &id, c.token.clone(), None).unwrap_err().code, "task_claimed");
    // after the lease ran out the same token is a new claim, with a new epoch, and the old epoch is lost even with that token
    w.now = c.until;
    let again = w.claim_with(&a, &id, c.token.clone(), None).unwrap();
    assert_eq!(again.epoch, c.epoch + 1);
    assert_eq!(w.complete(&a, &id, &c).unwrap_err().code, "claim_lost");
    w.complete(&a, &id, &again).unwrap();
}

fn a_retried_claim_ready_answers_the_claim_never_a_second_task(w: &mut World) {
    let o = julian();
    let (first, second) = (w.make(&o, "first"), w.make(&o, "second"));
    let ready = |token: &str| Command::ClaimReady { channel: "work".into(), labels: BTreeMap::new(), from: vec![], lease_ms: None, token: token.into() };
    let one = w.ok(ready("t"), &o);
    let before = w.log.len();
    assert_eq!(w.ok(ready("t"), &o), one, "the retry answers the claim it made");
    assert_eq!(w.log.len(), before);
    assert!(matches!(&one, Reply::Claim { task, .. } if task.id == first));
    assert_eq!(w.state(&second), TaskState::Ready);
    // another token is another claim
    assert!(matches!(w.ok(ready("u"), &o), Reply::Claim { task, .. } if task.id == second));
    // a lapsed claim is no claim to answer
    w.now += 16 * MIN;
    assert!(matches!(w.ok(ready("t"), &o), Reply::Claim { task, claim, .. } if task.id == first && claim.epoch == 2));
}

fn every_write_that_sees_a_lapsed_claim_writes_the_expiry_first(w: &mut World) {
    let (o, a) = (julian(), claude());
    assert_eq!(w.make(&o, "what the needs name"), "1");
    let writes: [fn(&Id) -> Command; 4] = [
        |id| Command::Block { id: id.clone(), reason: "r".into(), kind: None, epoch: None, token: None },
        |id| Command::Cancel { id: id.clone(), reason: "r".into() },
        |id| Command::Needs { id: id.clone(), needs: vec!["1".into()] },
        |id| Command::Assign { id: id.clone(), to: Some(fixer().id) },
    ];
    for write in writes {
        let id = w.make(&o, "lapsing");
        let c = w.claim(&a, &id);
        w.now = c.until;
        let before = w.log.len();
        w.ok(write(&id), &o);
        assert!(matches!(w.log[before], Event::TaskExpired { epoch, .. } if epoch == c.epoch), "{:?}", w.log[before]);
        assert_eq!(w.complete(&a, &id, &c).unwrap_err().code, "claim_lost");
    }
}

fn claim_ready_takes_a_lapsed_task(w: &mut World) {
    let (o, a) = (julian(), claude());
    let id = w.make(&o, "lapsing");
    let c = w.claim(&a, &id);
    let nothing = ready_claim(w);
    assert_eq!(w.no(nothing, &o), "nothing_ready");
    w.now = c.until;
    let before = w.log.len();
    let take = ready_claim(w);
    assert!(matches!(w.ok(take, &o), Reply::Claim { task, claim, .. } if task.id == id && claim.epoch == c.epoch + 1));
    assert!(matches!(w.log[before], Event::TaskExpired { .. }) && matches!(w.log[before + 1], Event::TaskClaimed { .. }));
}

fn only_the_engine_extends_or_ends_a_claim_without_its_token(w: &mut World) {
    let (o, a, e) = (julian(), claude(), Actor::engine());
    let id = w.make(&o, "worked");
    let c = w.claim(&a, &id);
    let extend = |epoch| Command::Extend { id: id.clone(), epoch, lease_ms: Some(10 * MIN) };
    let end = |epoch| Command::End { id: id.clone(), epoch, reason: "its terminal is gone".into() };
    for who in [o.clone(), a.clone(), eve()] {
        assert_eq!(w.no(extend(c.epoch), &who), "task_not_owned");
        assert_eq!(w.no(end(c.epoch), &who), "task_not_owned");
    }
    // the lease runs from now, and the holder's own token still renews it
    w.now += 5 * MIN;
    assert!(matches!(w.ok(extend(c.epoch), &e), Reply::Task { task, outcome: Outcome::Extended } if task.until == Some(w.now + 10 * MIN)));
    w.ok(Command::Renew { id: id.clone(), epoch: c.epoch, token: c.token.clone(), lease_ms: None }, &a);
    // fenced by the epoch
    assert_eq!(w.no(extend(c.epoch + 1), &e), "claim_lost");
    assert_eq!(w.no(end(c.epoch + 1), &e), "claim_lost");
    assert_eq!(w.state(&id), TaskState::Claimed);
    // the end is at once, as an expiry with its reason, and the holder's next write is lost
    assert!(matches!(w.ok(end(c.epoch), &e), Reply::Task { task, outcome: Outcome::Ended } if task.state == TaskState::Ready));
    assert!(matches!(w.log.last(), Some(Event::TaskExpired { reason: Some(r), .. }) if r == "its terminal is gone"));
    assert_eq!(w.complete(&a, &id, &c).unwrap_err().code, "claim_lost");
    assert_eq!(w.no(end(c.epoch), &e), "claim_lost");
    assert_eq!(w.no(extend(c.epoch), &e), "claim_lost");
    // a newer claim is not the old epoch's
    let c2 = w.claim(&fixer(), &id);
    assert_eq!(w.no(extend(c.epoch), &e), "claim_lost");
    w.ok(extend(c2.epoch), &e);
}

fn a_claim_is_settled_by_the_actor_that_made_it_and_the_engine_extends_a_lapsed_one_nobody_took(w: &mut World) {
    let (o, a, e) = (julian(), claude(), Actor::engine());
    let id = w.make(&o, "worked");
    let c = w.claim(&a, &id);
    // another agent that has the token (it read the claims file) is not the holder
    let other = Actor::agent("julian", "codex", Some("term-1".into()));
    assert_eq!(w.complete(&other, &id, &c).unwrap_err().code, "claim_lost");
    for command in [
        Command::Renew { id: id.clone(), epoch: c.epoch, token: c.token.clone(), lease_ms: None },
        Command::Release { id: id.clone(), epoch: c.epoch, token: c.token.clone() },
        Command::Fail { id: id.clone(), epoch: c.epoch, token: c.token.clone(), reason: "x".into() },
        Command::Block { id: id.clone(), reason: "x".into(), kind: None, epoch: Some(c.epoch), token: Some(c.token.clone()) },
    ] {
        assert_eq!(w.no(command, &other), "claim_lost");
    }
    assert_eq!(w.state(&id), TaskState::Claimed);
    // the lease lapsed while the engine did not watch, nothing has written the expiry: the engine extends the claim, as it does a live one
    w.now = c.until + 3 * MIN;
    let before = w.log.len();
    assert!(matches!(w.ok(Command::Extend { id: id.clone(), epoch: c.epoch, lease_ms: None }, &e), Reply::Task { outcome: Outcome::Extended, .. }));
    assert!(w.log[before..].iter().all(|ev| matches!(ev, Event::TaskRenewed { .. })), "no expiry is written: {:?}", &w.log[before..]);
    assert_eq!(w.state(&id), TaskState::Claimed);
    w.complete(&a, &id, &c).unwrap();
    // once another agent took the lapsed task, the old epoch is gone
    let again = w.make(&o, "second");
    let c2 = w.claim(&a, &again);
    w.now = c2.until + MIN;
    w.claim(&fixer(), &again);
    assert_eq!(w.no(Command::Extend { id: again.clone(), epoch: c2.epoch, lease_ms: None }, &e), "claim_lost");
}

fn a_person_acts_for_what_the_engine_made(w: &mut World) {
    let (e, o, a) = (Actor::engine(), julian(), claude());
    let id = w.make(&e, "made by an automation");
    // on one machine the person stands where `manage` stands; an agent does not
    assert_eq!(w.no(Command::Cancel { id: id.clone(), reason: "x".into() }, &a), "task_not_owned");
    let block = Command::Block { id: id.clone(), reason: "look".into(), kind: None, epoch: None, token: None };
    w.ok(block, &o);
    w.ok(Command::Unblock { id: id.clone() }, &eve());
    // assignment carries a whole actor id, and the owner being the engine does not matter
    assert_eq!(w.no(Command::Assign { id: id.clone(), to: Some("fixer".into()) }, &o), "invalid_request");
    w.ok(Command::Assign { id: id.clone(), to: Some(fixer().id) }, &o);
    assert_eq!(w.row(&id).assigned, Actor::from_id(&fixer().id));
    assert_eq!(w.row(&id).assigned.map(|x| x.name), Some("fixer via julian".to_owned()));
    w.claim(&fixer(), &id);
    w.cancel(&o, &id).unwrap();
    assert_eq!(w.state(&id), TaskState::Canceled);
}

fn labels_under_rundr_are_the_engines(w: &mut World) {
    let (e, o, a) = (Actor::engine(), julian(), claude());
    let folder = BTreeMap::from([("rundr.folder".to_owned(), "/work/web".to_owned())]);
    let post = |labels: &BTreeMap<String, String>| Command::Post { channel: "work".into(), text: "x".into(), labels: labels.clone(), client_id: None };
    let create = |labels: &BTreeMap<String, String>| Command::TaskCreate { channel: "work".into(), text: "x".into(), labels: labels.clone(), needs: vec![], assign: None, client_id: None };
    let id = w.make(&o, "task");
    for who in [&o, &a, &eve()] {
        assert_eq!(w.no(post(&folder), who), "reserved_label");
        assert_eq!(w.no(create(&folder), who), "reserved_label");
        assert_eq!(w.no(Command::Label { id: id.clone(), set: folder.clone(), remove: vec![], expect: BTreeMap::new() }, who), "reserved_label");
        assert_eq!(w.no(Command::Label { id: id.clone(), set: BTreeMap::new(), remove: vec!["rundr.branch".into()], expect: BTreeMap::new() }, who), "reserved_label");
    }
    w.ok(post(&folder), &e);
    w.ok(create(&folder), &e);
    w.ok(Command::Label { id: id.clone(), set: folder.clone(), remove: vec![], expect: BTreeMap::new() }, &e);
    assert_eq!(w.row(&id).labels.get("rundr.folder").map(String::as_str), Some("/work/web"));
    // anyone may hold a write on what the engine's label is now
    let step = BTreeMap::from([("step".to_owned(), "fix".to_owned())]);
    let hold = BTreeMap::from([("rundr.folder".to_owned(), Some("/work/web".to_owned()))]);
    w.ok(Command::Label { id: id.clone(), set: step, remove: vec![], expect: hold }, &o);
    w.ok(Command::Label { id: id.clone(), set: BTreeMap::new(), remove: vec!["rundr.folder".into()], expect: BTreeMap::new() }, &e);
    assert_eq!(w.row(&id).labels.get("rundr.folder"), None);
    // the state label cannot be asked for in a claim --ready: it is drawn from the state, not stored
    let filter = Command::ClaimReady { channel: "work".into(), labels: BTreeMap::from([("board.task".to_owned(), "ready".to_owned())]), from: vec![], lease_ms: None, token: "t".into() };
    assert_eq!(w.no(filter, &o), "reserved_label");
}

fn a_retried_create_answers_what_landed_whatever_the_board_is_now(w: &mut World) {
    let o = julian();
    let a = w.make(&o, "a");
    let create = |needs: &[&Id]| Command::TaskCreate {
        channel: "work".into(),
        text: "b".into(),
        labels: BTreeMap::new(),
        needs: needs.iter().map(|s| (*s).clone()).collect(),
        assign: None,
        client_id: Some("k".into()),
    };
    let first = w.ok(create(&[&a]), &o);
    w.cancel(&o, &a).unwrap();
    let before = w.log.len();
    assert_eq!(w.ok(create(&[&a]), &o), first, "the need was canceled since: the retry still answers the task that landed");
    assert_eq!(w.log.len(), before);
    assert_eq!(w.no(create(&[]), &o), "duplicate_id");
    // a new create with a canceled need is still refused
    let fresh = Command::TaskCreate { channel: "work".into(), text: "c".into(), labels: BTreeMap::new(), needs: vec![a.clone()], assign: None, client_id: Some("k2".into()) };
    assert_eq!(w.no(fresh, &o), "invalid_needs");
}

fn a_client_id_is_the_persons_own(w: &mut World) {
    let post = |text: &str| Command::Post { channel: "chat".into(), text: text.into(), labels: BTreeMap::new(), client_id: Some("k".into()) };
    let mine = w.ok(post("hello"), &julian());
    // another person's key is theirs: other content under it is no duplicate of mine
    let theirs = w.ok(post("other"), &eve());
    assert_ne!(theirs, mine);
    assert_eq!(w.ok(post("other"), &eve()), theirs);
    // a person's agents share the person's keys
    assert_eq!(w.ok(post("hello"), &claude()), mine);
    assert_eq!(w.no(post("other"), &claude()), "duplicate_id");
}

#[test]
fn the_tasks_table() {
    type Case = (&'static str, fn(&mut World));
    let cases: &[Case] = &[
        ("of claims that race, one lands", races_one_claim_lands),
        ("a claim's writes are claim_lost once it is over", a_claims_writes_are_claim_lost_when_the_claim_is_over),
        ("leases", leases_are_30s_to_1h_and_15_minutes_by_default),
        ("a lapsed lease is claimable at once", a_lapsed_lease_is_claimable_at_once_and_expiry_is_written),
        ("waiting and ready through needs", a_task_waits_for_what_it_needs),
        ("a failed or canceled prerequisite, reopen", a_failed_or_canceled_prerequisite_readies_nothing),
        ("needs change; cycles", needs_change_while_nobody_holds_the_task),
        ("holds", a_hold_is_for_a_person),
        ("assignment", assignment_keeps_a_task_for_one_actor),
        ("ownership", the_owner_changes_a_task_and_nobody_else_does),
        ("claim --ready and --from", claim_ready_takes_only_your_own_unless_from_names_the_owner),
        ("reserved labels", labels_under_board_are_the_boards_own),
        ("idempotent writes", a_client_id_lands_once),
        ("a thread is a task and its log", a_thread_is_the_task_and_its_work_log),
        ("a retried claim", a_retried_claim_answers_the_claim),
        ("a retried claim --ready", a_retried_claim_ready_answers_the_claim_never_a_second_task),
        ("expiry is written by the write that sees it", every_write_that_sees_a_lapsed_claim_writes_the_expiry_first),
        ("claim --ready takes a lapsed task", claim_ready_takes_a_lapsed_task),
        ("the engine's extend and end", only_the_engine_extends_or_ends_a_claim_without_its_token),
        ("a claim belongs to its actor; extending a lapsed claim", a_claim_is_settled_by_the_actor_that_made_it_and_the_engine_extends_a_lapsed_one_nobody_took),
        ("a person and the engine's tasks", a_person_acts_for_what_the_engine_made),
        ("labels under rundr.", labels_under_rundr_are_the_engines),
        ("a retried create", a_retried_create_answers_what_landed_whatever_the_board_is_now),
        ("client ids are a person's", a_client_id_is_the_persons_own),
    ];
    for (name, case) in cases {
        let mut w = World::new();
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            case(&mut w);
            w.check_replay();
        }));
        if let Err(e) = ran {
            eprintln!("case failed: {name}");
            std::panic::resume_unwind(e);
        }
    }
}
