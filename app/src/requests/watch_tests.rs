//! The watcher's schedule and memory with the t3code design: a request already found is asked about by number with the fingerprint of its last full
//! read, a rate limit pauses and is no failure, 8 hard failures in a row give a request up until a refresh, a host `glab` has no login for is stopped
//! on its own, and the events (once each, never on the first look, the account's own comments left out, merged or closed ends the watch) with the
//! words the sidebar and the Overview show for a while. No forge is asked: the answers are made here.

use super::tests::{at, ids, info, look, step_of, watched_of, wants};
use super::*;
use rundr_explain::forge::watch::Remark;
use rundr_explain::forge::{Checks, Review, ReviewState, Reviewer};

fn read_of(checks: Checks) -> forge::watch::Watched {
    watched_of(&info(Forge::Gitlab, 565, checks, Review::Pending))
}

/// Starts `id`'s poll at `t0 + secs` and ends it with `reply`.
fn poll(w: &mut Watcher, id: &str, t0: Instant, secs: u64, reply: Result<Reply, ForgeError>) -> Vec<Notice> {
    let started = w.plan(&wants(&[id]), at(t0, secs));
    assert_eq!(ids(&started), [id], "a poll starts at {secs}");
    w.finish(id, &started[0].1, reply, at(t0, secs))
}

fn read(read: forge::watch::Watched, viewer: Option<&str>) -> Result<Reply, ForgeError> {
    Ok(Reply { step: step_of(read), viewer: viewer.map(str::to_owned) })
}

fn unchanged() -> Result<Reply, ForgeError> {
    Ok(Reply { step: Step::Unchanged, viewer: None })
}

// ---- the poll of a request that is known -------------------------------------------------------------------------------------------------

#[test]
fn a_poll_of_a_known_request_carries_where_it_is_and_the_fingerprint_and_reads_in_full_once_in_30_minutes_or_on_a_refresh() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let first = w.plan(&wants(&["sp1"]), t0);
    assert_eq!(w.ask("sp1", t0), Ask::default(), "nothing is known of the request yet: the poll looks for it");
    w.finish("sp1", &first[0].1, read(read_of(Checks::Running), None), at(t0, 1));
    let ask = {
        w.plan(&wants(&["sp1"]), at(t0, 100));
        w.ask("sp1", at(t0, 100))
    };
    assert_eq!(ask.known.as_ref().map(|k| k.number), Some(565), "the request is asked about by its number");
    assert_eq!(ask.last.as_ref().map(|f| f.remarks.as_str()), Some(""), "with the fingerprint of the last full read");
    assert!(!ask.force);
    w.finish("sp1", &look("fix", "a1"), unchanged(), at(t0, 101));
    // Unchanged keeps the request, its line and the schedule: 90 seconds.
    assert!(w.found.contains_key("sp1"));
    assert!(w.plan(&wants(&["sp1"]), at(t0, 190)).is_empty());
    assert_eq!(ids(&w.plan(&wants(&["sp1"]), at(t0, 191))), ["sp1"]);
    w.finish("sp1", &look("fix", "a1"), unchanged(), at(t0, 191));
    // A full read is owed once FULL_EVERY has passed since the last one, whatever the fingerprint says.
    assert!(!w.ask("sp1", at(t0, 1 + 30 * 60 - 1)).force);
    assert!(w.ask("sp1", at(t0, 1 + 30 * 60)).force);
    // A refresh: the next poll reads in full, once.
    w.refresh();
    w.plan(&wants(&["sp1"]), at(t0, 200));
    assert!(w.ask("sp1", at(t0, 200)).force);
    assert!(!w.ask("sp1", at(t0, 200)).force, "once");
}

#[test]
fn a_new_head_asks_at_once_without_forgetting_the_request_and_another_branch_forgets_it() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let first = w.plan(&wants(&["sp1"]), t0);
    w.finish("sp1", &first[0].1, read(read_of(Checks::Running), None), at(t0, 1));
    let pushed = vec![("sp1".to_owned(), look("fix", "b2"))];
    assert_eq!(ids(&w.plan(&pushed, at(t0, 5))), ["sp1"], "a commit is asked about at once");
    assert_eq!(w.ask("sp1", at(t0, 5)).known.map(|k| k.number), Some(565), "by number: the fingerprint is the cheap question");
    w.finish("sp1", &look("fix", "b2"), unchanged(), at(t0, 6));
    let other = vec![("sp1".to_owned(), look("other", "c3"))];
    assert_eq!(ids(&w.plan(&other, at(t0, 8))), ["sp1"]);
    assert_eq!(w.ask("sp1", at(t0, 8)), Ask::default(), "another branch is another request: nothing of the old one is carried");
    assert!(w.found.is_empty());
}

