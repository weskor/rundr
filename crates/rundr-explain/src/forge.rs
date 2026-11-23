//! The open pull request (GitHub, `gh`) or merge request (GitLab, `glab`) a checkout's branch has, for the sidebar's request line.
//!
//! READ-ONLY. Every forge command here lists or shows; none creates, edits, comments on, approves or merges anything, and
//! `tests/forge.rs` fails if an argument vector names a write subcommand. Children go through [`run_tool`]: argument arrays (the
//! branch is always an argument of its own, never joined into another), the cleaned environment (no prompts), a timeout that kills
//! the child. A missing CLI, a CLI that is not logged in, no network and a timeout are different [`ForgeError`]s, so the caller can
//! stop asking when asking is pointless and say why once.
//!
//! The text shown is today's vocabulary ([`summary`], [`status`]): `!565 in review`, and the colour words `blocked`, `done`, `idle`.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::change::{Origin, parse_origin};
use crate::git::{GitError, GitErrorCode, RunOptions, run_git, run_tool};
use crate::model::Forge;

/// How long one `gh`, `glab` or `git` run may take before it is killed.
pub const TIMEOUT: Duration = Duration::from_secs(20);

// ---- the commands, in one place ------------------------------------------------------------------------------------------------
//
// VERIFIED against this machine's `gh` 2.104.0 (`gh pr list --help`, and a real run against weskor/nudge).
//
// NOT VERIFIED AGAINST A REAL `glab`: none is installed here. The flags below were checked against GitLab's published pages for the
// commands (docs.gitlab.com/cli/mr/list, /mr/view and /api): `mr list` has `-R/--repo` (OWNER/REPO, GROUP/NAMESPACE/REPO or a full URL),
// `-s/--source-branch` and `-F/--output text|json`, and lists open merge requests by default; `mr view` has `-R` and `-F json` (the same
// call the change loader already makes); `api` has `--hostname` and `-X/--method` (default GET), and a path may carry a URL-encoded
// project path (`projects/gitlab-com%2Fwww-gitlab-com/issues`). What those pages do not say, and a real run has to confirm: the JSON `mr list`
// prints for a project (whether `head_pipeline` is in it; the code asks `mr view` when it is not), what `glab` prints when nothing
// matches (an empty array is assumed; "No open merge requests" text is tolerated), and its exit codes and wording when not logged in.

/// The fields asked of `gh pr list --json`.
const GITHUB_FIELDS: &str = "number,title,url,isDraft,reviewDecision,mergeable,mergeStateStatus,baseRefName,headRefOid,isCrossRepository,statusCheckRollup";

fn github_list(origin: &Origin, branch: &str) -> Vec<String> {
    ["pr", "list", "-R", &origin.repo_arg, "--head", branch, "--state", "open", "--limit", "1", "--json", GITHUB_FIELDS].map(String::from).to_vec()
}

fn gitlab_list(origin: &Origin, branch: &str) -> Vec<String> {
    ["mr", "list", "-R", &origin.repo_arg, "--source-branch", branch, "-F", "json"].map(String::from).to_vec()
}

fn gitlab_view(origin: &Origin, iid: u64) -> Vec<String> {
    ["mr", "view", &iid.to_string(), "-R", &origin.repo_arg, "-F", "json"].map(String::from).to_vec()
}

fn gitlab_approvals(origin: &Origin, iid: u64) -> Vec<String> {
    let (host, path) = gitlab_place(origin);
    let mut args = vec!["api".to_string()];
    if host != "gitlab.com" {
        args.extend(["--hostname".to_string(), host]);
    }
    args.extend(["--method".to_string(), "GET".to_string(), format!("projects/{}/merge_requests/{iid}/approvals", encode_path(&path))]);
    args
}

/// The host and the project path of a GitLab origin (`group/sub/name`, or `https://host/group/name`).
fn gitlab_place(origin: &Origin) -> (String, String) {
    match origin.repo_arg.strip_prefix("https://").and_then(|rest| rest.split_once('/')) {
        Some((host, path)) => (host.to_string(), path.to_string()),
        None => ("gitlab.com".to_string(), origin.repo_arg.clone()),
    }
}

