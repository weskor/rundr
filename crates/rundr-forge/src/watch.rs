//! What the request watcher reads of a request it already knows: a cheap [`fingerprint`] first, and the full [`watched`] read only when the
//! fingerprint moved (t3code's `getChangeRequestWatchFingerprint`, MIT, T3 Tools Inc.). [`step`] is the pair, with the discovery of the
//! checkout's request before the first of them.
//!
//! READ-ONLY, like the rest of `forge`: GitLab is `glab api graphql` (a POST of one *query*), `glab mr view` and `glab api` GETs; GitHub is
//! `gh pr view` and one `gh api graphql` query. **GitLab reads GraphQL first**: one query answers state, draft, approvals and reviewers' states,
//! the head pipeline's stages and jobs, mergeability, the unresolved discussions, the head commit, the time of the last update and the newest
//! comments. A host that refuses it (an older self-hosted GitLab, a field it does not know fails the whole query) is asked the leaner query and then
//! REST (`mr view`, the approvals, the notes and, for a failed pipeline, its jobs); what a host answered is remembered per host
//! ([`glab::reads_for`]) so the next poll starts where the last one succeeded.
//!
//! Every name and every text is the forge's and untrusted: logins and job names are one line without control characters
//! ([`details::line`]) before anything else sees them.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use super::details::{RequestDetails, ReviewState, gitlab_details, json, line, parse_github_details, parse_time, pipeline_id, rest_jobs};
use super::glab::{self, Auth, Reads};
use super::{
    ForgeError, GitErrorCode, Known, RequestInfo, Review, classify, cli, extra, github_view, gitlab_approvals, gitlab_get, gitlab_notes, gitlab_place, gitlab_view, glab_host_opts, glab_run, graphql_call, host_of,
    locate_within, run_tool, text, tool,
};
use rundr_git::model::Forge;

/// What a poll reads first. Equal to the last one: nothing the watcher reports on changed, and nothing else is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    /// State, mergeability, head commit, time of the last update, the pipeline and the figures of its jobs, who approved and what each reviewer said.
    pub status: String,
    /// How many comments there are, and when one was last edited.
    pub remarks: String,
}

/// A comment someone left on the request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remark {
    /// The forge's own id for it: what tells one comment from another.
    pub id: String,
    pub login: String,
    /// Unix seconds.
    pub at: Option<i64>,
}

/// Everything the watcher reports on, from one full read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watched {
    /// The request as the Overview reads it (without a description): state, draft, head commit, updated time, reviewers, checks, conflicts.
    pub details: RequestDetails,
    pub review: Review,
    /// The newest comments (at most 50), the forge's own words left out where it marks them (GitLab's system notes).
    pub remarks: Vec<Remark>,
    /// How many discussions are unresolved: GraphQL counts them (the newest 100); REST says only whether they are all resolved, so it is none
    /// there unless they are (then 0). GitHub's `gh pr view` has no review threads: none.
    pub unresolved: Option<u32>,
    /// How the answer was read: none for GitHub.
    pub reads: Option<Reads>,
}

impl Watched {
    /// The sidebar's view of the request: the details' own reading, with the review the forge decided.
    pub fn info(&self) -> RequestInfo {
        RequestInfo { review: self.review, ..self.details.info() }
    }
}

// ---- GitLab's queries ------------------------------------------------------------------------------------------------------------------