// ---- rate limits, failures ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_rate_limit_pauses_the_host_for_30_seconds_doubling_to_15_minutes_and_is_no_failure() {
    let secs: Vec<u64> = (1..=8).map(|n| pause_for(n).as_secs()).collect();
    assert_eq!(secs, [30, 60, 120, 240, 480, 900, 900, 900]);
    let (mut w, t0) = (Watcher::default(), Instant::now());
    poll(&mut w, "sp1", t0, 0, read(read_of(Checks::Running), None));
    let limited = |w: &mut Watcher, secs: u64| {
        let started = w.plan(&wants(&["sp1"]), at(t0, secs));
        assert_eq!(ids(&started), ["sp1"], "sp1 is polled at {secs}");
        assert_eq!(w.finish("sp1", &started[0].1, Err(ForgeError::RateLimited(Forge::Gitlab)), at(t0, secs)), [], "quiet: no toast, no notice");
    };
    limited(&mut w, 91);
    assert!(w.plan(&wants(&["sp1"]), at(t0, 91 + 29)).is_empty(), "paused 30 seconds");
    assert_eq!(w.slots["sp1"].health.failures(), 0, "and no failure");
    assert_eq!(w.slots["sp1"].health.hard(), 0);
    // The pause ends; a second rate limit in a row is 60 seconds.
    limited(&mut w, 91 + 30);
    assert!(w.plan(&wants(&["sp1"]), at(t0, 121 + 59)).is_empty());
    assert_eq!(w.problem("sp1"), Some(&ForgeError::RateLimited(Forge::Gitlab)), "the Overview can say so");
    let again = w.plan(&wants(&["sp1"]), at(t0, 121 + 60));
    assert_eq!(ids(&again), ["sp1"]);
    // A poll that works ends the run of rate limits: the next one is 30 seconds again.
    w.finish("sp1", &again[0].1, unchanged(), at(t0, 181));
    assert_eq!(w.problem("sp1"), None);
    limited(&mut w, 271);
    assert!(w.plan(&wants(&["sp1"]), at(t0, 271 + 29)).is_empty());
    assert_eq!(ids(&w.plan(&wants(&["sp1"]), at(t0, 271 + 30))), ["sp1"], "30 seconds, not 120");
    w.finish("sp1", &look("fix", "a1"), unchanged(), at(t0, 301));
    // A rate limit never gives a request up, however many there are in a row.
    for n in 0..20 {
        limited(&mut w, 5000 + n * 2000);
    }
    assert!(!w.is_given_up("sp1"));
}

#[test]
fn eight_hard_failures_in_a_row_give_a_request_up_until_a_refresh_and_the_network_a_timeout_and_a_rate_limit_do_not_count() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    poll(&mut w, "sp1", t0, 0, read(read_of(Checks::Running), None));
    let mut now = 1000;
    // The network being down and a timeout can outlast any limit and heal by themselves.
    for n in 0..20 {
        poll(&mut w, "sp1", t0, now, Err(if n % 2 == 0 { ForgeError::Offline(Forge::Gitlab) } else { ForgeError::Timeout(Forge::Gitlab) }));
        now += 2000;
    }
    assert!(!w.is_given_up("sp1"));
    for n in 1..=8 {
        assert!(!w.is_given_up("sp1"), "before the {n}th");
        poll(&mut w, "sp1", t0, now, Err(ForgeError::Failed("boom".into())));
        now += 2000;
    }
    assert!(w.is_given_up("sp1"), "the 8th in a row");
    assert!(w.plan(&wants(&["sp1"]), at(t0, now + 100_000)).is_empty(), "not asked again, however long it is");
    assert_eq!(w.problem("sp1"), Some(&ForgeError::Failed("boom".into())));
    // A refresh asks again, and a success starts the count over.
    w.refresh();
    assert!(!w.is_given_up("sp1"));
    poll(&mut w, "sp1", t0, now + 100_001, Err(ForgeError::Failed("boom".into())));
    assert!(!w.is_given_up("sp1"));
    // 6 more with a success in between: never 8 in a row.
    let mut later = now + 200_000;
    for _ in 0..6 {
        poll(&mut w, "sp1", t0, later, Err(ForgeError::Failed("boom".into())));
        later += 2000;
    }
    poll(&mut w, "sp1", t0, later, unchanged());
    for _ in 0..7 {
        later += 2000;
        poll(&mut w, "sp1", t0, later, Err(ForgeError::Failed("boom".into())));
    }
    assert!(!w.is_given_up("sp1"), "a success in between starts the count over");
}

