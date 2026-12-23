//! What was merged in a checkout's repository since a moment, for the Repositories page: one list call, titles and authors only.
//!
//! GitHub: `gh pr list --state merged --search "merged:>=…"` (VERIFIED against gh 2.104.0 and a real run on cli/cli). GitLab: one GraphQL query, and where the host refuses it the documented
//! `GET /projects/:id/merge_requests?state=merged&updated_after=…`, whose answers are held to the moment they were merged. NOT VERIFIED AGAINST A REAL `glab`.
//!
//! READ-ONLY, as the rest of `forge`.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use super::open_requests::{is_bot, nodes};
use super::{Forge, ForgeError, Origin, encode_path, extra, gitlab_get, gitlab_mrs, gitlab_place, glab, glab_run, graphql_call, host_of, origin_of, parse_time, safe_url, text, tool};

/// The most one look lists.
pub const LIMIT: usize = 50;

const GITLAB_QUERY: &str = "query($fullPath: ID!, $since: Time!) {
  project(fullPath: $fullPath) {
    mergeRequests(state: merged, mergedAfter: $since, first: 50, sort: MERGED_AT_DESC) {
      nodes { iid title webUrl mergedAt author { username } }
      pageInfo { hasNextPage }
    }
  }
}";

/// One merged request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergedRequest {
    pub number: u64,
    pub title: String,
    pub author: String,
    /// A program opened it.
    pub bot: bool,
    /// When it was merged (ms since the epoch).
    pub at: i64,
    /// Its page, where that is `https://` on the origin's own host.
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merged {
    pub forge: Forge,
    /// The newest first.
    pub requests: Vec<MergedRequest>,
    /// There are more than [`LIMIT`].
    pub more: bool,
}

/// What was merged since `since` (ms since the epoch) in the repository `root` is a checkout of. `Ok(None)`: its `origin` is on neither GitHub nor GitLab.
pub fn merged_requests(root: &Path, since: i64, timeout: Duration) -> Result<Option<Merged>, ForgeError> {
    let Some(origin) = origin_of(root, timeout)? else { return Ok(None) };
    // To the second: GitHub's search takes no fraction.
    let from = format!("{}Z", crate::store::iso_from_millis(since).split('.').next().unwrap_or_default());
    let (found, more) = match origin.forge {
        Forge::Github => github(root, &origin, &from, timeout)?,
        Forge::Gitlab => gitlab(root, &origin, &from, timeout)?,
    };
    let host = host_of(&origin);
    let mut requests: Vec<MergedRequest> = found.iter().filter_map(|v| request(v, &host)).filter(|m| m.at >= since).collect();
    requests.sort_by_key(|m| std::cmp::Reverse(m.at));
    Ok(Some(Merged { forge: origin.forge, requests, more }))
}

fn github(root: &Path, origin: &Origin, from: &str, timeout: Duration) -> Result<(Vec<Value>, bool), ForgeError> {
    let (search, limit) = (format!("merged:>={from} sort:updated-desc"), (LIMIT + 1).to_string());
    let args = ["pr", "list", "-R", &origin.repo_arg, "--state", "merged", "--search", &search, "--limit", &limit, "--json", "number,title,url,author,mergedAt"].map(String::from);
    let printed = tool(Forge::Github, &host_of(origin), root, &args, timeout)?;
    let mut found: Vec<Value> = serde_json::from_str(&printed).map_err(|_| ForgeError::Failed("gh did not print JSON for the merged pull requests".to_string()))?;
    let more = found.len() > LIMIT;
    found.truncate(LIMIT);
    Ok((found, more))
}

fn gitlab(root: &Path, origin: &Origin, from: &str, timeout: Duration) -> Result<(Vec<Value>, bool), ForgeError> {
    let (host, path) = gitlab_place(origin);
    let (args, body) = graphql_call(&host, GITLAB_QUERY, json!({ "fullPath": path, "since": from }));
    let answer = extra(glab_run(root, origin, &args, timeout, Some(body)))?;
    if let Some(answer) = answer.filter(|a| nodes(a, "/errors").is_empty() && a.get("data").is_some_and(Value::is_object)) {
        let Some(list) = answer.pointer("/data/project/mergeRequests") else { return Err(ForgeError::NotFound(Forge::Gitlab)) };
        return Ok((nodes(list, "/nodes").to_vec(), list.pointer("/pageInfo/hasNextPage").and_then(Value::as_bool) == Some(true)));
    }
    let query = format!("projects/{}/merge_requests?state=merged&updated_after={}&order_by=updated_at&sort=desc&per_page={LIMIT}", encode_path(&path), encode_path(from));
    let found = gitlab_mrs(&glab(root, origin, &gitlab_get(&host, &query), timeout)?)?;
    let more = found.len() >= LIMIT;
    Ok((found, more))
}

/// One of any of the three answers: they differ in the names of their fields only.
fn request(v: &Value, host: &str) -> Option<MergedRequest> {
    let either = |keys: [&str; 2]| keys.into_iter().find_map(|k| text(v, k));
    let number = v.get("number").or_else(|| v.get("iid")).and_then(|n| n.as_u64().or_else(|| n.as_str()?.parse().ok()))?;
    let author = v.pointer("/author/login").or_else(|| v.pointer("/author/username")).and_then(Value::as_str).unwrap_or("");
    let url = text(v, "url").or_else(|| either(["webUrl", "web_url"]));
    Some(MergedRequest {
        number,
        title: text(v, "title").unwrap_or("").to_string(),
        bot: v.pointer("/author/is_bot").and_then(Value::as_bool) == Some(true) || is_bot(author),
        author: author.strip_prefix("app/").unwrap_or(author).to_string(),
        at: either(["mergedAt", "merged_at"]).and_then(parse_time)? * 1000,
        url: url.and_then(|u| safe_url(u, host)).map(str::to_string),
    })
}
