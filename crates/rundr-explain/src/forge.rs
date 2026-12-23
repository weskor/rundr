//! The open pull request (GitHub, `gh`) or merge request (GitLab, `glab`) a checkout's branch has, for the sidebar's request line, and what the
//! request watcher reads of it.
//!
//! READ-ONLY, with one exception that is not in this file: [`post`] sends the person's own notes to GitLab as one review, by their explicit act, and
//! has an allowlist and tests of its own. Every forge command here lists or shows; none creates, edits, comments on, approves or merges anything, and
//! `tests/forge.rs` and `tests/forge_glab.rs` fail if an argument vector names a write subcommand. Children go through [`run_tool`]: argument
//! arrays (the branch is always an argument of its own, never joined into another), the cleaned environment (no prompts), a timeout that kills
//! the child. A missing CLI, a CLI that is not logged in for the host, a rate limit, no network, a missing request and a timeout are different
//! [`ForgeError`]s, told apart by the CLI's own words ([`glab::failure_of`]), so the caller can stop asking when asking is pointless, pause when
//! the forge asks for it, and say why once.
//!
//! The text shown is today's vocabulary ([`summary`], [`status`]): `!565 in review`, and the colour words `blocked`, `done`, `idle`.
//!
//! [`request_details`] (module `details`) is the same lookups for one request by number, for the Change view's Overview: its description,
//! reviewers and checks. The watcher's reads are module `watch`: a cheap [`watch::fingerprint`] first, the full [`watch::watched`] read when it
//! moved, and the events between two reads ([`events`]).
//!
//! **Environment.** The children inherit the parent's environment (cleaned of what points git elsewhere and of prompts). That includes
//! `glab`'s own login variables, `GITLAB_TOKEN`, `GITLAB_ACCESS_TOKEN` and `OAUTH_TOKEN`: they are the user's own `glab` login, and `glab`
//! uses them for whichever host a command resolves to. This is a deliberate exception to the generator's rule that nothing that looks like a
//! credential reaches a child (`gen::child_env`): `glab` cannot be signed in without them where they are the login. The exception is for glab's
//! default host only (`GITLAB_HOST`, else gitlab.com); for any other host the three are blank in the child's environment, so a token for one GitLab
//! is never sent to another (t3code's rule, `GitLabCli.ts`: `ENVIRONMENT_TOKEN_VARIABLES`).

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::change::{Origin, gitlab_origin, parse_origin, remote_parts};
use crate::git::{GitError, GitErrorCode, RunOptions, run_git, run_tool};
use crate::model::Forge;

pub mod events;
pub mod fixture;
pub mod glab;
pub mod space_requests;
mod details;
mod discussions;
mod joblog;
pub mod merged_requests;
pub mod open_requests;
pub mod watch;
pub use details::*;
pub use discussions::*;
pub use joblog::*;

/// How long one `gh`, `glab` or `git` run may take before it is killed: t3code's default for `glab` (30 s; it allows 60 s for a diff).
pub const TIMEOUT: Duration = Duration::from_secs(30);

