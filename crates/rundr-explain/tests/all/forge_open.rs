//! The open requests of a repository (`forge::open_requests`): what is asked (reads only, and how many), whose they are, who is asked for a review, and what a host that refuses the query still gives.

use crate::common;

use common::shim::begin;
use common::{Temp, commit_all, git, make_repo, write};
use rundr_explain::forge::open_requests::{Listed, OpenRequest, open_requests};
use rundr_explain::forge::{Checks, ForgeError, Review};
use serde_json::{Value, json};
use std::time::Duration;

const T: Duration = Duration::from_secs(20);

fn repo(origin: Option<&str>) -> Temp {
    let repo = make_repo();
    write(&repo.path, "a.txt", "one\n");
    commit_all(&repo.path, "first");
    if let Some(origin) = origin {
        git(&repo.path, &["remote", "add", "origin", origin]);
    }
    repo
}

fn merged(mut base: Value, extra: Value) -> Value {
    for (k, v) in extra.as_object().expect("an object") {
        base[k] = v.clone();
    }
    base
}

/// A pull request as gh 2.104.0 printed one of cli/cli.
fn pr(extra: Value) -> Value {
    let base = json!({
        "additions": 3, "deletions": 2, "author": { "is_bot": false, "login": "sam", "name": "Sam" }, "headRefName": "fix", "headRefOid": "d3d9018045cf83f67d11272a8fb868c1bde82f20", "baseRefName": "main",
        "isCrossRepository": false, "isDraft": false, "mergeStateStatus": "BLOCKED", "mergeable": "MERGEABLE", "number": 12, "reviewDecision": "REVIEW_REQUIRED", "reviewRequests": [],
        "statusCheckRollup": [], "title": "Fix it", "updatedAt": "2026-07-02T10:00:00Z", "url": "https://github.com/acme/app/pull/12"
    });
    merged(base, extra)
}

/// A merge request of the query, as GitLab's schema has it.
fn mr(extra: Value) -> Value {
    let base = json!({
        "iid": "565", "title": "Fix it", "webUrl": "https://gitlab.com/acme/app/-/merge_requests/565", "state": "opened", "draft": false, "sourceBranch": "fix", "targetBranch": "main",
        "sourceProjectId": 7, "targetProjectId": 7, "diffHeadSha": null, "updatedAt": "2026-07-02T10:00:00Z", "author": { "username": "sam" }, "conflicts": false, "detailedMergeStatus": "MERGEABLE",
        "approved": false, "diffStatsSummary": { "additions": 3, "deletions": 2 }, "reviewers": { "nodes": [] }, "headPipeline": { "status": "SUCCESS" }
    });
    merged(base, extra)
}

fn reviewer(state: &str) -> Value {
    json!({ "nodes": [{ "username": "wes", "mergeRequestInteraction": { "reviewState": state } }] })
}

fn answer(nodes: Vec<Value>) -> String {
    json!({ "data": { "currentUser": { "username": "wes" }, "project": { "mergeRequests": { "nodes": nodes, "pageInfo": { "hasNextPage": false } } } } }).to_string()
}

fn read(repo: &Temp) -> Listed {
    open_requests(&repo.path, T).expect("a read").expect("a forge")
}

fn marks(q: &OpenRequest) -> (u64, bool, bool, bool, bool) {
    (q.info.number, q.mine, q.asked, q.bot, q.fork)
}

