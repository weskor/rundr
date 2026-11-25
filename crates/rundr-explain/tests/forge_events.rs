//! `forge::events`: what is worth telling between two reads of a request. Pure: the reads are built here, no forge is asked.

use rundr_explain::forge::events::{Event, Job, Seen};
use rundr_explain::forge::watch::{Remark, Watched};
use rundr_explain::forge::{Check, CheckStatus, RequestDetails, RequestState, Review, ReviewState, Reviewer};
use rundr_explain::model::Forge;

fn check(name: &str, status: CheckStatus) -> Check {
    Check { name: name.into(), status, url: None, external_url: None, duration: None, group: None }
}

fn job(name: &str) -> Job {
    Job { name: name.into(), stage: None }
}

fn read() -> Watched {
    Watched {
        details: RequestDetails {
            number: 565,
            forge: Forge::Gitlab,
            host: "gitlab.com".into(),
            url: "https://gitlab.com/acme/widget/-/merge_requests/565".into(),
            state: RequestState::Open,
            title: "Fix the thing".into(),
            description: String::new(),
            description_cut: false,
            author: "me".into(),
            draft: false,
            source_branch: "fix".into(),
            target_branch: "main".into(),
            head_sha: Some("a1".into()),
            diff_refs: None,
            created_at: None,
            updated_at: None,
            reviewers: Vec::new(),
            labels: Vec::new(),
            conflicts: false,
            mergeable: Some(true),
            checks: vec![check("build / compile", CheckStatus::Passing)],
            checks_more: false,
        },
        review: Review::Pending,
        remarks: Vec::new(),
        unresolved: None,
        reads: None,
    }
}

fn with_checks(mut w: Watched, checks: &[(&str, CheckStatus)]) -> Watched {
    w.details.checks = checks.iter().map(|(n, s)| check(n, *s)).collect();
    w
}

fn with_head(mut w: Watched, head: &str) -> Watched {
    w.details.head_sha = Some(head.into());
    w
}

fn with_reviewer(mut w: Watched, login: &str, state: ReviewState) -> Watched {
    w.details.reviewers.retain(|r| r.login != login);
    w.details.reviewers.push(Reviewer { login: login.into(), state });
    w
}

fn with_remark(mut w: Watched, id: &str, login: &str) -> Watched {
    w.remarks.push(Remark { id: id.into(), login: login.into(), at: None });
    w
}

fn with_state(mut w: Watched, state: RequestState) -> Watched {
    w.details.state = state;
    w
}

fn failing(name: &str) -> Watched {
    with_checks(read(), &[("build / compile", CheckStatus::Passing), (name, CheckStatus::Failing)])
}

#[test]
fn a_failing_job_carries_the_stage_it_is_in() {
    let mut seen = Seen::first(&read());
    let mut w = failing("unit");
    w.details.checks[1].group = Some("test".into());
    assert_eq!(seen.next(&w, Some("me")), [Event::ChecksFailed { jobs: vec![Job { name: "unit".into(), stage: Some("test".into()) }] }]);
}

#[test]
fn the_first_look_tells_nothing_whatever_it_finds() {
    let busy = with_remark(with_reviewer(with_reviewer(failing("test / unit"), "ana", ReviewState::Approved), "bo", ReviewState::ChangesRequested), "n1", "ana");
    let mut conflicting = busy.clone();
    conflicting.details.conflicts = true;
    let mut seen = Seen::first(&conflicting);
    // Reading the same thing again is not news either.
    assert_eq!(seen.next(&conflicting, Some("me")), Vec::<Event>::new());
}

#[test]
fn a_check_that_fails_is_told_once_and_again_only_for_a_job_that_was_not_failing() {
    let mut seen = Seen::first(&read());
    assert_eq!(seen.next(&failing("test / unit"), Some("me")), [Event::ChecksFailed { jobs: vec![job("test / unit")] }]);
    assert_eq!(seen.next(&failing("test / unit"), Some("me")), []);
    let two = with_checks(read(), &[("test / unit", CheckStatus::Failing), ("test / lint", CheckStatus::Failing)]);
    assert_eq!(seen.next(&two, Some("me")), [Event::ChecksFailed { jobs: vec![job("test / lint")] }], "only the new one");
    // A job a pipeline allows to fail, a cancelled one and a skipped one are not failures.
    let mut quiet = Seen::first(&read());
    let others = with_checks(read(), &[("a", CheckStatus::Skipped), ("b", CheckStatus::Cancelled), ("c", CheckStatus::Passing)]);
    assert_eq!(quiet.next(&others, Some("me")), []);
}

