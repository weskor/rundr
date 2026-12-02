//! What the request watcher's events become for the engine (`sources::forge::translate`): the event names, the data a prompt or a script reads, and ids that are unique by content so that the same
//! event is never run twice and a new one with the same words is.

use rundr_automations::sources::forge::translate;
use rundr_explain::forge::events::{Event, Job};
use rundr_explain::forge::watch::{Remark, Watched};
use rundr_explain::forge::{Check, CheckStatus, RequestDetails, RequestState, Review, ReviewState};
use rundr_explain::model::Forge;
use serde_json::json;

const NOW: i64 = 1_800_000_000_000;

fn watched(head: &str) -> Watched {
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
            head_sha: Some(head.into()),
            diff_refs: None,
            created_at: None,
            updated_at: None,
            reviewers: Vec::new(),
            labels: vec!["urgent".into()],
            conflicts: false,
            mergeable: Some(true),
            checks: vec![Check { name: "lint".into(), status: CheckStatus::Failing, url: Some("https://gitlab.com/acme/widget/-/jobs/4412".into()), external_url: None, duration: None, group: Some("test".into()) }],
            checks_more: false,
        },
        review: Review::Pending,
        remarks: vec![Remark { id: "n1".into(), login: "ana".into(), at: None }, Remark { id: "n2".into(), login: "bo".into(), at: None }],
        unresolved: None,
        reads: None,
    }
}

fn failed() -> Event {
    Event::ChecksFailed { jobs: vec![Job { name: "lint".into(), stage: Some("test".into()) }] }
}

#[test]
fn a_failed_check_carries_the_request_the_job_its_page_and_the_old_one_line_clause() {
    let made = translate(&watched("a1b2c3"), &[failed()], NOW);
    assert_eq!(made.len(), 1);
    let e = &made[0];
    assert_eq!((e.server.as_str(), e.event.as_str(), e.time), ("forge", "checks.failed", NOW));
    assert_eq!(e.data["request"], "!565");
    assert_eq!(e.data["number"], 565);
    assert_eq!(e.data["job"], "lint");
    assert_eq!(e.data["stage"], "test");
    assert_eq!(e.data["jobs"], json!([{ "name": "lint", "stage": "test", "url": "https://gitlab.com/acme/widget/-/jobs/4412" }]));
    assert_eq!(e.data["labels"], json!(["urgent"]));
    assert_eq!(e.data["clause"], "check failed: \"lint\" (stage test)");
    assert!(e.id.starts_with("forge/checks.failed/gitlab.com/!565@a1b2c3"), "{}", e.id);
}

#[test]
fn the_id_is_the_same_for_the_same_event_and_new_for_a_new_head_or_other_jobs() {
    let a = translate(&watched("a1"), &[failed()], NOW)[0].id.clone();
    assert_eq!(translate(&watched("a1"), &[failed()], NOW + 60_000)[0].id, a, "the same event seen again is the same id");
    assert_ne!(translate(&watched("b2"), &[failed()], NOW)[0].id, a, "a new push is a new event");
    let other = Event::ChecksFailed { jobs: vec![Job { name: "e2e".into(), stage: Some("deploy".into()) }] };
    assert_ne!(translate(&watched("a1"), &[other], NOW)[0].id, a, "another failing job is another event");
}

#[test]
fn reviews_comments_conflicts_and_the_end_have_their_own_names_and_data() {
    let events = [
        Event::Review { login: "bo".into(), state: ReviewState::Approved },
        Event::Review { login: "bo".into(), state: ReviewState::ChangesRequested },
        Event::Comment { logins: vec!["ana".into()], count: 1 },
        Event::Conflicts,
        Event::Ended { merged: true },
        Event::ChecksPassed { count: 3 },
    ];
    let made = translate(&watched("a1"), &events, NOW);
    let names: Vec<&str> = made.iter().map(|e| e.event.as_str()).collect();
    assert_eq!(names, ["review.changed", "review.changed", "comment.created", "conflicts", "request.ended", "checks.passed"]);
    assert_eq!((made[0].data["state"].clone(), made[0].data["login"].clone()), (json!("approved"), json!("bo")));
    assert_eq!(made[1].data["state"], "changes_requested");
    assert_eq!(made[2].data["login"], "ana");
    assert_eq!(made[2].data["comments"], json!([{ "id": "n1", "login": "ana" }]), "the comment ids, never a body: that takes the allowlist and a fetch");
    assert_eq!(made[4].data["merged"], true);
    let ids: std::collections::BTreeSet<&str> = made.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids.len(), made.len(), "every event of one poll has its own id");
}
