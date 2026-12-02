//! One request by number: what the Change view's Overview shows of it (title, description, author, reviewers, labels, checks).
//!
//! READ-ONLY, like the rest of `forge`: `gh pr view`, `glab mr view`, `glab api` GETs and one GraphQL *query*. The description and every name in
//! it are the forge's untrusted text: nothing here fetches or opens a URL from them, and the URLs of checks are kept only when they pass
//! [`https_host`] (the ones on the origin's own host are [`Check::url`], the rest [`Check::external_url`]).
//!
//! GitHub is one call. GitLab is `mr view` for the request's own fields and one GraphQL query for its approvals, reviewers' states and head
//! pipeline (stages, and in them jobs); where that query is refused (an older GitLab, an unknown field) REST is asked instead: the approvals
//! endpoint and the pipeline's jobs. What each call returns is read tolerantly: any field may be missing.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use super::glab::Reads;
use super::{
    Checks, ForgeError, GitErrorCode, RequestInfo, Review, TIMEOUT, classify, cli, extra, flag, github_view, gitlab_approvals, gitlab_draft, gitlab_graphql, gitlab_jobs, gitlab_number, gitlab_view, glab, glab_opts,
    glab_run, host_of, https_host, origin_of, run_tool, safe_url, text, tool, watch,
};
use crate::change::Origin;
use crate::model::Forge;

/// The most of a description kept, in bytes (cut at a character boundary).
pub const DESCRIPTION_MAX: usize = 200 * 1024;
/// The jobs asked of GitLab in one page, and the smaller page asked when the first answer was too large to hold.
const PAGE: u32 = 100;
const SMALL_PAGE: u32 = 25;

/// How one check stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CheckStatus {
    Passing,
    Failing,
    /// Started, not finished.
    Running,
    /// Not started: queued, waiting, scheduled.
    Pending,
    /// Skipped, neutral, manual, or failed where the pipeline allows it.
    Skipped,
    Cancelled,
    Unknown,
}

impl CheckStatus {
    /// The word for the status: `passing`, `failing`, `running`, `pending`, `skipped`, `cancelled`, `unknown`.
    pub fn word(self) -> &'static str {
        match self {
            CheckStatus::Passing => "passing",
            CheckStatus::Failing => "failing",
            CheckStatus::Running => "running",
            CheckStatus::Pending => "pending",
            CheckStatus::Skipped => "skipped",
            CheckStatus::Cancelled => "cancelled",
            CheckStatus::Unknown => "unknown",
        }
    }

    /// Where a check with this status goes in a list that puts what needs a look first: failing, running, pending, unknown, cancelled,
    /// skipped, passing.
    pub fn rank(self) -> u8 {
        match self {
            CheckStatus::Failing => 0,
            CheckStatus::Running => 1,
            CheckStatus::Pending => 2,
            CheckStatus::Unknown => 3,
            CheckStatus::Cancelled => 4,
            CheckStatus::Skipped => 5,
            CheckStatus::Passing => 6,
        }
    }
}

/// One check of a request: a GitHub check run or commit status, or a job of the head pipeline on GitLab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub status: CheckStatus,
    /// Where its page is, when that is `https://` on the origin's own host.
    pub url: Option<String>,
    /// Where its page is when that is `https://` somewhere else (a CI service that reports to GitHub); never set with `url`.
    pub external_url: Option<String>,
    pub duration: Option<Duration>,
    /// The workflow (GitHub) or stage (GitLab) it belongs to.
    pub group: Option<String>,
}

impl Check {
    /// The address a press on the check opens: the origin's own, else the external one.
    pub fn link(&self) -> Option<&str> {
        self.url.as_deref().or(self.external_url.as_deref())
    }
}

/// What a reviewer has said last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ReviewState {
    Approved,
    ChangesRequested,
    /// Asked for a review, and has not given one (or not since it was dismissed).
    Pending,
    Commented,
}

