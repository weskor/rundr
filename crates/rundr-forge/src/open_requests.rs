//! Every open request of a checkout's repository, for the Repositories page: one list call where the forge gives it in one, never a call per request.
//!
//! GitHub: `gh pr list` (its field names are VERIFIED against gh 2.104.0 and a real run on cli/cli), and a second list, only when a team was asked for a review, which says which of them
//! wait for the person (`review-requested:@me` counts their teams). GitLab: one GraphQL query, and where the host refuses it `glab mr list`, which does not say how large a merge request is or how
//! its pipeline went. NOT VERIFIED AGAINST A REAL `glab`: the fields are those `watch` reads, with `diffStatsSummary`, `sourceProjectId` and `targetProjectId` from GitLab's published schema.
//!
//! READ-ONLY, as the rest of `forge`.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use super::{Forge, ForgeError, Origin, RequestInfo, extra, flag, gitlab_mrs, gitlab_place, gitlab_request, glab, glab_run, graphql_call, host_of, origin_of, parse_time, same_project, text, tool, watch};

/// The most requests one look lists, the most recently changed first.
pub const LIMIT: usize = 50;

const GITHUB_FIELDS: &str = "number,title,url,isDraft,author,reviewRequests,reviewDecision,mergeable,mergeStateStatus,baseRefName,headRefName,headRefOid,isCrossRepository,statusCheckRollup,additions,deletions,updatedAt";

const GITLAB_QUERY: &str = "query($fullPath: ID!) {
  currentUser { username }
  project(fullPath: $fullPath) {
    mergeRequests(state: opened, first: 50, sort: UPDATED_DESC) {
      nodes {
        iid title webUrl state draft sourceBranch targetBranch sourceProjectId targetProjectId diffHeadSha createdAt updatedAt
        author { username }
        conflicts detailedMergeStatus approved
        diffStatsSummary { additions deletions }
        reviewers(first: 20) { nodes { username mergeRequestInteraction { reviewState } } }
        headPipeline { status }
      }
      pageInfo { hasNextPage }
    }
  }
}";

/// One open request of a repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenRequest {
    pub info: RequestInfo,
    pub author: String,
    /// The account asking opened it.
    pub mine: bool,
    /// A program opened it (Renovate, Dependabot, a project's token).
    pub bot: bool,
    /// The account asking was asked to review it, and has not.
    pub asked: bool,
    /// The branch it comes from; in another project when `fork`.
    pub branch: String,
    pub fork: bool,
    /// Lines added and removed, where the forge says.
    pub size: Option<(u64, u64)>,
    /// When it last changed (ms since the epoch).
    pub updated: Option<i64>,
}

/// What a repository's forge listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub forge: Forge,
    pub requests: Vec<OpenRequest>,
    /// There are more than [`LIMIT`].
    pub more: bool,
}

/// The open requests of the repository `root` is a checkout of. `Ok(None)`: its `origin` is on neither GitHub nor GitLab.
pub fn open_requests(root: &Path, timeout: Duration) -> Result<Option<Listed>, ForgeError> {
    let Some(origin) = origin_of(root, timeout)? else { return Ok(None) };
    match origin.forge {
        Forge::Github => github(root, &origin, timeout),
        Forge::Gitlab => gitlab(root, &origin, timeout),
    }
    .map(Some)
}

/// Whether a login is a program's: `renovate[bot]`, `app/dependabot`, `project_12_bot_ab34`.
pub(super) fn is_bot(login: &str) -> bool {
    let login = login.to_ascii_lowercase();
    let token = (login.starts_with("project_") || login.starts_with("group_")) && login.contains("_bot");
    token || login.starts_with("app/") || login.ends_with("[bot]") || login.ends_with("-bot") || login.starts_with("renovate") || login.starts_with("dependabot")
}

fn same(login: &str, me: Option<&str>) -> bool {
    !login.is_empty() && me.is_some_and(|me| me.eq_ignore_ascii_case(login))
}

pub(super) fn nodes<'a>(v: &'a Value, at: &str) -> &'a [Value] {
    v.pointer(at).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

// ---- GitHub ----------------------------------------------------------------------------------------------------------------------

fn github(root: &Path, origin: &Origin, timeout: Duration) -> Result<Listed, ForgeError> {
    let host = host_of(origin);
    let list = |more: &[&str]| -> Result<Vec<Value>, ForgeError> {
        let mut args: Vec<String> = ["pr", "list", "-R", &origin.repo_arg, "--state", "open"].map(String::from).to_vec();
        args.extend(more.iter().map(|a| (*a).to_string()));
        let printed = tool(Forge::Github, &host, root, &args, timeout)?;
        serde_json::from_str(&printed).map_err(|_| ForgeError::Failed("gh did not print JSON for the pull request list".to_string()))
    };
    let mut found = list(&["--limit", &(LIMIT + 1).to_string(), "--json", GITHUB_FIELDS])?;
    let more = found.len() > LIMIT;
    found.truncate(LIMIT);
    if found.is_empty() {
        return Ok(Listed { forge: Forge::Github, requests: Vec::new(), more });
    }
    let me = watch::viewer(root, origin, timeout)?;
    // A request that asks a team names the team only: who is in it is the forge's to say.
    let teams = found.iter().any(|pr| nodes(pr, "/reviewRequests").iter().any(|r| text(r, "__typename") == Some("Team")));
    let waiting: Vec<u64> = if teams {
        list(&["--search", "review-requested:@me", "--limit", "100", "--json", "number"])?.iter().filter_map(|pr| pr.get("number").and_then(Value::as_u64)).collect()
    } else {
        Vec::new()
    };
    let requests = found.iter().map(|pr| github_request(pr, &host, me.as_deref(), &waiting)).collect::<Result<_, _>>()?;
    Ok(Listed { forge: Forge::Github, requests, more })
}