/// A project path as one path segment of the API's URL: `group/name` is `group%2Fname`.
fn encode_path(path: &str) -> String {
    path.replace('/', "%2F")
}

/// The host a forge's origin is on: `github.com`, `gitlab.com` or the self-hosted one `repo_arg` names.
pub fn host_of(origin: &Origin) -> String {
    match origin.forge {
        Forge::Gitlab => gitlab_place(origin).0,
        Forge::Github => match origin.repo_arg.matches('/').count() {
            2 => origin.repo_arg.split('/').next().unwrap_or("github.com").to_string(),
            _ => "github.com".to_string(),
        },
    }
}

/// The program that talks to `forge`.
pub fn cli(forge: Forge) -> &'static str {
    match forge {
        Forge::Github => "gh",
        Forge::Gitlab => "glab",
    }
}

// ---- the answer ------------------------------------------------------------------------------------------------------------------

/// Whether the request's checks (GitHub's status checks, GitLab's pipeline) pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checks {
    Passing,
    Failing,
    Running,
    /// The request has no checks at all.
    None,
    /// The forge did not say.
    Unknown,
}

/// What reviewers have said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Review {
    Approved,
    ChangesRequested,
    /// A review is wanted and has not come.
    Pending,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestInfo {
    pub number: u64,
    pub forge: Forge,
    /// The host the origin is on (`github.com`): the only host [`RequestInfo::openable_url`] lets through.
    pub host: String,
    pub title: String,
    pub url: String,
    pub draft: bool,
    pub checks: Checks,
    pub review: Review,
    pub conflicts: bool,
    pub target_branch: String,
    pub head_sha: Option<String>,
}

impl RequestInfo {
    /// The URL to open in a browser: `https://` on the origin's own host, else none (an answer from a forge, or a stub, must not be
    /// able to send the browser elsewhere).
    pub fn openable_url(&self) -> Option<&str> {
        safe_url(&self.url, &self.host)
    }
}

/// `url` when it is `https://` and its host (port and case aside) is `host`; no userinfo, no whitespace, no control character.
pub fn safe_url<'a>(url: &'a str, host: &str) -> Option<&'a str> {
    let scheme = url.get(..8).filter(|s| s.eq_ignore_ascii_case("https://"))?;
    let rest = &url[scheme.len()..];
    if url.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let name = match authority.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => name,
        Some(_) => return None,
        None => authority,
    };
    (!name.is_empty() && !name.contains('@') && name.eq_ignore_ascii_case(host)).then_some(url)
}

/// The words after the number, in the order that decides: draft, conflicts, checks failing, changes requested, checks running, approved,
/// else in review.
fn word(r: &RequestInfo) -> &'static str {
    if r.draft {
        "draft"
    } else if r.conflicts {
        "conflicts"
    } else if r.checks == Checks::Failing {
        "checks failing"
    } else if r.review == Review::ChangesRequested {
        "changes requested"
    } else if r.checks == Checks::Running {
        "checks running"
    } else if r.review == Review::Approved {
        "approved"
    } else {
        "in review"
    }
}

/// How the request is written: `!565` on GitLab, `#12` on GitHub.
pub fn reference(r: &RequestInfo) -> String {
    format!("{}{}", if r.forge == Forge::Gitlab { '!' } else { '#' }, r.number)
}

/// The sidebar's line: `!565 in review` on GitLab, `#12 in review` on GitHub.
pub fn summary(r: &RequestInfo) -> String {
    format!("{} {}", reference(r), word(r))
}

/// The colour word the sidebar reads: `blocked` (failing checks, conflicts, changes requested), `done` (approved, checks not failing),
/// else `idle`.
pub fn status(r: &RequestInfo) -> &'static str {
    if r.checks == Checks::Failing || r.conflicts || r.review == Review::ChangesRequested {
        "blocked"
    } else if r.review == Review::Approved {
        "done"
    } else {
        "idle"
    }
}

// ---- errors ----------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForgeError {
    /// `gh` or `glab` is not installed (not on PATH).
    MissingCli(Forge),
    /// It is installed and has no usable login.
    NotLoggedIn(Forge),
    /// The forge could not be reached.
    Offline(Forge),
    /// The forge did not answer in time; the child was killed.
    Timeout(Forge),
    /// The branch name was refused before anything ran.
    BadBranch(String),
    /// Anything else: git failed, the CLI failed in another way, its answer was not what it should be.
    Failed(String),
}

