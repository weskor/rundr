//! How `glab` is asked and how its answers are read: the project and the host named in every call, paging, the output cap, a fork's merge
//! request, the login variables, the failure kinds, `glab auth status`. `glab` and `gh` are the shim of `tests/common/shim.rs`; what they print is
//! mostly t3code's fixtures (`tests/fixtures/glab/ORIGIN.md`). Every call is read by `assert_read_only`.
#[path = "all/common/mod.rs"]
mod common;

use std::ffi::OsString;
use std::time::{Duration, Instant};

use common::shim::{Call, begin, fixture};
use common::{Temp, commit_all, git, make_repo, write};
use rundr_explain::change::parse_origin;
use rundr_explain::forge::glab::{self, Auth, Failure};
use rundr_explain::forge::{self, Checks, ForgeError, Known, RequestInfo, Review, request_for_branch, request_for_branch_within};
use rundr_explain::model::Forge;
use serde_json::{Value, json};

/// Nothing a call does can change anything on a forge: a list or a view, `auth status`, a plain GET through `api`, and `api graphql`, which is a
/// POST of one query document (never a mutation or a subscription, read from the body that was sent); for `gh` a view, a list, `api user` and one
/// GraphQL query.
fn assert_read_only(calls: &[Call]) {
    const WRITES: [&str; 10] = ["create", "merge", "approve", "comment", "edit", "close", "note", "update", "delete", "rebase"];
    for call in calls {
        for arg in &call.args {
            assert!(!WRITES.contains(&arg.as_str()), "{} {:?} names a write subcommand", call.tool, call.args);
        }
        let first = call.args.first().map(String::as_str).unwrap_or("");
        let second = call.args.get(1).map(String::as_str).unwrap_or("");
        match (call.tool.as_str(), first) {
            ("glab", "api") => {
                let graphql = call.args.last().map(String::as_str) == Some("graphql");
                for arg in &call.args {
                    assert!(!["-f", "-F", "--field", "--raw-field", "--form", "-X", "PATCH", "PUT", "DELETE"].contains(&arg.as_str()), "api call with {arg}: {:?}", call.args);
                    assert!(graphql || !["--input", "POST"].contains(&arg.as_str()), "only a GraphQL query is posted: {:?}", call.args);
                }
                let method = call.args.iter().position(|a| a == "--method").map(|i| call.args[i + 1].as_str());
                if graphql {
                    assert_eq!(method, Some("POST"), "{:?}", call.args);
                    let sent: Value = serde_json::from_str(&call.input).unwrap_or_else(|e| panic!("the body of {:?} is JSON: {e}: {}", call.args, call.input));
                    assert_eq!(sent.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()), Some(vec!["query".to_string(), "variables".to_string()]), "{sent}");
                    let query = sent["query"].as_str().expect("a query text").trim_start().to_lowercase();
                    assert!(query.starts_with("query"), "a query document: {query}");
                    assert!(!query.contains("mutation") && !query.contains("subscription"), "no mutation: {query}");
                } else {
                    assert_eq!(method, Some("GET"), "{:?}", call.args);
                    assert_eq!(call.input, "", "a GET sends no body");
                }
                assert!(call.args.iter().any(|a| a == "--hostname"), "the host is named in every api call: {:?}", call.args);
            }
            ("glab", "mr") => assert!(["list", "view"].contains(&second), "glab {:?} is not a list or a view", call.args),
            ("glab", "auth") => assert_eq!(second, "status", "{:?}", call.args),
            ("gh", "pr") => assert!(["list", "view"].contains(&second), "gh {:?} is not a list or a view", call.args),
            ("gh", "api") => {
                let query = call.args.iter().find_map(|a| a.strip_prefix("query=")).map(str::to_lowercase);
                match query {
                    Some(q) => assert!(q.trim_start().starts_with("query") && !q.contains("mutation"), "a query: {q}"),
                    None => assert_eq!(call.args.last().map(String::as_str), Some("user"), "{:?}", call.args),
                }
            }
            (tool, _) => panic!("{tool} {:?} is not a read", call.args),
        }
        assert_eq!(call.env, "1 0", "no prompts: GH_PROMPT_DISABLED and GIT_TERMINAL_PROMPT in the child's environment");
    }
}

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

fn repo_on(branch: &str, origin: Option<&str>) -> Temp {
    let repo = make_repo();
    write(&repo.path, "a.txt", "one\n");
    commit_all(&repo.path, "first");
    git(&repo.path, &["checkout", "-q", "-b", branch]);
    if let Some(url) = origin {
        git(&repo.path, &["remote", "add", "origin", url]);
    }
    repo
}