#[test]
fn github_is_one_list_and_who_is_asking_and_a_team_costs_one_more() {
    let (w, _g) = begin();
    let repo = repo(Some("git@github.com:acme/app.git"));
    w.says("gh_user", r#"{ "login": "Wes" }"#);
    let list = json!([
        pr(json!({ "reviewRequests": [{ "__typename": "User", "login": "wes" }] })),
        pr(json!({ "number": 13, "author": { "login": "wes" }, "statusCheckRollup": [{ "__typename": "CheckRun", "status": "COMPLETED", "conclusion": "FAILURE" }] })),
        pr(json!({ "number": 14, "author": { "is_bot": true, "login": "app/dependabot" }, "isCrossRepository": true })),
    ]);
    w.says("gh_list", &list.to_string());
    let got = read(&repo);
    assert_eq!(got.requests.iter().map(marks).collect::<Vec<_>>(), [(12, false, true, false, false), (13, true, false, false, false), (14, false, false, true, true)]);
    let first = &got.requests[0];
    assert_eq!((first.size, first.updated, first.branch.as_str(), got.more), (Some((3, 2)), Some(1_782_986_400_000), "fix", false));
    assert_eq!((got.requests[1].info.checks, got.requests[2].author.as_str()), (Checks::Failing, "dependabot"));
    let calls = w.calls();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!((&calls[0].args[..2], calls[1].args.last().map(String::as_str)), (&["pr".to_string(), "list".to_string()][..], Some("user")));

    // A team is asked: only the forge knows who is in it.
    let (w, repo) = (w, repo);
    let team = json!([pr(json!({ "reviewRequests": [{ "__typename": "Team", "name": "Core", "slug": "acme/core" }] })), pr(json!({ "number": 13, "reviewRequests": [{ "__typename": "Team", "slug": "acme/ops" }] }))]);
    std::fs::write(w.shim.path.join("gh_list.out.2"), team.to_string()).unwrap();
    std::fs::write(w.shim.path.join("gh_list.out.3"), r#"[{ "number": 12 }]"#).unwrap();
    assert_eq!(read(&repo).requests.iter().map(|q| (q.info.number, q.asked)).collect::<Vec<_>>(), [(12, true), (13, false)]);
}

#[test]
fn gitlab_is_one_query_and_a_reviewer_who_has_spoken_is_not_waited_for() {
    let (w, _g) = begin();
    let repo = repo(Some("git@gitlab.com:acme/app.git"));
    w.says(
        "glab_graphql",
        &answer(vec![
            mr(json!({ "reviewers": reviewer("UNREVIEWED") })),
            mr(json!({ "iid": "566", "reviewers": reviewer("REVIEWED") })),
            mr(json!({ "iid": "567", "author": { "username": "wes" }, "reviewers": { "nodes": [{ "username": "ana", "mergeRequestInteraction": { "reviewState": "REQUESTED_CHANGES" } }] } })),
            mr(json!({ "iid": "568", "sourceProjectId": 9, "author": { "username": "project_7_bot_ab12" }, "approved": true, "headPipeline": { "status": "FAILED" } })),
        ]),
    );
    let got = read(&repo);
    assert_eq!(got.requests.iter().map(marks).collect::<Vec<_>>(), [(565, false, true, false, false), (566, false, false, false, false), (567, true, false, false, false), (568, false, false, true, true)]);
    assert_eq!((got.requests[0].info.checks, got.requests[0].size, got.requests[0].updated), (Checks::Passing, Some((3, 2)), Some(1_782_986_400_000)));
    assert_eq!((got.requests[2].info.review, got.requests[3].info.review, got.requests[3].info.checks), (Review::ChangesRequested, Review::Approved, Checks::Failing));
    let calls = w.calls();
    assert_eq!(calls.len(), 1);
    let sent: Value = serde_json::from_str(&calls[0].input).unwrap();
    let query = sent["query"].as_str().unwrap();
    assert!(query.starts_with("query") && !query.contains("mutation"), "a read");
    assert_eq!(sent["variables"], json!({ "fullPath": "acme/app" }));
}

#[test]
fn a_gitlab_that_refuses_the_query_is_listed_and_a_project_it_does_not_show_is_an_error_not_an_empty_page() {
    let (w, _g) = begin();
    let repo = repo(Some("git@gitlab.com:acme/app.git"));
    w.says("glab_graphql", r#"{ "errors": [{ "message": "Query has complexity of 400, which exceeds max complexity of 250" }] }"#);
    w.says("glab_auth", "gitlab.com\n  \u{2713} Logged in to gitlab.com as wes (keyring)\n");
    w.says("glab_list", &json!([{ "iid": 565, "title": "Fix it", "web_url": "https://gitlab.com/acme/app/-/merge_requests/565", "source_branch": "fix", "author": { "username": "sam" }, "reviewers": [{ "username": "wes" }], "updated_at": "2026-07-02T10:00:00Z" }]).to_string());
    let got = read(&repo);
    assert_eq!((marks(&got.requests[0]), got.requests[0].size), ((565, false, true, false, false), None));

    w.says("glab_graphql", r#"{ "data": { "currentUser": { "username": "wes" }, "project": null } }"#);
    assert!(matches!(open_requests(&repo.path, T), Err(ForgeError::NotFound(_))));
    w.says("glab_graphql", r#"{ "data": { "currentUser": null, "project": null } }"#);
    assert!(matches!(open_requests(&repo.path, T), Err(ForgeError::NotLoggedIn(..))));
}

#[test]
fn a_repository_with_no_forge_asks_nothing() {
    let (w, _g) = begin();
    assert_eq!(open_requests(&repo(None).path, T), Ok(None));
    assert!(w.calls().is_empty());
}