// ---- the commands, in one place ------------------------------------------------------------------------------------------------
//
// VERIFIED against this machine's `gh` 2.104.0 (`gh pr list --help`, and a real run against weskor/nudge).
//
// NOT VERIFIED AGAINST A REAL `glab`: none is installed here. What backs the GitLab calls is t3code's code and its test fixtures (it runs `glab`
// in production; `tests/fixtures/glab/`), and GitLab's published pages (docs.gitlab.com/cli/mr/list, /mr/view, /api, /auth/status). Where
// rundr and t3code differ, and why:
//
// * Addressing. t3code runs `glab` in the checkout with no `-R` and lets it pick the project from a remote; `api` calls carry the project as one
//   URL-encoded path segment (`projects/group%2Fsub%2Fproject`), and `GITLAB_HOST` names the host (and `--hostname` where a project is named by
//   URL). rundr already knows the project (the `origin` remote, which `parse_origin` reads), so it names it: `-R` for `mr` (OWNER/REPO, or the
//   full URL for a host that is not gitlab.com), the encoded path and `--hostname` for `api`, `GITLAB_HOST` in the environment. A checkout with
//   an `upstream` remote or a second GitLab host cannot then send `glab` to another project. `:fullpath` is not used: it is the project glab
//   picks from the checkout, which is the one thing rundr does not want to leave to it. Subgroups are one encoded segment (`group%2Fsub%2Fp`).
// * `--output json` and `--per-page`/`--page` as t3code's list; the output cap is 8 MB (t3code's list cap is 8,000,000 bytes) and a list that
//   passes it is asked again with half the page, down to one.
// * A merge request from a fork. Listing the origin's project finds merge requests whose source project is the target (`source_project_id`
//   equals `target_project_id`): a fork's merge request with the same branch name by chance is not this checkout's. When the checkout has an
//   `upstream` remote on the same GitLab host (origin is the fork), that project is listed too, and a merge request there counts when its
//   source project is origin's (t3code's `resolveSourceProjectPaths`: `api projects/<source_project_id>` names it).
// * `api` is asked with an explicit `--method GET` (glab's default; t3code leaves it off): the read-only test reads it.
//
// The discussions (module `discussions`): GitLab's `glab api --method GET projects/<encoded path>/merge_requests/<iid>/discussions?per_page=100&page=N`
// is NOT VERIFIED AGAINST A REAL `glab` (GitLab's documented discussions API, t3code's `RawDiscussionNoteSchema`; the fixtures are shaped by
// them). GitHub's `gh api graphql` read of `reviewThreads` IS VERIFIED against gh 2.104.0 and real pull requests of cli/cli (#14951, #14952,
// #15081; `tests/fixtures/gh/`).

/// The fields asked of `gh pr list --json`.
const GITHUB_FIELDS: &str = "number,title,url,isDraft,reviewDecision,mergeable,mergeStateStatus,baseRefName,headRefOid,isCrossRepository,statusCheckRollup";

fn github_list(origin: &Origin, branch: &str) -> Vec<String> {
    ["pr", "list", "-R", &origin.repo_arg, "--head", branch, "--state", "open", "--limit", "1", "--json", GITHUB_FIELDS].map(String::from).to_vec()
}

/// The most merge requests one page of a branch's list holds, to begin with (t3code's default limit is 20).
const LIST_PAGE: u32 = 20;
/// How many pages of a branch's merge requests are read before giving up on finding one of this checkout's.
const LIST_PAGES: u32 = 5;

/// `glab mr list` for the open merge requests whose source branch is `branch` (t3code: `mr list --source-branch … --per-page … --output json`).
fn gitlab_list(origin: &Origin, branch: &str, per_page: u32, page: u32) -> Vec<String> {
    let mut args: Vec<String> = ["mr", "list", "-R", &origin.repo_arg, "--source-branch", branch, "--per-page", &per_page.to_string()].map(String::from).to_vec();
    if page > 1 {
        args.extend(["--page".to_string(), page.to_string()]);
    }
    args.extend(["--output", "json"].map(String::from));
    args
}

/// `glab mr view` of one merge request (t3code: `mr view --output json -- <reference>`; the `--` ends the options, as there).
fn gitlab_view(origin: &Origin, iid: u64) -> Vec<String> {
    ["mr", "view", "--output", "json", "-R", &origin.repo_arg, "--", &iid.to_string()].map(String::from).to_vec()
}

/// A plain GET through `glab api` of `path` on `host`: the host is named every time (glab otherwise takes it from the checkout).
fn gitlab_get(host: &str, path: &str) -> Vec<String> {
    ["api", "--hostname", host, "--method", "GET", path].map(String::from).to_vec()
}

fn gitlab_approvals(origin: &Origin, iid: u64) -> Vec<String> {
    let (host, path) = gitlab_place(origin);
    gitlab_get(&host, &format!("projects/{}/merge_requests/{iid}/approvals", encode_path(&path)))
}

/// The comments of a merge request, newest first (system notes are in it too and are left out when read).
fn gitlab_notes(origin: &Origin, iid: u64) -> Vec<String> {
    let (host, path) = gitlab_place(origin);
    gitlab_get(&host, &format!("projects/{}/merge_requests/{iid}/notes?order_by=created_at&sort=desc&per_page=50", encode_path(&path)))
}

