//! The watcher's schedule and memory, through its machine: every case with the answers a forge would give.

use super::fixture::*;
use super::*;
use rundr_explain::forge::watch::Watched;
use rundr_explain::forge::{Checks, Review};

#[test]
fn a_space_is_looked_at_when_it_first_appears_and_not_again_while_that_look_runs() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let w1 = wants(&["sp1"]);
    assert_eq!(ids(&w.plan(&w1, t0)), ["sp1"]);
    assert!(w.plan(&w1, at(t0, 1)).is_empty(), "the first look has not ended");
    assert!(w.plan(&w1, at(t0, 1000)).is_empty(), "however long it takes");
}

#[test]
fn a_space_with_a_request_is_looked_at_every_90_seconds_and_one_without_every_5_minutes() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let w2 = wants(&["with", "without"]);
    assert_eq!(w.plan(&w2, t0).len(), 2);
    answer(&mut w, "with", &look("fix", "a1"), open(7), t0, 1);
    answer(&mut w, "without", &look("fix", "a1"), Ok(None), t0, 1);
    assert!(w.plan(&w2, at(t0, 90)).is_empty(), "89 s after the answer");
    assert_eq!(ids(&w.plan(&w2, at(t0, 91))), ["with"]);
    answer(&mut w, "with", &look("fix", "a1"), open(7), t0, 91);
    assert!(w.plan(&w2, at(t0, 180)).is_empty(), "89 s after the second answer");
    // The space without a request waits five minutes from its answer.
    let only = wants(&["without"]);
    assert!(w.plan(&only, at(t0, 300)).is_empty());
    assert_eq!(ids(&w.plan(&only, at(t0, 301))), ["without"], "300 s after its answer");
    assert_eq!(QUIET_EVERY, Duration::from_secs(300));
    assert_eq!(OPEN_EVERY, Duration::from_secs(90));
}

#[test]
fn a_new_branch_or_head_is_looked_at_at_once_even_before_the_interval_and_the_old_request_goes() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let one = |l: Look| vec![("sp1".to_string(), l)];
    w.plan(&one(look("fix", "a1")), t0);
    answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 1);
    assert!(w.request_for("sp1").is_some());
    // A new commit on the same branch: asked again, and the request stays up until the answer.
    assert_eq!(ids(&w.plan(&one(look("fix", "b2")), at(t0, 5))), ["sp1"]);
    assert!(w.request_for("sp1").is_some());
    answer(&mut w, "sp1", &look("fix", "b2"), open(7), t0, 6);
    // Another branch: the old branch's request is gone the moment it is seen, and the new branch is asked about.
    assert_eq!(ids(&w.plan(&one(look("other", "c3")), at(t0, 8))), ["sp1"]);
    assert!(w.request_for("sp1").is_none());
}

#[test]
fn an_answer_for_a_branch_the_space_has_left_is_dropped() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let one = |l: Look| vec![("sp1".to_string(), l)];
    w.plan(&one(look("fix", "a1")), t0);
    // The space moves to another branch while the first look runs: that look is held back, and its answer is not the new branch's.
    assert!(w.plan(&one(look("other", "c3")), at(t0, 1)).is_empty());
    answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 2);
    assert!(w.request_for("sp1").is_none());
    assert_eq!(ids(&w.plan(&one(look("other", "c3")), at(t0, 3))), ["sp1"], "and the new branch is looked at next");
}

#[test]
fn never_more_than_two_looks_run_and_the_rest_wait_for_a_place() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let w4 = wants(&["a", "b", "c", "d"]);
    assert_eq!(ids(&w.plan(&w4, t0)), ["a", "b"]);
    assert!(w.plan(&w4, at(t0, 1)).is_empty());
    answer(&mut w, "a", &look("fix", "a1"), Ok(None), t0, 2);
    assert_eq!(ids(&w.plan(&w4, at(t0, 2))), ["c"], "one place is free");
    answer(&mut w, "b", &look("fix", "a1"), Ok(None), t0, 3);
    answer(&mut w, "c", &look("fix", "a1"), Ok(None), t0, 3);
    assert_eq!(ids(&w.plan(&w4, at(t0, 3))), ["d"]);
}

