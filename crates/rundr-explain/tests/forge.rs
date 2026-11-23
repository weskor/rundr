//! `forge::request_for_branch`: what `gh` and `glab` are asked and what their answers mean. Both programs are scripts in a shim directory
//! at the front of PATH; each call is logged (its arguments one by one, so a branch is seen to be an argument of its own), and what each
//! subcommand prints, exits with or waits for is a file in the same directory. `git` is the real one, run in throwaway repositories.
//! The tests share PATH and the shim, so each holds `begin()`'s guard.
mod common;

use std::os::unix::fs::PermissionsExt;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use common::{Temp, commit_all, git, make_repo, temp_dir_until_exit, write};
use rundr_explain::change::parse_origin;
use rundr_explain::forge::{self, Checks, ForgeError, RequestInfo, Review, request_for_branch, request_for_branch_within};
use rundr_explain::model::Forge;
use serde_json::{Value, json};

const SCRIPT: &str = r#"#!/bin/sh
d=$(dirname "$0")
tool=$(basename "$0")
{ echo "CALL $tool"; for a in "$@"; do printf 'ARG %s\n' "$a"; done; echo "ENV $GH_PROMPT_DISABLED $GIT_TERMINAL_PROMPT"; } >> "$d/calls.log"
case "$tool $1 $2" in
  "gh pr list") key=gh_list;;
  "glab mr list") key=glab_list;;
  "glab mr view") key=glab_view;;
  "glab api "*) key=glab_api;;
  *) echo "unexpected: $tool $*" >&2; exit 99;;
esac
if [ -f "$d/$key.sleep" ]; then echo $$ > "$d/$key.pid"; exec sleep "$(cat "$d/$key.sleep")"; fi
[ -f "$d/$key.err" ] && cat "$d/$key.err" >&2
[ -f "$d/$key.out" ] && cat "$d/$key.out"
code=0
[ -f "$d/$key.exit" ] && code=$(cat "$d/$key.exit")
exit "$code"
"#;

struct World {
    shim: Temp,
    git_only: Temp,
    lock: Mutex<()>,
}

static WORLD: LazyLock<World> = LazyLock::new(|| {
    let shim = temp_dir_until_exit();
    for name in ["gh", "glab"] {
        let path = shim.path.join(name);
        std::fs::write(&path, SCRIPT).expect("write shim");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod shim");
    }
    // A PATH with git and nothing else: gh and glab are not installed.
    let git_only = temp_dir_until_exit();
    std::os::unix::fs::symlink(common::real_git(), git_only.path.join("git")).expect("link git");
    let original = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs = vec![shim.path.clone()];
    dirs.extend(std::env::split_paths(&original));
    // SAFETY: every test of this binary forces this LazyLock before it starts a process.
    unsafe { std::env::set_var("PATH", std::env::join_paths(dirs).expect("join PATH")) };
    World { shim, git_only, lock: Mutex::new(()) }
});

fn world() -> &'static World {
    &WORLD
}