#[test]
fn a_rate_limit_pauses_every_space_on_that_host_and_not_a_space_on_another() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let corp = RequestInfo { host: "gitlab.corp.example".into(), ..info(Forge::Gitlab, 7, Checks::Running, Review::Pending) };
    let three = wants(&["a", "b", "other"]);
    let started = w.plan(&three, t0);
    assert_eq!(started.len(), 2);
    for (id, l) in &started {
        w.finish(id, l, read(read_of(Checks::Running), None), at(t0, 1));
    }
    let last = w.plan(&three, at(t0, 2));
    w.finish("other", &last[0].1, read(watched_of(&corp), None), at(t0, 3));
    // All three are due at 91; `a` is told to wait.
    let due = w.plan(&three, at(t0, 91));
    assert_eq!(ids(&due), ["a", "b"]);
    w.finish("a", &due[0].1, Err(ForgeError::RateLimited(Forge::Gitlab)), at(t0, 91));
    w.finish("b", &due[1].1, unchanged(), at(t0, 91));
    // `b` is due again, but it is on the paused host; `other` is on another and goes.
    w.slots.get_mut("b").unwrap().next = None;
    let during = w.plan(&three, at(t0, 100));
    assert_eq!(ids(&during), ["other"], "gitlab.com is paused, the corporate host is not");
    w.finish("other", &during[0].1, unchanged(), at(t0, 100));
    assert!(w.plan(&three, at(t0, 91 + 29)).is_empty());
    assert_eq!(ids(&w.plan(&three, at(t0, 91 + 30))), ["a", "b"], "the pause is over: both of the host go");
}

#[test]
fn a_host_glab_has_no_login_for_is_stopped_on_its_own_and_said_once_for_that_host() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let corp = info(Forge::Gitlab, 7, Checks::Running, Review::Pending);
    let corp = RequestInfo { host: "gitlab.corp.example".into(), ..corp };
    let started = w.plan(&wants(&["corp", "public"]), t0);
    assert_eq!(started.len(), 2);
    w.finish("corp", &started[0].1, read(watched_of(&corp), None), at(t0, 1));
    w.finish("public", &started[1].1, read(read_of(Checks::Running), None), at(t0, 1));
    let said = poll(&mut w, "corp", t0, 100, Err(ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.corp.example".into())));
    assert_eq!(said, [Notice::Cli { forge: Forge::Gitlab, host: Some("gitlab.corp.example".into()), missing: false }]);
    assert!(w.stopped_for(Forge::Gitlab, Some("gitlab.corp.example")));
    assert!(!w.stopped_for(Forge::Gitlab, Some("gitlab.com")), "gitlab.com is not stopped");
    assert!(!w.stopped_for(Forge::Github, Some("gitlab.corp.example")));
    let due = w.plan(&wants(&["corp", "public"]), at(t0, 100_000));
    assert_eq!(ids(&due), ["public"], "only the other host is asked");
    // A second look at the host with the login still missing is not said again; a missing CLI stops the whole forge.
    assert_eq!(w.finish("public", &due[0].1, Err(ForgeError::MissingCli(Forge::Gitlab)), at(t0, 100_001)).len(), 1);
    assert!(w.stopped_for(Forge::Gitlab, Some("gitlab.com")));
    w.refresh();
    assert!(!w.stopped_for(Forge::Gitlab, Some("gitlab.corp.example")));
}

// ---- the events ------------------------------------------------------------------------------------------------------------------------

fn with_remark(mut w: forge::watch::Watched, id: &str, login: &str) -> forge::watch::Watched {
    w.remarks.push(Remark { id: id.into(), login: login.into(), at: None });
    w
}

#[test]
fn someone_elses_comment_and_review_are_told_and_the_accounts_own_are_not_and_the_login_comes_with_the_first_read() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    // The first read brings the account's login with it (asked once per host): `me`.
    assert_eq!(poll(&mut w, "sp1", t0, 0, read(with_remark(read_of(Checks::Passing), "n1", "ana"), Some("me"))), []);
    assert_eq!(w.ask("sp1", at(t0, 1)).viewer.as_deref(), Some("me"), "the next poll knows it already");
    let mut next = with_remark(with_remark(read_of(Checks::Passing), "n1", "ana"), "n2", "Me");
    next.remarks.push(Remark { id: "n3".into(), login: "bo".into(), at: None });
    next.details.reviewers.push(Reviewer { login: "cy".into(), state: ReviewState::ChangesRequested });
    let told = poll(&mut w, "sp1", t0, 100, read(next, None));
    let events: Vec<String> = events_of(&told).iter().map(|e| e.words()).collect();
    assert_eq!(events, ["review from cy", "comment from bo"], "the account's own comment (any case) is left out, and n1 was there at the first look");
    let bad: Vec<bool> = events_of(&told).iter().map(|e| e.is_bad()).collect();
    assert_eq!(bad, [true, false]);
}

fn events_of(notices: &[Notice]) -> Vec<&Event> {
    notices.iter().filter_map(|n| if let Notice::Event { event, .. } = n { Some(event) } else { None }).collect()
}