/// Sets (or, for `None`, removes) environment variables for the test and puts them back (the guard of `begin()` is held: no other test starts a
/// process meanwhile).
struct Env(Vec<(&'static str, Option<OsString>)>);

impl Env {
    fn new(vars: &[(&'static str, Option<&str>)]) -> Env {
        let kept = vars.iter().map(|(k, v)| {
            let before = std::env::var_os(k);
            // SAFETY: the tests of this binary that start a process hold the guard of `begin()`.
            unsafe {
                match v {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
            (*k, before)
        });
        Env(kept.collect())
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        for (k, before) in self.0.drain(..) {
            // SAFETY: as in `Env::new`.
            unsafe {
                match before {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
    }
}

const NO_LOGIN: [(&str, Option<&str>); 4] = [("GITLAB_HOST", None), ("GITLAB_TOKEN", None), ("GITLAB_ACCESS_TOKEN", None), ("OAUTH_TOKEN", None)];

fn found(r: Result<Option<RequestInfo>, ForgeError>) -> RequestInfo {
    r.expect("no error").expect("a request")
}

fn mr_row(iid: u64, source_project: u64, target_project: u64) -> Value {
    json!({ "iid": iid, "title": "Fix the thing", "web_url": format!("https://gitlab.com/acme/widget/-/merge_requests/{iid}"), "target_branch": "main",
        "source_branch": "topic", "sha": "0123456789abcdef0123456789abcdef01234567", "has_conflicts": false, "head_pipeline": { "status": "success" },
        "source_project_id": source_project, "target_project_id": target_project })
}

// ---- the fixtures: what t3code's tests feed to its readers, read by ours --------------------------------------------------------------

fn fixture_json(name: &str) -> Value {
    serde_json::from_str(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn t3codes_merge_request_list_fixture_reads_as_two_requests_with_the_fields_that_are_there() {
    let rows = fixture_json("mr_list_open.json");
    let first = forge::gitlab_request(&rows[0], None, None, "gitlab.com").expect("builds");
    assert_eq!((first.number, first.draft, first.conflicts, first.checks, first.review), (42, false, false, Checks::Unknown, Review::Unknown));
    assert_eq!((first.title.as_str(), first.target_branch.as_str(), first.head_sha.as_deref()), ("Add the merge requests page", "main", None));
    // The second row has nothing but its branches and labels, as `labels` of objects: still a request.
    let second = forge::gitlab_request(&rows[1], None, None, "gitlab.com").expect("builds");
    assert_eq!(second.number, 43);
    assert_eq!(forge::first_gitlab_mr(&fixture("mr_list_open.json")).unwrap().unwrap()["iid"], 42);
}

#[test]
fn t3codes_view_fixtures_read_draft_conflicts_the_pipeline_and_the_head_commit() {
    // `work_in_progress` is the legacy draft flag; `has_conflicts` wins over a merge check that is still pending.
    let wip = forge::gitlab_request(&fixture_json("mr_view_legacy_wip_conflicts.json"), None, None, "gitlab.com").unwrap();
    assert_eq!((wip.draft, wip.conflicts, forge::summary(&wip).as_str(), forge::status(&wip)), (true, true, "!1 draft", "blocked"));
    // A required rebase while the pipeline runs.
    let rebase = forge::gitlab_request(&fixture_json("mr_view_need_rebase_running.json"), None, None, "gitlab.com").unwrap();
    assert_eq!((rebase.checks, rebase.conflicts), (Checks::Running, false));
    let passed = fixture_json("mr_view_pipeline_success.json");
    let info = forge::gitlab_request(&passed, None, Some(&json!({ "approved": true })), "gitlab.com").unwrap();
    assert_eq!((info.checks, info.review, forge::summary(&info).as_str()), (Checks::Passing, Review::Approved, "!1 approved"));
    // The details read the same file: description, the reviewer who has not answered, the pipeline as one check.
    let d = forge::gitlab_details(&passed, None, None, None, "gitlab.com", 1).unwrap();
    assert_eq!((d.description.as_str(), d.reviewers.len(), d.checks.len(), d.state), ("Ships the page.", 1, 1, forge::RequestState::Open));
    assert_eq!(d.checks[0].status, forge::CheckStatus::Passing);
    assert_eq!(d.checks[0].url.as_deref(), Some("https://gitlab.com/acme/web/-/pipelines/9"));
    let closed = forge::gitlab_details(&fixture_json("mr_view_closed_fork.json"), None, None, None, "gitlab.com", 42).unwrap();
    assert_eq!((closed.state, closed.head_sha.as_deref(), closed.target_branch.as_str()), (forge::RequestState::Closed, Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"), "main"));
}

#[test]
fn t3codes_stage_fixture_lists_every_job_under_its_stage_and_leaves_out_what_was_retried() {
    let stages = fixture_json("graphql_stages.json");
    let d = forge::gitlab_details(&fixture_json("mr_view_pipeline_success.json"), Some(&stages), None, None, "gitlab.example.com", 1).unwrap();
    let got: Vec<(&str, forge::CheckStatus, &str, Option<&str>)> = d.checks.iter().map(|c| (c.name.as_str(), c.status, c.group.as_deref().unwrap_or(""), c.url.as_deref())).collect();
    use forge::CheckStatus::{Cancelled, Failing, Passing, Running, Skipped};
    assert_eq!(
        got,
        [
            ("compile", Passing, "build", Some("https://gitlab.example.com/acme/web/-/jobs/2")),
            ("unit", Failing, "test", Some("https://gitlab.example.com/acme/web/-/jobs/3")),
            ("lint", Skipped, "test", Some("https://gitlab.example.com/acme/web/-/jobs/4")),
            ("slow", Cancelled, "test", Some("https://gitlab.example.com/acme/web/-/jobs/5")),
            ("e2e", Running, "test", Some("https://gitlab.example.com/acme/web/-/jobs/6")),
            ("release", Skipped, "deploy", Some("https://gitlab.example.com/acme/web/-/jobs/7")),
        ],
        "the retried compile is left out; a failed job the pipeline allows to fail is skipped; the job's address (a path) is on the origin's host"
    );
}

#[test]
fn a_row_with_no_number_is_skipped_and_the_next_one_is_the_request() {
    let (w, _g) = begin();
    let _env = Env::new(&NO_LOGIN);
    w.says_fixture("glab_list", "mr_list_malformed_row.json").says("glab_approvals", r#"{"approved": false}"#);
    let repo = repo_on("feat/page", Some("git@gitlab.com:acme/web.git"));
    let info = found(request_for_branch(&repo.path));
    assert_eq!(info.number, 1);
    assert_read_only(&w.calls());
}

#[test]
fn a_fork_s_merge_request_with_the_same_branch_name_is_not_this_checkouts() {
    let (w, _g) = begin();
    let _env = Env::new(&NO_LOGIN);
    // t3code's fixture: the fork's row (source project 101, target 100) first, then the project's own (100, 100).
    w.says_fixture("glab_list", "mr_list_fork_and_own.json").says("glab_approvals", r#"{"approved": false}"#);
    let repo = repo_on("feature", Some("git@gitlab.com:acme/web.git"));
    assert_eq!(found(request_for_branch(&repo.path)).number, 4);
    let only_the_fork = json!([mr_row(9, 101, 100)]).to_string();
    w.says("glab_list", &only_the_fork);
    assert_eq!(request_for_branch(&repo.path), Ok(None));
    assert_read_only(&w.calls());
}

// ---- the arguments of every call -------------------------------------------------------------------------------------------------------

#[test]
fn every_gitlab_call_names_the_project_and_the_host_and_a_subgroup_is_one_encoded_segment() {
    let (w, _g) = begin();
    let _env = Env::new(&NO_LOGIN);
    w.says("glab_list", &json!([mr_row(565, 1, 1)]).to_string()).says("glab_approvals", r#"{"approved": true}"#);
    let public = repo_on("topic", Some("git@gitlab.com:acme/widget.git"));
    let corp = repo_on("topic", Some("https://gitlab.corp.example/group/sub/widget.git"));
    found(request_for_branch(&public.path));
    found(request_for_branch(&corp.path));
    let calls = w.calls();
    let args: Vec<Vec<String>> = calls.iter().map(|c| c.args.clone()).collect();
    assert_eq!(args[0], strings(&["mr", "list", "-R", "acme/widget", "--source-branch", "topic", "--per-page", "20", "--output", "json"]));
    assert_eq!(args[1], strings(&["api", "--hostname", "gitlab.com", "--method", "GET", "projects/acme%2Fwidget/merge_requests/565/approvals"]));
    assert_eq!(args[2], strings(&["mr", "list", "-R", "https://gitlab.corp.example/group/sub/widget", "--source-branch", "topic", "--per-page", "20", "--output", "json"]));
    assert_eq!(args[3], strings(&["api", "--hostname", "gitlab.corp.example", "--method", "GET", "projects/group%2Fsub%2Fwidget/merge_requests/565/approvals"]));
    assert_read_only(&calls);
}

#[test]
fn the_branch_is_one_argument_of_its_own_whatever_it_holds() {
    let (w, _g) = begin();
    let _env = Env::new(&NO_LOGIN);
    w.says("glab_list", "[]");
    let repo = repo_on("fix/a&b;c$(d)", Some("git@gitlab.com:acme/widget.git"));
    assert_eq!(request_for_branch(&repo.path), Ok(None));
    let calls = w.calls();
    assert_eq!(calls[0].args[calls[0].args.iter().position(|a| a == "--source-branch").unwrap() + 1], "fix/a&b;c$(d)");
    assert_read_only(&calls);
}

#[test]
fn a_list_too_large_to_hold_is_asked_again_with_half_the_page_down_to_one() {
    let (w, _g) = begin();
    let _env = Env::new(&NO_LOGIN);
    w.overflows_first("glab_list").says("glab_list", &json!([mr_row(7, 1, 1)]).to_string()).says("glab_approvals", r#"{"approved": false}"#);
    let repo = repo_on("topic", Some("git@gitlab.com:acme/widget.git"));
    assert_eq!(found(request_for_branch(&repo.path)).number, 7);
    let per_page: Vec<String> = w.calls().iter().filter(|c| c.args[..2] == ["mr", "list"]).map(|c| c.args[c.args.iter().position(|a| a == "--per-page").unwrap() + 1].clone()).collect();
    assert_eq!(per_page, ["20", "10"], "the first answer was over 8 MB: half the page, from the first page");
    // Always too large: one merge request fewer each time, then it says so instead of asking for ever.
    w.reset();
    w.overflows("glab_list");
    match request_for_branch(&repo.path) {
        Err(ForgeError::Failed(why)) => assert!(why.contains("larger than 8 MB"), "{why}"),
        other => panic!("{other:?}"),
    }
    let sizes: Vec<String> = w.calls().iter().filter(|c| c.args[..2] == ["mr", "list"]).map(|c| c.args[c.args.iter().position(|a| a == "--per-page").unwrap() + 1].clone()).collect();
    assert_eq!(sizes, ["20", "10", "5", "2", "1"]);
}

#[test]
fn a_page_of_other_peoples_merge_requests_is_followed_by_the_next_page_and_a_short_page_ends_the_list() {
    let (w, _g) = begin();
    let _env = Env::new(&NO_LOGIN);
    let strangers: Vec<Value> = (1..=20).map(|n| mr_row(n, 7, 1)).collect();
    w.says_nth("glab_list", 1, &Value::Array(strangers.clone()).to_string()).says_nth("glab_list", 2, &json!([mr_row(30, 1, 1)]).to_string()).says("glab_approvals", r#"{"approved": false}"#);
    let repo = repo_on("topic", Some("git@gitlab.com:acme/widget.git"));
    assert_eq!(found(request_for_branch(&repo.path)).number, 30);
    let lists: Vec<Vec<String>> = w.calls().into_iter().filter(|c| c.args[..2] == ["mr", "list"]).map(|c| c.args).collect();
    assert_eq!(lists.len(), 2);
    assert!(!lists[0].contains(&"--page".to_string()), "the first page is the default");
    assert_eq!(lists[1][lists[1].iter().position(|a| a == "--page").unwrap() + 1], "2");
    // A short page of strangers ends it: no third call.
    w.reset();
    w.says("glab_list", &json!([mr_row(1, 7, 1)]).to_string());
    assert_eq!(request_for_branch(&repo.path), Ok(None));
    assert_eq!(w.calls().len(), 1);
}

#[test]
fn a_checkout_whose_origin_is_a_fork_finds_the_merge_request_in_the_upstream_project() {
    let (w, _g) = begin();
    let _env = Env::new(&NO_LOGIN);
    let repo = repo_on("topic", Some("git@gitlab.com:me/widget.git"));
    git(&repo.path, &["remote", "add", "upstream", "https://gitlab.com/acme/widget.git"]);
    // The fork's own project has none; the upstream's has one from the project with id 7, which is `me/widget`.
    w.says_nth("glab_list", 1, "[]").says_nth("glab_list", 2, &json!([mr_row(565, 7, 3)]).to_string());
    w.says("glab_project", r#"{"id": 7, "path_with_namespace": "Me/Widget"}"#).says("glab_approvals", r#"{"approved": false}"#);
    let (known, info) = forge::locate(&repo.path).expect("no error").expect("a request");
    assert_eq!((info.number, info.host.as_str()), (565, "gitlab.com"));
    assert_eq!(known, Known { origin: parse_origin("https://gitlab.com/acme/widget.git").unwrap(), number: 565 }, "what the watcher asks about afterwards is the upstream's");
    let calls = w.calls();
    let args: Vec<Vec<String>> = calls.iter().map(|c| c.args.clone()).collect();
    assert_eq!(args[0][..4], strings(&["mr", "list", "-R", "me/widget"])[..]);
    assert_eq!(args[1][..4], strings(&["mr", "list", "-R", "acme/widget"])[..]);
    assert_eq!(args[2], strings(&["api", "--hostname", "gitlab.com", "--method", "GET", "projects/7"]), "the source project is named by its id");
    assert_eq!(args[3], strings(&["api", "--hostname", "gitlab.com", "--method", "GET", "projects/acme%2Fwidget/merge_requests/565/approvals"]));
    assert_read_only(&calls);
    // Another fork's merge request in the upstream project is not this checkout's.
    w.reset();
    w.says_nth("glab_list", 1, "[]").says_nth("glab_list", 2, &json!([mr_row(565, 8, 3)]).to_string()).says("glab_project", r#"{"id": 8, "path_with_namespace": "someone-else/widget"}"#);
    assert_eq!(forge::locate(&repo.path), Ok(None));
    // An upstream that is the same project is not asked a second time, and one on another host is not asked at all.
    w.reset();
    w.says("glab_list", "[]");
    git(&repo.path, &["remote", "set-url", "upstream", "https://gitlab.com/me/widget.git"]);
    assert_eq!(forge::locate(&repo.path), Ok(None));
    assert_eq!(w.calls().len(), 1);
    w.reset();
    w.says("glab_list", "[]");
    git(&repo.path, &["remote", "set-url", "upstream", "https://gitlab.other.example/acme/widget.git"]);
    assert_eq!(forge::locate(&repo.path), Ok(None));
    assert_eq!(w.calls().len(), 1);
}

// ---- the login variables ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_environments_gitlab_login_goes_to_glabs_default_host_only_in_every_call() {
    let (w, _g) = begin();
    w.says("glab_list", &json!([mr_row(565, 1, 1)]).to_string()).says("glab_approvals", r#"{"approved": true}"#);
    let public = repo_on("topic", Some("git@gitlab.com:acme/widget.git"));
    let corp = repo_on("topic", Some("https://gitlab.corp.example/group/widget.git"));
    {
        let _env = Env::new(&[("GITLAB_HOST", None), ("GITLAB_TOKEN", Some("t1")), ("GITLAB_ACCESS_TOKEN", Some("t2")), ("OAUTH_TOKEN", Some("t3"))]);
        found(request_for_branch(&public.path));
        found(request_for_branch(&corp.path));
    }
    let logins: Vec<String> = w.calls().into_iter().map(|c| c.login).collect();
    assert_eq!(logins, ["gitlab.com|t1|t2|t3", "gitlab.com|t1|t2|t3", "gitlab.corp.example|||", "gitlab.corp.example|||"], "the default host keeps the user's own glab login; another gets blank variables");
    w.reset();
    w.says("glab_list", &json!([mr_row(565, 1, 1)]).to_string()).says("glab_approvals", r#"{"approved": true}"#);
    {
        // `GITLAB_HOST` moves the default: the corporate host is now the one the login is for, and gitlab.com is not.
        let _env = Env::new(&[("GITLAB_HOST", Some("https://GitLab.Corp.Example/")), ("GITLAB_TOKEN", Some("t1")), ("GITLAB_ACCESS_TOKEN", None), ("OAUTH_TOKEN", None)]);
        found(request_for_branch(&corp.path));
        found(request_for_branch(&public.path));
    }
    let logins: Vec<String> = w.calls().into_iter().map(|c| c.login).collect();
    assert_eq!(logins, ["gitlab.corp.example|t1|unset|unset", "gitlab.corp.example|t1|unset|unset", "gitlab.com|||", "gitlab.com|||"]);
}

// ---- the failure kinds ---------------------------------------------------------------------------------------------------------------------

#[test]
fn glabs_words_are_told_apart_the_way_t3code_tells_them_and_each_kind_is_its_own_error() {
    let words = |name: &str| fixture(name).to_lowercase();
    assert_eq!(glab::failure_of(Forge::Gitlab, 1, &words("stderr_not_authenticated.txt")), Failure::Authentication);
    assert_eq!(glab::failure_of(Forge::Gitlab, 1, &words("stderr_invalid_grant.txt")), Failure::Authentication, "an expired OAuth login");
    assert_eq!(glab::failure_of(Forge::Gitlab, 1, &words("stderr_rate_limited.txt")), Failure::RateLimited);
    assert_eq!(glab::failure_of(Forge::Gitlab, 1, &words("stderr_merge_request_not_found.txt")), Failure::NotFound);
    assert_eq!(glab::failure_of(Forge::Gitlab, 1, &words("stderr_project_not_found.txt")), Failure::NotFound);
    assert_eq!(glab::failure_of(Forge::Gitlab, 1, &words("stderr_forbidden.txt")), Failure::Other, "a refused read is none of the kinds that stop or pause");
    assert_eq!(glab::failure_of(Forge::Gitlab, 1, "post \"https://gitlab.example/api/graphql\": dial tcp: lookup gitlab.example: no such host"), Failure::Offline);
    assert_eq!(glab::failure_of(Forge::Gitlab, 1, "get https://gitlab.com/api/v4/user: 429 too many requests"), Failure::RateLimited);
    assert_eq!(glab::failure_of(Forge::Gitlab, 1, "get https://gitlab.com/api/v4/user: 401 {message: 401 unauthorized}"), Failure::Authentication, "the auth status fixture's line");
    // gh: the exit code and its words.
    assert_eq!(glab::failure_of(Forge::Github, 4, "anything"), Failure::Authentication);
    assert_eq!(glab::failure_of(Forge::Github, 1, "graphql: could not resolve to a pullrequest with the number of 3."), Failure::NotFound);
    assert_eq!(glab::failure_of(Forge::Github, 1, "http 403: api rate limit exceeded for user id 1."), Failure::RateLimited);
    assert_eq!(glab::failure_of(Forge::Github, 1, "http 404: not found"), Failure::Other, "gh's 404 is not a missing pull request");
}

#[test]
fn each_failure_of_a_glab_call_is_its_own_error_for_the_lookup_and_the_watcher_s_reads() {
    let (w, _g) = begin();
    let _env = Env::new(&NO_LOGIN);
    let repo = repo_on("topic", Some("https://gitlab.corp.example/group/widget.git"));
    let known = Known { origin: parse_origin("https://gitlab.corp.example/group/widget.git").unwrap(), number: 565 };
    let host = "gitlab.corp.example".to_string();
    let cases: [(&str, ForgeError); 4] = [
        ("stderr_not_authenticated.txt", ForgeError::NotLoggedIn(Forge::Gitlab, host.clone())),
        ("stderr_invalid_grant.txt", ForgeError::NotLoggedIn(Forge::Gitlab, host.clone())),
        ("stderr_rate_limited.txt", ForgeError::RateLimited(Forge::Gitlab)),
        ("stderr_project_not_found.txt", ForgeError::NotFound(Forge::Gitlab)),
    ];
    for (file, want) in &cases {
        let text = fixture(file);
        for key in ["glab_list", "glab_fingerprint", "glab_watch_full", "glab_watch_lean", "glab_view", "glab_approvals"] {
            w.fails(key, 1, text.trim_end());
        }
        let t = Duration::from_secs(20);
        assert_eq!(request_for_branch(&repo.path), Err(want.clone()), "{file}: the lookup");
        assert_eq!(forge::watch::fingerprint(&repo.path, &known, t), Err(want.clone()), "{file}: the cheap read");
        assert_eq!(forge::watch::watched(&repo.path, &known, t).map(|_| ()), Err(want.clone()), "{file}: the full read");
        // The host's refusal of a query is not an error (the next read is asked), so a project that is not there is found out by the last one.
        glab::forget_reads(None);
    }
    // The network, and anything else: the CLI's own words are kept.
    w.fails("glab_list", 1, "dial tcp: lookup gitlab.corp.example: no such host");
    assert_eq!(request_for_branch(&repo.path), Err(ForgeError::Offline(Forge::Gitlab)));
    w.fails("glab_list", 1, "something went wrong");
    match request_for_branch(&repo.path) {
        Err(ForgeError::Failed(why)) => assert!(why.contains("something went wrong"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert_read_only(&w.calls());
}

#[test]
fn a_missing_cli_a_timeout_and_a_rate_limit_are_told_apart_for_the_watchers_reads() {
    let (w, _g) = begin();
    let _env = Env::new(&NO_LOGIN);
    let repo = repo_on("topic", Some("git@gitlab.com:acme/widget.git"));
    let known = Known { origin: parse_origin("git@gitlab.com:acme/widget.git").unwrap(), number: 565 };
    let normal = std::env::var_os("PATH").unwrap_or_default();
    // SAFETY: the guard serialises every test of this binary that starts a process.
    unsafe { std::env::set_var("PATH", &w.git_only.path) };
    let missing = forge::watch::fingerprint(&repo.path, &known, Duration::from_secs(20));
    unsafe { std::env::set_var("PATH", normal) };
    assert_eq!(missing, Err(ForgeError::MissingCli(Forge::Gitlab)));
    w.hangs("glab_fingerprint");
    let started = Instant::now();
    assert_eq!(forge::watch::fingerprint(&repo.path, &known, Duration::from_millis(400)), Err(ForgeError::Timeout(Forge::Gitlab)));
    assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    w.hangs("glab_list");
    assert_eq!(request_for_branch_within(&repo.path, Duration::from_millis(400)), Err(ForgeError::Timeout(Forge::Gitlab)));
}

// ---- glab auth status ------------------------------------------------------------------------------------------------------------------

#[test]
fn glab_auth_status_is_read_per_host_from_t3codes_fixtures() {
    let hosts = |name: &str| glab::parse_auth_status(&fixture(name));
    let one = |host: &str, account: Option<&str>| glab::AuthHost { host: host.into(), account: account.map(str::to_string) };
    assert_eq!(hosts("auth_status_signed_in.txt"), [one("gitlab.com", Some("gitlab-user"))], "no status marks");
    assert_eq!(hosts("auth_status_all_hosts.txt"), [one("gitlab.com", Some("gitlab-user")), one("gitlab.gnome.org", None)], "the account is the one before the config path");
    assert_eq!(hosts("auth_status_default_host_signed_out.txt"), [one("gitlab.gnome.org", None)]);
    assert_eq!(hosts("auth_status_self_hosted.txt"), [one("gitlab.com", None), one("self-hosted.example.test", Some("gitlab-user"))]);
    assert_eq!(hosts("auth_status_port.txt"), [one("self-hosted.example.test:8443", Some("gitlab-user"))], "a port is part of the host");
    assert_eq!(hosts("auth_status_no_instances.txt"), []);
    // The state of one host.
    let state = |name: &str, host: &str| glab::auth_of(&fixture(name), host);
    assert_eq!(state("auth_status_all_hosts.txt", "gitlab.com"), Auth::SignedIn("gitlab-user".into()));
    assert_eq!(state("auth_status_all_hosts.txt", "GitLab.Gnome.org"), Auth::SignedOut, "listed, refused");
    assert_eq!(state("auth_status_all_hosts.txt", "gitlab.example"), Auth::Unknown, "not listed: nothing is said");
    assert_eq!(state("auth_status_default_host_signed_out.txt", "gitlab.gnome.org"), Auth::SignedOut);
    assert_eq!(state("auth_status_self_hosted.txt", "self-hosted.example.test"), Auth::SignedIn("gitlab-user".into()));
    assert_eq!(state("auth_status_self_hosted.txt", "gitlab.com"), Auth::SignedOut, "no token found");
    assert_eq!(state("auth_status_port.txt", "self-hosted.example.test:8443"), Auth::SignedIn("gitlab-user".into()));
    assert_eq!(state("auth_status_no_instances.txt", "gitlab.com"), Auth::SignedOut, "no instance at all is signed out everywhere");
}

#[test]
fn the_account_is_learned_from_glab_auth_status_for_the_host_and_the_environments_token_is_not_sent_to_another_host() {
    let (w, _g) = begin();
    let repo = repo_on("topic", Some("https://self-hosted.example.test/group/widget.git"));
    let origin = rundr_explain::change::gitlab_origin("self-hosted.example.test", "group/widget").unwrap();
    {
        let _env = Env::new(&[("GITLAB_HOST", None), ("GITLAB_TOKEN", Some("secret")), ("GITLAB_ACCESS_TOKEN", None), ("OAUTH_TOKEN", None)]);
        w.says_fixture("glab_auth", "auth_status_self_hosted.txt");
        assert_eq!(forge::watch::viewer(&repo.path, &origin, Duration::from_secs(20)), Ok(Some("gitlab-user".to_string())));
    }
    let calls = w.calls();
    assert_eq!(calls.len(), 1, "the account is in the status: nothing else is asked");
    assert_eq!(calls[0].args, strings(&["auth", "status", "--hostname", "self-hosted.example.test"]));
    assert_eq!(calls[0].login, "self-hosted.example.test|||", "the environment's token is for the default host, not this one");
    assert_read_only(&calls);
}

#[test]
fn a_host_glab_does_not_list_gives_its_account_through_the_api_and_a_signed_out_one_is_the_per_host_error() {
    let (w, _g) = begin();
    let _env = Env::new(&NO_LOGIN);
    let repo = repo_on("topic", Some("git@gitlab.com:acme/widget.git"));
    let origin = parse_origin("git@gitlab.com:acme/widget.git").unwrap();
    // Listed for another host only: ask the API, as t3code's `getViewerUsername` does.
    w.says_fixture("glab_auth", "auth_status_default_host_signed_out.txt").says("glab_user", r#"{"id": 5, "username": "gl-user"}"#);
    assert_eq!(forge::watch::viewer(&repo.path, &origin, Duration::from_secs(20)), Ok(Some("gl-user".to_string())));
    assert_eq!(w.calls()[1].args, strings(&["api", "--hostname", "gitlab.com", "--method", "GET", "user"]));
    // glab exits 1 where a login is refused, and still says what it found: signed out for that host.
    w.reset();
    w.fails("glab_auth", 1, fixture("auth_status_all_hosts.txt").trim_end());
    let gnome = parse_origin("https://gitlab.gnome.org/GNOME/gtk.git").unwrap();
    assert_eq!(forge::watch::viewer(&repo.path, &gnome, Duration::from_secs(20)), Err(ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.gnome.org".into())));
    assert_eq!(forge::watch::glab_auth(&repo.path, "gitlab.gnome.org", Duration::from_secs(20)), Ok(Auth::SignedOut));
    assert_eq!(forge::watch::glab_auth(&repo.path, "gitlab.com", Duration::from_secs(20)), Ok(Auth::SignedIn("gitlab-user".into())));
    assert_read_only(&w.calls());
}

#[test]
fn the_accounts_login_on_github_is_gh_api_user() {
    let (w, _g) = begin();
    let repo = repo_on("topic", Some("git@github.com:acme/widget.git"));
    let origin = parse_origin("git@github.com:acme/widget.git").unwrap();
    w.says("gh_user", r#"{"login": "weskor", "id": 560024}"#);
    assert_eq!(forge::watch::viewer(&repo.path, &origin, Duration::from_secs(20)), Ok(Some("weskor".to_string())));
    assert_eq!(w.calls()[0].args, strings(&["api", "user"]));
    assert_read_only(&w.calls());
}

#[test]
fn a_gitlab_whose_host_name_does_not_say_so_is_one_where_glab_is_signed_in_to_it_and_the_answer_is_remembered() {
    let (w, _g) = begin();
    let _env = Env::new(&NO_LOGIN);
    let corp = repo_on("topic", Some("https://self-hosted.example.test/group/widget.git"));
    // t3code claims a remote "without relying on host naming": `glab auth status --hostname <host>` has an account for it.
    w.says_fixture("glab_auth", "auth_status_self_hosted.txt").says("glab_list", &json!([mr_row(565, 1, 1)]).to_string()).says("glab_approvals", r#"{"approved": true}"#);
    assert_eq!(found(request_for_branch(&corp.path)).number, 565);
    found(request_for_branch(&corp.path));
    let calls = w.calls();
    assert_eq!(calls[0].args, strings(&["auth", "status", "--hostname", "self-hosted.example.test"]));
    assert_eq!(calls[1].args[..4], strings(&["mr", "list", "-R", "https://self-hosted.example.test/group/widget"])[..]);
    assert_eq!(calls.iter().filter(|c| c.args[0] == "auth").count(), 1, "a yes is remembered");
    assert_read_only(&calls);
    // A host `glab` has no login for is not a GitLab: no request, no forge asked, and the no is remembered for a while.
    w.reset();
    let other = repo_on("topic", Some("https://bitbucket.example.org/acme/widget.git"));
    w.fails("glab_auth", 1, "No GitLab instances have been authenticated with glab.");
    assert_eq!(request_for_branch(&other.path), Ok(None));
    assert_eq!(request_for_branch(&other.path), Ok(None));
    assert_eq!(w.calls().iter().map(Call::what).collect::<Vec<_>>(), ["auth status"], "asked once");
    glab::forget_reads(None);
    assert_eq!(request_for_branch(&other.path), Ok(None));
    assert_eq!(w.calls().len(), 2, "asked again after a refresh");
    // The host `glab` itself defaults to (`GITLAB_HOST`) is a GitLab without asking.
    w.reset();
    w.says("glab_list", &json!([mr_row(565, 1, 1)]).to_string()).says("glab_approvals", r#"{"approved": true}"#);
    {
        let _env = Env::new(&[("GITLAB_HOST", Some("bitbucket.example.org")), ("GITLAB_TOKEN", None), ("GITLAB_ACCESS_TOKEN", None), ("OAUTH_TOKEN", None)]);
        assert_eq!(found(request_for_branch(&other.path)).number, 565);
    }
    assert!(w.calls().iter().all(|c| c.args[0] != "auth"));
}

#[test]
fn the_discussions_of_a_request_are_read_by_the_same_read_only_rule_on_both_forges_and_on_every_page() {
    let (w, _g) = begin();
    // Page 1 is full (a hundred plain comments), page 2 is the end.
    let plain: Vec<Value> = (0..100).map(|i| json!({ "id": format!("d{i}"), "notes": [{ "id": i, "body": "c", "resolvable": false }] })).collect();
    w.says_nth("glab_discussions", 1, &Value::Array(plain).to_string()).says_nth("glab_discussions", 2, &fixture("discussions_mixed.json"));
    let gitlab = repo_on("topic", Some("https://gitlab.corp.example/group/sub/widget.git"));
    let found = forge::discussions_within(&gitlab.path, 565, Duration::from_secs(20)).expect("discussions");
    assert_eq!((found.threads.len(), found.truncated), (9, false));
    let calls = w.calls();
    assert_eq!(calls.len(), 2);
    assert_read_only(&calls);

    w.reset();
    let page = |next: Option<&str>| json!({ "data": { "repository": { "pullRequest": { "reviewThreads": { "pageInfo": { "hasNextPage": next.is_some(), "endCursor": next }, "nodes": [] } } } } }).to_string();
    w.says_nth("gh_graphql", 1, &page(Some("C1"))).says_nth("gh_graphql", 2, &page(Some("C2"))).says_nth("gh_graphql", 3, &page(None));
    let github = repo_on("topic", Some("git@github.com:acme/widget.git"));
    let found = forge::discussions_within(&github.path, 7, Duration::from_secs(20)).expect("discussions");
    assert_eq!((found.threads.len(), found.truncated), (0, false));
    let calls = w.calls();
    assert_eq!(calls.len(), 3);
    assert_read_only(&calls);
    assert!(calls.iter().all(|c| c.args.iter().any(|a| a.starts_with("query=") && a.contains("reviewThreads") && a.lines().count() > 5)), "the whole multi-line query is what was read");
}