#[test]
fn a_failure_waits_twice_as_long_each_time_up_to_fifteen_minutes_and_a_success_starts_over() {
    assert_eq!(backoff(1, true), Duration::from_secs(180));
    assert_eq!(backoff(2, true), Duration::from_secs(360));
    assert_eq!(backoff(3, true), Duration::from_secs(720));
    assert_eq!(backoff(4, true), rundr_automations::poll::BACKOFF_MAX);
    assert_eq!(backoff(1, false), Duration::from_secs(600));
    assert_eq!(backoff(2, false), rundr_automations::poll::BACKOFF_MAX);
    assert_eq!(backoff(40, false), rundr_automations::poll::BACKOFF_MAX);
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let w1 = wants(&["sp1"]);
    let boom = || Err(ForgeError::Offline(Forge::Gitlab));
    w.plan(&w1, t0);
    answer(&mut w, "sp1", &look("fix", "a1"), boom(), t0, 1);
    assert!(w.plan(&w1, at(t0, 600)).is_empty(), "10 minutes: the quiet interval doubled is 601 s after the answer");
    assert_eq!(w.plan(&w1, at(t0, 602)).len(), 1);
    answer(&mut w, "sp1", &look("fix", "a1"), boom(), t0, 602);
    assert!(w.plan(&w1, at(t0, 602 + 899)).is_empty(), "now the cap, 15 minutes");
    assert_eq!(w.plan(&w1, at(t0, 602 + 900)).len(), 1);
    answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 1502);
    assert!(w.plan(&w1, at(t0, 1502 + 89)).is_empty());
    assert_eq!(w.plan(&w1, at(t0, 1502 + 90)).len(), 1, "back to the plain interval");
}

#[test]
fn a_space_without_a_request_is_polled_every_90_seconds_for_ten_minutes_after_its_head_moved_and_a_back_off_is_not_shortened() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let one = |l: Look| vec![("sp1".to_string(), l)];
    w.plan(&one(look("fix", "a1")), t0);
    answer(&mut w, "sp1", &look("fix", "a1"), Ok(None), t0, 1);
    assert!(w.plan(&one(look("fix", "a1")), at(t0, 299)).is_empty(), "a head that did not move: the quiet interval");
    // The head moves (looked at at once), finds none: the open pace until ten minutes after the move.
    assert_eq!(ids(&w.plan(&one(look("fix", "b2")), at(t0, 10))), ["sp1"]);
    answer(&mut w, "sp1", &look("fix", "b2"), Ok(None), t0, 11);
    assert!(w.plan(&one(look("fix", "b2")), at(t0, 100)).is_empty());
    assert_eq!(ids(&w.plan(&one(look("fix", "b2")), at(t0, 101))), ["sp1"], "90 s after the answer");
    answer(&mut w, "sp1", &look("fix", "b2"), Ok(None), t0, 101);
    // Poll on, 90 s apart, while the window (600 s after the move at 10) lasts.
    let mut secs = 191;
    while secs < 10 + 600 {
        assert_eq!(ids(&w.plan(&one(look("fix", "b2")), at(t0, secs))), ["sp1"], "at {secs}");
        answer(&mut w, "sp1", &look("fix", "b2"), Ok(None), t0, secs);
        assert!(w.plan(&one(look("fix", "b2")), at(t0, secs + 89)).is_empty());
        secs += 90;
    }
    // The look that ends after the window waits the quiet interval again.
    assert!(secs - 10 >= 600);
    assert_eq!(ids(&w.plan(&one(look("fix", "b2")), at(t0, secs))), ["sp1"]);
    answer(&mut w, "sp1", &look("fix", "b2"), Ok(None), t0, secs);
    assert!(w.plan(&one(look("fix", "b2")), at(t0, secs + 299)).is_empty());
    assert_eq!(w.plan(&one(look("fix", "b2")), at(t0, secs + 300)).len(), 1);
    // A failure after a move waits the back-off, not the open pace.
    let (mut w, t0) = (Watcher::default(), Instant::now());
    w.plan(&one(look("fix", "a1")), t0);
    answer(&mut w, "sp1", &look("fix", "a1"), Ok(None), t0, 1);
    assert_eq!(w.plan(&one(look("fix", "b2")), at(t0, 10)).len(), 1);
    answer(&mut w, "sp1", &look("fix", "b2"), Err(ForgeError::Offline(Forge::Gitlab)), t0, 11);
    assert!(w.plan(&one(look("fix", "b2")), at(t0, 11 + 599)).is_empty());
    assert_eq!(w.plan(&one(look("fix", "b2")), at(t0, 11 + 601)).len(), 1);
}