/// The lock, and a shim with nothing said and nothing logged.
fn begin() -> (&'static World, MutexGuard<'static, ()>) {
    let w = world();
    let guard = w.lock.lock().unwrap_or_else(|e| e.into_inner());
    for entry in std::fs::read_dir(&w.shim.path).expect("shim dir").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.contains('.') {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    (w, guard)
}

impl World {
    /// What a subcommand (`gh_list`, `glab_list`, `glab_view`, `glab_api`) prints, and how it ends.
    fn says(&self, key: &str, out: &str) -> &Self {
        std::fs::write(self.shim.path.join(format!("{key}.out")), out).expect("write out");
        self
    }

    fn fails(&self, key: &str, code: i32, stderr: &str) -> &Self {
        std::fs::write(self.shim.path.join(format!("{key}.exit")), code.to_string()).expect("write exit");
        std::fs::write(self.shim.path.join(format!("{key}.err")), format!("{stderr}\n")).expect("write err");
        self
    }

    fn hangs(&self, key: &str) -> &Self {
        std::fs::write(self.shim.path.join(format!("{key}.sleep")), "30").expect("write sleep");
        self
    }

    fn calls(&self) -> Vec<Call> {
        let text = std::fs::read_to_string(self.shim.path.join("calls.log")).unwrap_or_default();
        let mut calls: Vec<Call> = Vec::new();
        for line in text.lines() {
            if let Some(tool) = line.strip_prefix("CALL ") {
                calls.push(Call { tool: tool.to_string(), args: Vec::new(), env: String::new() });
            } else if let (Some(arg), Some(call)) = (line.strip_prefix("ARG "), calls.last_mut()) {
                call.args.push(arg.to_string());
            } else if let (Some(env), Some(call)) = (line.strip_prefix("ENV "), calls.last_mut()) {
                call.env = env.to_string();
            }
        }
        calls
    }
}

#[derive(Debug, PartialEq)]
struct Call {
    tool: String,
    args: Vec<String>,
    env: String,
}

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

/// Nothing a call does can change anything on a forge: no write subcommand anywhere in its arguments, and `api` is a plain GET.
fn assert_read_only(calls: &[Call]) {
    const WRITES: [&str; 8] = ["create", "merge", "approve", "comment", "edit", "close", "note", "update"];
    for call in calls {
        for arg in &call.args {
            assert!(!WRITES.contains(&arg.as_str()), "{} {:?} names a write subcommand", call.tool, call.args);
        }
        if call.args.first().map(String::as_str) == Some("api") {
            for arg in &call.args {
                assert!(!["-f", "-F", "--field", "--raw-field", "--form", "--input", "-X", "POST", "PATCH", "PUT", "DELETE"].contains(&arg.as_str()), "api call with {arg}: {:?}", call.args);
            }
            let method = call.args.iter().position(|a| a == "--method").map(|i| call.args[i + 1].as_str());
            assert_eq!(method, Some("GET"), "{:?}", call.args);
        }
        assert_eq!(call.env, "1 0", "no prompts: GH_PROMPT_DISABLED and GIT_TERMINAL_PROMPT in the child's environment");
    }
}

/// A repository on `branch` (an empty commit made) whose `origin` is `url`.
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

fn pr(extra: Value) -> String {
    let mut base = json!({
        "number": 12, "title": "Fix the thing", "url": "https://github.com/acme/widget/pull/12", "isDraft": false, "reviewDecision": "REVIEW_REQUIRED",
        "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN", "baseRefName": "main", "headRefOid": "cbd1ce6b46f144e27501f5c68d00dcade131d2a3",
        "isCrossRepository": false, "statusCheckRollup": [{ "__typename": "CheckRun", "status": "COMPLETED", "conclusion": "SUCCESS", "name": "check" }],
    });
    for (k, v) in extra.as_object().expect("an object") {
        base[k] = v.clone();
    }
    json!([base]).to_string()
}

fn mr(extra: Value) -> String {
    let mut base = json!({
        "iid": 565, "title": "Fix the thing", "web_url": "https://gitlab.com/acme/widget/-/merge_requests/565", "draft": false, "work_in_progress": false,
        "target_branch": "main", "sha": "0123456789abcdef0123456789abcdef01234567", "has_conflicts": false, "detailed_merge_status": "not_approved",
        "blocking_discussions_resolved": true, "head_pipeline": { "status": "success" },
    });
    for (k, v) in extra.as_object().expect("an object") {
        base[k] = v.clone();
    }
    json!([base]).to_string()
}

fn found(r: Result<Option<RequestInfo>, ForgeError>) -> RequestInfo {
    r.expect("no error").expect("a request")
}

// ---- GitHub ----------------------------------------------------------------------------------------------------------------------

#[test]
fn github_is_asked_for_the_open_request_of_the_branch_with_the_repo_and_the_branch_each_an_argument_of_their_own() {
    let (w, _g) = begin();
    w.says("gh_list", &pr(json!({})));
    let repo = repo_on("fix/retry-loop", Some("git@github.com:acme/widget.git"));
    let info = found(request_for_branch(&repo.path));
    let calls = w.calls();
    assert_eq!(
        calls,
        [Call {
            tool: "gh".into(),
            args: strings(&[
                "pr", "list", "-R", "acme/widget", "--head", "fix/retry-loop", "--state", "open", "--limit", "1", "--json",
                "number,title,url,isDraft,reviewDecision,mergeable,mergeStateStatus,baseRefName,headRefOid,isCrossRepository,statusCheckRollup",
            ]),
            env: "1 0".into(),
        }]
    );
    assert_read_only(&calls);
    assert_eq!((info.number, info.forge, info.host.as_str()), (12, Forge::Github, "github.com"));
    assert_eq!((info.title.as_str(), info.url.as_str(), info.target_branch.as_str()), ("Fix the thing", "https://github.com/acme/widget/pull/12", "main"));
    assert_eq!(info.head_sha.as_deref(), Some("cbd1ce6b46f144e27501f5c68d00dcade131d2a3"));
    assert_eq!(forge::summary(&info), "#12 in review");
}

#[test]
fn a_github_enterprise_origin_names_its_host_in_the_repo_argument() {
    let (w, _g) = begin();
    w.says("gh_list", &pr(json!({ "url": "https://github.corp.example/acme/widget/pull/12" })));
    let repo = repo_on("topic", Some("https://github.corp.example/acme/widget.git"));
    let info = found(request_for_branch(&repo.path));
    assert_eq!(w.calls()[0].args[3], "github.corp.example/acme/widget");
    assert_eq!(info.host, "github.corp.example");
    assert!(info.openable_url().is_some());
}

#[test]
fn a_branch_with_no_open_request_is_ok_none_after_one_call() {
    let (w, _g) = begin();
    w.says("gh_list", "[]");
    let repo = repo_on("topic", Some("https://github.com/acme/widget"));
    assert_eq!(request_for_branch(&repo.path), Ok(None));
    assert_eq!(w.calls().len(), 1);
}

#[test]
fn a_request_from_a_fork_with_the_same_branch_name_is_not_this_checkouts() {
    let (w, _g) = begin();
    w.says("gh_list", &pr(json!({ "isCrossRepository": true })));
    let repo = repo_on("main-ish", Some("https://github.com/acme/widget"));
    assert_eq!(request_for_branch(&repo.path), Ok(None));
}

fn github_state(extra: Value) -> RequestInfo {
    forge::parse_github(&pr(extra), "github.com").expect("parses").expect("a request")
}

#[test]
fn every_github_state_reads_as_the_words_and_colour_the_sidebar_knows() {
    let check = |status: &str, conclusion: &str| json!({ "__typename": "CheckRun", "status": status, "conclusion": conclusion });
    let context = |state: &str| json!({ "__typename": "StatusContext", "state": state });
    // (what the forge said, checks, review, conflicts, draft, the line, the colour word)
    let cases: Vec<(Value, Checks, Review, bool, bool, &str, &str)> = vec![
        (json!({}), Checks::Passing, Review::Pending, false, false, "#12 in review", "idle"),
        (json!({ "isDraft": true }), Checks::Passing, Review::Pending, false, true, "#12 draft", "idle"),
        (json!({ "mergeable": "CONFLICTING" }), Checks::Passing, Review::Pending, true, false, "#12 conflicts", "blocked"),
        (json!({ "mergeStateStatus": "DIRTY" }), Checks::Passing, Review::Pending, true, false, "#12 conflicts", "blocked"),
        (json!({ "statusCheckRollup": [check("COMPLETED", "FAILURE"), check("IN_PROGRESS", "")] }), Checks::Failing, Review::Pending, false, false, "#12 checks failing", "blocked"),
        (json!({ "statusCheckRollup": [context("ERROR")] }), Checks::Failing, Review::Pending, false, false, "#12 checks failing", "blocked"),
        (json!({ "statusCheckRollup": [check("COMPLETED", "TIMED_OUT")] }), Checks::Failing, Review::Pending, false, false, "#12 checks failing", "blocked"),
        (json!({ "reviewDecision": "CHANGES_REQUESTED" }), Checks::Passing, Review::ChangesRequested, false, false, "#12 changes requested", "blocked"),
        (json!({ "statusCheckRollup": [check("COMPLETED", "SUCCESS"), check("QUEUED", "")] }), Checks::Running, Review::Pending, false, false, "#12 checks running", "idle"),
        (json!({ "statusCheckRollup": [context("PENDING")] }), Checks::Running, Review::Pending, false, false, "#12 checks running", "idle"),
        (json!({ "reviewDecision": "APPROVED" }), Checks::Passing, Review::Approved, false, false, "#12 approved", "done"),
        (json!({ "reviewDecision": "APPROVED", "statusCheckRollup": [check("IN_PROGRESS", "")] }), Checks::Running, Review::Approved, false, false, "#12 checks running", "done"),
        (json!({ "reviewDecision": "APPROVED", "statusCheckRollup": [check("COMPLETED", "FAILURE")] }), Checks::Failing, Review::Approved, false, false, "#12 checks failing", "blocked"),
        (json!({ "statusCheckRollup": [] }), Checks::None, Review::Pending, false, false, "#12 in review", "idle"),
        (json!({ "statusCheckRollup": [check("COMPLETED", "CANCELLED"), check("COMPLETED", "SKIPPED")] }), Checks::Passing, Review::Pending, false, false, "#12 in review", "idle"),
        (json!({ "reviewDecision": "" }), Checks::Passing, Review::Unknown, false, false, "#12 in review", "idle"),
        (json!({ "isDraft": true, "mergeable": "CONFLICTING", "reviewDecision": "CHANGES_REQUESTED" }), Checks::Passing, Review::ChangesRequested, true, true, "#12 draft", "blocked"),
    ];
    for (extra, checks, review, conflicts, draft, line, colour) in cases {
        let info = github_state(extra.clone());
        assert_eq!((info.checks, info.review, info.conflicts, info.draft), (checks, review, conflicts, draft), "{extra}");
        assert_eq!((forge::summary(&info).as_str(), forge::status(&info)), (line, colour), "{extra}");
    }
}

#[test]
fn github_fields_that_are_missing_are_unknown_and_never_an_error() {
    let info = forge::parse_github(r#"[{"number": 3}]"#, "github.com").expect("parses").expect("a request");
    assert_eq!((info.checks, info.review, info.conflicts, info.draft), (Checks::Unknown, Review::Unknown, false, false));
    assert_eq!((info.title.as_str(), info.url.as_str(), info.target_branch.as_str(), info.head_sha.as_deref()), ("", "", "", None));
    assert_eq!(forge::summary(&info), "#3 in review");
    assert!(forge::parse_github("not json", "github.com").is_err());
    assert!(forge::parse_github(r#"[{"title": "x"}]"#, "github.com").is_err(), "a request with no number cannot be shown");
}

// ---- GitLab ----------------------------------------------------------------------------------------------------------------------

#[test]
fn gitlab_is_asked_for_the_list_and_then_for_the_approvals_of_the_one_it_found() {
    let (w, _g) = begin();
    w.says("glab_list", &mr(json!({}))).says("glab_api", r#"{"approved": false, "approvals_required": 1}"#);
    let repo = repo_on("fix/retry-loop", Some("git@gitlab.com:acme/widget.git"));
    let info = found(request_for_branch(&repo.path));
    let calls = w.calls();
    let tools: Vec<_> = calls.iter().map(|c| (c.tool.as_str(), c.args.clone())).collect();
    assert_eq!(
        tools,
        [
            ("glab", strings(&["mr", "list", "-R", "acme/widget", "--source-branch", "fix/retry-loop", "-F", "json"])),
            ("glab", strings(&["api", "--method", "GET", "projects/acme%2Fwidget/merge_requests/565/approvals"])),
        ]
    );
    assert_read_only(&calls);
    assert_eq!((info.number, info.forge, info.host.as_str(), info.review, info.checks), (565, Forge::Gitlab, "gitlab.com", Review::Pending, Checks::Passing));
    assert_eq!((info.title.as_str(), info.target_branch.as_str(), info.head_sha.as_deref()), ("Fix the thing", "main", Some("0123456789abcdef0123456789abcdef01234567")));
    assert_eq!(forge::summary(&info), "!565 in review");
}

#[test]
fn a_self_hosted_gitlab_is_named_by_url_and_by_hostname_with_a_nested_group_encoded_as_one_segment() {
    let (w, _g) = begin();
    w.says("glab_list", &mr(json!({ "web_url": "https://gitlab.corp.example/group/sub/widget/-/merge_requests/565" }))).says("glab_api", r#"{"approved": true}"#);
    let repo = repo_on("topic", Some("https://gitlab.corp.example/group/sub/widget.git"));
    let info = found(request_for_branch(&repo.path));
    let calls = w.calls();
    assert_eq!(calls[0].args[..4], strings(&["mr", "list", "-R", "https://gitlab.corp.example/group/sub/widget"])[..]);
    assert_eq!(calls[1].args, strings(&["api", "--hostname", "gitlab.corp.example", "--method", "GET", "projects/group%2Fsub%2Fwidget/merge_requests/565/approvals"]));
    assert_read_only(&calls);
    assert_eq!((info.host.as_str(), info.review), ("gitlab.corp.example", Review::Approved));
    assert_eq!((forge::summary(&info).as_str(), forge::status(&info)), ("!565 approved", "done"));
}

#[test]
fn a_list_without_the_pipeline_is_completed_from_the_merge_request_view() {
    let (w, _g) = begin();
    let one = |extra: Value| serde_json::from_str::<Value>(&mr(extra)).expect("json")[0].to_string();
    w.says("glab_list", &mr(json!({ "head_pipeline": null }))).says("glab_view", &one(json!({ "head_pipeline": { "status": "failed" } })));
    let repo = repo_on("topic", Some("https://gitlab.com/acme/widget"));
    let info = found(request_for_branch(&repo.path));
    let calls = w.calls();
    assert_eq!(calls.iter().map(|c| c.args[..2].join(" ")).collect::<Vec<_>>(), ["mr list", "mr view"], "failing checks decide the line: no approvals call");
    assert_eq!(calls[1].args, strings(&["mr", "view", "565", "-R", "acme/widget", "-F", "json"]));
    assert_read_only(&calls);
    assert_eq!((info.checks, forge::summary(&info).as_str(), forge::status(&info)), (Checks::Failing, "!565 checks failing", "blocked"));
}

#[test]
fn gitlab_with_nothing_listed_is_ok_none() {
    for out in ["[]", "", "No open merge requests available on acme/widget\n"] {
        let (w, _g) = begin();
        w.says("glab_list", out);
        let repo = repo_on("topic", Some("https://gitlab.com/acme/widget"));
        assert_eq!(request_for_branch(&repo.path), Ok(None), "{out:?}");
        assert_eq!(w.calls().len(), 1);
    }
}

fn gitlab_state(extra: Value, approvals: Option<Value>) -> RequestInfo {
    let list: Value = serde_json::from_str(&mr(extra)).expect("json");
    forge::gitlab_request(&list[0], None, approvals.as_ref(), "gitlab.com").expect("builds")
}

/// (what the forge said, the approvals, checks, review, conflicts, draft, the line, the colour word)
type GitlabCase = (Value, Option<Value>, Checks, Review, bool, bool, &'static str, &'static str);

#[test]
fn every_gitlab_state_reads_as_the_words_and_colour_the_sidebar_knows() {
    let approved = || Some(json!({ "approved": true }));
    let waiting = || Some(json!({ "approved": false }));
    let cases: Vec<GitlabCase> = vec![
        (json!({}), waiting(), Checks::Passing, Review::Pending, false, false, "!565 in review", "idle"),
        (json!({ "draft": true }), None, Checks::Passing, Review::Pending, false, true, "!565 draft", "idle"),
        (json!({ "work_in_progress": true }), None, Checks::Passing, Review::Pending, false, true, "!565 draft", "idle"),
        (json!({ "title": "Draft: not yet" }), None, Checks::Passing, Review::Pending, false, true, "!565 draft", "idle"),
        (json!({ "has_conflicts": true }), waiting(), Checks::Passing, Review::Pending, true, false, "!565 conflicts", "blocked"),
        (json!({ "head_pipeline": { "status": "failed" } }), waiting(), Checks::Failing, Review::Pending, false, false, "!565 checks failing", "blocked"),
        (json!({ "head_pipeline": null, "pipeline": { "status": "failed" } }), waiting(), Checks::Failing, Review::Pending, false, false, "!565 checks failing", "blocked"),
        (json!({ "detailed_merge_status": "requested_changes" }), None, Checks::Passing, Review::ChangesRequested, false, false, "!565 changes requested", "blocked"),
        (json!({ "head_pipeline": { "status": "running" } }), waiting(), Checks::Running, Review::Pending, false, false, "!565 checks running", "idle"),
        (json!({ "head_pipeline": { "status": "pending" } }), waiting(), Checks::Running, Review::Pending, false, false, "!565 checks running", "idle"),
        (json!({ "head_pipeline": null, "detailed_merge_status": "ci_still_running" }), None, Checks::Running, Review::Unknown, false, false, "!565 checks running", "idle"),
        (json!({}), approved(), Checks::Passing, Review::Approved, false, false, "!565 approved", "done"),
        (json!({ "head_pipeline": { "status": "canceled" } }), approved(), Checks::Unknown, Review::Approved, false, false, "!565 approved", "done"),
        (json!({ "head_pipeline": { "status": "running" } }), approved(), Checks::Running, Review::Approved, false, false, "!565 checks running", "done"),
        (json!({ "head_pipeline": null }), None, Checks::Unknown, Review::Pending, false, false, "!565 in review", "idle"),
    ];
    for (extra, approvals, checks, review, conflicts, draft, line, colour) in cases {
        let info = gitlab_state(extra.clone(), approvals);
        assert_eq!((info.checks, info.review, info.conflicts, info.draft), (checks, review, conflicts, draft), "{extra}");
        assert_eq!((forge::summary(&info).as_str(), forge::status(&info)), (line, colour), "{extra}");
    }
}

#[test]
fn a_gitlab_merge_request_with_fields_missing_is_unknown_in_those_and_never_a_failed_parse() {
    let (w, _g) = begin();
    w.says("glab_list", r#"[{"iid": 7}]"#);
    let repo = repo_on("topic", Some("https://gitlab.com/acme/widget"));
    let info = found(request_for_branch(&repo.path));
    assert_eq!((info.number, info.checks, info.review, info.conflicts, info.draft), (7, Checks::Unknown, Review::Unknown, false, false));
    assert_eq!((info.title.as_str(), info.url.as_str(), info.target_branch.as_str(), info.head_sha.as_deref()), ("", "", "", None));
    assert_eq!((forge::summary(&info).as_str(), forge::status(&info)), ("!7 in review", "idle"));
    assert_read_only(&w.calls());
    // The number can come from the address instead.
    let by_url: Value = serde_json::from_str(r#"{"web_url": "https://gitlab.com/acme/widget/-/merge_requests/99"}"#).unwrap();
    assert_eq!(forge::gitlab_request(&by_url, None, None, "gitlab.com").unwrap().number, 99);
    assert!(forge::gitlab_request(&json!({}), None, None, "gitlab.com").is_err(), "nothing to number it by");
    // Nothing nameable in the list at all is a failure to read, not a request.
    assert!(matches!(forge::first_gitlab_mr("{oops"), Err(ForgeError::Failed(_))));
}

#[test]
fn an_approvals_endpoint_that_fails_leaves_the_review_unknown_but_a_missing_login_still_stops_the_look() {
    let (w, _g) = begin();
    w.says("glab_list", &mr(json!({ "detailed_merge_status": "mergeable" }))).fails("glab_api", 1, "404 Not Found");
    let repo = repo_on("topic", Some("https://gitlab.com/acme/widget"));
    let info = found(request_for_branch(&repo.path));
    assert_eq!(info.review, Review::Unknown);
    w.fails("glab_api", 1, "glab: 401 Unauthorized");
    assert_eq!(request_for_branch(&repo.path), Err(ForgeError::NotLoggedIn(Forge::Gitlab)));
    assert_read_only(&w.calls());
}

// ---- where nothing is asked ------------------------------------------------------------------------------------------------------

#[test]
fn a_detached_head_an_unknown_host_no_origin_and_no_repository_all_say_none_without_calling_a_forge() {
    let (w, _g) = begin();
    let detached = repo_on("topic", Some("https://github.com/acme/widget"));
    git(&detached.path, &["checkout", "-q", "--detach"]);
    assert_eq!(request_for_branch(&detached.path), Ok(None));
    let elsewhere = repo_on("topic", Some("git@bitbucket.org:acme/widget.git"));
    assert_eq!(request_for_branch(&elsewhere.path), Ok(None));
    let lonely = repo_on("topic", None);
    assert_eq!(request_for_branch(&lonely.path), Ok(None));
    let plain = common::temp_dir();
    assert_eq!(request_for_branch(&plain.path), Ok(None));
    assert_eq!(w.calls(), []);
}

#[test]
fn a_branch_named_like_an_option_is_refused_before_anything_is_spawned() {
    let (w, _g) = begin();
    let repo = repo_on("topic", Some("https://github.com/acme/widget"));
    std::fs::write(repo.path.join(".git/HEAD"), "ref: refs/heads/-x\n").expect("point HEAD at -x");
    assert!(matches!(request_for_branch(&repo.path), Err(ForgeError::BadBranch(_))));
    let origin = parse_origin("https://github.com/acme/widget").unwrap();
    assert!(matches!(forge::lookup(&repo.path, &origin, "-x", forge::TIMEOUT), Err(ForgeError::BadBranch(_))));
    assert_eq!(w.calls(), [], "neither gh nor glab ran");
}

#[test]
fn branch_names_that_cannot_be_arguments_are_refused() {
    for bad in ["", "-x", "--head=evil", "a\nb", "a\u{7f}b", "a b", "a\tb", &"x".repeat(300)] {
        assert!(matches!(forge::validate_branch(bad), Err(ForgeError::BadBranch(_))), "{bad:?}");
    }
    for good in ["main", "fix/retry-loop", "feature/ö", "v1.2.3", "a-b_c", "x-"] {
        assert_eq!(forge::validate_branch(good), Ok(()), "{good:?}");
    }
}

// ---- failures --------------------------------------------------------------------------------------------------------------------

#[test]
fn a_cli_that_is_not_installed_is_its_own_error_for_each_forge() {
    let (w, _g) = begin();
    let github = repo_on("topic", Some("https://github.com/acme/widget"));
    let gitlab = repo_on("topic", Some("https://gitlab.com/acme/widget"));
    let normal = std::env::var_os("PATH").unwrap_or_default();
    // SAFETY: the guard serialises every test of this binary that starts a process.
    unsafe { std::env::set_var("PATH", &w.git_only.path) };
    let (a, b) = (request_for_branch(&github.path), request_for_branch(&gitlab.path));
    unsafe { std::env::set_var("PATH", normal) };
    assert_eq!(a, Err(ForgeError::MissingCli(Forge::Github)));
    assert_eq!(b, Err(ForgeError::MissingCli(Forge::Gitlab)));
    assert_eq!(a.unwrap_err().to_string(), "gh is not installed or not on PATH");
}

#[test]
fn a_cli_that_is_not_logged_in_is_its_own_error_in_the_words_the_clis_use() {
    let (w, _g) = begin();
    let github = repo_on("topic", Some("https://github.com/acme/widget"));
    let gitlab = repo_on("topic", Some("https://gitlab.com/acme/widget"));
    // gh 2.104.0 with no token and no stdin (read from a real run): exit 4.
    w.fails("gh_list", 4, "gh: To use GitHub CLI in automation, set the GH_TOKEN environment variable.");
    assert_eq!(request_for_branch(&github.path), Err(ForgeError::NotLoggedIn(Forge::Github)));
    w.fails("gh_list", 1, "To get started with GitHub CLI, please run:  gh auth login");
    assert_eq!(request_for_branch(&github.path), Err(ForgeError::NotLoggedIn(Forge::Github)));
    w.fails("gh_list", 1, "HTTP 401: Bad credentials (https://api.github.com/graphql)");
    assert_eq!(request_for_branch(&github.path), Err(ForgeError::NotLoggedIn(Forge::Github)));
    // glab: its wording is not read from a run.
    w.fails("glab_list", 1, "ERROR: Unauthorized. 401 Unauthorized. run `glab auth login`");
    assert_eq!(request_for_branch(&gitlab.path), Err(ForgeError::NotLoggedIn(Forge::Gitlab)));
}

#[test]
fn no_network_is_its_own_error_and_any_other_failure_keeps_the_clis_words() {
    let (w, _g) = begin();
    let github = repo_on("topic", Some("https://github.com/acme/widget"));
    // The message gh printed with a proxy that refuses connections (read from a real run).
    w.fails("gh_list", 1, r#"Post "https://api.github.com/graphql": proxyconnect tcp: dial tcp 127.0.0.1:9: connect: connection refused"#);
    assert_eq!(request_for_branch(&github.path), Err(ForgeError::Offline(Forge::Github)));
    w.fails("gh_list", 1, "error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com");
    assert_eq!(request_for_branch(&github.path), Err(ForgeError::Offline(Forge::Github)));
    w.fails("gh_list", 1, "GraphQL: Could not resolve to a Repository with the name 'acme/widget'. (repository)");
    match request_for_branch(&github.path) {
        Err(ForgeError::Failed(why)) => assert!(why.contains("Could not resolve to a Repository"), "{why}"),
        other => panic!("{other:?}"),
    }
    w.says("gh_list", "").fails("gh_list", 0, "");
    assert!(matches!(request_for_branch(&github.path), Err(ForgeError::Failed(_))), "nothing printed is not a list");
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

#[test]
fn a_run_that_takes_too_long_is_a_timeout_and_the_child_is_killed() {
    let (w, _g) = begin();
    w.hangs("gh_list");
    let repo = repo_on("topic", Some("https://github.com/acme/widget"));
    let started = Instant::now();
    let result = request_for_branch_within(&repo.path, Duration::from_millis(400));
    assert_eq!(result, Err(ForgeError::Timeout(Forge::Github)));
    assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    let pid: i32 = std::fs::read_to_string(w.shim.path.join("gh_list.pid")).expect("the child said who it is").trim().parse().expect("a pid");
    // Reaped by the library when it killed it: nothing is left to wait for.
    let until = Instant::now() + Duration::from_secs(5);
    while alive(pid) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!alive(pid), "the child {pid} still runs");
}

// ---- the pure parts --------------------------------------------------------------------------------------------------------------

fn info(forge: Forge) -> RequestInfo {
    RequestInfo {
        number: 565,
        forge,
        host: "gitlab.com".into(),
        title: String::new(),
        url: String::new(),
        draft: false,
        checks: Checks::Passing,
        review: Review::Pending,
        conflicts: false,
        target_branch: "main".into(),
        head_sha: None,
    }
}

#[test]
fn the_state_word_is_the_first_that_applies_in_the_order_draft_conflicts_failing_changes_running_approved() {
    let mut r = info(Forge::Gitlab);
    r.draft = true;
    r.conflicts = true;
    r.checks = Checks::Failing;
    r.review = Review::ChangesRequested;
    let mut words = Vec::new();
    for step in 0..6 {
        words.push(forge::summary(&r));
        match step {
            0 => r.draft = false,
            1 => r.conflicts = false,
            2 => r.checks = Checks::Running,
            3 => r.review = Review::Approved,
            _ => r.checks = Checks::Passing,
        }
    }
    assert_eq!(words, ["!565 draft", "!565 conflicts", "!565 checks failing", "!565 changes requested", "!565 checks running", "!565 approved"].map(String::from));
    // The mark is # on GitHub.
    assert_eq!(forge::summary(&info(Forge::Github)), "#565 in review");
}

#[test]
fn the_colour_word_is_blocked_for_failing_conflicts_and_changes_done_for_approved_and_idle_otherwise() {
    let mut r = info(Forge::Github);
    assert_eq!(forge::status(&r), "idle");
    r.checks = Checks::Running;
    assert_eq!(forge::status(&r), "idle");
    r.checks = Checks::Failing;
    assert_eq!(forge::status(&r), "blocked");
    r.checks = Checks::Passing;
    r.conflicts = true;
    assert_eq!(forge::status(&r), "blocked");
    r.conflicts = false;
    r.review = Review::ChangesRequested;
    assert_eq!(forge::status(&r), "blocked");
    r.review = Review::Approved;
    assert_eq!(forge::status(&r), "done");
    r.checks = Checks::Failing;
    assert_eq!(forge::status(&r), "blocked", "approved with failing checks is not done");
}

#[test]
fn only_an_https_address_on_the_origins_own_host_is_openable() {
    let ok = |url: &str| forge::safe_url(url, "github.com").is_some();
    assert!(ok("https://github.com/acme/widget/pull/12"));
    assert!(ok("HTTPS://GitHub.com/acme/widget/pull/12"));
    assert!(ok("https://github.com:443/acme/widget/pull/12"));
    assert!(ok("https://github.com"));
    for bad in [
        "http://github.com/acme/widget/pull/12",
        "https://github.com.evil.example/acme",
        "https://evil.example/github.com",
        "https://evil.example/?https://github.com/",
        "https://github.com@evil.example/acme",
        "https://evil.example@github.com/acme",
        "https://github.com:evil/acme",
        "https:///acme",
        "ftp://github.com/acme",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https://github.com/a b",
        "https://github.com/a\nb",
        "https://github.com\\@evil.example/",
        "",
        "https://",
    ] {
        assert!(!ok(bad), "{bad:?}");
    }
    assert!(forge::safe_url("https://gitlab.corp.example:8443/g/p/-/merge_requests/1", "gitlab.corp.example").is_some());
    let origin = parse_origin("https://gitlab.corp.example/group/widget").unwrap();
    assert_eq!(forge::host_of(&origin), "gitlab.corp.example");
    assert_eq!(forge::host_of(&parse_origin("git@gitlab.com:a/b.git").unwrap()), "gitlab.com");
    assert_eq!(forge::host_of(&parse_origin("git@github.com:a/b.git").unwrap()), "github.com");
}

#[test]
fn errors_name_their_forge_and_say_what_to_do() {
    assert_eq!(ForgeError::NotLoggedIn(Forge::Github).forge(), Some(Forge::Github));
    assert_eq!(ForgeError::Failed("x".into()).forge(), None);
    assert_eq!(ForgeError::NotLoggedIn(Forge::Gitlab).to_string(), "glab is not logged in (run `glab auth login`)");
}