impl ForgeError {
    /// The forge a CLI error is about.
    pub fn forge(&self) -> Option<Forge> {
        match self {
            ForgeError::MissingCli(f) | ForgeError::NotLoggedIn(f) | ForgeError::Offline(f) | ForgeError::Timeout(f) => Some(*f),
            ForgeError::BadBranch(_) | ForgeError::Failed(_) => None,
        }
    }
}

impl std::fmt::Display for ForgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ForgeError::MissingCli(forge) => write!(f, "{} is not installed or not on PATH", cli(*forge)),
            ForgeError::NotLoggedIn(forge) => write!(f, "{} is not logged in (run `{} auth login`)", cli(*forge), cli(*forge)),
            ForgeError::Offline(forge) => write!(f, "{} could not reach the forge", cli(*forge)),
            ForgeError::Timeout(forge) => write!(f, "{} did not answer in time", cli(*forge)),
            ForgeError::BadBranch(why) | ForgeError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ForgeError {}

fn failed(err: GitError) -> ForgeError {
    ForgeError::Failed(err.message)
}

/// What the CLI's own words say. `gh` exits 4 when it needs a login ("To use GitHub CLI in automation, set the GH_TOKEN environment
/// variable", read here); an HTTP 401 is a login that was refused. The `glab` wordings are the ones its docs and issues show, not read
/// from a run.
fn logged_out(text: &str) -> bool {
    ["auth login", "gh_token", "gitlab_token", "http 401", "401 unauthorized", "bad credentials", "not logged in", "no token", "unauthorized"].iter().any(|m| text.contains(m))
}

fn offline(text: &str) -> bool {
    [
        "dial tcp",
        "no such host",
        "connection refused",
        "network is unreachable",
        "no route to host",
        "i/o timeout",
        "check your internet connection",
        "could not resolve host",
        "temporary failure in name resolution",
        "tls handshake",
        "proxyconnect",
        "connection reset",
    ]
    .iter()
    .any(|m| text.contains(m))
}

/// A failed forge run as the error it means.
fn classify(forge: Forge, err: GitError) -> ForgeError {
    match err.code {
        GitErrorCode::NotFound => ForgeError::MissingCli(forge),
        GitErrorCode::Timeout => ForgeError::Timeout(forge),
        GitErrorCode::Exit(code) => {
            let text = format!("{} {}", err.stderr, err.message).to_lowercase();
            if (forge == Forge::Github && code == 4) || logged_out(&text) {
                ForgeError::NotLoggedIn(forge)
            } else if offline(&text) {
                ForgeError::Offline(forge)
            } else {
                ForgeError::Failed(err.message)
            }
        }
        _ => ForgeError::Failed(err.message),
    }
}

fn tool(forge: Forge, root: &Path, args: &[String], timeout: Duration) -> Result<String, ForgeError> {
    run_tool(cli(forge), args, RunOptions::new(root).timeout(timeout)).map(|out| out.text()).map_err(|err| classify(forge, err))
}

// ---- the branch and the origin ---------------------------------------------------------------------------------------------------

/// A branch name fit to be an argument: not empty, not starting with `-` (an option to `gh`, `glab`), no whitespace or control character.
pub fn validate_branch(branch: &str) -> Result<(), ForgeError> {
    let bad = |why: &str| Err(ForgeError::BadBranch(format!("branch {branch:?} {why}")));
    if branch.is_empty() {
        return Err(ForgeError::BadBranch("the branch name is empty".to_string()));
    }
    if branch.starts_with('-') {
        return bad("starts with \"-\"");
    }
    if branch.chars().any(|c| c.is_control()) {
        return bad("has a control character");
    }
    if branch.chars().any(char::is_whitespace) {
        return bad("has whitespace");
    }
    if branch.len() > 255 {
        return bad("is too long");
    }
    Ok(())
}

fn git(root: &Path, args: &[&str], timeout: Duration) -> Result<String, GitError> {
    run_git(args, RunOptions::new(root).timeout(timeout)).map(|out| out.text())
}