/// The fields asked of `gh pr view --json` for a request's details. VERIFIED against `gh pr view --help` of gh 2.104.0 (every name is in its
/// "JSON FIELDS" list) and a real run against weskor/nudge #13. `reviews`, which holds every review ever left, is not asked for: `latestReviews`
/// has each reviewer's last word.
const GITHUB_DETAIL_FIELDS: &str = "number,state,title,body,author,isDraft,baseRefName,headRefName,headRefOid,createdAt,updatedAt,latestReviews,reviewRequests,labels,mergeable,mergeStateStatus,statusCheckRollup,url";

fn github_view(origin: &Origin, number: u64) -> Vec<String> {
    ["pr", "view", &number.to_string(), "-R", &origin.repo_arg, "--json", GITHUB_DETAIL_FIELDS].map(String::from).to_vec()
}

/// The GraphQL read of a merge request's approvals, reviewers' states and head pipeline (its stages, and in them its jobs), in one call
/// where REST would take three. Its shape is t3code's (MIT, T3 Tools Inc.: `packages/source-control-gitlab`, `LIST_STATE_GRAPHQL_FIELDS` and
/// `PIPELINE_STAGES_GRAPHQL_QUERY`), which runs these reads through `glab` in production; the two are joined here and `duration` is added
/// (`CiJob.duration`, seconds: NOT seen in a real answer, so an answer with `errors` is treated as no answer and REST is asked instead).
const GITLAB_DETAIL_QUERY: &str = "query($fullPath: ID!, $iid: String!) {
  project(fullPath: $fullPath) {
    mergeRequest(iid: $iid) {
      approved
      approvedBy(first: 20) { nodes { username } }
      reviewers(first: 50) { nodes { username mergeRequestInteraction { reviewState approved } } }
      headPipeline {
        id status path
        stages(first: 100) {
          nodes {
            name status
            jobs(first: 100) {
              nodes {
                name status allowFailure retried webPath duration
                downstreamPipeline { status path }
              }
              pageInfo { hasNextPage }
            }
          }
          pageInfo { hasNextPage }
        }
      }
    }
  }
}";

/// `glab api graphql`: a POST of one query document (never a mutation: the documents in this crate are the only texts sent, and the tests read
/// every body that was sent). The body goes in on stdin, as t3code's does, with the Content-Type `glab` leaves off for `--input`.
/// NOT VERIFIED AGAINST A REAL `glab`; the shape is what t3code's `GitLabPullRequestCli` runs (`api graphql --method POST --input -`).
fn graphql_call(host: &str, query: &str, variables: Value) -> (Vec<String>, String) {
    let mut args = ["api", "--hostname", host].map(String::from).to_vec();
    args.extend(["--method", "POST", "--input", "-", "--header", "Content-Type: application/json", "graphql"].map(String::from));
    (args, serde_json::json!({ "query": query, "variables": variables }).to_string())
}

fn gitlab_graphql(origin: &Origin, iid: u64) -> (Vec<String>, String) {
    let (host, path) = gitlab_place(origin);
    graphql_call(&host, GITLAB_DETAIL_QUERY, serde_json::json!({ "fullPath": path, "iid": iid.to_string() }))
}

/// One page of up to `per_page` jobs of a pipeline (GitLab's most is 100; t3code notes versions that refuse more than 30 on other endpoints,
/// which `forge::details` answers with a smaller page when the output was too large). Retried jobs are left out by default. NOT VERIFIED AGAINST
/// A REAL `glab`: GitLab's documented `GET /projects/:id/pipelines/:pipeline_id/jobs`.
fn gitlab_jobs(origin: &Origin, pipeline: u64, per_page: u32) -> Vec<String> {
    let (host, path) = gitlab_place(origin);
    gitlab_get(&host, &format!("projects/{}/pipelines/{pipeline}/jobs?per_page={per_page}", encode_path(&path)))
}

