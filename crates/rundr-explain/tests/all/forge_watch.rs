//! What the watcher reads: the cheap fingerprint, the full read (one GraphQL query for GitLab, with the leaner query and REST behind it, and
//! what a host answered remembered), the pair as one poll (`watch::step`), and GitHub's two reads. `glab` and `gh` are the shim of
//! `tests/common/shim.rs`; the GitLab answers are t3code's fixtures where it has one (`tests/fixtures/glab/ORIGIN.md`) and the GitHub ones are what
//! this machine's `gh` 2.104.0 printed (`tests/fixtures/gh/`: a merged pull request of weskor/nudge, and a pull request of cli/cli with a comment).
use crate::common;

use std::time::Duration;

use common::shim::{Call, begin, fixture};
use common::{Temp, commit_all, git, make_repo, write};
use rundr_explain::change::parse_origin;
use rundr_explain::forge::glab::{self, Reads};
use rundr_explain::forge::watch::{self, Fingerprint, Step};
use rundr_explain::forge::{CheckStatus, Checks, ForgeError, Known, RequestState, Review, ReviewState};
use rundr_explain::model::Forge;
use serde_json::{Value, json};

const T: Duration = Duration::from_secs(20);

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

/// Every call a read, as `tests/forge_glab.rs` reads it (a GraphQL body is one query; `api` is named for a host; gh's GraphQL is a `-f query=`).
fn assert_read_only(calls: &[Call]) {
    for call in calls {
        let first = call.args.first().map(String::as_str).unwrap_or("");
        match (call.tool.as_str(), first) {
            ("glab", "api") => {
                let graphql = call.args.last().map(String::as_str) == Some("graphql");
                let method = call.args.iter().position(|a| a == "--method").map(|i| call.args[i + 1].as_str());
                assert!(call.args.iter().any(|a| a == "--hostname"), "{:?}", call.args);
                if graphql {
                    assert_eq!(method, Some("POST"));
                    let sent: Value = serde_json::from_str(&call.input).expect("a JSON body");
                    let query = sent["query"].as_str().expect("a query").trim_start().to_lowercase();
                    assert!(query.starts_with("query") && !query.contains("mutation") && !query.contains("subscription"), "{query}");
                } else {
                    assert_eq!((method, call.input.as_str()), (Some("GET"), ""));
                }
            }
            ("glab", "mr") => assert!(["list", "view"].contains(&call.args[1].as_str())),
            ("gh", "pr") => assert!(["list", "view"].contains(&call.args[1].as_str())),
            ("gh", "api") => {
                let query = call.args.iter().find_map(|a| a.strip_prefix("query=")).map(str::to_lowercase);
                match query {
                    Some(q) => assert!(q.trim_start().starts_with("query") && !q.contains("mutation"), "{q}"),
                    None => assert_eq!(call.args.last().map(String::as_str), Some("user")),
                }
            }
            (tool, _) => panic!("{tool} {:?} is not a read", call.args),
        }
    }
}

fn repo_on(branch: &str, origin: &str) -> Temp {
    let repo = make_repo();
    write(&repo.path, "a.txt", "one\n");
    commit_all(&repo.path, "first");
    git(&repo.path, &["checkout", "-q", "-b", branch]);
    git(&repo.path, &["remote", "add", "origin", origin]);
    repo
}

fn known(url: &str, number: u64) -> Known {
    Known { origin: parse_origin(url).expect("an origin"), number }
}

fn widget() -> Known {
    known("git@gitlab.com:acme/widget.git", 565)
}

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

fn pipeline() -> Value {
    let mut p = fixture_json("graphql_stages.json")["data"]["project"]["mergeRequest"]["headPipeline"].clone();
    p["id"] = json!("gid://gitlab/Ci::Pipeline/777");
    p["status"] = json!("FAILED");
    p
}