#[test]
fn merged_or_closed_is_told_once_ends_the_watch_and_a_reopened_request_is_watched_again_silently() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    poll(&mut w, "sp1", t0, 0, read(read_of(Checks::Running), None));
    let mut merged = read_of(Checks::Passing);
    merged.details.state = forge::RequestState::Merged;
    let told = poll(&mut w, "sp1", t0, 100, read(merged, None));
    assert_eq!(events_of(&told).len(), 1);
    assert_eq!(events_of(&told)[0], &Event::Ended { merged: true });
    // Watching it has ended: the poll asks for no request by number, it looks for an open one on the branch (every 5 minutes).
    assert_eq!(w.ask("sp1", at(t0, 101)), Ask { viewer: None, ..Ask::default() });
    assert!(w.slots["sp1"].known.is_none() && w.found.contains_key("sp1"), "its line stays for a while: `!565 merged`");
    assert!(w.plan(&wants(&["sp1"]), at(t0, 100 + 299)).is_empty());
    // The branch has no open request: nothing is told again, and the line stays until its words have been shown long enough.
    assert_eq!(poll(&mut w, "sp1", t0, 100 + 300, Ok(Reply { step: Step::NoRequest, viewer: None })), []);
    assert!(w.found.contains_key("sp1") && w.latest_of("sp1", at(t0, 400)).is_some_and(|l| l.words == "merged" && l.good && l.ended));
    assert!(!w.expire(at(t0, 100 + 599)));
    assert!(w.expire(at(t0, 100 + 600)), "the words are gone");
    assert!(!w.found.contains_key("sp1"), "and with them the ended request's line");
    // Reopened: the same request is found open again: nothing is told, and the watch goes on from what it is.
    assert_eq!(poll(&mut w, "sp1", t0, 1000, read(read_of(Checks::Failing), None)), []);
    assert_eq!(w.ask("sp1", at(t0, 1001)).known.map(|k| k.number), Some(565));
    let told = poll(&mut w, "sp1", t0, 1100, read(read_of(Checks::Passing), None));
    assert_eq!(events_of(&told).len(), 1, "and events are told as before");
}

#[test]
fn the_latest_events_words_follow_the_state_for_ten_minutes_and_then_only_the_state_is_left() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    poll(&mut w, "sp1", t0, 0, read(read_of(Checks::Running), None));
    assert!(w.latest_of("sp1", at(t0, 1)).is_none());
    poll(&mut w, "sp1", t0, 100, read(read_of(Checks::Passing), None));
    let l = w.latest_of("sp1", at(t0, 101)).expect("an event");
    assert_eq!((l.words.as_str(), l.bad, l.good), ("checks passed", false, true));
    assert!(w.latest_of("sp1", at(t0, 100 + 599)).is_some());
    assert!(w.latest_of("sp1", at(t0, 100 + 600)).is_none());
    // A later event replaces it.
    poll(&mut w, "sp1", t0, 700, read(read_of(Checks::Failing), None));
    assert_eq!(w.latest_of("sp1", at(t0, 701)).map(|l| (l.words.as_str(), l.bad)), Some(("checks failing", true)));
    // Another branch: the old request's words go with it.
    w.plan(&[("sp1".to_owned(), look("other", "c3"))], at(t0, 710));
    assert!(w.latest_of("sp1", at(t0, 711)).is_none());
}

#[test]
fn the_sidebar_line_keeps_the_state_word_and_adds_the_latest_event_after_it_and_says_nothing_twice() {
    let request = info(Forge::Gitlab, 565, Checks::Running, Review::Pending);
    let failing = info(Forge::Gitlab, 565, Checks::Failing, Review::Pending);
    let native: HashMap<String, RequestInfo> = [("sp1".to_owned(), request.clone()), ("sp2".to_owned(), failing), ("sp3".to_owned(), request)].into();
    let events: HashMap<String, (String, bool, bool)> = [("sp1".to_owned(), ("review from ana".to_owned(), false, false)), ("sp2".to_owned(), ("checks failing".to_owned(), true, false))].into();
    let lines = crate::spaces::requests(&HashMap::new(), &native, &events);
    assert_eq!((lines["sp1"].summary.as_str(), lines["sp1"].status.as_str()), ("!565 checks running \u{b7} review from ana", "idle"), "the state stays; the news follows it, and is not a failure");
    assert_eq!((lines["sp2"].summary.as_str(), lines["sp2"].status.as_str()), ("!565 checks failing", "blocked"), "the event that is the state says nothing twice; red is for failing");
    assert_eq!((lines["sp3"].summary.as_str(), lines["sp3"].status.as_str()), ("!565 checks running", "idle"), "no event: the state, as before");
}