/// The branch HEAD is on; none for a detached head or a folder that is not a repository.
fn current_branch(root: &Path, timeout: Duration) -> Result<Option<String>, ForgeError> {
    match git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"], timeout) {
        Ok(text) => Ok(Some(text.trim_end_matches('\n').to_string()).filter(|b| !b.is_empty())),
        Err(err) if matches!(err.code, GitErrorCode::Exit(_)) => Ok(None),
        Err(err) if err.code == GitErrorCode::NotFound => Err(ForgeError::Failed("git is not installed or not on PATH".to_string())),
        Err(err) => Err(failed(err)),
    }
}

/// The recognised forge origin of the checkout; none for no `origin` or a host that is neither GitHub nor GitLab.
fn origin_of(root: &Path, timeout: Duration) -> Result<Option<Origin>, ForgeError> {
    match git(root, &["remote", "get-url", "origin"], timeout) {
        Ok(text) => Ok(parse_origin(text.trim())),
        Err(err) if matches!(err.code, GitErrorCode::Exit(_)) => Ok(None),
        Err(err) => Err(failed(err)),
    }
}

/// The open request whose source branch is the checkout's branch, if there is one. `Ok(None)`: a detached head, no recognised origin, or no
/// open request. See [`request_for_branch_within`].
pub fn request_for_branch(root: &Path) -> Result<Option<RequestInfo>, ForgeError> {
    request_for_branch_within(root, TIMEOUT)
}

/// [`request_for_branch`] with the time one child may take (tests shorten it).
pub fn request_for_branch_within(root: &Path, timeout: Duration) -> Result<Option<RequestInfo>, ForgeError> {
    let Some(branch) = current_branch(root, timeout)? else { return Ok(None) };
    validate_branch(&branch)?;
    let Some(origin) = origin_of(root, timeout)? else { return Ok(None) };
    lookup(root, &origin, &branch, timeout)
}

/// Asks `origin`'s forge for the open request from `branch`. The branch is checked before anything runs.
pub fn lookup(root: &Path, origin: &Origin, branch: &str, timeout: Duration) -> Result<Option<RequestInfo>, ForgeError> {
    validate_branch(branch)?;
    match origin.forge {
        Forge::Github => {
            let text = tool(Forge::Github, root, &github_list(origin, branch), timeout)?;
            parse_github(&text, &host_of(origin))
        }
        Forge::Gitlab => gitlab(root, origin, branch, timeout),
    }
}

// ---- GitHub ----------------------------------------------------------------------------------------------------------------------

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool) == Some(true)
}

/// GitHub's rollup of a request's checks: any failure is failing (even with others running), else anything not finished is running, else
/// passing. A check run that was cancelled or skipped is neither: it neither fails nor holds the request up.
fn github_checks(rollup: Option<&Value>) -> Checks {
    let Some(items) = rollup.and_then(Value::as_array) else { return Checks::Unknown };
    if items.is_empty() {
        return Checks::None;
    }
    let (mut running, mut failing) = (false, false);
    for item in items {
        let upper = |key: &str| text(item, key).unwrap_or("").to_ascii_uppercase();
        if item.get("__typename").and_then(Value::as_str) == Some("StatusContext") || item.get("state").is_some() {
            // A commit status: SUCCESS, FAILURE, ERROR, PENDING, EXPECTED.
            match upper("state").as_str() {
                "FAILURE" | "ERROR" => failing = true,
                "PENDING" | "EXPECTED" => running = true,
                _ => {}
            }
        } else if upper("status") != "COMPLETED" {
            // A check run that has not finished: QUEUED, IN_PROGRESS, WAITING, PENDING, REQUESTED.
            running = true;
        } else if matches!(upper("conclusion").as_str(), "FAILURE" | "TIMED_OUT" | "STARTUP_FAILURE" | "ACTION_REQUIRED") {
            failing = true;
        }
    }
    if failing {
        Checks::Failing
    } else if running {
        Checks::Running
    } else {
        Checks::Passing
    }
}