fn github_request(pr: &Value, host: &str, me: Option<&str>, waiting: &[u64]) -> Result<OpenRequest, ForgeError> {
    let info = super::github_info(pr, host)?;
    let author = pr.pointer("/author/login").and_then(Value::as_str).unwrap_or("").to_string();
    let asked = waiting.contains(&info.number) || nodes(pr, "/reviewRequests").iter().any(|r| same(text(r, "login").unwrap_or(""), me));
    Ok(OpenRequest {
        mine: same(&author, me),
        bot: pr.pointer("/author/is_bot").and_then(Value::as_bool) == Some(true) || is_bot(&author),
        asked,
        branch: text(pr, "headRefName").unwrap_or("").to_string(),
        fork: flag(pr, "isCrossRepository"),
        size: pr.get("additions").and_then(Value::as_u64).zip(pr.get("deletions").and_then(Value::as_u64)),
        updated: text(pr, "updatedAt").and_then(parse_time).map(|s| s * 1000),
        author: author.strip_prefix("app/").map_or(author.clone(), str::to_string),
        info,
    })
}

// ---- GitLab ----------------------------------------------------------------------------------------------------------------------

fn gitlab(root: &Path, origin: &Origin, timeout: Duration) -> Result<Listed, ForgeError> {
    let (host, path) = gitlab_place(origin);
    let (args, body) = graphql_call(&host, GITLAB_QUERY, json!({ "fullPath": path }));
    let answer = extra(glab_run(root, origin, &args, timeout, Some(body)))?;
    if let Some(answer) = answer.filter(|a| nodes(a, "/errors").is_empty() && a.get("data").is_some_and(Value::is_object)) {
        let Some(me) = answer.pointer("/data/currentUser/username").and_then(Value::as_str) else { return Err(ForgeError::NotLoggedIn(Forge::Gitlab, host)) };
        let Some(list) = answer.pointer("/data/project/mergeRequests") else { return Err(ForgeError::NotFound(Forge::Gitlab)) };
        let requests = nodes(list, "/nodes").iter().map(|node| graphql_request(node, &host, me)).collect::<Result<_, _>>()?;
        return Ok(Listed { forge: Forge::Gitlab, requests, more: list.pointer("/pageInfo/hasNextPage").and_then(Value::as_bool) == Some(true) });
    }
    // The host does not take the query: the plain list, and who is asking.
    let args: Vec<String> = ["mr", "list", "-R", &origin.repo_arg, "--per-page", &LIMIT.to_string(), "--output", "json"].map(String::from).to_vec();
    let found = gitlab_mrs(&glab(root, origin, &args, timeout)?)?;
    let me = if found.is_empty() { None } else { watch::viewer(root, origin, timeout)? };
    let requests = found.iter().map(|mr| rest_request(mr, &host, me.as_deref())).collect::<Result<_, _>>()?;
    Ok(Listed { forge: Forge::Gitlab, requests, more: found.len() >= LIMIT })
}

fn graphql_request(node: &Value, host: &str, me: &str) -> Result<OpenRequest, ForgeError> {
    let mut mr = watch::rest_shape(node, 0);
    mr["head_pipeline"] = node.get("headPipeline").cloned().unwrap_or(Value::Null);
    let project = |key: &str| node.get(key).and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()));
    if let (Some(source), Some(target)) = (project("sourceProjectId"), project("targetProjectId")) {
        mr["source_project_id"] = json!(source);
        mr["target_project_id"] = json!(target);
    }
    let approvals = node.get("approved").map(|a| json!({ "approved": a }));
    // A reviewer who has said something is not waited for, until they are asked again (GitLab then says UNREVIEWED).
    let asked = nodes(node, "/reviewers/nodes").iter().any(|r| {
        let said = r.pointer("/mergeRequestInteraction/reviewState").and_then(Value::as_str).unwrap_or("");
        same(text(r, "username").unwrap_or(""), Some(me)) && !["REVIEWED", "APPROVED", "REQUESTED_CHANGES"].contains(&said)
    });
    let mut request = rest_request_of(&mr, approvals.as_ref(), host, Some(me))?;
    request.asked = asked;
    request.size = node.pointer("/diffStatsSummary/additions").and_then(Value::as_u64).zip(node.pointer("/diffStatsSummary/deletions").and_then(Value::as_u64));
    if nodes(node, "/reviewers/nodes").iter().any(|r| r.pointer("/mergeRequestInteraction/reviewState").and_then(Value::as_str) == Some("REQUESTED_CHANGES")) {
        request.info.review = super::Review::ChangesRequested;
    }
    Ok(request)
}

fn rest_request(mr: &Value, host: &str, me: Option<&str>) -> Result<OpenRequest, ForgeError> {
    rest_request_of(mr, None, host, me)
}

fn rest_request_of(mr: &Value, approvals: Option<&Value>, host: &str, me: Option<&str>) -> Result<OpenRequest, ForgeError> {
    let author = mr.pointer("/author/username").and_then(Value::as_str).unwrap_or("").to_string();
    Ok(OpenRequest {
        info: gitlab_request(mr, None, approvals, host)?,
        mine: same(&author, me),
        bot: is_bot(&author),
        asked: nodes(mr, "/reviewers").iter().any(|r| same(text(r, "username").unwrap_or(""), me)),
        branch: text(mr, "source_branch").unwrap_or("").to_string(),
        fork: same_project(mr) == Some(false),
        size: None,
        updated: text(mr, "updated_at").and_then(parse_time).map(|s| s * 1000),
        author,
    })
}