fn fixture_json(name: &str) -> Value {
    serde_json::from_str(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The merge request node of the full read, as GitLab answers it (camelCase; the pipeline is t3code's stage fixture).
fn node(extra: Value) -> Value {
    let mut base = json!({
        "iid": "565", "title": "Fix the thing", "webUrl": "https://gitlab.com/acme/widget/-/merge_requests/565", "state": "opened", "draft": false,
        "sourceBranch": "topic", "targetBranch": "main", "diffHeadSha": HEAD, "createdAt": "2026-07-01T00:00:00Z", "updatedAt": "2026-07-02T10:00:00Z",
        "author": { "username": "me" }, "conflicts": false, "detailedMergeStatus": "MERGEABLE", "approved": false,
        "approvedBy": { "nodes": [] },
        "reviewers": { "nodes": [{ "username": "ana", "mergeRequestInteraction": { "reviewState": "UNREVIEWED", "approved": false } }] },
        "headPipeline": pipeline(),
        "notes": { "nodes": [{ "id": "gid://gitlab/Note/1", "createdAt": "2026-07-02T09:00:00Z", "author": { "username": "ana" } }] },
        "discussions": { "nodes": [{ "resolvable": true, "resolved": false }, { "resolvable": true, "resolved": true }, { "resolvable": false, "resolved": false }] },
    });
    for (k, v) in extra.as_object().expect("an object") {
        base[k] = v.clone();
    }
    base
}

fn answer(node: Value) -> String {
    json!({ "data": { "project": { "mergeRequest": node } } }).to_string()
}

// ---- the full read: one GraphQL query ------------------------------------------------------------------------------------------------------

#[test]
fn one_graphql_query_reads_state_approvals_reviewers_the_pipeline_conflicts_discussions_the_head_the_time_and_the_comments() {
    let (w, _g) = begin();
    w.says("glab_watch_full", &answer(node(json!({}))));
    let repo = repo_on("topic", "git@gitlab.com:acme/widget.git");
    let read = watch::watched(&repo.path, &widget(), T).expect("a read");
    let calls = w.calls();
    assert_eq!(calls.len(), 1, "one call");
    assert_eq!(calls[0].args, strings(&["api", "--hostname", "gitlab.com", "--method", "POST", "--input", "-", "--header", "Content-Type: application/json", "graphql"]));
    let body: Value = serde_json::from_str(&calls[0].input).unwrap();
    assert_eq!(body["variables"], json!({ "fullPath": "acme/widget", "iid": "565" }));
    let query = body["query"].as_str().unwrap();
    for field in ["state", "draft", "approved", "approvedBy", "reviewers", "mergeRequestInteraction", "headPipeline", "stages", "conflicts", "detailedMergeStatus", "discussions", "diffHeadSha", "updatedAt", "notes(filter: ONLY_COMMENTS"] {
        assert!(query.contains(field), "the query asks for {field}");
    }
    assert_read_only(&calls);
    let d = &read.details;
    assert_eq!((d.state, d.draft, d.conflicts, d.mergeable, d.head_sha.as_deref()), (RequestState::Open, false, false, Some(true), Some(HEAD)));
    assert_eq!((d.number, d.title.as_str(), d.target_branch.as_str(), d.updated_at), (565, "Fix the thing", "main", Some(1_782_986_400)));
    assert_eq!(d.reviewers.iter().map(|r| (r.login.as_str(), r.state)).collect::<Vec<_>>(), [("ana", ReviewState::Pending)]);
    let counts = d.counts();
    assert_eq!((counts.passing, counts.failing, counts.running, counts.skipped, counts.cancelled), (1, 1, 1, 2, 1), "t3code's stage fixture: the retried job is left out");
    assert_eq!((read.review, read.reads, read.unresolved), (Review::Pending, Some(Reads::Full), Some(1)), "one thread is unresolved, one is resolved, one is no thread");
    assert_eq!(read.remarks.len(), 1);
    assert_eq!((read.remarks[0].id.as_str(), read.remarks[0].login.as_str(), read.remarks[0].at), ("gid://gitlab/Note/1", "ana", Some(1_782_982_800)));
    let info = read.info();
    assert_eq!((info.checks, info.review, info.number, info.url.as_str()), (Checks::Failing, Review::Pending, 565, "https://gitlab.com/acme/widget/-/merge_requests/565"));
    assert_eq!(glab::reads_for("gitlab.com"), Reads::Full, "what worked is remembered");
}

#[test]
fn draft_conflicts_approvals_and_a_reviewer_asking_for_changes_read_from_the_same_answer() {
    let (w, _g) = begin();
    let repo = repo_on("topic", "git@gitlab.com:acme/widget.git");
    let read = |extra: Value| {
        w.says("glab_watch_full", &answer(node(extra)));
        watch::watched(&repo.path, &widget(), T).expect("a read")
    };
    let approved = read(json!({ "approved": true, "approvedBy": { "nodes": [{ "username": "bo" }] }, "reviewers": { "nodes": [] } }));
    assert_eq!((approved.review, approved.details.reviewers.iter().map(|r| (r.login.as_str(), r.state)).collect::<Vec<_>>()), (Review::Approved, vec![("bo", ReviewState::Approved)]));
    let asked = read(json!({ "approved": true, "approvedBy": { "nodes": [{ "username": "bo" }] },
        "reviewers": { "nodes": [{ "username": "ana", "mergeRequestInteraction": { "reviewState": "REQUESTED_CHANGES", "approved": false } }] } }));
    assert_eq!(asked.review, Review::ChangesRequested, "a reviewer asking for changes outranks an approval");
    let draft = read(json!({ "draft": true, "conflicts": true, "detailedMergeStatus": "CONFLICT" }));
    assert_eq!((draft.details.draft, draft.details.conflicts, draft.details.mergeable), (true, true, Some(false)));
    assert_eq!(read(json!({ "state": "merged" })).details.state, RequestState::Merged);
    assert_eq!(read(json!({ "state": "closed" })).details.state, RequestState::Closed);
    // Every field may be missing.
    let bare = read(json!({ "reviewers": null, "approvedBy": null, "approved": null, "headPipeline": null, "notes": null, "discussions": null, "detailedMergeStatus": null, "conflicts": null }));
    assert_eq!((bare.review, bare.unresolved, bare.remarks.len(), bare.details.checks.len()), (Review::Unknown, None, 0, 0));
}

#[test]
fn an_answer_with_no_merge_request_is_not_found_and_not_a_refusal() {
    let (w, _g) = begin();
    let repo = repo_on("topic", "git@gitlab.com:acme/widget.git");
    for name in ["graphql_no_merge_request.json", "graphql_project_not_visible.json"] {
        w.says_fixture("glab_watch_full", name).says_fixture("glab_fingerprint", name);
        assert_eq!(watch::watched(&repo.path, &widget(), T).map(|_| ()), Err(ForgeError::NotFound(Forge::Gitlab)), "{name}");
        assert_eq!(watch::fingerprint(&repo.path, &widget(), T), Ok(None), "{name}");
        assert_eq!(glab::reads_for("gitlab.com"), Reads::Full, "an answer is not a refusal: {name}");
    }
}

// ---- the fingerprint -----------------------------------------------------------------------------------------------------------------------

#[test]
fn the_fingerprint_of_t3codes_fixture_moves_with_pipeline_progress_and_comment_edits_in_their_own_halves() {
    let (w, _g) = begin();
    let repo = repo_on("topic", "git@gitlab.com:acme/widget.git");
    let read = |edit: &dyn Fn(&mut Value)| {
        let mut f = fixture_json("graphql_fingerprint.json");
        edit(&mut f["data"]["project"]["mergeRequest"]);
        w.says("glab_fingerprint", &f.to_string());
        watch::fingerprint(&repo.path, &widget(), T).expect("no error").expect("a fingerprint")
    };
    let base = read(&|_| {});
    assert_eq!(base.remarks, "2 2026-07-02T00:00:00Z", "the comment count and the newest edit by a person");
    for part in ["opened", "CAN_BE_MERGED", "MERGEABLE", &"a".repeat(40), "RUNNING", "gid://gitlab/Ci::Pipeline/9", "0/0/0", "deploy:RUNNING:gid://gitlab/Ci::Pipeline/10:RUNNING"] {
        assert!(base.status.contains(part), "{part} is in {}", base.status);
    }
    assert_eq!(read(&|_| {}), base, "the same answer is the same fingerprint");
    let passed = read(&|mr| mr["headPipeline"]["status"] = json!("SUCCESS"));
    assert_ne!(passed.status, base.status);
    let downstream = read(&|mr| mr["headPipeline"]["jobs"]["nodes"][0]["downstreamPipeline"]["status"] = json!("SUCCESS"));
    assert_ne!(downstream.status, base.status, "a trigger job's downstream pipeline is a check of its own");
    let job_failed = read(&|mr| mr["headPipeline"]["failed"]["count"] = json!(1));
    assert_ne!(job_failed.status, base.status, "a job settling moves the figures while the pipeline still runs");
    assert_eq!((passed.remarks.as_str(), job_failed.remarks.as_str()), (base.remarks.as_str(), base.remarks.as_str()), "pipeline progress does not touch the comments");
    let edited = read(&|mr| mr["notes"]["nodes"] = json!([{ "lastEditedAt": "2026-07-03T00:00:00Z", "lastEditedBy": { "username": "reviewer" }, "resolved": false }]));
    assert_eq!((edited.status.as_str(), edited.remarks.as_str() != base.remarks), (base.status.as_str(), true), "an edited comment moves only the comments' half");
    let resolved = read(&|mr| mr["notes"]["nodes"] = json!([{ "lastEditedAt": "2026-07-03T00:00:00Z", "lastEditedBy": null, "resolved": true }]));
    assert_eq!(resolved.remarks, "2 ", "resolving a thread restamps its notes without an edit: not a comment change");
    assert_ne!(read(&|mr| mr["userNotesCount"] = json!(3)).remarks, base.remarks);
    assert_ne!(read(&|mr| mr["detailedMergeStatus"] = json!("NEED_REBASE")).status, base.status, "a target that moved on leaves merge_status at can_be_merged");
    assert_ne!(read(&|mr| mr["diffHeadSha"] = json!("b".repeat(40))).status, base.status, "a push");
    assert_ne!(read(&|mr| mr["updatedAt"] = json!("2026-07-05T00:00:00Z")).status, base.status);
    assert_ne!(read(&|mr| mr["approvedBy"] = json!({ "nodes": [{ "username": "bo" }] })).status, base.status, "an approval");
    assert_ne!(read(&|mr| mr["reviewers"] = json!({ "nodes": [{ "username": "ana", "mergeRequestInteraction": { "reviewState": "REQUESTED_CHANGES" } }] })).status, base.status, "a review");
    assert_read_only(&w.calls());
}

// ---- what a host answered is remembered ------------------------------------------------------------------------------------------------------

#[test]
fn a_host_that_refuses_the_whole_query_is_asked_the_leaner_one_then_rest_and_the_answer_is_remembered() {
    let (w, _g) = begin();
    let repo = repo_on("topic", "git@gitlab.com:acme/widget.git");
    // 1. the full query fails with `errors` (a field an older GitLab does not know), the leaner one is answered.
    w.says("glab_watch_full", r#"{"errors": [{"message": "Field 'discussions' doesn't exist on type 'MergeRequest'"}]}"#).says("glab_watch_lean", &answer(node(json!({ "discussions": null }))));
    let read = watch::watched(&repo.path, &widget(), T).expect("a read");
    assert_eq!((read.reads, read.unresolved), (Some(Reads::Lean), None));
    assert_eq!(w.calls().len(), 2, "the full query, then the leaner one");
    assert!(!w.calls()[1].input.contains("discussions"));
    assert_eq!(glab::reads_for("gitlab.com"), Reads::Lean);
    // The next poll starts with the leaner query.
    watch::watched(&repo.path, &widget(), T).expect("a read");
    assert_eq!(w.calls().len(), 3);
    // 2. both refused (the command fails, an HTTP 400 as `glab` prints it): REST, whose fields are the same facts from other endpoints.
    w.reset();
    w.fails("glab_watch_full", 1, "GET https://gitlab.example/api/graphql: 400 Bad Request").fails("glab_watch_lean", 1, "GET https://gitlab.example/api/graphql: 404 Not Found");
    let mr = json!({ "iid": 565, "title": "Fix the thing", "web_url": "https://gitlab.com/acme/widget/-/merge_requests/565", "state": "opened", "target_branch": "main", "sha": HEAD,
        "updated_at": "2026-07-02T10:00:00Z", "has_conflicts": false, "detailed_merge_status": "not_approved", "blocking_discussions_resolved": true, "head_pipeline": { "id": 777, "status": "failed" } });
    w.says("glab_view", &mr.to_string()).says("glab_approvals", r#"{"approved": false, "approved_by": []}"#).says("glab_jobs", r#"[{"name": "unit", "stage": "test", "status": "failed"}, {"name": "build", "stage": "build", "status": "success"}]"#);
    w.says("glab_notes", &json!([{ "id": 12, "author": { "username": "bot" }, "system": true, "created_at": "2026-07-02T09:30:00Z" }, { "id": 11, "author": { "username": "ana" }, "system": false, "created_at": "2026-07-02T09:00:00Z" }]).to_string());
    let rest = watch::watched(&repo.path, &widget(), T).expect("a read");
    let calls = w.calls();
    assert_eq!(calls.iter().map(Call::what).collect::<Vec<_>>(), ["api graphql", "api graphql", "mr view", "api projects/acme%2Fwidget/merge_requests/565/approvals", "api projects/acme%2Fwidget/merge_requests/565/notes?order_by=created_at&sort=desc&per_page=50", "api projects/acme%2Fwidget/pipelines/777/jobs?per_page=100"]);
    assert_eq!(calls[2].args, strings(&["mr", "view", "--output", "json", "-R", "acme/widget", "--", "565"]));
    assert_read_only(&calls);
    assert_eq!((rest.reads, rest.unresolved, rest.review), (Some(Reads::Rest), Some(0), Review::Pending));
    assert_eq!(rest.remarks.iter().map(|r| (r.id.as_str(), r.login.as_str())).collect::<Vec<_>>(), [("11", "ana")], "the system note is left out");
    assert_eq!(rest.details.checks.iter().map(|c| (c.name.as_str(), c.status)).collect::<Vec<_>>(), [("unit", CheckStatus::Failing), ("build", CheckStatus::Passing)]);
    assert_eq!(glab::reads_for("gitlab.com"), Reads::Rest);
    // The next poll does not start at GraphQL again: view, approvals, notes (no job list: the pipeline did not fail now).
    w.reset();
    glab::remember_reads("gitlab.com", Reads::Rest);
    w.says("glab_view", &json!({ "iid": 565, "state": "opened", "head_pipeline": { "id": 778, "status": "running" } }).to_string()).says("glab_approvals", r#"{"approved": true}"#).says("glab_notes", "[]");
    let again = watch::watched(&repo.path, &widget(), T).expect("a read");
    assert_eq!(w.calls().iter().map(Call::what).collect::<Vec<_>>(), ["mr view", "api projects/acme%2Fwidget/merge_requests/565/approvals", "api projects/acme%2Fwidget/merge_requests/565/notes?order_by=created_at&sort=desc&per_page=50"]);
    assert_eq!((again.review, again.details.checks.len()), (Review::Approved, 1), "the running pipeline is one check");
}

#[test]
fn a_refusal_is_remembered_per_host_for_an_hour_and_a_refresh_forgets_it() {
    let (w, _g) = begin();
    glab::remember_reads("gitlab.old.example", Reads::Rest);
    assert_eq!(glab::reads_for("GitLab.Old.Example"), Reads::Rest, "a host is the same in any case");
    assert_eq!(glab::reads_for("gitlab.com"), Reads::Full, "another host is asked the full query");
    glab::forget_reads(Some("gitlab.old.example"));
    assert_eq!(glab::reads_for("gitlab.old.example"), Reads::Full);
    glab::remember_reads("a.example", Reads::Lean);
    glab::remember_reads("b.example", Reads::Rest);
    glab::forget_reads(None);
    assert_eq!((glab::reads_for("a.example"), glab::reads_for("b.example")), (Reads::Full, Reads::Full));
    let _ = w;
}

#[test]
fn a_login_or_a_rate_limit_or_the_network_is_not_a_refusal_and_changes_nothing_remembered() {
    let (w, _g) = begin();
    let repo = repo_on("topic", "git@gitlab.com:acme/widget.git");
    for (stderr, want) in [
        (fixture("stderr_not_authenticated.txt"), ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.com".into())),
        (fixture("stderr_rate_limited.txt"), ForgeError::RateLimited(Forge::Gitlab)),
        ("dial tcp: lookup gitlab.com: no such host\n".to_string(), ForgeError::Offline(Forge::Gitlab)),
    ] {
        w.fails("glab_watch_full", 1, stderr.trim_end());
        assert_eq!(watch::watched(&repo.path, &widget(), T).map(|_| ()), Err(want));
        assert_eq!(glab::reads_for("gitlab.com"), Reads::Full);
    }
    assert_eq!(w.calls().len(), 3, "one call each: no leaner query, no REST");
}

#[test]
fn a_refused_fingerprint_is_read_from_the_merge_request_itself_and_remembered() {
    let (w, _g) = begin();
    let repo = repo_on("topic", "git@gitlab.com:acme/widget.git");
    w.says_fixture("glab_fingerprint", "graphql_refused.json").says_fixture("glab_view", "mr_view_pipeline_success.json");
    let first = watch::fingerprint(&repo.path, &widget(), T).expect("no error").expect("a fingerprint");
    assert_eq!(w.calls().iter().map(Call::what).collect::<Vec<_>>(), ["api graphql", "mr view"]);
    assert!(first.status.contains("2026-07-02T00:00:00Z") && first.status.contains("success"), "{first:?}");
    assert_eq!(glab::reads_for("gitlab.com"), Reads::Rest);
    watch::fingerprint(&repo.path, &widget(), T).expect("no error");
    assert_eq!(w.calls().len(), 3, "the next one goes straight to the view");
    assert_read_only(&w.calls());
}

// ---- one poll ------------------------------------------------------------------------------------------------------------------------------

fn says_a_request(w: &common::shim::World) {
    w.says("glab_list", &json!([{ "iid": 565, "title": "Fix the thing", "web_url": "https://gitlab.com/acme/widget/-/merge_requests/565", "target_branch": "main", "source_branch": "topic",
        "sha": HEAD, "head_pipeline": { "status": "success" }, "source_project_id": 1, "target_project_id": 1 }]).to_string());
    w.says("glab_approvals", r#"{"approved": false}"#).says_fixture("glab_fingerprint", "graphql_fingerprint.json").says("glab_watch_full", &answer(node(json!({}))));
}

#[test]
fn a_poll_that_does_not_know_the_request_finds_it_then_reads_the_fingerprint_and_then_everything() {
    let (w, _g) = begin();
    says_a_request(w);
    let repo = repo_on("topic", "git@gitlab.com:acme/widget.git");
    let step = watch::step(&repo.path, None, None, false, T).expect("a step");
    let Step::Read { known, fingerprint, read } = step else { panic!("{step:?}") };
    assert_eq!(known, widget());
    assert!(fingerprint.is_some());
    assert_eq!(read.details.number, 565);
    assert_eq!(w.calls().iter().map(Call::what).collect::<Vec<_>>(), ["mr list", "api projects/acme%2Fwidget/merge_requests/565/approvals", "api graphql", "api graphql"]);
    assert_read_only(&w.calls());
}

#[test]
fn a_poll_that_knows_the_request_reads_the_fingerprint_and_the_rest_only_when_it_moved() {
    let (w, _g) = begin();
    says_a_request(w);
    let repo = repo_on("topic", "git@gitlab.com:acme/widget.git");
    let Step::Read { fingerprint: Some(fp), .. } = watch::step(&repo.path, Some(&widget()), None, false, T).expect("a step") else { panic!("the first poll reads") };
    assert_eq!(w.calls().len(), 2, "the fingerprint, then the full read");
    // The same fingerprint: one call, and nothing else read.
    w.reset();
    says_a_request(w);
    assert_eq!(watch::step(&repo.path, Some(&widget()), Some(&fp), false, T), Ok(Step::Unchanged));
    assert_eq!(w.calls().len(), 1);
    assert!(w.calls()[0].input.contains("userNotesCount"), "the cheap query");
    // Another fingerprint (it moved): both.
    w.reset();
    says_a_request(w);
    let stale = Fingerprint { status: "older".into(), remarks: fp.remarks.clone() };
    assert!(matches!(watch::step(&repo.path, Some(&widget()), Some(&stale), false, T), Ok(Step::Read { .. })));
    assert_eq!(w.calls().len(), 2);
    // A refresh reads in full whatever the fingerprint says.
    w.reset();
    says_a_request(w);
    assert!(matches!(watch::step(&repo.path, Some(&widget()), Some(&fp), true, T), Ok(Step::Read { .. })));
    assert_eq!(w.calls().len(), 2);
}

#[test]
fn a_branch_with_no_open_request_is_none_and_a_request_that_is_gone_is_the_forges_not_found() {
    let (w, _g) = begin();
    w.says("glab_list", "[]");
    let repo = repo_on("topic", "git@gitlab.com:acme/widget.git");
    assert_eq!(watch::step(&repo.path, None, None, false, T), Ok(Step::NoRequest));
    assert_eq!(w.calls().len(), 1);
    w.reset();
    w.says_fixture("glab_fingerprint", "graphql_no_merge_request.json").says_fixture("glab_watch_full", "graphql_no_merge_request.json");
    assert_eq!(watch::step(&repo.path, Some(&widget()), None, false, T), Err(ForgeError::NotFound(Forge::Gitlab)));
    // A rate limit on the cheap read stops the poll there: nothing else is asked.
    w.reset();
    w.fails("glab_fingerprint", 1, fixture("stderr_rate_limited.txt").trim_end());
    assert_eq!(watch::step(&repo.path, Some(&widget()), None, false, T), Err(ForgeError::RateLimited(Forge::Gitlab)));
    assert_eq!(w.calls().len(), 1);
}

#[test]
fn a_fork_s_poll_asks_the_upstream_project_every_time() {
    let (w, _g) = begin();
    let repo = repo_on("topic", "git@gitlab.com:me/widget.git");
    git(&repo.path, &["remote", "add", "upstream", "https://gitlab.com/acme/widget.git"]);
    w.says_nth("glab_list", 1, "[]").says_nth("glab_list", 2, &json!([{ "iid": 565, "title": "t", "source_branch": "topic", "target_branch": "main", "head_pipeline": { "status": "success" }, "source_project_id": 7, "target_project_id": 3 }]).to_string());
    w.says("glab_project", r#"{"path_with_namespace": "me/widget"}"#).says("glab_approvals", r#"{"approved": false}"#).says_fixture("glab_fingerprint", "graphql_fingerprint.json").says("glab_watch_full", &answer(node(json!({}))));
    let Step::Read { known, .. } = watch::step(&repo.path, None, None, false, T).expect("a step") else { panic!("a read") };
    assert_eq!(known.origin.repo_arg, "acme/widget");
    let calls = w.calls();
    let graphql: Vec<Value> = calls.iter().filter(|c| c.args.last().map(String::as_str) == Some("graphql")).map(|c| serde_json::from_str::<Value>(&c.input).unwrap()["variables"].clone()).collect();
    assert_eq!(graphql, [json!({ "fullPath": "acme/widget", "iid": "565" }), json!({ "fullPath": "acme/widget", "iid": "565" })]);
    assert_read_only(&calls);
}

// ---- GitHub -------------------------------------------------------------------------------------------------------------------------------

fn gh_fixture(name: &str) -> String {
    let path: std::path::PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "gh", name].iter().collect();
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn github_s_fingerprint_is_one_graphql_query_run_against_a_real_pull_request() {
    let (w, _g) = begin();
    w.says("gh_graphql", &gh_fixture("graphql_fingerprint_merged.json"));
    let repo = repo_on("topic", "git@github.com:weskor/nudge.git");
    let k = known("git@github.com:weskor/nudge.git", 13);
    let fp = watch::fingerprint(&repo.path, &k, T).expect("no error").expect("a fingerprint");
    let calls = w.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].args[..2], strings(&["api", "graphql"])[..]);
    assert_eq!(calls[0].args[4..], strings(&["-f", "owner=weskor", "-f", "name=nudge", "-F", "number=13"])[..]);
    assert!(calls[0].args[2] == "-f" && calls[0].args[3].starts_with("query=query("), "{:?}", calls[0].args[3]);
    assert_read_only(&calls);
    assert_eq!(fp.status, "MERGED false UNKNOWN cbd1ce6b46f144e27501f5c68d00dcade131d2a3 2026-11-03T12:57:28Z  SUCCESS 3");
    assert_eq!(fp.remarks, "0 0 0", "comments, reviews, review threads");
    // An enterprise host is named.
    w.reset();
    w.says("gh_graphql", &gh_fixture("graphql_fingerprint_merged.json"));
    let corp = known("https://github.corp.example/acme/widget.git", 4);
    watch::fingerprint(&repo.path, &corp, T).expect("no error");
    assert_eq!(w.calls()[0].args[..4], strings(&["api", "--hostname", "github.corp.example", "graphql"])[..]);
    // No such pull request: none.
    w.reset();
    w.says("gh_graphql", r#"{"data": {"repository": {"pullRequest": null}}}"#);
    assert_eq!(watch::fingerprint(&repo.path, &k, T), Ok(None));
}

#[test]
fn github_s_full_read_is_gh_pr_view_with_the_comments_and_reads_a_real_one() {
    let (w, _g) = begin();
    w.says("gh_view", &gh_fixture("pr_view_with_comments.json"));
    let repo = repo_on("topic", "git@github.com:cli/cli.git");
    let k = known("git@github.com:cli/cli.git", 15143);
    let read = watch::watched(&repo.path, &k, T).expect("a read");
    let calls = w.calls();
    assert_eq!(calls[0].args[..6], strings(&["pr", "view", "15143", "-R", "cli/cli", "--json"])[..]);
    assert!(calls[0].args[6].ends_with(",comments"), "{}", calls[0].args[6]);
    assert_read_only(&calls);
    assert_eq!((read.details.number, read.details.state, read.reads, read.unresolved), (15143, RequestState::Merged, None, None));
    assert_eq!(read.remarks.iter().map(|r| (r.id.as_str(), r.login.as_str())).collect::<Vec<_>>(), [("IC_kwDODKw3uc8AAAABp3E7_Q", "cli-triage")]);
    assert!(read.remarks[0].at.is_some());
}