impl ReviewState {
    pub fn word(self) -> &'static str {
        match self {
            ReviewState::Approved => "approved",
            ReviewState::ChangesRequested => "changes requested",
            ReviewState::Pending => "pending",
            ReviewState::Commented => "commented",
        }
    }

    fn rank(self) -> u8 {
        match self {
            ReviewState::ChangesRequested => 0,
            ReviewState::Approved => 1,
            ReviewState::Commented => 2,
            ReviewState::Pending => 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reviewer {
    pub login: String,
    pub state: ReviewState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestState {
    Open,
    Merged,
    Closed,
}

/// The three commits GitLab places a comment on a diff by (`diff_refs` of a merge request): the merge base, the target branch's tip it was compared with, and
/// the head. t3code reads them the same way for a review's positions (`getDiffRefs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffRefs {
    pub base_sha: String,
    pub start_sha: String,
    pub head_sha: String,
}

fn diff_refs_of(mr: &Value) -> Option<DiffRefs> {
    let refs = mr.get("diff_refs").filter(|r| r.is_object())?;
    let sha = |k: &str| text(refs, k).filter(|s| !s.is_empty()).map(str::to_string);
    Some(DiffRefs { base_sha: sha("base_sha")?, start_sha: sha("start_sha")?, head_sha: sha("head_sha")? })
}

/// Everything the Overview shows of one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestDetails {
    pub number: u64,
    pub forge: Forge,
    /// The host the origin is on: the only host [`RequestDetails::openable_url`] and [`Check::url`] let through.
    pub host: String,
    pub url: String,
    pub state: RequestState,
    pub title: String,
    /// Markdown, at most [`DESCRIPTION_MAX`] bytes.
    pub description: String,
    /// The description was longer than that and was cut.
    pub description_cut: bool,
    pub author: String,
    pub draft: bool,
    pub source_branch: String,
    pub target_branch: String,
    pub head_sha: Option<String>,
    /// GitLab's `diff_refs` of the request (the three commits a comment's position is placed against); none on GitHub, and where GitLab has not made the diff yet.
    pub diff_refs: Option<DiffRefs>,
    /// Unix seconds.
    pub created_at: Option<i64>,
    pub updated_at: Option<i64>,
    /// Changes requested first, then approved, commented and pending.
    pub reviewers: Vec<Reviewer>,
    pub labels: Vec<String>,
    pub conflicts: bool,
    /// `Some(true)` where the forge says it can be merged, `Some(false)` where it says it cannot (conflicts), none where it did not say.
    pub mergeable: Option<bool>,
    /// In the forge's order.
    pub checks: Vec<Check>,
    /// There are more checks than the forge was asked for (or could be read): the list is partial.
    pub checks_more: bool,
}

impl RequestDetails {
    /// The address to open the request at: `https://` on the origin's own host, else none.
    pub fn openable_url(&self) -> Option<&str> {
        safe_url(&self.url, &self.host)
    }

    pub fn counts(&self) -> CheckCounts {
        let mut counts = CheckCounts::default();
        for check in &self.checks {
            let slot = match check.status {
                CheckStatus::Passing => &mut counts.passing,
                CheckStatus::Failing => &mut counts.failing,
                CheckStatus::Running => &mut counts.running,
                CheckStatus::Pending => &mut counts.pending,
                CheckStatus::Skipped => &mut counts.skipped,
                CheckStatus::Cancelled => &mut counts.cancelled,
                CheckStatus::Unknown => &mut counts.unknown,
            };
            *slot += 1;
        }
        counts
    }

    /// The sidebar's view of the request, as far as the details say it: what the Overview shows where the watcher has no look of its own (with
    /// Watch merge requests off). Checks: failing if any fails, running while any runs or waits, none for no checks. Review: changes requested if any
    /// reviewer asked for them, else approved when someone approved and nobody is pending, else pending when anyone is, else unknown (the forge's
    /// own decision, which also counts the approvals a project requires, is not in the details).
    pub fn info(&self) -> RequestInfo {
        let counts = self.counts();
        let checks = if counts.failing > 0 {
            Checks::Failing
        } else if counts.running + counts.pending > 0 {
            Checks::Running
        } else if counts.total() == 0 {
            Checks::None
        } else {
            Checks::Passing
        };
        let has = |state: ReviewState| self.reviewers.iter().any(|r| r.state == state);
        let review = if has(ReviewState::ChangesRequested) {
            Review::ChangesRequested
        } else if has(ReviewState::Approved) && !has(ReviewState::Pending) {
            Review::Approved
        } else if has(ReviewState::Pending) {
            Review::Pending
        } else {
            Review::Unknown
        };
        RequestInfo {
            number: self.number,
            forge: self.forge,
            host: self.host.clone(),
            title: self.title.clone(),
            url: self.url.clone(),
            draft: self.draft,
            checks,
            review,
            conflicts: self.conflicts,
            target_branch: self.target_branch.clone(),
            head_sha: self.head_sha.clone(),
        }
    }
}

/// How many checks stand each way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CheckCounts {
    pub passing: usize,
    pub failing: usize,
    pub running: usize,
    pub pending: usize,
    pub skipped: usize,
    pub cancelled: usize,
    pub unknown: usize,
}

