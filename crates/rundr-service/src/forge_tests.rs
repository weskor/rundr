//! The engine's own watcher of requests: back-off after a failure, a forge that cannot be asked stopped until a refresh and said once, a request given up on after eight hard failures, and only the
//! workspaces an active automation listens to polled at all.

use super::forge::{Look, Poller, Reply, Said};
use rundr_automations::model::Ms;
use rundr_explain::forge::events::{Event, Job};
use rundr_explain::forge::watch::{Step, Watched};
use rundr_explain::forge::{Check, CheckStatus, ForgeError, Known, RequestDetails, RequestState, Review};
use rundr_explain::model::Forge;

const T0: Ms = 1_000_000;

fn look(branch: &str) -> Look {
    Look { top: "/work/x".into(), branch: branch.into() }
}

fn wants(ids: &[&str]) -> Vec<(String, Look)> {
    ids.iter().map(|id| ((*id).to_owned(), look("fix"))).collect()
}

fn none() -> Result<Reply, ForgeError> {
    Ok(Reply { step: Step::NoRequest, viewer: None })
}

fn ids(started: &[(String, Look, super::forge::Ask)]) -> Vec<&str> {
    started.iter().map(|(id, ..)| id.as_str()).collect()
}

/// A workspace no active automation listens to is not polled, and one that is is polled once and again only when its interval has run out; a failure waits twice as long each time, up to 15 minutes,
/// and a success starts over.
#[test]
fn only_what_is_listened_to_is_polled_and_a_failure_waits_twice_as_long_each_time_and_a_success_starts_over() {
    let mut p = Poller::default();
    assert!(p.plan(&[], T0).is_empty(), "nobody listens: nothing is asked");
    let w = wants(&["a"]);
    assert_eq!(ids(&p.plan(&w, T0)), ["a"]);
    assert!(p.plan(&w, T0 + 1_000).is_empty(), "its poll is still running");
    let boom = || Err(ForgeError::Offline(Forge::Gitlab));
    let (landed, said) = p.finish("a", &look("fix"), boom(), T0 + 1_000);
    assert!(landed.is_none() && said.is_empty());
    let first = p.wake().expect("a retry is planned") - (T0 + 1_000);
    assert!(p.plan(&w, T0 + 1_000 + first - 1).is_empty(), "not before it is due");
    assert_eq!(ids(&p.plan(&w, T0 + 1_000 + first)), ["a"]);
    let at = T0 + 1_000 + first;
    p.finish("a", &look("fix"), boom(), at);
    let second = p.wake().expect("another retry") - at;
    assert!(second > first && second <= 15 * 60_000, "it waits longer: {first} then {second}");
    // A success starts the pace over: the quiet interval, not the back-off.
    let at = at + second;
    assert_eq!(ids(&p.plan(&w, at)), ["a"]);
    p.finish("a", &look("fix"), none(), at);
    let quiet = p.wake().expect("the next look") - at;
    assert_eq!(quiet, rundr_automations::poll::QUIET_EVERY.as_millis() as Ms);
    // The automation that listened is gone: the workspace is forgotten.
    assert!(p.plan(&[], at + quiet).is_empty());
}

/// A missing CLI stops that forge for every workspace until a refresh, and is said once.
#[test]
fn a_missing_cli_stops_that_forge_until_a_refresh_and_is_said_once() {
    let mut p = Poller::default();
    let w = wants(&["a", "b"]);
    assert_eq!(p.plan(&w, T0).len(), 2);
    let (_, said) = p.finish("a", &look("fix"), Err(ForgeError::MissingCli(Forge::Gitlab)), T0 + 1);
    assert_eq!(said, [Said::Cli { forge: Forge::Gitlab, host: None, missing: true }]);
    let (_, said) = p.finish("b", &look("fix"), Err(ForgeError::MissingCli(Forge::Gitlab)), T0 + 1);
    assert!(said.is_empty(), "not said again: {said:?}");
    assert!(p.plan(&w, T0 + 3_600_000).is_empty(), "an hour later it is still not asked: the CLI is not there");
    p.refresh();
    assert_eq!(p.plan(&w, T0 + 3_600_001).len(), 2, "a refresh asks again");
}