/// The request out of `gh pr list --json …`'s text: none for an empty list, and for a request from a fork (the branch name is the
/// same by chance there, and it is not this checkout's).
pub fn parse_github(list: &str, host: &str) -> Result<Option<RequestInfo>, ForgeError> {
    let value: Value = serde_json::from_str(list).map_err(|_| ForgeError::Failed("gh did not print JSON for the pull request list".to_string()))?;
    let Some(pr) = value.as_array().and_then(|a| a.first()) else { return Ok(None) };
    if flag(pr, "isCrossRepository") {
        return Ok(None);
    }
    let number = pr.get("number").and_then(Value::as_u64).ok_or_else(|| ForgeError::Failed("gh gave a pull request with no number".to_string()))?;
    let review = match text(pr, "reviewDecision").unwrap_or("").to_ascii_uppercase().as_str() {
        "APPROVED" => Review::Approved,
        "CHANGES_REQUESTED" => Review::ChangesRequested,
        "REVIEW_REQUIRED" => Review::Pending,
        _ => Review::Unknown,
    };
    let conflicts = text(pr, "mergeable").is_some_and(|m| m.eq_ignore_ascii_case("CONFLICTING")) || text(pr, "mergeStateStatus").is_some_and(|m| m.eq_ignore_ascii_case("DIRTY"));
    Ok(Some(RequestInfo {
        number,
        forge: Forge::Github,
        host: host.to_string(),
        title: text(pr, "title").unwrap_or("").to_string(),
        url: text(pr, "url").unwrap_or("").to_string(),
        draft: flag(pr, "isDraft"),
        checks: github_checks(pr.get("statusCheckRollup")),
        review,
        conflicts,
        target_branch: text(pr, "baseRefName").unwrap_or("").to_string(),
        head_sha: text(pr, "headRefOid").filter(|s| !s.is_empty()).map(str::to_string),
    }))
}

// ---- GitLab ----------------------------------------------------------------------------------------------------------------------