/// The cheap read. Taken substantially as written from t3code (MIT, T3 Tools Inc.: `packages/source-control-gitlab`,
/// `MERGE_REQUEST_WATCH_FINGERPRINT_GRAPHQL_QUERY`), which runs it in production through `glab`; added are the time of the last update and who
/// approved and what each reviewer said (a review changes none of the rest). The finished-job counts move whenever one job settles while its
/// pipeline still runs, and bridge jobs are read because their downstream pipelines are checks of their own. NOT run against a real GitLab here.
const FINGERPRINT_QUERY: &str = "query($fullPath: ID!, $iid: String!) {
  project(fullPath: $fullPath) {
    mergeRequest(iid: $iid) {
      state mergeStatusEnum detailedMergeStatus conflicts diffHeadSha updatedAt
      approvedBy(first: 20) { nodes { username } }
      reviewers(first: 50) { nodes { username mergeRequestInteraction { reviewState } } }
      headPipeline {
        id status
        succeeded: jobs(retried: false, statuses: [SUCCESS]) { count }
        failed: jobs(retried: false, statuses: [FAILED]) { count }
        stopped: jobs(retried: false, statuses: [CANCELED, SKIPPED]) { count }
        jobs(jobKind: BRIDGE, retried: false, first: 100) {
          pageInfo { hasNextPage }
          nodes { name status downstreamPipeline { id status } }
        }
      }
      userNotesCount
      notes(filter: ONLY_COMMENTS, last: 100) { nodes { lastEditedAt lastEditedBy { username } } }
    }
  }
}";

/// What the full read asks, in the order of the answer. The merge request fields, the approvals and reviewers and the head pipeline's stages are
/// t3code's (`LIST_ITEM_GRAPHQL_FIELDS`, `LIST_STATE_GRAPHQL_FIELDS`, `PIPELINE_STAGES_GRAPHQL_QUERY`); the comments are the notes of its
/// fingerprint query with their ids, authors and times.
const WATCH_FIELDS: &str = "iid title webUrl state draft sourceBranch targetBranch diffHeadSha createdAt updatedAt
      author { username }
      conflicts detailedMergeStatus
      approved approvedBy(first: 20) { nodes { username } }
      reviewers(first: 50) { nodes { username mergeRequestInteraction { reviewState approved } } }
      headPipeline {
        id status path
        stages(first: 100) {
          nodes {
            name status
            jobs(first: 100) {
              nodes { name status allowFailure retried webPath downstreamPipeline { status path } }
              pageInfo { hasNextPage }
            }
          }
          pageInfo { hasNextPage }
        }
      }
      notes(filter: ONLY_COMMENTS, last: 50) { nodes { id createdAt author { username } } }";

/// The unresolved discussions: `Discussion.resolvable` and `.resolved` (GitLab's GraphQL schema). NOT seen in any answer t3code has fixtures
/// for, so the query without it ([`Reads::Lean`]) is asked when this one is refused.
const WATCH_DISCUSSIONS: &str = "
      discussions(first: 100) { nodes { resolvable resolved } }";

fn watch_query(reads: Reads) -> String {
    let discussions = if reads == Reads::Full { WATCH_DISCUSSIONS } else { "" };
    format!("query($fullPath: ID!, $iid: String!) {{\n  project(fullPath: $fullPath) {{\n    mergeRequest(iid: $iid) {{\n      {WATCH_FIELDS}{discussions}\n    }}\n  }}\n}}")
}

/// What a GraphQL answer says.
enum Gql<'a> {
    Node(&'a Value),
    /// The project or the merge request is not there (or not visible to this account): an answer, not a refusal.
    Missing,
    /// `errors`, or no `data`: the host does not take the query.
    Refused,
}

fn gql(response: &Value) -> Gql<'_> {
    if response.get("errors").and_then(Value::as_array).is_some_and(|e| !e.is_empty()) {
        return Gql::Refused;
    }
    let Some(data) = response.get("data").filter(|d| d.is_object()) else { return Gql::Refused };
    match data.pointer("/project/mergeRequest") {
        Some(node) if node.is_object() => Gql::Node(node),
        _ if data.get("project").is_some() => Gql::Missing,
        _ => Gql::Refused,
    }
}

/// Whether `response` (none: `glab` printed nothing usable) is a refusal of the query rather than an answer, which includes "no such project or
/// merge request": the Overview's read asks the same host the same way, and remembers what the host did ([`glab::remember_reads`]).
pub(super) fn refused(response: Option<&Value>) -> bool {
    response.is_none_or(|r| matches!(gql(r), Gql::Refused))
}