/// The host and the project path of a GitLab origin (`group/sub/name`, or `https://host/group/name`).
fn gitlab_place(origin: &Origin) -> (String, String) {
    match origin.repo_arg.strip_prefix("https://").and_then(|rest| rest.split_once('/')) {
        Some((host, path)) => (host.to_string(), path.to_string()),
        None => ("gitlab.com".to_string(), origin.repo_arg.clone()),
    }
}

/// A project path as one path segment of the API's URL: `group/name` is `group%2Fname` (every byte but the unreserved ones is escaped, as
/// `encodeURIComponent` does).
fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 8);
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Review {
    Approved,
    ChangesRequested,
    /// A review is wanted and has not come.
    Pending,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

/// The host name (no port, no userinfo) of `url` when it is `https://` with no whitespace, control character or backslash and has a host.
pub fn https_host(url: &str) -> Option<&str> {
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
    (!name.is_empty() && !name.contains('@')).then_some(name)
}

/// `url` when it is `https://` and its host (port and case aside) is `host`; no userinfo, no whitespace, no control character.
pub fn safe_url<'a>(url: &'a str, host: &str) -> Option<&'a str> {
    https_host(url).filter(|name| name.eq_ignore_ascii_case(host)).map(|_| url)
}

/// The words after the number, in the order that decides: draft, conflicts, checks failing, changes requested, checks running, approved,
/// else in review.
pub fn word(r: &RequestInfo) -> &'static str {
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
    /// The CLI is installed and has no usable login for this host (the name is the host's, `gitlab.corp.example`): `glab` keeps a login per host,
    /// so the person is told which one is missing.
    NotLoggedIn(Forge, String),
    /// The forge could not be reached.
    Offline(Forge),
    /// The forge did not answer in time; the child was killed.
    Timeout(Forge),
    /// The forge asked to be asked less often (`API rate limit exceeded`, HTTP 429). Not a failure: a watcher pauses and tries again.
    RateLimited(Forge),
    /// The forge has no such request, or the account cannot see it (a bare 404, `Could not resolve to a PullRequest`). Only a lookup by number
    /// can end so: the branch lookups list, and an empty list is no error.
    NotFound(Forge),
    /// The branch name was refused before anything ran.
    BadBranch(String),
    /// Anything else: git failed, the CLI failed in another way, its answer was not what it should be.
    Failed(String),
}

impl ForgeError {
    /// The forge a CLI error is about.
    pub fn forge(&self) -> Option<Forge> {
        match self {
            ForgeError::MissingCli(f) | ForgeError::NotLoggedIn(f, _) | ForgeError::Offline(f) | ForgeError::Timeout(f) | ForgeError::RateLimited(f) | ForgeError::NotFound(f) => Some(*f),
            ForgeError::BadBranch(_) | ForgeError::Failed(_) => None,
        }
    }

    /// The host a login error is about.
    pub fn host(&self) -> Option<&str> {
        match self {
            ForgeError::NotLoggedIn(_, host) => Some(host),
            _ => None,
        }
    }
}

impl std::fmt::Display for ForgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ForgeError::MissingCli(forge) => write!(f, "{} is not installed or not on PATH", cli(*forge)),
            ForgeError::NotLoggedIn(forge, host) => write!(f, "{} is not signed in to {host} (run `{} auth login --hostname {host}`)", cli(*forge), cli(*forge)),
            ForgeError::Offline(forge) => write!(f, "{} could not reach the forge", cli(*forge)),
            ForgeError::Timeout(forge) => write!(f, "{} did not answer in time", cli(*forge)),
            ForgeError::RateLimited(forge) => write!(f, "{} is rate limited: the forge will be asked again later", cli(*forge)),
            ForgeError::NotFound(forge) => write!(f, "{} could not find that request (or the account cannot see it)", cli(*forge)),
            ForgeError::BadBranch(why) | ForgeError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ForgeError {}

fn failed(err: GitError) -> ForgeError {
    ForgeError::Failed(err.message)
}