impl CheckCounts {
    pub fn total(&self) -> usize {
        self.passing + self.failing + self.running + self.pending + self.skipped + self.cancelled + self.unknown
    }

    /// `12 passing · 1 failing · 2 running`: the figures that are not zero, in that order and then pending, skipped, cancelled, unknown;
    /// "No checks" where there are none.
    pub fn line(&self) -> String {
        let parts: Vec<String> = [
            (self.passing, "passing"),
            (self.failing, "failing"),
            (self.running, "running"),
            (self.pending, "pending"),
            (self.skipped, "skipped"),
            (self.cancelled, "cancelled"),
            (self.unknown, "unknown"),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, word)| format!("{n} {word}"))
        .collect();
        if parts.is_empty() { "No checks".to_string() } else { parts.join(" \u{b7} ") }
    }
}

// ---- reading -----------------------------------------------------------------------------------------------------------------------

/// `text` with every control character but a line break or a tab replaced by a space, and cut to `max` bytes at a character boundary.
pub(super) fn cap_text(raw: &str, max: usize) -> (String, bool) {
    let mut out = String::with_capacity(raw.len().min(max));
    let mut cut = false;
    for c in raw.chars() {
        let c = match c {
            '\n' | '\t' => c,
            '\r' => continue,
            c if c.is_control() => ' ',
            c => c,
        };
        if out.len() + c.len_utf8() > max {
            cut = true;
            break;
        }
        out.push(c);
    }
    (out, cut)
}

/// A one-line name from the forge: no control characters.
pub(super) fn line(raw: Option<&str>) -> String {
    raw.unwrap_or("").chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

fn field<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| v.get(*k)).filter(|x| !x.is_null())
}

fn field_text<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    field(v, keys).and_then(Value::as_str)
}

fn items<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

pub(super) fn json(text: &str, what: &str) -> Result<Value, ForgeError> {
    serde_json::from_str(text.trim()).map_err(|_| ForgeError::Failed(format!("{what} did not print JSON for the request")))
}

/// RFC 3339 / ISO 8601 (`2026-11-03T12:33:19Z`, `…19.123+01:00`, `2026-11-03 12:33:19 UTC`) as unix seconds.
pub fn parse_time(raw: &str) -> Option<i64> {
    let t = raw.trim();
    let (date, rest) = t.split_once(['T', ' '])?;
    let mut d = date.split('-');
    let (y, m, day) = (d.next()?.parse::<i64>().ok()?, d.next()?.parse::<i64>().ok()?, d.next()?.parse::<i64>().ok()?);
    if d.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    let rest = rest.trim().trim_end_matches("UTC").trim();
    let (clock, offset) = match rest.find(['Z', 'z', '+', '-']) {
        Some(i) => (&rest[..i], rest[i..].trim()),
        None => (rest, "Z"),
    };
    let mut c = clock.split(':');
    let hour = c.next()?.parse::<i64>().ok()?;
    let minute = c.next()?.parse::<i64>().ok()?;
    let second = c.next().map_or(Some(0), |s| s.split('.').next()?.parse::<i64>().ok())?;
    if !(0..24).contains(&hour) || !(0..60).contains(&minute) || !(0..61).contains(&second) {
        return None;
    }
    let shift = match offset {
        "Z" | "z" | "" => 0,
        o => {
            let sign = if o.starts_with('-') { -1 } else { 1 };
            let digits: String = o[1..].chars().filter(char::is_ascii_digit).collect();
            let (h, mm) = match digits.len() {
                2 => (digits.parse::<i64>().ok()?, 0),
                4 => (digits[..2].parse::<i64>().ok()?, digits[2..].parse::<i64>().ok()?),
                _ => return None,
            };
            sign * (h * 3600 + mm * 60)
        }
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - shift)
}

/// The two addresses a check can have: on the origin's host, or any other `https://` one.
fn links(raw: Option<&str>, host: &str) -> (Option<String>, Option<String>) {
    let Some(raw) = raw.map(str::trim).filter(|r| !r.is_empty()) else { return (None, None) };
    if safe_url(raw, host).is_some() {
        (Some(raw.to_string()), None)
    } else if https_host(raw).is_some() {
        (None, Some(raw.to_string()))
    } else {
        (None, None)
    }
}