/// One GraphQL query to `known`'s project. `Ok(None)`: `glab` or the host refused it (an exit that is not about the machine, the login or the
/// rate, or an answer that is not JSON); everything that is, is the error.
fn graphql(root: &Path, known: &Known, query: &str, timeout: Duration) -> Result<Option<Value>, ForgeError> {
    let (host, path) = gitlab_place(&known.origin);
    let (args, body) = graphql_call(&host, query, json!({ "fullPath": path, "iid": known.number.to_string() }));
    extra(glab_run(root, &known.origin, &args, timeout, Some(body)))
}

fn count(v: Option<&Value>) -> String {
    v.and_then(|c| c.get("count")).and_then(Value::as_i64).map_or(String::new(), |n| n.to_string())
}

fn names(v: &Value, key: &str) -> Vec<String> {
    let mut out: Vec<String> = v.get(key).and_then(|c| c.get("nodes")).and_then(Value::as_array).map_or(&[][..], Vec::as_slice).iter().filter_map(|n| n.get("username").and_then(Value::as_str)).map(|u| line(Some(u))).collect();
    out.sort();
    out
}

/// The fingerprint of a GraphQL merge request node (t3code's `decodeMergeRequestWatchFingerprintJson`).
fn graphql_fingerprint(mr: &Value) -> Fingerprint {
    let s = |k: &str| mr.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let pipeline = mr.get("headPipeline").filter(|p| p.is_object());
    let bridges = {
        let mut jobs: Vec<String> = pipeline
            .and_then(|p| p.get("jobs"))
            .and_then(|j| j.get("nodes"))
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter(|j| j.is_object())
            .map(|j| {
                let down = j.get("downstreamPipeline").filter(|d| d.is_object());
                let part = |v: Option<&Value>, k: &str| v.and_then(|v| v.get(k)).and_then(Value::as_str).unwrap_or("").to_string();
                [part(Some(j), "name"), part(Some(j), "status"), part(down, "id"), part(down, "status")].join(":")
            })
            .collect();
        jobs.sort();
        jobs.join(",")
    };
    let reviewers: Vec<String> = {
        let mut r: Vec<String> = mr
            .pointer("/reviewers/nodes")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter(|r| r.is_object())
            .map(|r| format!("{}:{}", r.get("username").and_then(Value::as_str).unwrap_or(""), r.pointer("/mergeRequestInteraction/reviewState").and_then(Value::as_str).unwrap_or("")))
            .collect();
        r.sort();
        r
    };
    let status = [
        s("state"),
        s("mergeStatusEnum"),
        s("detailedMergeStatus"),
        mr.get("conflicts").and_then(Value::as_bool).map_or(String::new(), |b| b.to_string()),
        s("diffHeadSha"),
        s("updatedAt"),
        pipeline.and_then(|p| p.get("id")).and_then(Value::as_str).unwrap_or("").to_string(),
        pipeline.and_then(|p| p.get("status")).and_then(Value::as_str).unwrap_or("").to_string(),
        ["succeeded", "failed", "stopped"].map(|k| count(pipeline.and_then(|p| p.get(k)))).join("/"),
        bridges,
        names(mr, "approvedBy").join(","),
        reviewers.join(","),
    ]
    .join(" ");
    // Resolving a thread restamps its notes without an edit, so only a text edit (an editor is named) counts.
    let newest = mr
        .pointer("/notes/nodes")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter(|n| n.pointer("/lastEditedBy/username").and_then(Value::as_str).is_some())
        .filter_map(|n| n.get("lastEditedAt").and_then(Value::as_str))
        .max()
        .unwrap_or("");
    let notes = mr.get("userNotesCount").and_then(Value::as_i64).map_or(String::new(), |n| n.to_string());
    Fingerprint { status, remarks: format!("{notes} {newest}") }
}