#[test]
fn a_missing_cli_or_login_stops_that_forge_until_a_refresh_and_is_said_once_per_forge() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let w3 = wants(&["a", "b", "c"]);
    assert_eq!(w.plan(&w3, t0).len(), 2);
    let said = answer(&mut w, "a", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 1);
    assert_eq!(said, [Notice::Cli { forge: Forge::Gitlab, host: None, missing: true }]);
    // The other gitlab space that was running ends the same way: not said again.
    assert_eq!(answer(&mut w, "b", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 1), []);
    assert!(w.is_stopped(Forge::Gitlab));
    // `a` and `b` know their forge: never asked again, however long it is. `c` never answered, so it is asked once.
    assert_eq!(ids(&w.plan(&w3, at(t0, 100_000))), ["c"]);
    assert_eq!(answer(&mut w, "c", &look("fix", "a1"), Err(ForgeError::NotLoggedIn(Forge::Github, "github.com".into())), t0, 100_001), [Notice::Cli { forge: Forge::Github, host: Some("github.com".into()), missing: false }]);
    assert!(w.plan(&w3, at(t0, 200_000)).is_empty());
    // A refresh asks again; a second failure of a forge already told about is silent.
    w.refresh();
    assert!(!w.is_stopped(Forge::Gitlab));
    assert_eq!(w.plan(&w3, at(t0, 200_001)).len(), 2);
    assert_eq!(answer(&mut w, "a", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 200_002), []);
    assert!(w.is_stopped(Forge::Gitlab), "and it stops again");
}

#[test]
fn a_failure_that_is_not_about_the_cli_backs_off_quietly() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let w1 = wants(&["sp1"]);
    w.plan(&w1, t0);
    for error in [ForgeError::Offline(Forge::Github), ForgeError::Timeout(Forge::Github), ForgeError::Failed("x".into())] {
        w.slots.get_mut("sp1").unwrap().running = true;
        w.running = 1;
        assert_eq!(w.finish("sp1", &look("fix", "a1"), Err(error), t0), []);
    }
    assert!(!w.is_stopped(Forge::Github));
}

#[test]
fn a_space_that_is_gone_is_forgotten_with_its_request_and_its_running_look_is_dropped() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    w.plan(&wants(&["sp1", "sp2"]), t0);
    answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 1);
    assert!(w.plan(&wants(&["sp2"]), at(t0, 2)).is_empty());
    assert!(w.request_for("sp1").is_none());
    // The answer of the look that was running arrives after the space left: nothing happens.
    assert_eq!(answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 3), []);
    assert!(w.request_for("sp1").is_none());
}

impl Watcher {
    fn request_for(&self, id: &str) -> Option<&RequestInfo> {
        self.found.get(id)
    }
}

fn run(w: &mut Watcher, id: &str, t0: Instant, secs: u64, r: RequestInfo) -> Vec<Notice> {
    w.slots.entry(id.into()).or_default().running = true;
    w.slots.get_mut(id).unwrap().wanted = Some(look("fix", "a1"));
    w.running += 1;
    w.finish(id, &look("fix", "a1"), reply(Ok(Some(r))), at(t0, secs))
}

/// A poll that reads `read`, by an account called `me`.
fn run_read(w: &mut Watcher, id: &str, t0: Instant, secs: u64, read: Watched) -> Vec<Notice> {
    w.slots.entry(id.into()).or_default().running = true;
    w.slots.get_mut(id).unwrap().wanted = Some(look("fix", "a1"));
    w.running += 1;
    w.finish(id, &look("fix", "a1"), Ok(Reply { step: step_of(read), viewer: Some("me".into()) }), at(t0, secs))
}

fn events_of(notices: &[Notice]) -> Vec<&Event> {
    notices.iter().filter_map(|n| if let Notice::Event { event, .. } = n { Some(event) } else { None }).collect()
}