/// A failed forge run as the error it means: what the CLI's own words say ([`glab::failure_of`]: t3code's reading of `glab`'s stderr, and the
/// words `gh` prints, which `gh` exiting 4 backs). `host` is the host the call was for.
fn classify(forge: Forge, host: &str, err: GitError) -> ForgeError {
    match err.code {
        GitErrorCode::NotFound => ForgeError::MissingCli(forge),
        GitErrorCode::Timeout => ForgeError::Timeout(forge),
        GitErrorCode::Exit(code) => {
            let text = format!("{} {}", err.stderr, err.message).to_lowercase();
            match glab::failure_of(forge, code, &text) {
                glab::Failure::Authentication => ForgeError::NotLoggedIn(forge, host.to_string()),
                glab::Failure::RateLimited => ForgeError::RateLimited(forge),
                glab::Failure::Offline => ForgeError::Offline(forge),
                glab::Failure::NotFound => ForgeError::NotFound(forge),
                glab::Failure::Other => ForgeError::Failed(err.message),
            }
        }
        _ => ForgeError::Failed(err.message),
    }
}

fn tool(forge: Forge, host: &str, root: &Path, args: &[String], timeout: Duration) -> Result<String, ForgeError> {
    run_tool(cli(forge), args, RunOptions::new(root).timeout(timeout)).map(|out| out.text()).map_err(|err| classify(forge, host, err))
}

/// The variables that carry a login for glab's default host. t3code (MIT, T3 Tools Inc.) blanks them for any other host: glab would use them for
/// whichever host a command resolves to, and a token for one GitLab must not be sent to another.
const GLAB_TOKEN_VARS: [&str; 3] = ["GITLAB_TOKEN", "GITLAB_ACCESS_TOKEN", "OAUTH_TOKEN"];

/// The host glab's environment logins are for: `GITLAB_HOST` (its host part, lower case), else gitlab.com.
fn glab_default_host(env_host: Option<&str>) -> String {
    let named = env_host.map(str::trim).filter(|h| !h.is_empty()).unwrap_or("gitlab.com");
    let bare = named.split_once("://").map_or(named, |(_, rest)| rest);
    bare.split('/').next().unwrap_or(bare).to_ascii_lowercase()
}

/// How a `glab` call for `host` runs: told which host it is for (so it does not pick another of the checkout's remotes), and for a host
/// that is not glab's default without the environment's logins.
fn glab_options(root: &Path, host: &str, timeout: Duration, default_host: &str) -> RunOptions<'static> {
    let mut opts = RunOptions::new(root).timeout(timeout).env("GITLAB_HOST", host);
    if !host.eq_ignore_ascii_case(default_host) {
        for name in GLAB_TOKEN_VARS {
            opts = opts.env(name, "");
        }
    }
    opts
}

/// The options of a `glab` call for `host`.
fn glab_host_opts(root: &Path, host: &str, timeout: Duration) -> RunOptions<'static> {
    let default_host = glab_default_host(std::env::var("GITLAB_HOST").ok().as_deref());
    glab_options(root, host, timeout, &default_host)
}

/// The options of a `glab` call about `origin`'s project.
fn glab_opts(root: &Path, origin: &Origin, timeout: Duration) -> RunOptions<'static> {
    glab_host_opts(root, &gitlab_place(origin).0, timeout)
}

/// One `glab` run for `host`, with `input` on its stdin where there is some.
fn glab_host_run(root: &Path, host: &str, args: &[String], timeout: Duration, input: Option<String>) -> Result<String, ForgeError> {
    let mut opts = glab_host_opts(root, host, timeout);
    if let Some(input) = input {
        opts = opts.input(input);
    }
    run_tool(cli(Forge::Gitlab), args, opts).map(|out| out.text()).map_err(|err| classify(Forge::Gitlab, host, err))
}

fn glab_run(root: &Path, origin: &Origin, args: &[String], timeout: Duration, input: Option<String>) -> Result<String, ForgeError> {
    glab_host_run(root, &gitlab_place(origin).0, args, timeout, input)
}