/// The fingerprint of the REST merge request (`mr view`): without GraphQL the status is the merge request's own fields.
fn rest_fingerprint(mr: &Value) -> Fingerprint {
    let s = |k: &str| mr.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let pipeline = ["head_pipeline", "pipeline"].iter().find_map(|k| mr.get(*k)).filter(|p| p.is_object());
    let status = [
        s("state"),
        s("detailed_merge_status"),
        mr.get("has_conflicts").and_then(Value::as_bool).map_or(String::new(), |b| b.to_string()),
        s("sha"),
        s("updated_at"),
        pipeline.and_then(|p| p.get("id")).and_then(Value::as_u64).map_or(String::new(), |n| n.to_string()),
        pipeline.and_then(|p| p.get("status")).and_then(Value::as_str).unwrap_or("").to_string(),
    ]
    .join(" ");
    Fingerprint { status, remarks: mr.get("user_notes_count").and_then(Value::as_i64).map_or(String::new(), |n| n.to_string()) }
}

// ---- GitLab's reads ----------------------------------------------------------------------------------------------------------------------

fn gitlab_fingerprint(root: &Path, known: &Known, timeout: Duration) -> Result<Option<Fingerprint>, ForgeError> {
    let host = host_of(&known.origin);
    if glab::reads_for(&host) != Reads::Rest {
        match graphql(root, known, FINGERPRINT_QUERY, timeout)?.as_ref().map(gql) {
            Some(Gql::Node(mr)) => return Ok(Some(graphql_fingerprint(mr))),
            Some(Gql::Missing) => return Ok(None),
            Some(Gql::Refused) | None => glab::remember_reads(&host, Reads::Rest),
        }
    }
    let viewed = super::glab(root, &known.origin, &gitlab_view(&known.origin, known.number), timeout)?;
    Ok(Some(rest_fingerprint(&json(&viewed, "glab")?)))
}

/// `mr`, the REST shape of a merge request, from a GraphQL node: the names `gitlab_details` reads.
pub(super) fn rest_shape(node: &Value, number: u64) -> Value {
    let mut mr = serde_json::Map::new();
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(v) = value.filter(|v| !v.is_null()) {
            mr.insert(key.to_string(), v);
        }
    };
    let copy = |key: &str| node.get(key).cloned();
    put("iid", Some(json!(node.get("iid").and_then(Value::as_str).and_then(|s| s.parse::<u64>().ok()).unwrap_or(number))));
    put("title", copy("title"));
    put("web_url", copy("webUrl"));
    put("state", copy("state"));
    put("draft", copy("draft"));
    put("source_branch", copy("sourceBranch"));
    put("target_branch", copy("targetBranch"));
    put("sha", copy("diffHeadSha"));
    put("created_at", copy("createdAt"));
    put("updated_at", copy("updatedAt"));
    put("author", copy("author"));
    put("has_conflicts", copy("conflicts"));
    put("detailed_merge_status", node.get("detailedMergeStatus").and_then(Value::as_str).map(|s| json!(s.to_ascii_lowercase())));
    put("headPipeline", copy("headPipeline"));
    Value::Object(mr)
}

fn remarks_of(notes: &[Value], id: &str, login: &str, at: &str) -> Vec<Remark> {
    notes
        .iter()
        .filter(|n| n.is_object() && n.get("system").and_then(Value::as_bool) != Some(true))
        .filter_map(|n| {
            let id = match n.get(id)? {
                Value::String(s) => s.clone(),
                Value::Number(num) => num.to_string(),
                _ => return None,
            };
            let login = n.pointer(login).and_then(Value::as_str).map(|l| line(Some(l))).unwrap_or_default();
            Some(Remark { id, login, at: n.get(at).and_then(Value::as_str).and_then(parse_time) })
        })
        .collect()
}

fn review_of(details: &RequestDetails, approved: Option<bool>, requested_changes: bool) -> Review {
    if requested_changes || details.reviewers.iter().any(|r| r.state == ReviewState::ChangesRequested) {
        Review::ChangesRequested
    } else {
        match approved {
            Some(true) => Review::Approved,
            Some(false) => Review::Pending,
            None => Review::Unknown,
        }
    }
}