#[test]
fn a_failing_check_the_checks_passing_and_a_conflict_are_said_once_each_and_the_first_look_says_nothing() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let state = |checks| watched_of(&info(Forge::Gitlab, 565, checks, Review::Pending));
    // The first look, even of a request that is failing, says nothing.
    assert_eq!(run_read(&mut w, "sp1", t0, 0, state(Checks::Failing)), []);
    // The same state again: nothing. A check that runs is not worth saying.
    assert_eq!(run_read(&mut w, "sp1", t0, 90, state(Checks::Failing)), []);
    assert_eq!(run_read(&mut w, "sp1", t0, 180, state(Checks::Running)), []);
    let passed = run_read(&mut w, "sp1", t0, 270, state(Checks::Passing));
    assert!(matches!(passed.as_slice(), [Notice::Event { space, event: Event::ChecksPassed { count: 1 }, info }] if space == "sp1" && info.number == 565), "{passed:?}");
    assert_eq!(run_read(&mut w, "sp1", t0, 360, state(Checks::Passing)), [], "never again for the same state");
    // Failing after that: said once, with the job's name.
    let failed = run_read(&mut w, "sp1", t0, 450, state(Checks::Failing));
    assert!(matches!(events_of(&failed).as_slice(), [Event::ChecksFailed { jobs }] if jobs.len() == 1 && jobs[0].name == "build"), "{failed:?}");
    assert_eq!(run_read(&mut w, "sp1", t0, 540, state(Checks::Failing)), []);
    // A conflict is said once.
    assert_eq!(run_read(&mut w, "sp1", t0, 600, state(Checks::Passing)).len(), 1, "passing again");
    let mut conflicted = state(Checks::Passing);
    conflicted.details.conflicts = true;
    conflicted.details.mergeable = Some(false);
    assert_eq!(events_of(&run_read(&mut w, "sp1", t0, 700, conflicted.clone())), [&Event::Conflicts]);
    assert_eq!(run_read(&mut w, "sp1", t0, 790, conflicted), []);
}

#[test]
fn a_request_that_appears_is_news_and_another_requests_first_state_is_not_a_change() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let bad = |n| info(Forge::Github, n, Checks::Failing, Review::Pending);
    // A look that found nothing, then a request already failing: it appeared, so what fails in it is news.
    w.slots.entry("sp1".into()).or_default().wanted = Some(look("fix", "a1"));
    w.slots.get_mut("sp1").unwrap().running = true;
    w.running = 1;
    w.finish("sp1", &look("fix", "a1"), reply(Ok(None)), t0);
    let appeared = run(&mut w, "sp1", t0, 10, bad(5));
    assert!(matches!(events_of(&appeared).as_slice(), [Event::ChecksFailed { jobs }] if jobs.len() == 1 && jobs[0].name == "build"), "{appeared:?}");
    // A different request on the branch (the first was merged, a new one opened): its first state says nothing.
    assert_eq!(run(&mut w, "sp1", t0, 20, info(Forge::Github, 6, Checks::Passing, Review::Pending)), []);
    let after = run(&mut w, "sp1", t0, 30, bad(6));
    assert_eq!(after.len(), 1);
    // A failed look in between does not forget the state: no repeat when the failure ends.
    w.slots.get_mut("sp1").unwrap().running = true;
    w.running = 1;
    w.finish("sp1", &look("fix", "a1"), Err(ForgeError::Offline(Forge::Github)), at(t0, 40));
    assert_eq!(run(&mut w, "sp1", t0, 50, bad(6)), []);
}

#[test]
fn clearing_the_watcher_for_the_setting_forgets_requests_but_not_what_the_person_was_told() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    w.plan(&wants(&["sp1"]), t0);
    answer(&mut w, "sp1", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 1);
    run(&mut w, "sp2", t0, 2, info(Forge::Github, 1, Checks::Passing, Review::Pending));
    assert!(w.clear());
    assert!(w.found.is_empty() && !w.is_stopped(Forge::Gitlab));
    assert!(!w.clear());
    // Turned on again, the CLI is still missing: not said a second time.
    w.plan(&wants(&["sp1"]), at(t0, 10));
    assert_eq!(answer(&mut w, "sp1", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 11), []);
}

// ---- the details of a request, for the Change view's Overview ---------------------------------------------------------------------------

fn detail_of(number: u64) -> forge::RequestDetails {
    let mut details = crate::fixture_overview::details(0);
    details.number = number;
    details
}