fn reviewers_sorted(mut reviewers: Vec<Reviewer>) -> Vec<Reviewer> {
    reviewers.sort_by_key(|r| r.state.rank());
    reviewers
}

fn add_reviewer(list: &mut Vec<Reviewer>, login: &str, state: ReviewState) {
    let login = line(Some(login));
    if login.is_empty() {
        return;
    }
    match list.iter_mut().find(|r| r.login == login) {
        Some(known) if known.state == ReviewState::Pending => known.state = state,
        Some(_) => {}
        None => list.push(Reviewer { login, state }),
    }
}

// ---- GitHub ------------------------------------------------------------------------------------------------------------------------

/// A check run's or commit status's standing. A check run is `status` (`QUEUED`, `IN_PROGRESS`, `COMPLETED`, `WAITING`, `PENDING`,
/// `REQUESTED`) and, once completed, a `conclusion` (`SUCCESS`, `FAILURE`, `NEUTRAL`, `CANCELLED`, `SKIPPED`, `TIMED_OUT`, `ACTION_REQUIRED`,
/// `STARTUP_FAILURE`, `STALE`); a commit status is a `state` (`SUCCESS`, `FAILURE`, `ERROR`, `PENDING`, `EXPECTED`).
fn github_check_status(item: &Value) -> CheckStatus {
    let upper = |key: &str| text(item, key).unwrap_or("").to_ascii_uppercase();
    if item.get("__typename").and_then(Value::as_str) == Some("StatusContext") || (item.get("state").is_some() && item.get("status").is_none()) {
        return match upper("state").as_str() {
            "SUCCESS" => CheckStatus::Passing,
            "FAILURE" | "ERROR" => CheckStatus::Failing,
            "PENDING" => CheckStatus::Running,
            "EXPECTED" => CheckStatus::Pending,
            _ => CheckStatus::Unknown,
        };
    }
    match upper("status").as_str() {
        "COMPLETED" => match upper("conclusion").as_str() {
            "SUCCESS" => CheckStatus::Passing,
            "FAILURE" | "TIMED_OUT" | "STARTUP_FAILURE" | "ACTION_REQUIRED" => CheckStatus::Failing,
            "NEUTRAL" | "SKIPPED" => CheckStatus::Skipped,
            "CANCELLED" => CheckStatus::Cancelled,
            _ => CheckStatus::Unknown,
        },
        "IN_PROGRESS" => CheckStatus::Running,
        "QUEUED" | "WAITING" | "PENDING" | "REQUESTED" => CheckStatus::Pending,
        _ => CheckStatus::Unknown,
    }
}

fn github_check(item: &Value, host: &str) -> Check {
    let status_context = item.get("__typename").and_then(Value::as_str) == Some("StatusContext") || item.get("context").is_some();
    let name = line(if status_context { text(item, "context").or_else(|| text(item, "name")) } else { text(item, "name") });
    let (url, external_url) = links(text(item, if status_context { "targetUrl" } else { "detailsUrl" }), host);
    let duration = match (text(item, "startedAt").and_then(parse_time), text(item, "completedAt").and_then(parse_time)) {
        (Some(a), Some(b)) if b >= a => Some(Duration::from_secs((b - a) as u64)),
        _ => None,
    };
    let group = Some(line(text(item, "workflowName"))).filter(|g| !g.is_empty());
    Check { name: if name.is_empty() { "check".to_string() } else { name }, status: github_check_status(item), url, external_url, duration, group }
}