fn glab(root: &Path, origin: &Origin, args: &[String], timeout: Duration) -> Result<String, ForgeError> {
    glab_run(root, origin, args, timeout, None)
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

/// Whether a host that is not named GitLab is a GitLab `glab` is signed in to: its own default host (`GITLAB_HOST`), or one `glab auth status
/// --hostname` has an account for (t3code's `refineUnknownRemoteProvider`, which says so "without relying on host naming"). Asked at most once
/// per host for a yes and every [`glab::NOT_GITLAB_MEMORY`] for a no.
fn is_gitlab_host(root: &Path, host: &str, timeout: Duration) -> bool {
    if glab_default_host(std::env::var("GITLAB_HOST").ok().as_deref()).eq_ignore_ascii_case(host) {
        return true;
    }
    if let Some(known) = glab::claimed(host) {
        return known;
    }
    let yes = matches!(watch::glab_auth(root, host, timeout), Ok(glab::Auth::SignedIn(_)));
    glab::claim(host, yes);
    yes
}

/// The recognised forge origin of the checkout; none for no `origin` or a host that is neither GitHub nor GitLab: a host with `github` or
/// `gitlab` in its name is one by name, any other is a GitLab where `glab` is signed in to it ([`is_gitlab_host`]).
fn origin_of(root: &Path, timeout: Duration) -> Result<Option<Origin>, ForgeError> {
    match git(root, &["remote", "get-url", "origin"], timeout) {
        Ok(text) => Ok(origin_from(root, text.trim(), timeout)),
        Err(err) if matches!(err.code, GitErrorCode::Exit(_)) => Ok(None),
        Err(err) => Err(failed(err)),
    }
}

fn origin_from(root: &Path, url: &str, timeout: Duration) -> Option<Origin> {
    if let Some(origin) = parse_origin(url) {
        return Some(origin);
    }
    let (host, slug) = remote_parts(url)?;
    if host.contains("github") || host.contains("gitlab") {
        return None;
    }
    is_gitlab_host(root, &host, timeout).then(|| gitlab_origin(&host, &slug)).flatten()
}

/// Where a request was found: the project it is in (the checkout's own, or the upstream's for a fork's checkout) and its number. What the
/// watcher asks about it afterwards.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Known {
    pub origin: Origin,
    pub number: u64,
}

/// The open request whose source branch is the checkout's branch, if there is one. `Ok(None)`: a detached head, no recognised origin, or no
/// open request. See [`request_for_branch_within`].
pub fn request_for_branch(root: &Path) -> Result<Option<RequestInfo>, ForgeError> {
    request_for_branch_within(root, TIMEOUT)
}

/// [`request_for_branch`] with the time one child may take (tests shorten it).
pub fn request_for_branch_within(root: &Path, timeout: Duration) -> Result<Option<RequestInfo>, ForgeError> {
    locate_within(root, timeout).map(|found| found.map(|(_, info)| info))
}

/// [`request_for_branch`] with where the request is.
pub fn locate(root: &Path) -> Result<Option<(Known, RequestInfo)>, ForgeError> {
    locate_within(root, TIMEOUT)
}

pub fn locate_within(root: &Path, timeout: Duration) -> Result<Option<(Known, RequestInfo)>, ForgeError> {
    let Some(branch) = current_branch(root, timeout)? else { return Ok(None) };
    validate_branch(&branch)?;
    let Some(origin) = origin_of(root, timeout)? else { return Ok(None) };
    locate_in(root, &origin, &branch, timeout)
}

/// Asks `origin`'s forge for the open request from `branch`. The branch is checked before anything runs.
pub fn lookup(root: &Path, origin: &Origin, branch: &str, timeout: Duration) -> Result<Option<RequestInfo>, ForgeError> {
    locate_in(root, origin, branch, timeout).map(|found| found.map(|(_, info)| info))
}

