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
use rundr_explain::forge::{self, CheckStatus, Checks, ForgeError, RequestInfo, RequestState, Review, ReviewState, request_details, request_details_within, request_for_branch, request_for_branch_within};
use rundr_explain::model::Forge;
use serde_json::{Value, json};

const SCRIPT: &str = r#"#!/bin/sh
d=$(dirname "$0")
tool=$(basename "$0")
input=$(cat)
last=
for a in "$@"; do last=$a; done
{
  echo "CALL $tool"; for a in "$@"; do printf 'ARG %s\n' "$a"; done
  echo "ENV $GH_PROMPT_DISABLED $GIT_TERMINAL_PROMPT"
  echo "LOGIN ${GITLAB_HOST-unset}|${GITLAB_TOKEN-unset}|${GITLAB_ACCESS_TOKEN-unset}|${OAUTH_TOKEN-unset}"
  printf 'IN %s\n' "$input"
} >> "$d/calls.log"
case "$tool $1 $2" in
  "gh pr list") key=gh_list;;
  "gh pr view") key=gh_view;;
  "glab mr list") key=glab_list;;
  "glab mr view") key=glab_view;;
  "glab api "*)
    case "$last" in
      graphql) key=glab_graphql;;
      *pipelines/*/jobs?per_page=*) key=glab_jobs;;
      *) key=glab_api;;
    esac;;
  *) echo "unexpected: $tool $*" >&2; exit 99;;
esac
if [ -f "$d/$key.sleep" ]; then echo $$ > "$d/$key.pid"; exec sleep "$(cat "$d/$key.sleep")"; fi
if [ -f "$d/$key.bigfirst" ] && [ ! -f "$d/$key.seen" ]; then : > "$d/$key.seen"; head -c 9000000 /dev/zero | tr '\0' 'x'; exit 0; fi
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
    rundr_explain::forge::glab::forget_reads(None);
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
                calls.push(Call { tool: tool.to_string(), args: Vec::new(), env: String::new(), input: String::new(), login: String::new() });
            } else if let (Some(arg), Some(call)) = (line.strip_prefix("ARG "), calls.last_mut()) {
                call.args.push(arg.to_string());
            } else if let (Some(env), Some(call)) = (line.strip_prefix("ENV "), calls.last_mut()) {
                call.env = env.to_string();
            } else if let (Some(login), Some(call)) = (line.strip_prefix("LOGIN "), calls.last_mut()) {
                call.login = login.to_string();
            } else if let (Some(input), Some(call)) = (line.strip_prefix("IN "), calls.last_mut()) {
                call.input = input.to_string();
            }
        }
        calls
    }

    /// What `key`'s next run prints is too large to hold (more than the 8 MB cap), once; the runs after it print what `says` set.
    fn overflows_first(&self, key: &str) -> &Self {
        std::fs::write(self.shim.path.join(format!("{key}.bigfirst")), "").expect("write bigfirst");
        self
    }
}

#[derive(Debug, PartialEq)]
struct Call {
    tool: String,
    args: Vec<String>,
    env: String,
    /// What the child read on stdin.
    input: String,
    /// `GITLAB_HOST|GITLAB_TOKEN|GITLAB_ACCESS_TOKEN|OAUTH_TOKEN` as the child saw them (`unset` for a variable that was not there).
    login: String,
}

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

/// The only commands any call may be: a list or a view, or `api`. Nothing can create, edit, comment on, approve or merge.
const READS: [(&str, &str, &str); 4] = [("gh", "pr", "list"), ("gh", "pr", "view"), ("glab", "mr", "list"), ("glab", "mr", "view")];

/// Nothing a call does can change anything on a forge: only a list or a view, no write subcommand anywhere in its arguments, and `api` is a plain
/// GET, except `api graphql`, which is a POST of one query document (never a mutation or a subscription, read from the body that was sent).
fn assert_read_only(calls: &[Call]) {
    const WRITES: [&str; 8] = ["create", "merge", "approve", "comment", "edit", "close", "note", "update"];
    for call in calls {
        for arg in &call.args {
            assert!(!WRITES.contains(&arg.as_str()), "{} {:?} names a write subcommand", call.tool, call.args);
        }
        let first = call.args.first().map(String::as_str);
        let second = call.args.get(1).map(String::as_str).unwrap_or("");
        if first == Some("api") {
            let graphql = call.args.last().map(String::as_str) == Some("graphql");
            for arg in &call.args {
                let write = ["-f", "-F", "--field", "--raw-field", "--form", "-X", "PATCH", "PUT", "DELETE"].contains(&arg.as_str());
                assert!(!write, "api call with {arg}: {:?}", call.args);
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
        } else {
            assert!(READS.contains(&(call.tool.as_str(), first.unwrap_or(""), second)), "{} {:?} is not a list or a view", call.tool, call.args);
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
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].tool, "gh");
    assert_eq!(
        calls[0].args,
        strings(&[
            "pr", "list", "-R", "acme/widget", "--head", "fix/retry-loop", "--state", "open", "--limit", "1", "--json",
            "number,title,url,isDraft,reviewDecision,mergeable,mergeStateStatus,baseRefName,headRefOid,isCrossRepository,statusCheckRollup",
        ])
    );
    assert_eq!(calls[0].env, "1 0");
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
            ("glab", strings(&["mr", "list", "-R", "acme/widget", "--source-branch", "fix/retry-loop", "--per-page", "20", "--output", "json"])),
            ("glab", strings(&["api", "--hostname", "gitlab.com", "--method", "GET", "projects/acme%2Fwidget/merge_requests/565/approvals"])),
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
    assert_eq!(calls[1].args, strings(&["mr", "view", "--output", "json", "-R", "acme/widget", "--", "565"]));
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
    assert_eq!(request_for_branch(&repo.path), Err(ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.com".into())));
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
    // Any host not named GitHub or GitLab is asked about once (is `glab` signed in to it?): nothing is looked up.
    assert_eq!(w.calls().into_iter().map(|c| c.args).collect::<Vec<_>>(), [strings(&["auth", "status", "--hostname", "bitbucket.org"])]);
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
    assert_eq!(request_for_branch(&github.path), Err(ForgeError::NotLoggedIn(Forge::Github, "github.com".into())));
    w.fails("gh_list", 1, "To get started with GitHub CLI, please run:  gh auth login");
    assert_eq!(request_for_branch(&github.path), Err(ForgeError::NotLoggedIn(Forge::Github, "github.com".into())));
    w.fails("gh_list", 1, "HTTP 401: Bad credentials (https://api.github.com/graphql)");
    assert_eq!(request_for_branch(&github.path), Err(ForgeError::NotLoggedIn(Forge::Github, "github.com".into())));
    // glab: t3code's fixture of what it prints with no login for the host (`tests/fixtures/glab/stderr_not_authenticated.txt`).
    w.fails("glab_list", 1, "x gitlab.com has not been authenticated with glab. Run `glab auth login`");
    assert_eq!(request_for_branch(&gitlab.path), Err(ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.com".into())));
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
    assert_eq!(ForgeError::NotLoggedIn(Forge::Github, "github.com".into()).forge(), Some(Forge::Github));
    assert_eq!(ForgeError::Failed("x".into()).forge(), None);
    assert_eq!(ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.corp.example".into()).to_string(), "glab is not signed in to gitlab.corp.example (run `glab auth login --hostname gitlab.corp.example`)");
    assert_eq!(ForgeError::RateLimited(Forge::Gitlab).to_string(), "glab is rate limited: the forge will be asked again later");
}

// ---- a request's details -------------------------------------------------------------------------------------------------------

fn gh_pr(extra: Value) -> String {
    let mut base = json!({
        "number": 12, "state": "OPEN", "title": "Fix the thing", "body": "## Why\n\n- [x] done\n- [ ] more\n",
        "author": { "id": "x", "is_bot": false, "login": "weskor", "name": "Wes" },
        "isDraft": false, "baseRefName": "main", "headRefName": "fix/retry-loop", "headRefOid": "cbd1ce6b46f144e27501f5c68d00dcade131d2a3",
        "createdAt": "2026-11-03T12:33:19Z", "updatedAt": "2026-11-03T14:00:00Z",
        "latestReviews": [], "reviewRequests": [], "labels": [], "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN",
        "statusCheckRollup": [], "url": "https://github.com/acme/widget/pull/12",
    });
    for (k, v) in extra.as_object().expect("an object") {
        base[k] = v.clone();
    }
    base.to_string()
}

fn glab_mr(extra: Value) -> String {
    let mut base = json!({
        "iid": 565, "title": "Fix the thing", "description": "Body text", "state": "opened", "web_url": "https://gitlab.com/acme/widget/-/merge_requests/565",
        "author": { "username": "weskor", "name": "Wes" }, "source_branch": "fix/retry-loop", "target_branch": "main", "sha": "0123456789abcdef0123456789abcdef01234567",
        "draft": false, "has_conflicts": false, "detailed_merge_status": "mergeable", "created_at": "2026-11-03T12:33:19.123Z", "updated_at": "2026-11-04T01:00:00+01:00",
        "labels": ["bug"], "reviewers": [], "head_pipeline": { "id": 777, "status": "running", "web_url": "https://gitlab.com/acme/widget/-/pipelines/777" },
    });
    for (k, v) in extra.as_object().expect("an object") {
        base[k] = v.clone();
    }
    base.to_string()
}

fn graphql(node: Value) -> String {
    json!({ "data": { "project": { "mergeRequest": node } } }).to_string()
}

/// A GraphQL job: `(name, status, extra)`.
fn job(name: &str, status: &str, extra: Value) -> Value {
    let mut base = json!({ "name": name, "status": status, "allowFailure": false, "retried": false, "webPath": format!("/acme/widget/-/jobs/{name}"), "downstreamPipeline": null });
    for (k, v) in extra.as_object().expect("an object") {
        base[k] = v.clone();
    }
    base
}

fn stage(name: &str, status: &str, jobs: Vec<Value>) -> Value {
    json!({ "name": name, "status": status, "jobs": { "nodes": jobs, "pageInfo": { "hasNextPage": false } } })
}

fn pipeline(stages: Vec<Value>) -> Value {
    json!({ "id": "gid://gitlab/Ci::Pipeline/777", "status": "RUNNING", "path": "/acme/widget/-/pipelines/777", "stages": { "nodes": stages, "pageInfo": { "hasNextPage": false } } })
}

fn details(r: Result<forge::RequestDetails, ForgeError>) -> forge::RequestDetails {
    r.expect("no error")
}

/// Sets (or, for `None`, removes) environment variables for the test and puts them back (the guard of `begin()` is held: no other test starts
/// a process meanwhile).
struct Env(Vec<(&'static str, Option<std::ffi::OsString>)>);

impl Env {
    fn new(vars: &[(&'static str, Option<&str>)]) -> Env {
        let kept = vars.iter().map(|(k, v)| {
            let before = std::env::var_os(k);
            // SAFETY: see `World`: the tests of this binary that start a process hold the guard.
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

#[test]
fn github_details_are_one_pr_view_with_the_repo_and_the_number_as_arguments_of_their_own() {
    let (w, _g) = begin();
    w.says("gh_view", &gh_pr(json!({})));
    let repo = repo_on("fix/retry-loop", Some("git@github.com:acme/widget.git"));
    let d = details(request_details(&repo.path, 12));
    let calls = w.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].tool, "gh");
    assert_eq!(
        calls[0].args,
        strings(&[
            "pr", "view", "12", "-R", "acme/widget", "--json",
            "number,state,title,body,author,isDraft,baseRefName,headRefName,headRefOid,createdAt,updatedAt,latestReviews,reviewRequests,labels,mergeable,mergeStateStatus,statusCheckRollup,url",
        ])
    );
    assert_read_only(&calls);
    assert_eq!((d.number, d.forge, d.host.as_str(), d.state), (12, Forge::Github, "github.com", RequestState::Open));
    assert_eq!((d.title.as_str(), d.author.as_str(), d.description.as_str()), ("Fix the thing", "weskor", "## Why\n\n- [x] done\n- [ ] more\n"));
    assert_eq!((d.source_branch.as_str(), d.target_branch.as_str(), d.head_sha.as_deref()), ("fix/retry-loop", "main", Some("cbd1ce6b46f144e27501f5c68d00dcade131d2a3")));
    assert_eq!((d.created_at, d.updated_at), (Some(1_793_709_199), Some(1_793_714_400)));
    assert_eq!(d.openable_url(), Some("https://github.com/acme/widget/pull/12"));
    assert_eq!((d.draft, d.conflicts, d.mergeable, d.checks_more, d.description_cut), (false, false, Some(true), false, false));
    assert!(d.checks.is_empty() && d.reviewers.is_empty() && d.labels.is_empty());
    assert_eq!(d.counts().line(), "No checks");
}

#[test]
fn a_github_pr_in_every_state_reads_as_its_reviewers_labels_and_merge_state() {
    let (w, _g) = begin();
    let reviews = json!([
        { "author": { "login": "ana" }, "state": "APPROVED" },
        { "author": { "login": "bo" }, "state": "CHANGES_REQUESTED" },
        { "author": { "login": "cy" }, "state": "COMMENTED" },
        { "author": { "login": "di" }, "state": "DISMISSED" },
        { "author": { "login": "fay" }, "state": "PENDING" },
    ]);
    let asked = json!([{ "__typename": "User", "login": "ed" }, { "__typename": "Team", "name": "Platform", "slug": "platform" }, { "login": "ana" }]);
    let labels = json!([{ "name": "bug", "color": "d73a4a" }, { "name": "needs\nreview" }, { "color": "000000" }]);
    w.says("gh_view", &gh_pr(json!({ "isDraft": true, "state": "MERGED", "latestReviews": reviews, "reviewRequests": asked, "labels": labels, "mergeable": "CONFLICTING", "mergeStateStatus": "DIRTY" })));
    let repo = repo_on("topic", Some("https://github.com/acme/widget"));
    let d = details(request_details(&repo.path, 12));
    let said: Vec<(&str, ReviewState)> = d.reviewers.iter().map(|r| (r.login.as_str(), r.state)).collect();
    assert_eq!(
        said,
        [("bo", ReviewState::ChangesRequested), ("ana", ReviewState::Approved), ("cy", ReviewState::Commented), ("ed", ReviewState::Pending), ("Platform", ReviewState::Pending)],
        "changes requested first; a dismissed review and the viewer's own pending one say nothing; a requested reviewer who has approved stays approved"
    );
    assert_eq!(d.labels, ["bug", "needs review"], "a label with no name is dropped and a line break is not kept");
    assert_eq!((d.draft, d.state, d.conflicts, d.mergeable), (true, RequestState::Merged, true, Some(false)));
    // Each word has its own state.
    for (extra, state) in [(json!({ "state": "CLOSED" }), RequestState::Closed), (json!({ "state": "open" }), RequestState::Open), (json!({ "state": null }), RequestState::Open)] {
        w.says("gh_view", &gh_pr(extra.clone()));
        assert_eq!(details(request_details(&repo.path, 12)).state, state, "{extra}");
    }
    w.says("gh_view", &gh_pr(json!({ "mergeable": "UNKNOWN", "mergeStateStatus": "UNKNOWN" })));
    let unknown = details(request_details(&repo.path, 12));
    assert_eq!((unknown.conflicts, unknown.mergeable), (false, None));
    assert_read_only(&w.calls());
}

#[test]
fn github_checks_are_mapped_from_check_runs_and_commit_statuses_with_their_workflow_duration_and_address() {
    let (w, _g) = begin();
    let run = |name: &str, workflow: &str, status: &str, conclusion: &str| {
        json!({ "__typename": "CheckRun", "name": name, "workflowName": workflow, "status": status, "conclusion": conclusion, "detailsUrl": format!("https://github.com/acme/widget/actions/runs/1/job/{name}"),
                "startedAt": "2026-11-03T12:50:52Z", "completedAt": if status == "COMPLETED" { "2026-11-03T12:53:30Z" } else { "" } })
    };
    let context = |name: &str, state: &str, url: &str| json!({ "__typename": "StatusContext", "context": name, "state": state, "targetUrl": url });
    let rollup = json!([
        run("build", "ci", "COMPLETED", "SUCCESS"),
        run("lint", "ci", "COMPLETED", "FAILURE"),
        run("slow", "ci", "COMPLETED", "TIMED_OUT"),
        run("manual", "ci", "COMPLETED", "ACTION_REQUIRED"),
        run("deploy", "cd", "IN_PROGRESS", ""),
        run("e2e", "cd", "QUEUED", ""),
        run("wait", "cd", "WAITING", ""),
        run("docs", "", "COMPLETED", "NEUTRAL"),
        run("skipme", "", "COMPLETED", "SKIPPED"),
        run("old", "", "COMPLETED", "CANCELLED"),
        run("odd", "", "COMPLETED", ""),
        run("stale", "", "COMPLETED", "STALE"),
        context("circleci", "SUCCESS", "https://circleci.com/gh/acme/widget/1"),
        context("bad", "FAILURE", "javascript:alert(1)"),
        context("hook", "ERROR", "http://github.com/acme/widget"),
        context("queued", "EXPECTED", "https://github.com.evil.example/x"),
        context("busy", "PENDING", ""),
    ]);
    w.says("gh_view", &gh_pr(json!({ "statusCheckRollup": rollup })));
    let repo = repo_on("topic", Some("https://github.com/acme/widget"));
    let d = details(request_details(&repo.path, 12));
    let seen: Vec<(&str, CheckStatus, Option<&str>)> = d.checks.iter().map(|c| (c.name.as_str(), c.status, c.group.as_deref())).collect();
    assert_eq!(
        seen,
        [
            ("build", CheckStatus::Passing, Some("ci")),
            ("lint", CheckStatus::Failing, Some("ci")),
            ("slow", CheckStatus::Failing, Some("ci")),
            ("manual", CheckStatus::Failing, Some("ci")),
            ("deploy", CheckStatus::Running, Some("cd")),
            ("e2e", CheckStatus::Pending, Some("cd")),
            ("wait", CheckStatus::Pending, Some("cd")),
            ("docs", CheckStatus::Skipped, None),
            ("skipme", CheckStatus::Skipped, None),
            ("old", CheckStatus::Cancelled, None),
            ("odd", CheckStatus::Unknown, None),
            ("stale", CheckStatus::Unknown, None),
            ("circleci", CheckStatus::Passing, None),
            ("bad", CheckStatus::Failing, None),
            ("hook", CheckStatus::Failing, None),
            ("queued", CheckStatus::Pending, None),
            ("busy", CheckStatus::Running, None),
        ]
    );
    assert_eq!(d.checks[0].duration, Some(Duration::from_secs(158)));
    assert_eq!(d.checks[4].duration, None, "a check that has not finished has no duration");
    assert_eq!(d.checks[0].url.as_deref(), Some("https://github.com/acme/widget/actions/runs/1/job/build"));
    assert_eq!(d.checks[0].external_url, None);
    // An address on another host is kept apart; an address that is not https, a script and a lookalike host are not kept at all.
    let circle = &d.checks[12];
    assert_eq!((circle.url.as_deref(), circle.external_url.as_deref()), (None, Some("https://circleci.com/gh/acme/widget/1")));
    assert_eq!(circle.link(), Some("https://circleci.com/gh/acme/widget/1"));
    for bad in [&d.checks[13], &d.checks[14]] {
        assert_eq!((bad.url.as_deref(), bad.external_url.as_deref()), (None, None), "{}", bad.name);
    }
    assert_eq!(d.checks[15].external_url.as_deref(), Some("https://github.com.evil.example/x"), "https on another host is external, never the origin's own");
    assert_eq!(d.checks[15].url, None);
    assert_eq!(d.counts().line(), "2 passing \u{b7} 5 failing \u{b7} 2 running \u{b7} 3 pending \u{b7} 2 skipped \u{b7} 1 cancelled \u{b7} 2 unknown");
}

#[test]
fn github_details_with_fields_missing_are_empty_and_never_an_error_but_an_answer_that_is_not_a_pr_is() {
    let (w, _g) = begin();
    let repo = repo_on("topic", Some("https://github.com/acme/widget"));
    w.says("gh_view", "{}");
    let d = details(request_details(&repo.path, 41));
    assert_eq!((d.number, d.title.as_str(), d.author.as_str(), d.description.as_str(), d.url.as_str()), (41, "", "", "", ""), "the number asked for stands in");
    assert_eq!((d.draft, d.state, d.created_at, d.head_sha.as_deref(), d.mergeable, d.conflicts), (false, RequestState::Open, None, None, None, false));
    assert_eq!(d.openable_url(), None);
    w.says("gh_view", r#"{"body": null, "author": null, "labels": null, "statusCheckRollup": null, "latestReviews": [{"state": "APPROVED"}], "createdAt": "yesterday"}"#);
    let d = details(request_details(&repo.path, 41));
    assert_eq!((d.description.as_str(), d.author.as_str(), d.created_at), ("", "", None));
    assert!(d.reviewers.is_empty(), "a review with no author names nobody");
    for bad in ["not json", "[]", "", "42"] {
        w.says("gh_view", bad);
        assert!(matches!(request_details(&repo.path, 41), Err(ForgeError::Failed(_))), "{bad:?}");
    }
    assert_read_only(&w.calls());
}

#[test]
fn a_description_is_kept_to_200_kilobytes_at_a_character_boundary_and_has_no_control_characters() {
    let (w, _g) = begin();
    let repo = repo_on("topic", Some("https://github.com/acme/widget"));
    w.says("gh_view", &gh_pr(json!({ "body": "é".repeat(150_000) })));
    let d = details(request_details(&repo.path, 12));
    assert_eq!(d.description.len(), 200 * 1024, "whole characters up to the cap");
    assert!(d.description_cut && d.description.chars().all(|c| c == 'é'));
    // A longer text with an odd byte at the boundary is cut a byte earlier.
    w.says("gh_view", &gh_pr(json!({ "body": format!("a{}", "é".repeat(150_000)) })));
    let d = details(request_details(&repo.path, 12));
    assert_eq!(d.description.len(), 200 * 1024 - 1);
    assert!(d.description_cut);
    // Exactly the cap is not cut.
    w.says("gh_view", &gh_pr(json!({ "body": "a".repeat(200 * 1024) })));
    let d = details(request_details(&repo.path, 12));
    assert_eq!((d.description.len(), d.description_cut), (200 * 1024, false));
    // Control characters (a terminal escape, a NUL) are spaces; line breaks and tabs stay, and a carriage return goes.
    w.says("gh_view", &gh_pr(json!({ "body": "a\r\nb\t\u{1b}[31mc\u{0}d" })));
    assert_eq!(details(request_details(&repo.path, 12)).description, "a\nb\t [31mc d");
    // The same cap holds for a merge request.
    let glab = repo_on("topic", Some("https://gitlab.com/acme/widget"));
    w.says("glab_view", &glab_mr(json!({ "description": "x".repeat(300_000) }))).says("glab_graphql", &graphql(json!({})));
    let d = details(request_details(&glab.path, 565));
    assert_eq!((d.description.len(), d.description_cut), (200 * 1024, true));
}

// ---- GitLab details

#[test]
fn gitlab_details_are_the_view_and_one_graphql_query_for_approvals_reviewers_and_every_job() {
    let (w, _g) = begin();
    let _env = Env::new(&[("GITLAB_HOST", None), ("GITLAB_TOKEN", None), ("GITLAB_ACCESS_TOKEN", None), ("OAUTH_TOKEN", None)]);
    let node = json!({
        "approved": false,
        "approvedBy": { "nodes": [{ "username": "cy" }] },
        "reviewers": { "nodes": [
            { "username": "ana", "mergeRequestInteraction": { "reviewState": "REQUESTED_CHANGES", "approved": false } },
            { "username": "bo", "mergeRequestInteraction": { "reviewState": "UNREVIEWED", "approved": false } },
            { "username": "di", "mergeRequestInteraction": { "reviewState": "REVIEWED", "approved": false } },
            { "username": "ed", "mergeRequestInteraction": { "reviewState": "APPROVED", "approved": true } },
            { "username": "fay", "mergeRequestInteraction": null },
        ] },
        "headPipeline": pipeline(vec![
            stage("build", "SUCCESS", vec![job("compile", "SUCCESS", json!({ "duration": 83 })), job("compile", "FAILED", json!({ "retried": true, "webPath": "/acme/widget/-/jobs/0" }))]),
            stage("test", "FAILED", vec![
                job("unit", "FAILED", json!({ "duration": 12 })),
                job("flaky", "FAILED", json!({ "allowFailure": true })),
                job("slow", "RUNNING", json!({})),
            ]),
            stage("deploy", "MANUAL", vec![
                job("prod", "MANUAL", json!({})),
                job("trigger", "SUCCESS", json!({ "downstreamPipeline": { "status": "FAILED", "path": "/other/proj/-/pipelines/9" } })),
                job("odd", "SUCCESS", json!({ "webPath": "//evil.example/x" })),
            ]),
            stage("post", "PENDING", vec![]),
        ]),
    });
    w.says("glab_view", &glab_mr(json!({ "draft": true, "labels": ["bug", { "name": "backend" }], "reviewers": [{ "username": "ana" }] }))).says("glab_graphql", &graphql(node));
    let repo = repo_on("fix/retry-loop", Some("git@gitlab.com:acme/widget.git"));
    let d = details(request_details(&repo.path, 565));
    let calls = w.calls();
    assert_eq!(calls.len(), 2, "the view and one query: no approvals or jobs call");
    assert_eq!(calls[0].args, strings(&["mr", "view", "--output", "json", "-R", "acme/widget", "--", "565"]));
    assert_eq!(calls[1].args, strings(&["api", "--hostname", "gitlab.com", "--method", "POST", "--input", "-", "--header", "Content-Type: application/json", "graphql"]));
    let body: Value = serde_json::from_str(&calls[1].input).expect("the body");
    assert_eq!(body["variables"], json!({ "fullPath": "acme/widget", "iid": "565" }));
    assert!(body["query"].as_str().unwrap().starts_with("query("));
    assert_read_only(&calls);
    assert_eq!(calls[0].login, "gitlab.com|unset|unset|unset", "told which host it is for, and the environment held no login");
    assert_eq!((d.number, d.forge, d.host.as_str(), d.state, d.draft), (565, Forge::Gitlab, "gitlab.com", RequestState::Open, true));
    assert_eq!((d.title.as_str(), d.author.as_str(), d.description.as_str()), ("Fix the thing", "weskor", "Body text"));
    assert_eq!((d.source_branch.as_str(), d.target_branch.as_str()), ("fix/retry-loop", "main"));
    assert_eq!((d.created_at, d.updated_at), (Some(1_793_709_199), Some(1_793_750_400)), "a fraction and an offset are read");
    assert_eq!(d.labels, ["bug", "backend"]);
    assert_eq!((d.conflicts, d.mergeable, d.checks_more), (false, Some(true), false));
    let said: Vec<(&str, ReviewState)> = d.reviewers.iter().map(|r| (r.login.as_str(), r.state)).collect();
    assert_eq!(
        said,
        [("ana", ReviewState::ChangesRequested), ("ed", ReviewState::Approved), ("cy", ReviewState::Approved), ("di", ReviewState::Commented), ("bo", ReviewState::Pending), ("fay", ReviewState::Pending)]
    );
    let checks: Vec<(String, CheckStatus, Option<&str>, Option<u64>)> = d.checks.iter().map(|c| (c.name.clone(), c.status, c.url.as_deref(), c.duration.map(|t| t.as_secs()))).collect();
    let on = |path: &str| Some(Box::leak(format!("https://gitlab.com{path}").into_boxed_str()) as &str);
    assert_eq!(
        checks,
        [
            ("compile".into(), CheckStatus::Passing, on("/acme/widget/-/jobs/compile"), Some(83)),
            ("unit".into(), CheckStatus::Failing, on("/acme/widget/-/jobs/unit"), Some(12)),
            ("flaky".into(), CheckStatus::Skipped, on("/acme/widget/-/jobs/flaky"), None),
            ("slow".into(), CheckStatus::Running, on("/acme/widget/-/jobs/slow"), None),
            ("prod".into(), CheckStatus::Skipped, on("/acme/widget/-/jobs/prod"), None),
            ("trigger".into(), CheckStatus::Failing, on("/other/proj/-/pipelines/9"), None),
            ("odd".into(), CheckStatus::Passing, None, None),
            ("post".into(), CheckStatus::Pending, None, None),
        ],
        "a retried job is left out, a trigger job is its downstream pipeline, a stage with no jobs is one check, a path that is not on this host has no address"
    );
    let groups: Vec<&str> = d.checks.iter().map(|c| c.group.as_deref().unwrap_or("")).collect();
    assert_eq!(groups, ["build", "test", "test", "test", "deploy", "deploy", "deploy", "post"]);
    assert_eq!(d.counts().line(), "2 passing · 2 failing · 1 running · 1 pending · 2 skipped");
}

#[test]
fn where_the_query_is_refused_gitlab_is_asked_for_the_approvals_and_the_jobs_instead() {
    for refusal in ["fails", "errors", "null project"] {
        let (w, _g) = begin();
        w.says("glab_view", &glab_mr(json!({ "reviewers": [{ "username": "ana" }, { "username": "cy" }] })));
        match refusal {
            "fails" => drop(w.fails("glab_graphql", 1, "GraphQL: Field 'duration' doesn't exist on type 'CiJob'")),
            "errors" => drop(w.says("glab_graphql", r#"{"errors": [{"message": "Field 'duration' doesn't exist on type 'CiJob'"}], "data": null}"#)),
            _ => drop(w.says("glab_graphql", r#"{"data": {"project": null}}"#)),
        };
        let jobs = json!([
            { "name": "build", "stage": "build", "status": "success", "web_url": "https://gitlab.com/acme/widget/-/jobs/1", "duration": 83.4, "allow_failure": false },
            { "name": "unit", "stage": "test", "status": "failed", "web_url": "https://gitlab.com/acme/widget/-/jobs/2", "duration": 12.0, "allow_failure": false },
            { "name": "unit", "stage": "test", "status": "failed", "web_url": "https://gitlab.com/acme/widget/-/jobs/3", "retried": true },
            { "name": "lint", "stage": "test", "status": "failed", "allow_failure": true, "web_url": "https://elsewhere.example/job/4" },
            { "name": "wait", "stage": "deploy", "status": "waiting_for_resource" },
            { "name": "go", "stage": "deploy", "status": "canceled" },
            { "name": "x", "stage": "deploy", "status": "manual" },
            { "name": "y", "stage": "deploy", "status": "something new" },
        ]);
        w.says("glab_api", r#"{"approved": true, "approved_by": [{"user": {"username": "cy"}}, {"user": {"username": "zed"}}]}"#).says("glab_jobs", &jobs.to_string());
        let repo = repo_on("topic", Some("https://gitlab.com/acme/widget"));
        let d = details(request_details(&repo.path, 565));
        let calls = w.calls();
        let seen: Vec<&[String]> = calls.iter().map(|c| &c.args[..]).collect();
        assert_eq!(seen.len(), 4, "{refusal}: view, query, approvals, jobs");
        assert_eq!(calls[2].args, strings(&["api", "--hostname", "gitlab.com", "--method", "GET", "projects/acme%2Fwidget/merge_requests/565/approvals"]));
        assert_eq!(calls[3].args, strings(&["api", "--hostname", "gitlab.com", "--method", "GET", "projects/acme%2Fwidget/pipelines/777/jobs?per_page=100"]));
        assert_read_only(&calls);
        let said: Vec<(&str, ReviewState)> = d.reviewers.iter().map(|r| (r.login.as_str(), r.state)).collect();
        assert_eq!(said, [("cy", ReviewState::Approved), ("zed", ReviewState::Approved), ("ana", ReviewState::Pending)], "{refusal}");
        let checks: Vec<(&str, CheckStatus, Option<&str>)> = d.checks.iter().map(|c| (c.name.as_str(), c.status, c.group.as_deref())).collect();
        assert_eq!(
            checks,
            [
                ("build", CheckStatus::Passing, Some("build")),
                ("unit", CheckStatus::Failing, Some("test")),
                ("lint", CheckStatus::Skipped, Some("test")),
                ("wait", CheckStatus::Pending, Some("deploy")),
                ("go", CheckStatus::Cancelled, Some("deploy")),
                ("x", CheckStatus::Skipped, Some("deploy")),
                ("y", CheckStatus::Unknown, Some("deploy")),
            ],
            "{refusal}"
        );
        assert_eq!(d.checks[0].duration, Some(Duration::from_secs(83)));
        assert_eq!(d.checks[2].url, None);
        assert_eq!(d.checks[2].external_url.as_deref(), Some("https://elsewhere.example/job/4"));
        assert!(!d.checks_more);
    }
}

#[test]
fn a_page_of_jobs_too_large_to_hold_is_asked_again_smaller_and_a_full_page_says_there_are_more() {
    let (w, _g) = begin();
    w.says("glab_view", &glab_mr(json!({}))).fails("glab_graphql", 1, "GraphQL: not available");
    let jobs: Vec<Value> = (0..25).map(|n| json!({ "name": format!("j{n}"), "stage": "test", "status": "success" })).collect();
    w.says("glab_jobs", &Value::Array(jobs).to_string()).overflows_first("glab_jobs");
    let repo = repo_on("topic", Some("https://gitlab.com/acme/widget"));
    let d = details(request_details(&repo.path, 565));
    let pages: Vec<String> = w.calls().iter().filter(|c| c.args.last().is_some_and(|a| a.contains("/jobs?"))).map(|c| c.args.last().unwrap().rsplit('=').next().unwrap().to_owned()).collect();
    assert_eq!(pages, ["100", "25"], "the second ask is smaller");
    assert_eq!(d.checks.len(), 25);
    assert!(d.checks_more, "a full page may not be all of them");
    assert_read_only(&w.calls());
}

#[test]
fn with_no_jobs_to_list_the_pipeline_is_one_check_and_with_no_pipeline_there_are_none() {
    let (w, _g) = begin();
    let repo = repo_on("topic", Some("https://gitlab.com/acme/widget"));
    w.says("glab_view", &glab_mr(json!({}))).says("glab_graphql", &graphql(json!({ "headPipeline": { "id": "1", "status": "RUNNING", "stages": { "nodes": [], "pageInfo": { "hasNextPage": false } } } })));
    let d = details(request_details(&repo.path, 565));
    assert_eq!(d.checks.len(), 1);
    assert_eq!((d.checks[0].name.as_str(), d.checks[0].status, d.checks[0].group.as_deref()), ("Pipeline", CheckStatus::Running, None));
    assert_eq!(d.checks[0].url.as_deref(), Some("https://gitlab.com/acme/widget/-/pipelines/777"));
    w.says("glab_view", &glab_mr(json!({ "head_pipeline": null }))).says("glab_graphql", &graphql(json!({ "headPipeline": null })));
    assert!(details(request_details(&repo.path, 565)).checks.is_empty());
    // A stage with more jobs than were listed is one check of its own, and the list is said to be partial.
    let long = json!({ "name": "test", "status": "FAILED", "jobs": { "nodes": [job("a", "SUCCESS", json!({}))], "pageInfo": { "hasNextPage": true } } });
    w.says("glab_graphql", &graphql(json!({ "headPipeline": pipeline(vec![long]) })));
    let d = details(request_details(&repo.path, 565));
    assert_eq!(d.checks.iter().map(|c| (c.name.as_str(), c.status)).collect::<Vec<_>>(), [("test", CheckStatus::Failing)]);
    assert!(d.checks_more);
}

#[test]
fn a_gitlab_merge_request_with_fields_missing_is_empty_in_those_and_conflicts_and_state_are_read() {
    let (w, _g) = begin();
    let repo = repo_on("topic", Some("https://gitlab.com/acme/widget"));
    w.says("glab_view", r#"{"iid": 7}"#).says("glab_graphql", "{}");
    let d = details(request_details(&repo.path, 7));
    assert_eq!((d.number, d.title.as_str(), d.author.as_str(), d.description.as_str(), d.draft, d.mergeable), (7, "", "", "", false, None));
    assert!(d.checks.is_empty() && d.reviewers.is_empty() && d.labels.is_empty());
    w.says("glab_view", &glab_mr(json!({ "has_conflicts": true, "state": "merged", "detailed_merge_status": "mergeable", "author": null, "title": "Draft: not yet", "draft": null })));
    let d = details(request_details(&repo.path, 7));
    assert_eq!((d.conflicts, d.mergeable, d.state, d.author.as_str(), d.draft), (true, Some(false), RequestState::Merged, "", true), "a conflict wins over a stale mergeable; the title says draft");
    w.says("glab_view", &glab_mr(json!({ "detailed_merge_status": "conflict", "has_conflicts": null, "state": "closed" })));
    let d = details(request_details(&repo.path, 7));
    assert_eq!((d.conflicts, d.state), (true, RequestState::Closed));
    for bad in ["not json", "[]", ""] {
        w.says("glab_view", bad);
        assert!(matches!(request_details(&repo.path, 7), Err(ForgeError::Failed(_))), "{bad:?}");
    }
    assert_read_only(&w.calls());
}

#[test]
fn a_self_hosted_gitlab_is_named_to_glab_and_gets_no_login_from_the_environment() {
    let (w, _g) = begin();
    w.says("glab_view", &glab_mr(json!({ "web_url": "https://gitlab.corp.example/group/sub/widget/-/merge_requests/565" }))).says("glab_graphql", &graphql(json!({})));
    let corp = repo_on("topic", Some("https://gitlab.corp.example/group/sub/widget.git"));
    let public = repo_on("topic", Some("git@gitlab.com:acme/widget.git"));
    {
        let _env = Env::new(&[("GITLAB_HOST", None), ("GITLAB_TOKEN", Some("secret-1")), ("GITLAB_ACCESS_TOKEN", Some("secret-2")), ("OAUTH_TOKEN", Some("secret-3"))]);
        // gitlab.com is glab's default host, and the environment's login is for it.
        details(request_details(&public.path, 565));
        // Another host gets blank tokens: a token for one GitLab must not be sent to another.
        details(request_details(&corp.path, 565));
    }
    let calls = w.calls();
    let logins: Vec<&str> = calls.iter().map(|c| c.login.as_str()).collect();
    assert_eq!(logins, ["gitlab.com|secret-1|secret-2|secret-3"; 2].into_iter().chain(["gitlab.corp.example|||"; 2]).collect::<Vec<_>>());
    assert_eq!(calls[2].args, strings(&["mr", "view", "--output", "json", "-R", "https://gitlab.corp.example/group/sub/widget", "--", "565"]));
    assert_eq!(calls[3].args, strings(&["api", "--hostname", "gitlab.corp.example", "--method", "POST", "--input", "-", "--header", "Content-Type: application/json", "graphql"]));
    let body: Value = serde_json::from_str(&calls[3].input).unwrap();
    assert_eq!(body["variables"]["fullPath"], "group/sub/widget", "the project path goes in the query unencoded");
    assert_read_only(&calls);
}

#[test]
fn the_host_glab_is_set_to_use_is_its_default_and_keeps_the_environments_login() {
    let (w, _g) = begin();
    w.says("glab_view", &glab_mr(json!({}))).says("glab_graphql", &graphql(json!({})));
    let corp = repo_on("topic", Some("https://gitlab.corp.example/group/sub/widget.git"));
    let public = repo_on("topic", Some("git@gitlab.com:acme/widget.git"));
    {
        let _env = Env::new(&[("GITLAB_HOST", Some("https://GitLab.Corp.Example/")), ("GITLAB_TOKEN", Some("secret-1")), ("GITLAB_ACCESS_TOKEN", None), ("OAUTH_TOKEN", None)]);
        details(request_details(&corp.path, 565));
        details(request_details(&public.path, 565));
    }
    let logins: Vec<String> = w.calls().into_iter().map(|c| c.login).collect();
    assert_eq!(logins, ["gitlab.corp.example|secret-1|unset|unset"; 2].into_iter().chain(["gitlab.com|||"; 2]).map(String::from).collect::<Vec<_>>());
}

#[test]
fn every_gitlab_pipeline_word_is_a_check_status_in_either_case() {
    let (w, _g) = begin();
    let repo = repo_on("topic", Some("https://gitlab.com/acme/widget"));
    let words = [
        ("success", CheckStatus::Passing), ("passed", CheckStatus::Passing), ("success_with_warnings", CheckStatus::Passing), ("failed", CheckStatus::Failing),
        ("running", CheckStatus::Running), ("pending", CheckStatus::Pending), ("created", CheckStatus::Pending), ("preparing", CheckStatus::Pending),
        ("scheduled", CheckStatus::Pending), ("waiting_for_resource", CheckStatus::Pending), ("waiting_for_callback", CheckStatus::Pending),
        ("canceled", CheckStatus::Cancelled), ("canceling", CheckStatus::Cancelled), ("skipped", CheckStatus::Skipped), ("manual", CheckStatus::Skipped), ("", CheckStatus::Unknown),
    ];
    for upper in [false, true] {
        let jobs: Vec<Value> = words.iter().map(|(w, _)| json!({ "name": format!("job {w}"), "stage": "s", "status": if upper { w.to_uppercase() } else { w.to_string() } })).collect();
        w.says("glab_view", &glab_mr(json!({}))).fails("glab_graphql", 1, "unavailable").says("glab_jobs", &Value::Array(jobs).to_string());
        let d = details(request_details(&repo.path, 565));
        let seen: Vec<CheckStatus> = d.checks.iter().map(|c| c.status).collect();
        assert_eq!(seen, words.iter().map(|(_, s)| *s).collect::<Vec<_>>(), "upper case: {upper}");
    }
}

// ---- details: failures

#[test]
fn details_fail_in_the_error_kinds_the_lookup_has_and_a_missing_request_is_its_own() {
    let (w, _g) = begin();
    let github = repo_on("topic", Some("https://github.com/acme/widget"));
    let gitlab = repo_on("topic", Some("https://gitlab.com/acme/widget"));
    w.fails("gh_view", 1, "GraphQL: Could not resolve to a PullRequest with the number of 99. (repository.pullRequest)");
    assert_eq!(request_details(&github.path, 99), Err(ForgeError::NotFound(Forge::Github)));
    w.fails("gh_view", 1, "GraphQL: Could not resolve to a Repository with the name 'acme/widget'. (repository)");
    assert!(matches!(request_details(&github.path, 99), Err(ForgeError::Failed(_))), "a missing repository stays a plain failure");
    w.fails("gh_view", 4, "gh: To use GitHub CLI in automation, set the GH_TOKEN environment variable.");
    assert_eq!(request_details(&github.path, 12), Err(ForgeError::NotLoggedIn(Forge::Github, "github.com".into())));
    w.fails("gh_view", 1, "error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com");
    assert_eq!(request_details(&github.path, 12), Err(ForgeError::Offline(Forge::Github)));
    w.fails("glab_view", 1, "GET https://gitlab.com/api/v4/projects/acme%2Fwidget/merge_requests/99: 404 {message: 404 Not found}");
    assert_eq!(request_details(&gitlab.path, 99), Err(ForgeError::NotFound(Forge::Gitlab)));
    assert_eq!(request_details(&gitlab.path, 99).unwrap_err().to_string(), "glab could not find that request (or the account cannot see it)");
    w.fails("glab_view", 1, "oauth2: \"invalid_grant\" \"The provided authorization grant is invalid, expired, revoked\"");
    assert_eq!(request_details(&gitlab.path, 12), Err(ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.com".into())), "an expired OAuth login is a login problem");
    w.fails("glab_view", 0, "").says("glab_view", &glab_mr(json!({}))).fails("glab_graphql", 1, "glab: 401 Unauthorized");
    assert_eq!(request_details(&gitlab.path, 12), Err(ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.com".into())), "a login that goes away mid-look still stops it");
    w.fails("glab_graphql", 1, "dial tcp: lookup gitlab.com: no such host");
    assert_eq!(request_details(&gitlab.path, 12), Err(ForgeError::Offline(Forge::Gitlab)));
    assert_read_only(&w.calls());
}

#[test]
fn details_name_a_missing_cli_a_timeout_and_a_checkout_with_no_forge() {
    let (w, _g) = begin();
    let github = repo_on("topic", Some("https://github.com/acme/widget"));
    let gitlab = repo_on("topic", Some("https://gitlab.com/acme/widget"));
    let normal = std::env::var_os("PATH").unwrap_or_default();
    // SAFETY: the guard serialises every test of this binary that starts a process.
    unsafe { std::env::set_var("PATH", &w.git_only.path) };
    let (a, b) = (request_details(&github.path, 12), request_details(&gitlab.path, 12));
    unsafe { std::env::set_var("PATH", normal) };
    assert_eq!((a, b), (Err(ForgeError::MissingCli(Forge::Github)), Err(ForgeError::MissingCli(Forge::Gitlab))));
    w.hangs("gh_view");
    let started = Instant::now();
    assert_eq!(request_details_within(&github.path, 12, Duration::from_millis(400)), Err(ForgeError::Timeout(Forge::Github)));
    assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    let elsewhere = repo_on("topic", Some("git@bitbucket.org:acme/widget.git"));
    let before = w.calls().len();
    assert!(matches!(request_details(&elsewhere.path, 12), Err(ForgeError::Failed(why)) if why.contains("no GitHub or GitLab origin")));
    assert!(matches!(request_details(&common::temp_dir().path, 12), Err(ForgeError::Failed(_))));
    let asked: Vec<Vec<String>> = w.calls().into_iter().skip(before).map(|c| c.args).collect();
    assert_eq!(asked, [strings(&["auth", "status", "--hostname", "bitbucket.org"])], "only glab was asked whether it is signed in to the host, which is no forge lookup (the second checkout has no origin at all)");
}

// ---- details: the pure parts

#[test]
fn times_are_read_as_utc_seconds_in_the_forms_the_forges_print() {
    let at = |s: &str| forge::parse_time(s);
    assert_eq!(at("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(at("2026-11-03T12:33:19Z"), Some(1_793_709_199));
    assert_eq!(at("2026-11-03T12:33:19.123Z"), Some(1_793_709_199));
    assert_eq!(at("2026-11-03T13:33:19+01:00"), Some(1_793_709_199));
    assert_eq!(at("2026-11-03T07:33:19-0500"), Some(1_793_709_199));
    assert_eq!(at("2026-11-03 12:33:19 UTC"), Some(1_793_709_199));
    assert_eq!(at("2024-02-29T00:00:00Z"), Some(1_709_164_800), "a leap day");
    assert_eq!(at("1969-12-31T23:59:59Z"), Some(-1));
    for bad in ["", "yesterday", "2026-13-01T00:00:00Z", "2026-11-03", "2026-11-03T25:00:00Z", "2026-11-03T12:33:19+9", "2026-11-03T12:61:00Z"] {
        assert_eq!(at(bad), None, "{bad:?}");
    }
}

#[test]
fn an_https_host_needs_https_no_userinfo_and_no_whitespace_and_the_counts_read_as_a_line() {
    assert_eq!(forge::https_host("https://Example.com:8443/a?b#c"), Some("Example.com"));
    for bad in ["http://example.com", "https://", "https://user@example.com", "https://example.com/a b", "javascript:alert(1)", "file:///etc/passwd", "//example.com", "https://example.com:x/"] {
        assert_eq!(forge::https_host(bad), None, "{bad:?}");
    }
    let mut counts = forge::CheckCounts::default();
    assert_eq!((counts.line().as_str(), counts.total()), ("No checks", 0));
    counts.passing = 12;
    counts.failing = 1;
    counts.running = 2;
    assert_eq!(counts.line(), "12 passing \u{b7} 1 failing \u{b7} 2 running");
    counts.skipped = 3;
    counts.unknown = 1;
    assert_eq!((counts.line().as_str(), counts.total()), ("12 passing \u{b7} 1 failing \u{b7} 2 running \u{b7} 3 skipped \u{b7} 1 unknown", 19));
    let mut ranks = [CheckStatus::Passing, CheckStatus::Skipped, CheckStatus::Cancelled, CheckStatus::Unknown, CheckStatus::Pending, CheckStatus::Running, CheckStatus::Failing];
    ranks.sort_by_key(|s| s.rank());
    assert_eq!(ranks.map(CheckStatus::word), ["failing", "running", "pending", "unknown", "cancelled", "skipped", "passing"]);
}

#[test]
fn a_github_rollup_of_a_full_page_of_checks_says_there_may_be_more_and_a_shorter_one_does_not() {
    let (w, _g) = begin();
    let repo = repo_on("fix/retry-loop", Some("git@github.com:acme/widget.git"));
    let runs = |n: usize| -> Value { (0..n).map(|i| json!({ "__typename": "CheckRun", "name": format!("job {i}"), "status": "COMPLETED", "conclusion": "SUCCESS" })).collect::<Vec<_>>().into() };
    w.says("gh_view", &gh_pr(json!({ "statusCheckRollup": runs(99) })));
    let d = details(request_details(&repo.path, 12));
    assert_eq!((d.checks.len(), d.checks_more), (99, false), "one short of a page is the whole list");
    w.says("gh_view", &gh_pr(json!({ "statusCheckRollup": runs(100) })));
    let d = details(request_details(&repo.path, 12));
    assert_eq!((d.checks.len(), d.checks_more), (100, true), "a full page of 100 may not be all of them: gh gives no page marker");
}