/// The request out of `gh pr view --json …`'s text. `number` is the one asked for (used when the answer has none).
pub fn parse_github_details(raw: &str, number: u64, host: &str) -> Result<RequestDetails, ForgeError> {
    let v = json(raw, "gh")?;
    if !v.is_object() {
        return Err(ForgeError::Failed("gh did not print a pull request".to_string()));
    }
    let (description, description_cut) = cap_text(text(&v, "body").unwrap_or(""), DESCRIPTION_MAX);
    let mut reviewers = Vec::new();
    for review in items(&v, "latestReviews") {
        let login = review.pointer("/author/login").and_then(Value::as_str).unwrap_or("");
        let state = match text(review, "state").unwrap_or("").to_ascii_uppercase().as_str() {
            "APPROVED" => ReviewState::Approved,
            "CHANGES_REQUESTED" => ReviewState::ChangesRequested,
            "COMMENTED" => ReviewState::Commented,
            // A dismissed review counts for nothing, and a pending one is the viewer's own draft.
            _ => continue,
        };
        add_reviewer(&mut reviewers, login, state);
    }
    for asked in items(&v, "reviewRequests") {
        // A user has a `login`, a team a `name` and a `slug`.
        let who = text(asked, "login").or_else(|| text(asked, "name")).or_else(|| text(asked, "slug")).unwrap_or("");
        add_reviewer(&mut reviewers, who, ReviewState::Pending);
    }
    let labels = items(&v, "labels").iter().filter_map(|l| text(l, "name")).map(|n| line(Some(n))).filter(|n| !n.is_empty()).collect();
    let mergeable = text(&v, "mergeable").unwrap_or("").to_ascii_uppercase();
    let merge_state = text(&v, "mergeStateStatus").unwrap_or("").to_ascii_uppercase();
    let conflicts = mergeable == "CONFLICTING" || merge_state == "DIRTY";
    let state = match text(&v, "state").unwrap_or("").to_ascii_uppercase().as_str() {
        "MERGED" => RequestState::Merged,
        "CLOSED" => RequestState::Closed,
        _ => RequestState::Open,
    };
    // `gh pr view` has no page marker for the rollup and hands over at most a page (100) of its contexts; a full page may not be all of them.
    let checks: Vec<Check> = items(&v, "statusCheckRollup").iter().map(|c| github_check(c, host)).collect();
    Ok(RequestDetails {
        number: v.get("number").and_then(Value::as_u64).unwrap_or(number),
        forge: Forge::Github,
        host: host.to_string(),
        url: text(&v, "url").unwrap_or("").to_string(),
        state,
        title: line(text(&v, "title")),
        description,
        description_cut,
        author: line(v.pointer("/author/login").and_then(Value::as_str)),
        draft: flag(&v, "isDraft"),
        source_branch: line(text(&v, "headRefName")),
        target_branch: line(text(&v, "baseRefName")),
        head_sha: text(&v, "headRefOid").filter(|s| !s.is_empty()).map(str::to_string),
        diff_refs: None,
        created_at: text(&v, "createdAt").and_then(parse_time),
        updated_at: text(&v, "updatedAt").and_then(parse_time),
        reviewers: reviewers_sorted(reviewers),
        labels,
        conflicts,
        mergeable: match mergeable.as_str() {
            "MERGEABLE" => Some(true),
            "CONFLICTING" => Some(false),
            _ => None,
        },
        checks_more: checks.len() >= PAGE as usize,
        checks,
    })
}

// ---- GitLab ------------------------------------------------------------------------------------------------------------------------

/// A pipeline's or job's status word (REST's lower case, GraphQL's upper case) as a check status. `allow_failure` makes a failed job neutral:
/// the pipeline was told its failure does not fail it (t3code reads it the same way).
fn gitlab_check_status(word: Option<&str>, allow_failure: bool) -> CheckStatus {
    match word.map(str::to_ascii_lowercase).as_deref() {
        Some("success" | "passed" | "success_with_warnings") => CheckStatus::Passing,
        Some("failed") if allow_failure => CheckStatus::Skipped,
        Some("failed") => CheckStatus::Failing,
        Some("running") => CheckStatus::Running,
        Some("pending" | "created" | "waiting_for_resource" | "waiting_for_callback" | "preparing" | "scheduled") => CheckStatus::Pending,
        Some("canceled" | "cancelled" | "canceling") => CheckStatus::Cancelled,
        Some("skipped" | "manual") => CheckStatus::Skipped,
        _ => CheckStatus::Unknown,
    }
}

/// A path the GraphQL API gives (`/group/project/-/jobs/12`) as an address on `host`.
fn graphql_link(path: Option<&str>, host: &str) -> (Option<String>, Option<String>) {
    match path.map(str::trim).filter(|p| p.starts_with('/') && !p.starts_with("//")) {
        Some(path) => links(Some(&format!("https://{host}{path}")), host),
        None => (None, None),
    }
}

fn seconds(v: Option<&Value>) -> Option<Duration> {
    let n = v?.as_f64()?;
    (n.is_finite() && n >= 0.0).then(|| Duration::from_secs(n as u64))
}