fn gitlab_graphql_watched(response: &Value, node: &Value, reads: Reads, known: &Known) -> Result<Watched, ForgeError> {
    let host = host_of(&known.origin);
    let mr = rest_shape(node, known.number);
    let details = gitlab_details(&mr, Some(response), None, None, &host, known.number)?;
    let notes = node.pointer("/notes/nodes").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let unresolved = node.pointer("/discussions/nodes").and_then(Value::as_array).map(|d| d.iter().filter(|x| x.get("resolvable").and_then(Value::as_bool) == Some(true) && x.get("resolved").and_then(Value::as_bool) != Some(true)).count() as u32);
    let review = review_of(&details, node.get("approved").and_then(Value::as_bool), false);
    Ok(Watched { details, review, remarks: remarks_of(notes, "id", "/author/username", "createdAt"), unresolved, reads: Some(reads) })
}

fn gitlab_rest_watched(root: &Path, known: &Known, timeout: Duration) -> Result<Watched, ForgeError> {
    let origin = &known.origin;
    let host = host_of(origin);
    let mr = json(&super::glab(root, origin, &gitlab_view(origin, known.number), timeout)?, "glab")?;
    let approvals = extra(super::glab(root, origin, &gitlab_approvals(origin, known.number), timeout))?;
    let notes = extra(super::glab(root, origin, &gitlab_notes(origin, known.number), timeout))?;
    // The jobs name what failed; a pipeline that is not failed is one check, as the Overview reads it with no jobs.
    let failed = ["head_pipeline", "pipeline"].iter().find_map(|k| mr.get(*k)).and_then(|p| text(p, "status")).is_some_and(|s| s.eq_ignore_ascii_case("failed"));
    let jobs = if failed { pipeline_id(&mr).map(|id| rest_jobs(root, origin, id, timeout)).transpose()?.flatten() } else { None };
    let details = gitlab_details(&mr, None, approvals.as_ref(), jobs.as_ref().map(|(page, per_page)| (page, *per_page)), &host, known.number)?;
    let requested = text(&mr, "detailed_merge_status").is_some_and(|s| s.eq_ignore_ascii_case("requested_changes"));
    let review = review_of(&details, approvals.as_ref().and_then(|a| a.get("approved")).and_then(Value::as_bool), requested);
    let remarks = notes.as_ref().and_then(Value::as_array).map(|n| remarks_of(n, "id", "/author/username", "created_at")).unwrap_or_default();
    let unresolved = (mr.get("blocking_discussions_resolved").and_then(Value::as_bool) == Some(true)).then_some(0);
    Ok(Watched { details, review, remarks, unresolved, reads: Some(Reads::Rest) })
}

fn gitlab_watched(root: &Path, known: &Known, timeout: Duration) -> Result<Watched, ForgeError> {
    let host = host_of(&known.origin);
    let mut reads = glab::reads_for(&host);
    while reads != Reads::Rest {
        if let Some(response) = graphql(root, known, &watch_query(reads), timeout)? {
            match gql(&response) {
                Gql::Node(node) => {
                    glab::remember_reads(&host, reads);
                    return gitlab_graphql_watched(&response, node, reads, known);
                }
                Gql::Missing => return Err(ForgeError::NotFound(Forge::Gitlab)),
                Gql::Refused => {}
            }
        }
        reads = if reads == Reads::Full { Reads::Lean } else { Reads::Rest };
    }
    glab::remember_reads(&host, Reads::Rest);
    gitlab_rest_watched(root, known, timeout)
}

// ---- GitHub ------------------------------------------------------------------------------------------------------------------------------

/// The cheap read of a pull request: its state, head commit, last update, review decision, how many comments, reviews and review threads there
/// are, and the state of the head commit's check rollup. Shaped on t3code's `PullRequestWatchFingerprint` (MIT, T3 Tools Inc.); the field
/// names are GitHub's GraphQL schema, run against a real pull request (see `tests/forge_watch.rs`).
const GITHUB_FINGERPRINT_QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      state isDraft mergeable headRefOid updatedAt reviewDecision
      comments { totalCount }
      reviews { totalCount }
      reviewThreads { totalCount }
      commits(last: 1) { nodes { commit { statusCheckRollup { state contexts { totalCount } } } } }
    }
  }
}";