#[test]
fn the_checks_passing_is_told_when_none_fails_and_none_runs_and_once() {
    let mut seen = Seen::first(&with_checks(read(), &[("build", CheckStatus::Running), ("test", CheckStatus::Pending)]));
    assert_eq!(seen.next(&with_checks(read(), &[("build", CheckStatus::Passing), ("test", CheckStatus::Running)]), Some("me")), []);
    assert_eq!(seen.next(&with_checks(read(), &[("build", CheckStatus::Passing), ("test", CheckStatus::Passing)]), Some("me")), [Event::ChecksPassed { count: 2 }]);
    assert_eq!(seen.next(&with_checks(read(), &[("build", CheckStatus::Passing), ("test", CheckStatus::Passing)]), Some("me")), []);
    // Passed on the first look: nothing to tell, and nothing at the next either.
    let mut already = Seen::first(&read());
    assert_eq!(already.next(&read(), Some("me")), []);
    // No checks at all never "pass".
    let mut none = Seen::first(&with_checks(read(), &[]));
    assert_eq!(none.next(&with_checks(read(), &[]), Some("me")), []);
}

#[test]
fn the_checks_that_were_running_when_one_failed_are_told_once_when_they_finish() {
    let mut seen = Seen::first(&read());
    let running = with_checks(read(), &[("build", CheckStatus::Passing), ("unit", CheckStatus::Failing), ("e2e", CheckStatus::Running)]);
    assert_eq!(seen.next(&running, Some("me")), [Event::ChecksFailed { jobs: vec![job("unit")] }]);
    assert_eq!(seen.next(&running, Some("me")), [], "still running");
    let done = with_checks(read(), &[("build", CheckStatus::Passing), ("unit", CheckStatus::Failing), ("e2e", CheckStatus::Passing)]);
    assert_eq!(seen.next(&done, Some("me")), [Event::ChecksFinished { passed: 2, failing: vec![job("unit")] }]);
    assert_eq!(seen.next(&done, Some("me")), [], "told once");
    // A failure that was the last thing to finish is the failure, not "the rest finished".
    let mut plain = Seen::first(&read());
    assert_eq!(plain.next(&failing("unit"), Some("me")), [Event::ChecksFailed { jobs: vec![job("unit")] }]);
}

#[test]
fn a_push_makes_a_failure_or_a_pass_still_there_news_for_the_new_commit() {
    let mut seen = Seen::first(&read());
    assert_eq!(seen.next(&failing("unit"), Some("me")), [Event::ChecksFailed { jobs: vec![job("unit")] }]);
    let pushed = with_head(failing("unit"), "b2");
    assert_eq!(seen.next(&pushed, Some("me")), [Event::ChecksFailed { jobs: vec![job("unit")] }]);
    let fixed = with_head(read(), "c3");
    assert_eq!(seen.next(&fixed, Some("me")), [Event::ChecksPassed { count: 1 }]);
    // A read with no head says nothing about pushes.
    let mut headless = fixed.clone();
    headless.details.head_sha = None;
    assert_eq!(seen.next(&headless, Some("me")), []);
}

#[test]
fn someone_elses_comment_is_told_and_the_accounts_own_is_not() {
    let mut seen = Seen::first(&with_remark(read(), "n1", "ana"));
    let both = with_remark(with_remark(with_remark(read(), "n1", "ana"), "n2", "Me"), "n3", "bo");
    assert_eq!(seen.next(&both, Some("me")), [Event::Comment { logins: vec!["bo".into()], count: 1 }], "n1 was there, n2 is the account's (any case)");
    assert_eq!(seen.next(&both, Some("me")), [], "told once");
    let more = with_remark(with_remark(both, "n4", "bo"), "n5", "cy");
    assert_eq!(seen.next(&more, Some("me")), [Event::Comment { logins: vec!["bo".into(), "cy".into()], count: 2 }]);
}

#[test]
fn without_the_accounts_login_nothing_is_told_of_people_and_it_is_told_when_the_login_is_known() {
    let mut seen = Seen::first(&read());
    let busy = with_reviewer(with_remark(with_remark(read(), "n1", "me"), "n2", "ana"), "bo", ReviewState::Approved);
    assert_eq!(seen.next(&busy, None), [], "own comments cannot be told from others yet");
    assert_eq!(
        seen.next(&busy, Some("me")),
        [Event::Review { login: "bo".into(), state: ReviewState::Approved }, Event::Comment { logins: vec!["ana".into()], count: 1 }],
        "what waited is told, the account's own comment left out"
    );
    assert_eq!(seen.next(&busy, Some("me")), []);
}