/// The merge request node of a GraphQL answer; none for an answer with `errors` (a field the host does not know fails the whole query), with no
/// project or merge request, or that is not an object.
pub(super) fn mr_node(response: &Value) -> Option<&Value> {
    if response.get("errors").and_then(Value::as_array).is_some_and(|e| !e.is_empty()) {
        return None;
    }
    response.pointer("/data/project/mergeRequest").filter(|n| n.is_object())
}

fn nodes<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(|c| c.get("nodes")).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn has_next(v: &Value, key: &str) -> bool {
    v.get(key).and_then(|c| c.pointer("/pageInfo/hasNextPage")).and_then(Value::as_bool) == Some(true)
}

/// The head pipeline's stages as checks, one per job (a stage whose jobs were not all listed is one check of its own, with the stage's
/// status), and whether anything was left out. A trigger job reads as its downstream pipeline: without `strategy: depend` it succeeds as soon
/// as the other pipeline starts, so its own status says nothing (t3code's reading).
fn graphql_checks(pipeline: &Value, host: &str) -> (Vec<Check>, bool) {
    let mut checks = Vec::new();
    let mut more = has_next(pipeline, "stages");
    for stage in nodes(pipeline, "stages") {
        let name = line(text(stage, "name"));
        if name.is_empty() {
            more = true;
            continue;
        }
        let group = Some(name.clone());
        let jobs = nodes(stage, "jobs");
        let whole = !jobs.is_empty() && !has_next(stage, "jobs") && jobs.iter().all(|j| j.is_object() && !line(text(j, "name")).is_empty());
        if !whole {
            more |= has_next(stage, "jobs");
            checks.push(Check { name, status: gitlab_check_status(text(stage, "status"), false), url: None, external_url: None, duration: None, group });
            continue;
        }
        for job in jobs {
            if flag(job, "retried") {
                continue;
            }
            let downstream = job.get("downstreamPipeline").filter(|d| d.is_object());
            let status = gitlab_check_status(downstream.map_or(text(job, "status"), |d| text(d, "status")), flag(job, "allowFailure"));
            let (url, external_url) = graphql_link(downstream.map_or(text(job, "webPath"), |d| text(d, "path")), host);
            checks.push(Check { name: line(text(job, "name")), status, url, external_url, duration: seconds(job.get("duration")), group: group.clone() });
        }
    }
    (checks, more)
}

/// The jobs of `GET …/pipelines/:id/jobs`.
fn rest_checks(jobs: &Value, host: &str) -> Vec<Check> {
    jobs.as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter(|j| j.is_object() && !flag(j, "retried"))
        .map(|job| {
            let (url, external_url) = links(text(job, "web_url"), host);
            Check {
                name: line(text(job, "name")),
                status: gitlab_check_status(text(job, "status"), flag(job, "allow_failure")),
                url,
                external_url,
                duration: seconds(job.get("duration")),
                group: Some(line(text(job, "stage"))).filter(|g| !g.is_empty()),
            }
        })
        .filter(|c| !c.name.is_empty())
        .collect()
}

/// The head pipeline as one check, from the merge request's own JSON: what is left when no job could be listed.
fn pipeline_check(mr: &Value, host: &str) -> Option<Check> {
    let pipeline = ["head_pipeline", "pipeline", "headPipeline"].iter().find_map(|k| mr.get(*k)).filter(|p| p.is_object())?;
    let status = text(pipeline, "status").filter(|s| !s.is_empty())?;
    let (url, external_url) = links(field_text(pipeline, &["web_url", "webUrl"]), host);
    Some(Check { name: "Pipeline".to_string(), status: gitlab_check_status(Some(status), false), url, external_url, duration: seconds(pipeline.get("duration")), group: None })
}

pub(super) fn pipeline_id(mr: &Value) -> Option<u64> {
    ["head_pipeline", "pipeline"].iter().find_map(|k| mr.get(*k)).and_then(|p| p.get("id")).and_then(Value::as_u64)
}

/// A reviewer's state from GraphQL's `MergeRequestReviewState` (`REVIEWED`, `UNREVIEWED`, `REQUESTED_CHANGES`, `APPROVED`, `UNAPPROVED`,
/// `REVIEW_STARTED`) and the interaction's `approved`.
pub(super) fn gitlab_review_state(state: Option<&str>, approved: bool) -> ReviewState {
    match state.map(str::to_ascii_uppercase).as_deref() {
        Some("REQUESTED_CHANGES") => ReviewState::ChangesRequested,
        Some("APPROVED") => ReviewState::Approved,
        _ if approved => ReviewState::Approved,
        Some("REVIEWED") => ReviewState::Commented,
        _ => ReviewState::Pending,
    }
}