/// A watcher that has found a request for each of `spaces` (number 565, the head `a1`) and has been told the Overview of each is shown.
fn watching(spaces: &[&str]) -> (Watcher, Instant) {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let wanted = wants(spaces);
    // The looks start two at a time: each is answered at once, so the next two start.
    loop {
        let started = w.plan(&wanted, t0);
        if started.is_empty() {
            break;
        }
        for (id, l) in &started {
            let mut found = info(Forge::Gitlab, 565, Checks::Passing, Review::Pending);
            found.head_sha = Some("a1".into());
            answer(&mut w, id, l, Ok(Some(found)), t0, 0);
            w.want_details(id, false);
        }
    }
    (w, t0)
}

fn started(w: &mut Watcher, spaces: &[&str], now: Instant, watching: bool) -> Vec<(String, Option<u64>)> {
    w.plan_details(&wants(spaces), now, watching).into_iter().map(|(id, _, number)| (id, number)).collect()
}

#[test]
fn nothing_is_read_until_the_overview_has_been_shown_and_then_once_for_the_request_the_watcher_found() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let one = wants(&["sp1"]);
    let first = w.plan(&one, t0);
    answer(&mut w, "sp1", &first[0].1, open(565), t0, 0);
    assert!(w.plan_details(&one, at(t0, 1), true).is_empty(), "the Overview was never shown: nothing is asked of the forge");
    w.want_details("sp1", false);
    assert_eq!(started(&mut w, &["sp1"], at(t0, 2), true), [("sp1".to_owned(), Some(565))]);
    assert_eq!(w.detail("sp1").unwrap().fetch, Fetch::Loading);
    assert!(started(&mut w, &["sp1"], at(t0, 3), true).is_empty(), "not again while it runs");
    w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), at(t0, 4));
    let d = w.detail("sp1").unwrap();
    assert_eq!((d.fetch.clone(), d.details.as_ref().map(|d| d.number)), (Fetch::Ready, Some(565)));
    assert!(started(&mut w, &["sp1"], at(t0, 5), true).is_empty(), "read once for what the watcher found: not read on every poll");
}

#[test]
fn a_request_whose_head_checks_or_review_changed_is_read_again_and_one_that_did_not_is_not() {
    let (mut w, t0) = watching(&["sp1"]);
    assert_eq!(started(&mut w, &["sp1"], t0, true).len(), 1);
    w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), at(t0, 1));
    // The watcher looks again and finds the same request: nothing to read.
    let mut same = info(Forge::Gitlab, 565, Checks::Passing, Review::Pending);
    same.head_sha = Some("a1".into());
    for (n, change) in [("head", 0), ("checks", 1), ("review", 2), ("draft", 3), ("conflicts", 4)] {
        let mut found = same.clone();
        match change {
            0 => found.head_sha = Some("b2".into()),
            1 => found.checks = Checks::Failing,
            2 => found.review = Review::Approved,
            3 => found.draft = true,
            _ => found.conflicts = true,
        }
        w.found.insert("sp1".into(), same.clone());
        assert!(started(&mut w, &["sp1"], at(t0, 10), true).is_empty(), "{n}: the same");
        w.found.insert("sp1".into(), found.clone());
        let now = at(t0, 20 + change as u64 * 10);
        assert_eq!(started(&mut w, &["sp1"], now, true).len(), 1, "{n}: read again");
        // What was read is now for the new state, and is kept as it was read, until the new answer lands.
        assert!(w.detail("sp1").unwrap().details.is_some());
        w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), now);
        w.found.insert("sp1".into(), same.clone());
        w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), now);
        // Back to the first state: read once more, to put the details of that state back.
        assert_eq!(started(&mut w, &["sp1"], at(now, 1), true).len(), 1, "{n}: and back");
        w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), at(now, 2));
    }
}