/// `owner/name` of a GitHub origin (`repo_arg` is `owner/name`, or `host/owner/name` for an enterprise host).
fn github_slug(known: &Known) -> Option<(String, String)> {
    let parts: Vec<&str> = known.origin.repo_arg.split('/').collect();
    match parts.as_slice() {
        [owner, name] | [_, owner, name] => Some(((*owner).to_string(), (*name).to_string())),
        _ => None,
    }
}

fn github_fingerprint(root: &Path, known: &Known, timeout: Duration) -> Result<Option<Fingerprint>, ForgeError> {
    let host = host_of(&known.origin);
    let Some((owner, name)) = github_slug(known) else { return Ok(None) };
    let mut args = vec!["api".to_string()];
    if host != "github.com" {
        args.extend(["--hostname".to_string(), host.clone()]);
    }
    args.extend(["graphql", "-f", &format!("query={GITHUB_FINGERPRINT_QUERY}"), "-f", &format!("owner={owner}"), "-f", &format!("name={name}"), "-F", &format!("number={}", known.number)].map(String::from));
    let raw = tool(Forge::Github, &host, root, &args, timeout)?;
    let response = json(&raw, "gh")?;
    let Some(pr) = response.pointer("/data/repository/pullRequest").filter(|p| p.is_object()) else { return Ok(None) };
    let s = |k: &str| pr.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let total = |k: &str| pr.get(k).and_then(|c| c.get("totalCount")).and_then(Value::as_i64).map_or(String::new(), |n| n.to_string());
    let rollup = pr.pointer("/commits/nodes/0/commit/statusCheckRollup");
    let checks = rollup.and_then(|r| r.get("state")).and_then(Value::as_str).unwrap_or("").to_string();
    let contexts = rollup.and_then(|r| r.pointer("/contexts/totalCount")).and_then(Value::as_i64).map_or(String::new(), |n| n.to_string());
    Ok(Some(Fingerprint {
        status: [s("state"), pr.get("isDraft").and_then(Value::as_bool).map_or(String::new(), |b| b.to_string()), s("mergeable"), s("headRefOid"), s("updatedAt"), s("reviewDecision"), checks, contexts].join(" "),
        remarks: [total("comments"), total("reviews"), total("reviewThreads")].join(" "),
    }))
}

fn github_watched(root: &Path, known: &Known, timeout: Duration) -> Result<Watched, ForgeError> {
    let host = host_of(&known.origin);
    let args = {
        let mut a = github_view(&known.origin, known.number);
        // `comments` is in gh's JSON FIELDS list; the detail fields do not ask for it.
        if let Some(fields) = a.last_mut() {
            *fields = format!("{fields},comments");
        }
        a
    };
    let raw = tool(Forge::Github, &host, root, &args, timeout)?;
    let details = parse_github_details(&raw, known.number, &host)?;
    let value = json(&raw, "gh")?;
    let remarks: Vec<Remark> = value
        .get("comments")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|c| {
            let id = text(c, "id").filter(|i| !i.is_empty())?.to_string();
            Some(Remark { id, login: line(c.pointer("/author/login").and_then(Value::as_str)), at: text(c, "createdAt").and_then(parse_time) })
        })
        .collect();
    let decision = text(&value, "reviewDecision").unwrap_or("").to_ascii_uppercase();
    let review = match decision.as_str() {
        "APPROVED" => Review::Approved,
        "CHANGES_REQUESTED" => Review::ChangesRequested,
        "REVIEW_REQUIRED" => Review::Pending,
        _ => review_of(&details, None, false),
    };
    Ok(Watched { details, review, remarks, unresolved: None, reads: None })
}

// ---- the reads ---------------------------------------------------------------------------------------------------------------------------

/// The cheap read of `known`: none where the forge has no such request (the full read then says why).
pub fn fingerprint(root: &Path, known: &Known, timeout: Duration) -> Result<Option<Fingerprint>, ForgeError> {
    match known.origin.forge {
        Forge::Gitlab => gitlab_fingerprint(root, known, timeout),
        Forge::Github => github_fingerprint(root, known, timeout),
    }
}