fn gitlab_reviewers(mr: &Value, node: Option<&Value>, approvals: Option<&Value>) -> Vec<Reviewer> {
    let mut list = Vec::new();
    match node {
        Some(node) => {
            for r in nodes(node, "reviewers") {
                let interaction = r.get("mergeRequestInteraction").filter(|i| i.is_object());
                let state = gitlab_review_state(interaction.and_then(|i| text(i, "reviewState")), interaction.is_some_and(|i| flag(i, "approved")));
                add_reviewer(&mut list, text(r, "username").unwrap_or(""), state);
            }
            for a in nodes(node, "approvedBy") {
                add_reviewer(&mut list, text(a, "username").unwrap_or(""), ReviewState::Approved);
            }
        }
        None => {
            for r in items(mr, "reviewers") {
                add_reviewer(&mut list, text(r, "username").unwrap_or(""), ReviewState::Pending);
            }
            for a in approvals.map_or(&[][..], |a| items(a, "approved_by")) {
                add_reviewer(&mut list, a.pointer("/user/username").and_then(Value::as_str).unwrap_or(""), ReviewState::Approved);
            }
        }
    }
    reviewers_sorted(list)
}

/// The request from `glab mr view -F json`'s `mr` and whatever of the rest was read: `graphql` is the whole answer of the detail query,
/// `approvals` the approvals endpoint's and `jobs` the pipeline jobs' page with the size it was asked with (the last two only where the query
/// gave nothing). Every field may be missing; only a merge request with no number at all is an error.
pub fn gitlab_details(mr: &Value, graphql: Option<&Value>, approvals: Option<&Value>, jobs: Option<(&Value, u32)>, host: &str, number: u64) -> Result<RequestDetails, ForgeError> {
    if !mr.is_object() {
        return Err(ForgeError::Failed("glab did not print a merge request".to_string()));
    }
    let node = graphql.and_then(mr_node);
    let title = line(text(mr, "title"));
    let (description, description_cut) = cap_text(text(mr, "description").unwrap_or(""), DESCRIPTION_MAX);
    let detailed = field_text(mr, &["detailed_merge_status", "detailedMergeStatus"]).map(str::to_ascii_lowercase);
    let conflicts = field(mr, &["has_conflicts", "hasConflicts"]).and_then(Value::as_bool) == Some(true) || detailed.as_deref() == Some("conflict");
    let mergeable = if conflicts {
        Some(false)
    } else if detailed.as_deref() == Some("mergeable") {
        Some(true)
    } else {
        None
    };
    let state = match text(mr, "state").unwrap_or("").to_ascii_lowercase().as_str() {
        "merged" => RequestState::Merged,
        "closed" => RequestState::Closed,
        _ => RequestState::Open,
    };
    let (mut checks, mut more) = (Vec::new(), false);
    if let Some(pipeline) = node.and_then(|n| n.get("headPipeline")).filter(|p| p.is_object()) {
        (checks, more) = graphql_checks(pipeline, host);
    } else if let Some((jobs, per_page)) = jobs {
        checks = rest_checks(jobs, host);
        more = jobs.as_array().is_some_and(|a| a.len() >= per_page as usize);
    }
    if checks.is_empty() {
        checks.extend(pipeline_check(mr, host));
    }
    let author = mr.get("author").filter(|a| a.is_object()).and_then(|a| text(a, "username")).or_else(|| mr.pointer("/author/name").and_then(Value::as_str));
    let labels = mr
        .get("labels")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|l| l.as_str().or_else(|| text(l, "name")).or_else(|| text(l, "title")))
        .map(|n| line(Some(n)))
        .filter(|n| !n.is_empty())
        .collect();
    Ok(RequestDetails {
        number: gitlab_number(mr).unwrap_or(number),
        forge: Forge::Gitlab,
        host: host.to_string(),
        url: field_text(mr, &["web_url", "webUrl"]).unwrap_or("").to_string(),
        state,
        draft: gitlab_draft(&title, mr.get("draft"), mr.get("work_in_progress")),
        title,
        description,
        description_cut,
        author: line(author),
        source_branch: line(field_text(mr, &["source_branch", "sourceBranch"])),
        target_branch: line(field_text(mr, &["target_branch", "targetBranch"])),
        head_sha: text(mr, "sha").filter(|s| !s.is_empty()).map(str::to_string),
        diff_refs: diff_refs_of(mr),
        created_at: field_text(mr, &["created_at", "createdAt"]).and_then(parse_time),
        updated_at: field_text(mr, &["updated_at", "updatedAt"]).and_then(parse_time),
        reviewers: gitlab_reviewers(mr, node, approvals),
        labels,
        conflicts,
        mergeable,
        checks,
        checks_more: more,
    })
}