/// Eight hard failures in a row give the request up (said once); a refresh asks again.
#[test]
fn eight_hard_failures_in_a_row_give_a_request_up_until_a_refresh() {
    let mut p = Poller::default();
    let w = wants(&["a"]);
    let mut now = T0;
    let mut gave_up = Vec::new();
    for _ in 0..8 {
        let started = p.plan(&w, now);
        assert_eq!(started.len(), 1, "asked at {now}");
        let (_, said) = p.finish("a", &look("fix"), Err(ForgeError::Failed("boom".into())), now);
        gave_up.extend(said.into_iter().filter(|s| matches!(s, Said::GivenUp { .. })));
        now = p.wake().unwrap_or(now + 3_600_000).max(now + 1);
    }
    assert_eq!(gave_up, [Said::GivenUp { workspace: "a".into() }], "said once, at the eighth");
    assert!(p.plan(&w, now + 86_400_000).is_empty(), "given up: not asked, however long it is");
    p.refresh();
    assert_eq!(p.plan(&w, now + 86_400_001).len(), 1);
}

/// The request !565, open, its pipeline failing in the job `lint`.
fn failing_read() -> Result<Reply, ForgeError> {
    let check = |name: &str, status| Check { name: name.into(), status, url: None, external_url: None, duration: None, group: Some("test".into()) };
    let details = RequestDetails {
        number: 565,
        forge: Forge::Gitlab,
        host: "gitlab.com".into(),
        url: "https://gitlab.com/a/b/-/merge_requests/565".into(),
        state: RequestState::Open,
        title: "Fix the thing".into(),
        description: String::new(),
        description_cut: false,
        author: "me".into(),
        draft: false,
        source_branch: "fix".into(),
        target_branch: "main".into(),
        head_sha: Some("a1".into()),
        created_at: None,
        updated_at: None,
        reviewers: Vec::new(),
        labels: Vec::new(),
        conflicts: false,
        mergeable: Some(true),
        checks: vec![check("build", CheckStatus::Passing), check("lint", CheckStatus::Failing), check("e2e", CheckStatus::Running)],
        checks_more: false,
    };
    let read = Watched { details, review: Review::Pending, remarks: Vec::new(), unresolved: None, reads: None };
    let known = Known { origin: rundr_explain::change::Origin { forge: Forge::Gitlab, repo_arg: "a/b".into() }, number: 565 };
    Ok(Reply { step: Step::Read { known, fingerprint: None, read: Box::new(read) }, viewer: Some("me".into()) })
}

fn told(p: &mut Poller, branch: &str, result: Result<Reply, ForgeError>, now: Ms) -> Vec<Event> {
    p.finish("a", &look(branch), result, now).0.map(|l| l.events).expect("a read landed")
}

/// A request that appears on a branch the poller has looked at and found none on is news from its first read: its failing job is told once. The same request met at the poller's very first look
/// (the engine just started) and one that is the first of a branch that just changed are only a baseline: what was already failing is old news.
#[test]
fn a_request_that_appears_is_news_and_one_met_at_the_start_or_after_a_branch_change_is_a_baseline() {
    let lint = Job { name: "lint".into(), stage: Some("test".into()) };
    let quiet = rundr_automations::poll::QUIET_EVERY.as_millis() as Ms;
    // Looked at, none; then a request with a failing job.
    let mut p = Poller::default();
    let w = wants(&["a"]);
    assert_eq!(ids(&p.plan(&w, T0)), ["a"]);
    p.finish("a", &look("fix"), none(), T0);
    assert!(p.found_none("a"), "the automations' cursors are told the branch has none");
    assert_eq!(ids(&p.plan(&w, T0 + quiet)), ["a"]);
    assert_eq!(told(&mut p, "fix", failing_read(), T0 + quiet), [Event::ChecksFailed { jobs: vec![lint.clone()] }]);
    assert!(!p.found_none("a"));
    // Once: the next read of the same request tells nothing.
    assert_eq!(ids(&p.plan(&w, T0 + quiet + 90_000)), ["a"]);
    assert_eq!(told(&mut p, "fix", failing_read(), T0 + quiet + 90_000), []);

    // The first look after a start finds it: a baseline.
    let mut p = Poller::default();
    assert_eq!(ids(&p.plan(&w, T0)), ["a"]);
    assert!(!p.found_none("a"));
    assert_eq!(told(&mut p, "fix", failing_read(), T0), []);

    // The branch changes after a look that found none: the new branch's first request is a baseline.
    let mut p = Poller::default();
    assert_eq!(ids(&p.plan(&w, T0)), ["a"]);
    p.finish("a", &look("fix"), none(), T0);
    let other: Vec<(String, Look)> = vec![("a".to_owned(), look("other"))];
    assert_eq!(ids(&p.plan(&other, T0 + 1_000)), ["a"], "another branch is looked at at once");
    assert!(!p.found_none("a"), "what was read of the old branch is forgotten");
    assert_eq!(told(&mut p, "other", failing_read(), T0 + 1_000), []);
}