/// The full read of `known`.
pub fn watched(root: &Path, known: &Known, timeout: Duration) -> Result<Watched, ForgeError> {
    match known.origin.forge {
        Forge::Gitlab => gitlab_watched(root, known, timeout),
        Forge::Github => github_watched(root, known, timeout),
    }
}

/// What one poll of a space found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The checkout's branch has no open request.
    NoRequest,
    /// The fingerprint is the last one: nothing else was read.
    Unchanged,
    Read {
        known: Known,
        /// The fingerprint read before the full read (none where the forge had no answer for it): what the next poll compares with.
        fingerprint: Option<Fingerprint>,
        read: Box<Watched>,
    },
}

/// One poll: where the request is not yet known, the checkout's branch is looked up first ([`super::locate_within`]); then the fingerprint, and the
/// full read only when it is not `last` (or `force`: a refresh, or a read that is due whatever the fingerprint says).
pub fn step(root: &Path, known: Option<&Known>, last: Option<&Fingerprint>, force: bool, timeout: Duration) -> Result<Step, ForgeError> {
    let known = match known {
        Some(k) => k.clone(),
        None => match locate_within(root, timeout)? {
            Some((k, _)) => k,
            None => return Ok(Step::NoRequest),
        },
    };
    let fingerprint = fingerprint(root, &known, timeout)?;
    if !force && fingerprint.is_some() && fingerprint.as_ref() == last {
        return Ok(Step::Unchanged);
    }
    let read = Box::new(watched(root, &known, timeout)?);
    Ok(Step::Read { known, fingerprint, read })
}

// ---- who is asking -----------------------------------------------------------------------------------------------------------------------

/// Whether `glab` has a login for `host`, from `glab auth status --hostname <host>` (read-only; it exits 1 when the login is refused, and what it
/// prints is parsed either way: [`glab::auth_of`]).
pub fn glab_auth(root: &Path, host: &str, timeout: Duration) -> Result<Auth, ForgeError> {
    let args = ["auth", "status", "--hostname", host].map(String::from).to_vec();
    let printed = match run_tool(cli(Forge::Gitlab), &args, glab_host_opts(root, host, timeout)) {
        Ok(out) => out.text(),
        Err(err) if matches!(err.code, GitErrorCode::Exit(_)) => format!("{}\n{}", String::from_utf8_lossy(&err.stdout), err.stderr),
        Err(err) => return Err(classify(Forge::Gitlab, host, err)),
    };
    Ok(glab::auth_of(&printed, host))
}

/// The login the account asking is known by on `known`'s forge, so the watcher can leave the person's own comments out: `glab auth status`
/// (and the `glab api user` of t3code's `getViewerUsername` where it names no one) for GitLab, `gh api user` for GitHub. A host `glab` is
/// not signed in to is [`ForgeError::NotLoggedIn`] for that host.
pub fn viewer(root: &Path, origin: &super::Origin, timeout: Duration) -> Result<Option<String>, ForgeError> {
    let host = host_of(origin);
    match origin.forge {
        Forge::Gitlab => {
            match glab_auth(root, &host, timeout)? {
                Auth::SignedIn(account) => return Ok(Some(line(Some(&account))).filter(|a| !a.is_empty())),
                Auth::SignedOut => return Err(ForgeError::NotLoggedIn(Forge::Gitlab, host)),
                Auth::Unknown => {}
            }
            let got = extra(glab_run(root, origin, &gitlab_get(&host, "user"), timeout, None))?;
            Ok(got.and_then(|u| text(&u, "username").map(|n| line(Some(n)))).filter(|n| !n.is_empty()))
        }
        Forge::Github => {
            let mut args = vec!["api".to_string()];
            if host != "github.com" {
                args.extend(["--hostname".to_string(), host.clone()]);
            }
            args.push("user".to_string());
            let got = extra(tool(Forge::Github, &host, root, &args, timeout))?;
            Ok(got.and_then(|u| text(&u, "login").map(|n| line(Some(n)))).filter(|n| !n.is_empty()))
        }
    }
}