/// A page of the pipeline's jobs and the page size it was asked with: [`PAGE`], and [`SMALL_PAGE`] when the first answer was too large to hold
/// (t3code halves its page the same way). None where the jobs could not be listed for a reason that is the request's, not the machine's.
pub(super) fn rest_jobs(root: &Path, origin: &Origin, pipeline: u64, timeout: Duration) -> Result<Option<(Value, u32)>, ForgeError> {
    let mut per_page = PAGE;
    loop {
        match run_tool(cli(Forge::Gitlab), &gitlab_jobs(origin, pipeline, per_page), glab_opts(root, origin, timeout)) {
            Ok(out) => return Ok(serde_json::from_str(out.text().trim()).ok().map(|jobs| (jobs, per_page))),
            Err(err) if err.code == GitErrorCode::MaxBytes && per_page > SMALL_PAGE => per_page = SMALL_PAGE,
            Err(err) => return Ok(extra(Err(classify(Forge::Gitlab, &host_of(origin), err)))?.map(|jobs| (jobs, per_page))),
        }
    }
}

fn gitlab_details_of(root: &Path, origin: &Origin, iid: u64, timeout: Duration) -> Result<RequestDetails, ForgeError> {
    let host = host_of(origin);
    let viewed = glab(root, origin, &gitlab_view(origin, iid), timeout)?;
    let mr = json(&viewed, "glab")?;
    // A host that refused GraphQL before is not asked again for an hour (`glab::reads_for`); one that refuses now is remembered.
    let response = if super::glab::reads_for(&host) == Reads::Rest {
        None
    } else {
        let (args, body) = gitlab_graphql(origin, iid);
        let response = extra(glab_run(root, origin, &args, timeout, Some(body)))?;
        if watch::refused(response.as_ref()) {
            super::glab::remember_reads(&host, Reads::Rest);
        }
        response
    };
    let (approvals, jobs) = if response.as_ref().and_then(mr_node).is_some() {
        (None, None)
    } else {
        // The one query was not answered: the same facts from two endpoints.
        let approvals = extra(glab(root, origin, &gitlab_approvals(origin, iid), timeout))?;
        let jobs = match pipeline_id(&mr) {
            Some(id) => rest_jobs(root, origin, id, timeout)?,
            None => None,
        };
        (approvals, jobs)
    };
    gitlab_details(&mr, response.as_ref(), approvals.as_ref(), jobs.as_ref().map(|(page, per_page)| (page, *per_page)), &host, iid)
}

// ---- the lookup --------------------------------------------------------------------------------------------------------------------

/// The details of request `number` (a pull request on GitHub, a merge request's iid on GitLab) of the checkout at `root`: its `origin` says
/// which forge is asked. Read-only. See [`request_details_within`].
pub fn request_details(root: &Path, number: u64) -> Result<RequestDetails, ForgeError> {
    request_details_within(root, number, TIMEOUT)
}

/// [`request_details`] with the time one child may take (tests shorten it).
pub fn request_details_within(root: &Path, number: u64, timeout: Duration) -> Result<RequestDetails, ForgeError> {
    let Some(origin) = origin_of(root, timeout)? else { return Err(ForgeError::Failed("this checkout has no GitHub or GitLab origin".to_string())) };
    details_of(root, &origin, number, timeout)
}

/// [`request_details`] for a known origin.
pub fn details_of(root: &Path, origin: &Origin, number: u64, timeout: Duration) -> Result<RequestDetails, ForgeError> {
    match origin.forge {
        Forge::Github => {
            let raw = tool(Forge::Github, &host_of(origin), root, &github_view(origin, number), timeout)?;
            parse_github_details(&raw, number, &host_of(origin))
        }
        Forge::Gitlab => gitlab_details_of(root, origin, number, timeout),
    }
}