#[test]
fn a_review_by_someone_else_is_told_when_it_changes_and_not_also_as_a_comment() {
    let mut seen = Seen::first(&with_reviewer(read(), "ana", ReviewState::Pending));
    let approved = with_reviewer(read(), "ana", ReviewState::Approved);
    assert_eq!(seen.next(&approved, Some("me")), [Event::Review { login: "ana".into(), state: ReviewState::Approved }]);
    assert_eq!(seen.next(&approved, Some("me")), []);
    let changes = with_reviewer(read(), "ana", ReviewState::ChangesRequested);
    assert_eq!(seen.next(&changes, Some("me")), [Event::Review { login: "ana".into(), state: ReviewState::ChangesRequested }]);
    // The same person's comment with the review is one event.
    let said = with_remark(with_reviewer(read(), "ana", ReviewState::Commented), "n9", "ana");
    assert_eq!(seen.next(&said, Some("me")), [Event::Review { login: "ana".into(), state: ReviewState::Commented }]);
    // The account's own review and a request for a review are not news.
    let own = with_reviewer(with_reviewer(said, "me", ReviewState::Approved), "cy", ReviewState::Pending);
    assert_eq!(seen.next(&own, Some("me")), []);
}

#[test]
fn a_branch_that_starts_to_conflict_is_told_once_and_again_after_it_was_clear() {
    let mut seen = Seen::first(&read());
    let mut conflicting = read();
    conflicting.details.conflicts = true;
    conflicting.details.mergeable = Some(false);
    assert_eq!(seen.next(&conflicting, Some("me")), [Event::Conflicts]);
    assert_eq!(seen.next(&conflicting, Some("me")), []);
    // Mergeability still being worked out ("unknown", no conflicts) does not clear what was told.
    let mut unknown = read();
    unknown.details.mergeable = None;
    assert_eq!(seen.next(&unknown, Some("me")), []);
    assert_eq!(seen.next(&conflicting, Some("me")), [], "so it is not told again");
    assert_eq!(seen.next(&read(), Some("me")), [], "clear");
    assert_eq!(seen.next(&conflicting, Some("me")), [Event::Conflicts]);
}

#[test]
fn merged_or_closed_is_told_once_ends_the_watch_and_a_reopened_request_starts_over_silently() {
    let mut seen = Seen::first(&read());
    assert!(!seen.ended());
    assert_eq!(seen.next(&with_state(read(), RequestState::Merged), Some("me")), [Event::Ended { merged: true }]);
    assert!(seen.ended());
    assert_eq!(seen.next(&with_state(read(), RequestState::Merged), Some("me")), []);
    // Reopened: the baseline is the reopened request as it is, then events go on.
    assert_eq!(seen.next(&failing("unit"), Some("me")), []);
    assert!(!seen.ended());
    assert_eq!(seen.next(&with_state(failing("unit"), RequestState::Closed), Some("me")), [Event::Ended { merged: false }]);
    // Another request's read starts over, silently.
    let mut other = failing("unit");
    other.details.number = 566;
    assert_eq!(seen.next(&other, Some("me")), []);
    assert_eq!(seen.number(), 566);
}

#[test]
fn every_event_has_its_words_and_its_tone() {
    let words = |e: Event| (e.words(), e.is_bad());
    assert_eq!(words(Event::ChecksFailed { jobs: vec![job("x")] }), ("checks failing".into(), true));
    assert_eq!(words(Event::ChecksPassed { count: 3 }), ("checks passed".into(), false));
    assert_eq!(words(Event::ChecksFinished { passed: 1, failing: vec![] }), ("checks finished".into(), true));
    assert_eq!(words(Event::Comment { logins: vec!["ana".into()], count: 1 }), ("comment from ana".into(), false));
    assert_eq!(words(Event::Comment { logins: vec!["ana".into(), "bo".into(), "cy".into()], count: 3 }), ("comment from ana and 2 more".into(), false));
    assert_eq!(words(Event::Review { login: "ana".into(), state: ReviewState::Approved }), ("review from ana".into(), false));
    assert_eq!(words(Event::Review { login: "ana".into(), state: ReviewState::ChangesRequested }), ("review from ana".into(), true));
    assert_eq!(words(Event::Conflicts), ("conflicts".into(), true));
    assert_eq!(words(Event::Ended { merged: true }), ("merged".into(), false));
    assert_eq!(words(Event::Ended { merged: false }), ("closed".into(), true));
}