#[test]
fn reads_share_the_in_flight_cap_with_the_looks_and_back_off_like_them() {
    let (mut w, t0) = watching(&["sp1", "sp2", "sp3"]);
    // Two reads at once at most, whatever the number of spaces; the third waits for one to end.
    let first = started(&mut w, &["sp1", "sp2", "sp3"], t0, true);
    assert_eq!(first.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["sp1", "sp2"]);
    w.finish_details("sp1", &look("fix", "a1"), Err(ForgeError::Offline(Forge::Gitlab)), at(t0, 1));
    assert_eq!(started(&mut w, &["sp1", "sp2", "sp3"], at(t0, 2), true).iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["sp3"], "sp1 is backing off, sp2 runs: sp3 takes the free place");
    // A failure waits twice the open interval, as a look does, and then asks again.
    assert!(started(&mut w, &["sp1"], at(t0, 1 + 2 * 90 - 1), true).is_empty());
    w.finish_details("sp3", &look("fix", "a1"), Ok(Some(detail_of(565))), at(t0, 3));
    assert_eq!(started(&mut w, &["sp1"], at(t0, 1 + 2 * 90), true).len(), 1);
    // And a second failure waits four times.
    w.finish_details("sp1", &look("fix", "a1"), Err(ForgeError::Timeout(Forge::Gitlab)), at(t0, 200));
    assert!(started(&mut w, &["sp1"], at(t0, 200 + 4 * 90 - 1), true).is_empty());
    assert_eq!(started(&mut w, &["sp1"], at(t0, 200 + 4 * 90), true).len(), 1);
    // The looks count the same places: with two looks running no read starts.
    let (mut busy, t1) = watching(&["sp1", "sp2", "sp3"]);
    let looks = busy.plan(&wants(&["sp1", "sp2", "sp3"]), at(t1, 1000));
    assert_eq!(looks.len(), 2, "two looks run");
    assert!(started(&mut busy, &["sp1", "sp2", "sp3"], at(t1, 1000), true).is_empty(), "so no read does");
}

#[test]
fn a_forge_that_was_given_up_on_is_not_asked_for_details_before_a_refresh_and_a_refresh_asks_anyway() {
    let (mut w, t0) = watching(&["sp1"]);
    assert_eq!(started(&mut w, &["sp1"], t0, true).len(), 1);
    w.finish_details("sp1", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), at(t0, 1));
    assert_eq!(w.detail("sp1").unwrap().fetch, Fetch::Failed(ForgeError::MissingCli(Forge::Gitlab)));
    assert!(w.is_stopped(Forge::Gitlab), "the looks stop too");
    assert!(started(&mut w, &["sp1"], at(t0, 100_000), true).is_empty());
    w.refresh();
    assert_eq!(started(&mut w, &["sp1"], at(t0, 100_001), true).len(), 1, "a refresh asks again");
}

#[test]
fn with_watching_off_only_a_refresh_reads_and_it_asks_the_forge_for_the_branchs_request_itself() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    w.plan(&wants(&["sp1"]), t0);
    w.want_details("sp1", false);
    assert!(started(&mut w, &["sp1"], at(t0, 1), false).is_empty(), "the Overview alone reads nothing");
    w.want_details("sp1", true);
    assert_eq!(started(&mut w, &["sp1"], at(t0, 2), false), [("sp1".to_owned(), None)], "the watcher has no request, so no number: the lookup finds it");
    assert!(started(&mut w, &["sp1"], at(t0, 3), false).is_empty(), "one read for one refresh");
    w.finish_details("sp1", &look("fix", "a1"), Ok(None), at(t0, 4));
    assert_eq!(w.detail("sp1").unwrap().fetch, Fetch::Empty, "no open request for the branch");
    // What a refresh read stays while the watcher is off: the setting clears what the looks found, not that.
    w.want_details("sp1", true);
    w.plan_details(&wants(&["sp1"]), at(t0, 5), false);
    w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), at(t0, 6));
    w.clear();
    assert_eq!(w.detail("sp1").unwrap().details.as_ref().map(|d| d.number), Some(565));
}

#[test]
fn an_answer_for_a_branch_the_space_has_left_is_dropped_and_what_was_read_goes_with_the_branch() {
    let (mut w, t0) = watching(&["sp1"]);
    assert_eq!(started(&mut w, &["sp1"], t0, true).len(), 1);
    w.plan(&[("sp1".to_owned(), look("other", "c3"))], at(t0, 1));
    w.finish_details("sp1", &look("fix", "a1"), Ok(Some(detail_of(565))), at(t0, 2));
    let d = w.detail("sp1").unwrap();
    assert_eq!((d.details.is_none(), d.wanted), (true, true), "nothing of the old branch's request is kept, and the Overview is still wanted");
    // A space that is gone takes its details with it.
    w.plan(&[], at(t0, 3));
    assert!(w.detail("sp1").is_none());
}