fn locate_in(root: &Path, origin: &Origin, branch: &str, timeout: Duration) -> Result<Option<(Known, RequestInfo)>, ForgeError> {
    validate_branch(branch)?;
    match origin.forge {
        Forge::Github => {
            let host = host_of(origin);
            let text = tool(Forge::Github, &host, root, &github_list(origin, branch), timeout)?;
            Ok(parse_github(&text, &host)?.map(|info| (Known { origin: origin.clone(), number: info.number }, info)))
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
    github_info(pr, host).map(Some)
}

/// One pull request of `gh pr list --json …` ([`GITHUB_FIELDS`]).
fn github_info(pr: &Value, host: &str) -> Result<RequestInfo, ForgeError> {
    let number = pr.get("number").and_then(Value::as_u64).ok_or_else(|| ForgeError::Failed("gh gave a pull request with no number".to_string()))?;
    let review = match text(pr, "reviewDecision").unwrap_or("").to_ascii_uppercase().as_str() {
        "APPROVED" => Review::Approved,
        "CHANGES_REQUESTED" => Review::ChangesRequested,
        "REVIEW_REQUIRED" => Review::Pending,
        _ => Review::Unknown,
    };
    let conflicts = text(pr, "mergeable").is_some_and(|m| m.eq_ignore_ascii_case("CONFLICTING")) || text(pr, "mergeStateStatus").is_some_and(|m| m.eq_ignore_ascii_case("DIRTY"));
    Ok(RequestInfo {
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
    })
}

// ---- GitLab ----------------------------------------------------------------------------------------------------------------------

/// The merge requests of `glab mr list --output json`'s text, in its order; none for nothing listed.
fn gitlab_mrs(list: &str) -> Result<Vec<Value>, ForgeError> {
    let trimmed = list.trim();
    if trimmed.is_empty() || trimmed.to_ascii_lowercase().starts_with("no open merge requests") {
        return Ok(Vec::new());
    }
    let value: Value = serde_json::from_str(trimmed).map_err(|_| ForgeError::Failed("glab did not print JSON for the merge request list".to_string()))?;
    Ok(value.as_array().cloned().unwrap_or_default())
}

/// The first merge request of `glab mr list --output json`'s text; none for nothing listed.
pub fn first_gitlab_mr(list: &str) -> Result<Option<Value>, ForgeError> {
    Ok(gitlab_mrs(list)?.into_iter().next())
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
        Err(ForgeError::Failed(_) | ForgeError::NotFound(_)) => Ok(None),
        Err(other) => Err(other),
    }
}

/// What a merge request found by its branch has to be, for it to be this checkout's.
enum Scope {
    /// The checkout's own project: a merge request from a fork with the same branch name is not this checkout's.
    SameProject,
    /// The upstream project, listed because the checkout's origin is a fork: only a merge request whose source project is that fork counts.
    FromFork(String),
}

/// `Some(true)` where both project ids are in the merge request's JSON and are the same, `Some(false)` where they differ, none where either is
/// missing (a list that leaves them out says nothing against the merge request).
fn same_project(mr: &Value) -> Option<bool> {
    let (source, target) = (mr.get("source_project_id").and_then(Value::as_u64)?, mr.get("target_project_id").and_then(Value::as_u64)?);
    Some(source == target)
}

/// The path of the project with this id (`group/name`): t3code names a fork's source project so (`GET projects/<id>`, `path_with_namespace`).
fn project_path(root: &Path, origin: &Origin, id: u64, timeout: Duration) -> Result<Option<String>, ForgeError> {
    let (host, _) = gitlab_place(origin);
    let got = extra(glab(root, origin, &gitlab_get(&host, &format!("projects/{id}")), timeout))?;
    Ok(got.and_then(|p| text(&p, "path_with_namespace").map(str::to_string)))
}

/// The first merge request of `origin`'s project from `branch` that the scope accepts. A page of the list that is too large to hold (more than 8 MB:
/// merge request descriptions can be a million characters each) is asked again with half the page, from the first page, down to one merge request
/// (t3code's `listMergeRequests`); a short page ends the list, and so do [`LIST_PAGES`] pages.
fn first_listed(root: &Path, origin: &Origin, branch: &str, scope: &Scope, timeout: Duration) -> Result<Option<Value>, ForgeError> {
    let (mut per_page, mut page) = (LIST_PAGE, 1);
    let mut paths: std::collections::HashMap<u64, Option<String>> = std::collections::HashMap::new();
    loop {
        let args = gitlab_list(origin, branch, per_page, page);
        let listed = match run_tool(cli(Forge::Gitlab), &args, glab_opts(root, origin, timeout)) {
            Ok(out) => out.text(),
            Err(err) if err.code == GitErrorCode::MaxBytes && per_page > 1 => {
                per_page = (per_page / 2).max(1);
                page = 1;
                continue;
            }
            Err(err) if err.code == GitErrorCode::MaxBytes => return Err(ForgeError::Failed("glab printed a merge request larger than 8 MB".to_string())),
            Err(err) => return Err(classify(Forge::Gitlab, &gitlab_place(origin).0, err)),
        };
        let items = gitlab_mrs(&listed)?;
        for mr in &items {
            let ours = match scope {
                Scope::SameProject => same_project(mr) != Some(false),
                Scope::FromFork(fork) => {
                    if same_project(mr) != Some(false) {
                        false
                    } else {
                        let id = mr.get("source_project_id").and_then(Value::as_u64);
                        let path = match id {
                            Some(id) => match paths.get(&id) {
                                Some(known) => known.clone(),
                                None => {
                                    let found = project_path(root, origin, id, timeout)?;
                                    paths.insert(id, found.clone());
                                    found
                                }
                            },
                            None => None,
                        };
                        path.is_some_and(|p| p.eq_ignore_ascii_case(fork))
                    }
                }
            };
            // A row with no number cannot be asked about again: t3code skips it too (and counts it, so a page of them does not end the list).
            if ours && gitlab_number(mr).is_some() {
                return Ok(Some(mr.clone()));
            }
        }
        if items.len() < per_page as usize || page >= LIST_PAGES {
            return Ok(None);
        }
        page += 1;
    }
}

/// The `upstream` remote's project, where the checkout has one on the same GitLab host as `origin` and it is another project: the checkout is a
/// fork's, and its merge requests are in that project.
fn upstream_of(root: &Path, origin: &Origin, timeout: Duration) -> Result<Option<Origin>, ForgeError> {
    let upstream = match git(root, &["remote", "get-url", "upstream"], timeout) {
        Ok(text) => parse_origin(text.trim()),
        Err(err) if matches!(err.code, GitErrorCode::Exit(_)) => None,
        Err(err) => return Err(failed(err)),
    };
    let (here, there) = (gitlab_place(origin), upstream.as_ref().map(gitlab_place));
    Ok(upstream.filter(|u| u.forge == Forge::Gitlab && there.as_ref().is_some_and(|t| t.0.eq_ignore_ascii_case(&here.0) && !t.1.eq_ignore_ascii_case(&here.1))))
}

fn gitlab(root: &Path, origin: &Origin, branch: &str, timeout: Duration) -> Result<Option<(Known, RequestInfo)>, ForgeError> {
    let mr = match first_listed(root, origin, branch, &Scope::SameProject, timeout)? {
        Some(mr) => Some((origin.clone(), mr)),
        None => match upstream_of(root, origin, timeout)? {
            Some(upstream) => {
                let fork = gitlab_place(origin).1;
                first_listed(root, &upstream, branch, &Scope::FromFork(fork), timeout)?.map(|mr| (upstream, mr))
            }
            None => None,
        },
    };
    let Some((project, mr)) = mr else { return Ok(None) };
    let host = host_of(&project);
    let iid = gitlab_number(&mr).ok_or_else(|| ForgeError::Failed("glab gave a merge request with no number".to_string()))?;
    let detail = if pipeline_status(&mr).is_none() { extra(glab(root, &project, &gitlab_view(&project, iid), timeout))? } else { None };
    let known = Known { origin: project.clone(), number: iid };
    let first = gitlab_request(&mr, detail.as_ref(), None, &host)?;
    // Whether it is approved only matters where nothing else already decides the line.
    if first.draft || first.conflicts || first.checks == Checks::Failing || first.review == Review::ChangesRequested {
        return Ok(Some((known, first)));
    }
    let approvals = extra(glab(root, &project, &gitlab_approvals(&project, iid), timeout))?;
    gitlab_request(&mr, detail.as_ref(), approvals.as_ref(), &host).map(|info| Some((known, info)))
}