/// A branch with no request whose head commit moved is looked at at the open pace for ten minutes after the move, and at the quiet one again after; a head that did not move keeps the quiet pace.
#[test]
fn a_branch_without_a_request_is_looked_at_at_the_open_pace_for_a_while_after_its_head_moved() {
    use rundr_automations::poll::{FRESH_FOR, OPEN_EVERY, QUIET_EVERY};
    let (open, quiet, fresh) = (OPEN_EVERY.as_millis() as Ms, QUIET_EVERY.as_millis() as Ms, FRESH_FOR.as_millis() as Ms);
    let mut p = Poller::default();
    let w = wants(&["a"]);
    p.head("a", "a1", T0);
    assert_eq!(ids(&p.plan(&w, T0)), ["a"]);
    p.finish("a", &look("fix"), none(), T0);
    assert_eq!(p.wake(), Some(T0 + quiet), "the first sight of a head is no move");
    p.head("a", "a1", T0 + 1_000);
    p.head("a", "", T0 + 2_000);
    assert_eq!(p.wake(), Some(T0 + quiet), "a head that did not move (or is not known) keeps the quiet pace");
    // It moves: the look that waits out the quiet interval is brought forward.
    let moved = T0 + 10_000;
    p.head("a", "b2", moved);
    assert_eq!(p.wake(), Some(moved + open));
    assert!(p.plan(&w, moved + open - 1).is_empty());
    let mut now = moved + open;
    loop {
        assert_eq!(ids(&p.plan(&w, now)), ["a"], "looked at at {now}");
        p.finish("a", &look("fix"), none(), now);
        let wait = p.wake().expect("the next look") - now;
        if now - moved < fresh {
            assert_eq!(wait, open, "{} ms after the move", now - moved);
        } else {
            assert_eq!(wait, quiet, "{} ms after the move", now - moved);
            break;
        }
        now += wait;
    }
}

/// A back-off after a failed read is not shortened by a head that moved, before or after the failure, and neither is a branch whose request is open brought forward.
#[test]
fn a_head_that_moved_does_not_shorten_a_back_off() {
    use rundr_automations::poll::backoff;
    let w = wants(&["a"]);
    let boom = || Err(ForgeError::Offline(Forge::Gitlab));
    // The head moves while the look waits out a failure.
    let mut p = Poller::default();
    p.head("a", "a1", T0);
    p.plan(&w, T0);
    p.finish("a", &look("fix"), boom(), T0);
    let due = p.wake();
    assert_eq!(due, Some(T0 + backoff(1, false).as_millis() as Ms));
    p.head("a", "b2", T0 + 1_000);
    assert_eq!(p.wake(), due, "the back-off stands");
    assert!(p.plan(&w, T0 + 1_000 + 90_000).is_empty());
    // The head moved before the look that fails.
    let mut p = Poller::default();
    p.head("a", "a1", T0);
    p.plan(&w, T0);
    p.finish("a", &look("fix"), none(), T0);
    p.head("a", "b2", T0 + 1_000);
    assert_eq!(ids(&p.plan(&w, T0 + 1_000 + 90_000)), ["a"]);
    p.finish("a", &look("fix"), boom(), T0 + 91_000);
    assert_eq!(p.wake(), Some(T0 + 91_000 + backoff(1, false).as_millis() as Ms));
}