#[test]
fn the_watchers_own_failure_is_kept_for_the_page_and_cleared_by_an_answer() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let one = wants(&["sp1"]);
    let first = w.plan(&one, t0);
    answer(&mut w, "sp1", &first[0].1, Err(ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.com".into())), t0, 0);
    assert_eq!(w.problem("sp1"), Some(&ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.com".into())));
    w.refresh();
    let again = w.plan(&one, at(t0, 5));
    answer(&mut w, "sp1", &again[0].1, Ok(None), t0, 6);
    assert_eq!(w.problem("sp1"), None);
}

fn fact(seq: u64, events: &[(u64, Event)], request: Option<RequestInfo>) -> rundr_automations::requests::Fact {
    rundr_automations::requests::Fact { branch: "fix".into(), info: request, seq, polled_at: Some(1), events: events.iter().map(|(seq, event)| rundr_automations::requests::Told { seq: *seq, at: 1, event: event.clone() }).collect(), ..Default::default() }
}

/// The engine is the one poller: what the window takes from its file must not toast what happened before the window looked, nor the same event twice, and must say the request is gone when it is.
#[test]
fn what_the_window_takes_from_the_engines_file_tells_each_event_once_and_none_from_before_it_looked() {
    let mut w = Watcher::default();
    let t0 = Instant::now();
    let open = info(Forge::Github, 12, Checks::Failing, Review::Pending);
    let old = [(1, Event::ChecksFailed { jobs: Vec::new() })];
    assert!(w.adopt("sp1", &fact(1, &old, Some(open.clone())), t0).is_empty(), "an event told before this window looked is not toasted");
    assert_eq!(w.found.get("sp1"), Some(&open));
    assert!(w.adopt("sp1", &fact(1, &old, Some(open.clone())), at(t0, 1)).is_empty(), "the same file again tells nothing");
    let both = [(1, Event::ChecksFailed { jobs: Vec::new() }), (2, Event::Conflicts)];
    let told = w.adopt("sp1", &fact(2, &both, Some(open.clone())), at(t0, 2));
    assert_eq!(told.len(), 1, "only the new one");
    assert!(matches!(&told[0], Notice::Event { event: Event::Conflicts, .. }));
    assert_eq!(w.latest_of("sp1", at(t0, 3)).map(|l| l.words.as_str()), Some("conflicts"));
    assert!(w.adopt("sp1", &fact(2, &both, Some(open)), at(t0, 4)).is_empty());
    // The engine found no request any more: it goes.
    w.latest.clear();
    w.adopt("sp1", &fact(2, &both, None), at(t0, 5));
    assert!(!w.found.contains_key("sp1"));
}

#[test]
fn a_request_the_engine_gave_up_on_is_given_up_here_and_a_refresh_by_the_engine_clears_it() {
    let mut w = Watcher::default();
    let mut f = fact(0, &[], None);
    f.given_up = true;
    w.adopt("sp1", &f, Instant::now());
    assert!(w.is_given_up("sp1"));
    f.given_up = false;
    w.adopt("sp1", &f, Instant::now());
    assert!(!w.is_given_up("sp1"));
}

#[test]
fn nothing_runs_once_the_window_has_been_inactive_for_more_than_ten_minutes_and_everything_is_due_when_it_returns() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let w1 = wants(&["sp1"]);
    w.note_window(true, t0);
    assert_eq!(w.plan(&w1, t0).len(), 1);
    answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 1);
    w.note_window(false, at(t0, 10));
    w.note_window(false, at(t0, 400));
    assert_eq!(w.plan(&w1, at(t0, 100)).len(), 1, "inactive for 90 s: still watching, so a toast can come while another app is in front");
    answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 101);
    assert!(w.awake(at(t0, 610)) && !w.awake(at(t0, 611)), "ten minutes after the window left");
    assert!(w.plan(&w1, at(t0, 5000)).is_empty(), "long inactive: nothing");
    w.note_window(true, at(t0, 5001));
    assert_eq!(w.plan(&w1, at(t0, 5001)).len(), 1, "back in front: what is due runs");
}

// ---- the window's side ------------------------------------------------------------------------------------------------