/// The first merge request of `glab mr list -F json`'s text; none for nothing listed.
pub fn first_gitlab_mr(list: &str) -> Result<Option<Value>, ForgeError> {
    let trimmed = list.trim();
    if trimmed.is_empty() || trimmed.to_ascii_lowercase().starts_with("no open merge requests") {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(trimmed).map_err(|_| ForgeError::Failed("glab did not print JSON for the merge request list".to_string()))?;
    Ok(value.as_array().and_then(|a| a.first()).cloned())
}

/// The merge request's number: `iid`, else the one its `web_url` ends in (`…/-/merge_requests/565`).
fn gitlab_number(mr: &Value) -> Option<u64> {
    mr.get("iid").and_then(Value::as_u64).or_else(|| {
        let url = text(mr, "web_url")?;
        url.split('?').next()?.rsplit_once("/merge_requests/")?.1.trim_end_matches('/').parse().ok()
    })
}

/// The pipeline's own status word, from `head_pipeline` or `pipeline`.
fn pipeline_status(mr: &Value) -> Option<&str> {
    ["head_pipeline", "pipeline"].iter().find_map(|k| mr.get(*k).and_then(|p| text(p, "status"))).filter(|s| !s.is_empty())
}

fn has_pipeline_key(mr: &Value) -> bool {
    mr.get("head_pipeline").is_some() || mr.get("pipeline").is_some()
}

/// GitLab's pipeline statuses as checks. `canceled`, `skipped` and `manual` say nothing about whether the work is sound.
fn gitlab_checks(status: Option<&str>, detailed: Option<&str>, listed_without_any: bool) -> Checks {
    match status.map(str::to_ascii_lowercase).as_deref() {
        Some("success" | "passed" | "success_with_warnings") => Checks::Passing,
        Some("failed") => Checks::Failing,
        Some("running" | "pending" | "created" | "waiting_for_resource" | "preparing" | "scheduled" | "waiting_for_callback") => Checks::Running,
        Some(_) => Checks::Unknown,
        None if detailed == Some("ci_still_running") => Checks::Running,
        None if listed_without_any => Checks::None,
        None => Checks::Unknown,
    }
}

/// GitLab counts a title that starts with `Draft:`, `[Draft]` or `(Draft)` as a draft, and so does this.
fn gitlab_draft(title: &str, draft: Option<&Value>, wip: Option<&Value>) -> bool {
    let title = title.trim_start().to_ascii_lowercase();
    let on = |v: Option<&Value>| v.and_then(Value::as_bool) == Some(true);
    on(draft) || on(wip) || ["draft:", "[draft]", "(draft)"].iter().any(|p| title.starts_with(p))
}

/// The request from a merge request's JSON. `detail` is `glab mr view`'s (the list may leave the pipeline out) and `approvals` the approvals
/// endpoint's. Every field may be missing and gives "unknown" (or false); only a request with no number at all cannot be shown.
pub fn gitlab_request(mr: &Value, detail: Option<&Value>, approvals: Option<&Value>, host: &str) -> Result<RequestInfo, ForgeError> {
    // The detail's fields win over the list's where it has them (a null counts as missing).
    let pick = |key: &str| detail.and_then(|d| d.get(key)).filter(|v| !v.is_null()).or_else(|| mr.get(key).filter(|v| !v.is_null()));
    let number = gitlab_number(mr).or_else(|| detail.and_then(gitlab_number)).ok_or_else(|| ForgeError::Failed("glab gave a merge request with no number".to_string()))?;
    let detailed = pick("detailed_merge_status").and_then(Value::as_str).map(str::to_ascii_lowercase);
    let pipeline = ["head_pipeline", "pipeline"].iter().find_map(|k| pick(k).and_then(|p| text(p, "status"))).filter(|s| !s.is_empty());
    // A detail that names a pipeline key and holds no status says the request has no pipeline.
    let none_at_all = pipeline.is_none() && detail.is_some_and(has_pipeline_key);
    let checks = gitlab_checks(pipeline, detailed.as_deref(), none_at_all);
    let review = if detailed.as_deref() == Some("requested_changes") {
        Review::ChangesRequested
    } else {
        match approvals.and_then(|a| a.get("approved")).and_then(Value::as_bool) {
            Some(true) => Review::Approved,
            Some(false) => Review::Pending,
            None if detailed.as_deref() == Some("not_approved") => Review::Pending,
            None => Review::Unknown,
        }
    };
    Ok(RequestInfo {
        number,
        forge: Forge::Gitlab,
        host: host.to_string(),
        title: pick("title").and_then(Value::as_str).unwrap_or("").to_string(),
        url: pick("web_url").and_then(Value::as_str).unwrap_or("").to_string(),
        draft: gitlab_draft(pick("title").and_then(Value::as_str).unwrap_or(""), pick("draft"), pick("work_in_progress")),
        checks,
        review,
        conflicts: pick("has_conflicts").and_then(Value::as_bool) == Some(true),
        target_branch: pick("target_branch").and_then(Value::as_str).unwrap_or("").to_string(),
        head_sha: pick("sha").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
    })
}

/// A follow-up the answer can do without: a failure of the request itself (a 404 for an approvals endpoint the plan lacks) leaves it out;
/// a problem that is the forge's or the machine's (no CLI, no login, no network, a timeout) still stops the look.
fn extra(got: Result<String, ForgeError>) -> Result<Option<Value>, ForgeError> {
    match got {
        Ok(text) => Ok(serde_json::from_str(text.trim()).ok()),
        Err(ForgeError::Failed(_)) => Ok(None),
        Err(other) => Err(other),
    }
}

fn gitlab(root: &Path, origin: &Origin, branch: &str, timeout: Duration) -> Result<Option<RequestInfo>, ForgeError> {
    let listed = tool(Forge::Gitlab, root, &gitlab_list(origin, branch), timeout)?;
    let Some(mr) = first_gitlab_mr(&listed)? else { return Ok(None) };
    let host = host_of(origin);
    let iid = gitlab_number(&mr).ok_or_else(|| ForgeError::Failed("glab gave a merge request with no number".to_string()))?;
    let detail = if pipeline_status(&mr).is_none() { extra(tool(Forge::Gitlab, root, &gitlab_view(origin, iid), timeout))? } else { None };
    let first = gitlab_request(&mr, detail.as_ref(), None, &host)?;
    // Whether it is approved only matters where nothing else already decides the line.
    if first.draft || first.conflicts || first.checks == Checks::Failing || first.review == Review::ChangesRequested {
        return Ok(Some(first));
    }
    let approvals = extra(tool(Forge::Gitlab, root, &gitlab_approvals(origin, iid), timeout))?;
    gitlab_request(&mr, detail.as_ref(), approvals.as_ref(), &host).map(Some)
}
