//! The review threads of one request ("discussion"), read-only: who said what under which line, and whether it is resolved.
//!
//! READ-ONLY like the rest of `forge`: `glab api --method GET …/discussions` and one `gh api graphql` *query*. Every text and name is the forge's
//! and untrusted: a note's body is markdown text capped at [`NOTE_MAX`] bytes, a login is one line, system notes are dropped, nothing is fetched.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use super::details::{cap_text, json, line, parse_time};
use super::{ForgeError, TIMEOUT, encode_path, gitlab_get, gitlab_place, glab, host_of, origin_of, text, tool};
use rundr_git::change::Origin;
use rundr_git::model::Forge;

/// The most of one note kept, in bytes (cut at a character boundary).
pub const NOTE_MAX: usize = 20 * 1024;
/// The threads asked of the forge in one page.
pub const PER_PAGE: u32 = 100;
/// The pages read before giving up: [`Discussions::truncated`] says so.
pub const PAGES_MAX: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    Resolved,
    Unresolved,
    /// A thread the forge does not let anyone resolve (a plain comment).
    NotResolvable,
}

/// Which side of a diff a line number is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// The added or unchanged line at the head.
    New,
    /// The removed line, numbered at the base.
    Old,
}

/// Where a thread was made: the file, the line on one side, an optional range and the commits it was made against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    /// The file's path at the head the thread was made against (the new path where there are two).
    pub path: String,
    /// The file's path at the base, where the forge says it.
    pub old_path: Option<String>,
    pub side: Side,
    /// The line, numbered on `side` (the last line of a range); none for a thread on the whole file.
    pub line: Option<u32>,
    /// The first line of a range, on the same side; always below `line`.
    pub start: Option<u32>,
    pub base_sha: Option<String>,
    pub start_sha: Option<String>,
    pub head_sha: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    /// One line, no control characters; empty where the forge gave none.
    pub author: String,
    /// Unix seconds.
    pub created_at: Option<i64>,
    /// Markdown text, at most [`NOTE_MAX`] bytes.
    pub body: String,
    pub body_cut: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    pub id: String,
    pub resolution: Resolution,
    /// At least one: system notes are not here.
    pub notes: Vec<Note>,
    /// None: a thread on the request as a whole.
    pub position: Option<Position>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discussions {
    pub number: u64,
    pub forge: Forge,
    /// In the forge's order (oldest first).
    pub threads: Vec<Thread>,
    /// More threads (or notes in a thread) than were read: [`PAGES_MAX`] pages, or a thread with more notes than one page holds.
    pub truncated: bool,
}

impl Discussions {
    pub fn unresolved(&self) -> usize {
        self.threads.iter().filter(|t| t.resolution == Resolution::Unresolved).count()
    }
}

/// The threads of request `number` (a pull request on GitHub, a merge request's iid on GitLab) of the checkout at `root`. Read-only.
pub fn discussions(root: &Path, number: u64) -> Result<Discussions, ForgeError> {
    discussions_within(root, number, TIMEOUT)
}

/// [`discussions`] with the time one child may take (tests shorten it).
pub fn discussions_within(root: &Path, number: u64, timeout: Duration) -> Result<Discussions, ForgeError> {
    let Some(origin) = origin_of(root, timeout)? else { return Err(ForgeError::Failed("this checkout has no GitHub or GitLab origin".to_string())) };
    discussions_of(root, &origin, number, timeout)
}

/// [`discussions`] for a known origin.
pub fn discussions_of(root: &Path, origin: &Origin, number: u64, timeout: Duration) -> Result<Discussions, ForgeError> {
    let (threads, truncated) = match origin.forge {
        Forge::Github => github_threads(root, origin, number, timeout)?,
        Forge::Gitlab => gitlab_threads(root, origin, number, timeout)?,
    };
    Ok(Discussions { number, forge: origin.forge, threads, truncated })
}

fn note_of(id: String, login: Option<&str>, created: Option<&str>, body: Option<&str>) -> Note {
    let (body, body_cut) = cap_text(body.unwrap_or(""), NOTE_MAX);
    Note { id, author: line(login), created_at: created.and_then(parse_time), body, body_cut }
}

fn number_of(v: Option<&Value>) -> Option<u32> {
    v.and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
}

fn sha_of(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from)
}

/// A range's first line is kept only where it is above the last: a forge that says otherwise is not believed.
fn below(start: Option<u32>, line: Option<u32>) -> Option<u32> {
    start.filter(|s| line.is_some_and(|l| *s < l))
}

// ---- GitLab ------------------------------------------------------------------------------------------------------------------------
//
// NOT VERIFIED AGAINST A REAL GitLab: the shape is GitLab's documented discussions API and t3code's `RawDiscussionNoteSchema`
// (MIT, T3 Tools Inc.: `packages/source-control-gitlab`), which runs it in production. Every field is optional.

/// The position of a discussion's first note: a text position has a line on one side, a file or image position has none, any other type says
/// nothing about where.
fn gitlab_position(first: &Value) -> Option<Position> {
    let p = first.get("position").filter(|p| p.is_object())?;
    let (side, line, start) = match text(p, "position_type").unwrap_or("text") {
        "text" => {
            let range = |key: &str| number_of(p.pointer(&format!("/line_range/start/{key}")));
            if let Some(n) = number_of(p.get("new_line")) {
                (Side::New, Some(n), below(range("new_line"), Some(n)))
            } else if let Some(n) = number_of(p.get("old_line")) {
                (Side::Old, Some(n), below(range("old_line"), Some(n)))
            } else {
                (Side::New, None, None)
            }
        }
        "file" | "image" => (Side::New, None, None),
        _ => return None,
    };
    let path_of = |key: &str| text(p, key).filter(|s| !s.is_empty()).map(String::from);
    let (new_path, old_path) = (path_of("new_path"), path_of("old_path"));
    Some(Position {
        path: new_path.or_else(|| old_path.clone())?,
        old_path,
        side,
        line,
        start,
        base_sha: sha_of(p.get("base_sha")),
        start_sha: sha_of(p.get("start_sha")),
        head_sha: sha_of(p.get("head_sha")),
    })
}

fn gitlab_thread(discussion: &Value) -> Option<Thread> {
    let raw = discussion.get("notes").and_then(Value::as_array)?;
    let kept: Vec<&Value> = raw.iter().filter(|n| n.is_object() && n.get("system").and_then(Value::as_bool) != Some(true)).collect();
    let first = *kept.first()?;
    let position = gitlab_position(first);
    let resolvable = first.get("resolvable").and_then(Value::as_bool) == Some(true);
    if position.is_none() && !resolvable {
        return None;
    }
    let resolution = match (resolvable, first.get("resolved").and_then(Value::as_bool) == Some(true)) {
        (false, _) => Resolution::NotResolvable,
        (true, true) => Resolution::Resolved,
        (true, false) => Resolution::Unresolved,
    };
    let id = |v: &Value| match v.get("id") {
        Some(Value::String(s)) => line(Some(s)),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    let notes = kept.iter().map(|n| note_of(id(n), n.pointer("/author/username").and_then(Value::as_str), text(n, "created_at"), text(n, "body"))).collect();
    Some(Thread { id: id(discussion), resolution, notes, position })
}

/// The length of the page as the forge sent it (what ends the paging) and the threads in it.
fn parse_gitlab(raw: &str) -> Result<(usize, Vec<Thread>), ForgeError> {
    let value = json(raw, "glab")?;
    let Some(list) = value.as_array() else { return Err(ForgeError::Failed("glab did not print a list of discussions".to_string())) };
    Ok((list.len(), list.iter().filter_map(gitlab_thread).collect()))
}

/// Pages of [`PER_PAGE`] until a short one; [`PAGES_MAX`] full pages are cut off (and say so).
fn gitlab_threads(root: &Path, origin: &Origin, iid: u64, timeout: Duration) -> Result<(Vec<Thread>, bool), ForgeError> {
    let (host, path) = gitlab_place(origin);
    let mut threads = Vec::new();
    for page in 1..=PAGES_MAX {
        let url = format!("projects/{}/merge_requests/{iid}/discussions?per_page={PER_PAGE}&page={page}", encode_path(&path));
        let (len, found) = parse_gitlab(&glab(root, origin, &gitlab_get(&host, &url), timeout)?)?;
        threads.extend(found);
        if len < PER_PAGE as usize {
            return Ok((threads, false));
        }
    }
    Ok((threads, true))
}

// ---- GitHub ------------------------------------------------------------------------------------------------------------------------

/// The review threads of a pull request, a hundred at a time, each with its first hundred comments. VERIFIED against gh 2.104.0 and real
/// pull requests of cli/cli (see `tests/fixtures/gh/`). `headRefOid` is not used for placing: a thread carries the commit it stands at.
const THREADS_QUERY: &str = "query($owner: String!, $name: String!, $number: Int!, $after: String) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      headRefOid
      reviewThreads(first: 100, after: $after) {
        pageInfo { hasNextPage endCursor }
        nodes {
          id isResolved isOutdated path line originalLine startLine originalStartLine diffSide startDiffSide subjectType
          comments(first: 100) {
            pageInfo { hasNextPage }
            nodes { id author { login } createdAt body commit { oid } originalCommit { oid } }
          }
        }
      }
    }
  }
}";

/// What one page of threads holds.
struct GithubPage {
    threads: Vec<Thread>,
    /// A thread has more comments than the page asked for.
    cut: bool,
    /// The cursor of the next page, where there is one.
    next: Option<String>,
}

fn github_thread(t: &Value) -> Option<(Thread, bool)> {
    let comments = t.pointer("/comments/nodes").and_then(Value::as_array)?;
    let comments: Vec<&Value> = comments.iter().filter(|c| c.is_object()).collect();
    let first = *comments.first()?;
    let oid = |c: &Value, key: &str| sha_of(c.pointer(&format!("/{key}/oid")));
    let (at, start, head_sha) = match number_of(t.get("line")) {
        Some(l) => (Some(l), number_of(t.get("startLine")), oid(first, "commit")),
        None => (number_of(t.get("originalLine")), number_of(t.get("originalStartLine")), oid(first, "originalCommit").or_else(|| oid(first, "commit"))),
    };
    let (at, start) = if text(t, "subjectType") == Some("FILE") { (None, None) } else { (at, below(start, at)) };
    let position = text(t, "path").filter(|p| !p.is_empty()).map(|path| Position {
        path: path.to_string(),
        old_path: None,
        side: if text(t, "diffSide") == Some("LEFT") { Side::Old } else { Side::New },
        line: at,
        start,
        base_sha: None,
        start_sha: None,
        head_sha,
    });
    let notes = comments
        .iter()
        .map(|c| note_of(line(text(c, "id")), c.pointer("/author/login").and_then(Value::as_str), text(c, "createdAt"), text(c, "body")))
        .collect();
    let resolution = if t.get("isResolved").and_then(Value::as_bool) == Some(true) { Resolution::Resolved } else { Resolution::Unresolved };
    let cut = t.pointer("/comments/pageInfo/hasNextPage").and_then(Value::as_bool) == Some(true);
    Some((Thread { id: line(text(t, "id")), resolution, notes, position }, cut))
}

fn parse_github(raw: &str) -> Result<GithubPage, ForgeError> {
    let response = json(raw, "gh")?;
    if let Some(errors) = response.get("errors").and_then(Value::as_array).filter(|e| !e.is_empty()) {
        let message = errors.iter().find_map(|e| text(e, "message")).unwrap_or("");
        return Err(if message.to_lowercase().contains("could not resolve to a") { ForgeError::NotFound(Forge::Github) } else { ForgeError::Failed(format!("gh: {}", line(Some(message)))) });
    }
    let Some(pr) = response.pointer("/data/repository/pullRequest").filter(|p| p.is_object()) else { return Err(ForgeError::NotFound(Forge::Github)) };
    let nodes = pr.pointer("/reviewThreads/nodes").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let (mut threads, mut cut) = (Vec::new(), false);
    for (thread, more) in nodes.iter().filter_map(github_thread) {
        threads.push(thread);
        cut |= more;
    }
    let more_pages = pr.pointer("/reviewThreads/pageInfo/hasNextPage").and_then(Value::as_bool) == Some(true);
    let next = pr.pointer("/reviewThreads/pageInfo/endCursor").and_then(Value::as_str).filter(|c| more_pages && !c.is_empty()).map(String::from);
    // More pages and no cursor to ask for them: the rest cannot be read.
    Ok(GithubPage { cut: cut || (more_pages && next.is_none()), threads, next })
}

/// `owner/name` of a GitHub origin (`repo_arg` is `owner/name`, or `host/owner/name` for an enterprise host).
fn github_slug(origin: &Origin) -> Option<(&str, &str)> {
    let parts: Vec<&str> = origin.repo_arg.split('/').collect();
    match parts.as_slice() {
        [owner, name] | [_, owner, name] => Some((owner, name)),
        _ => None,
    }
}

fn github_threads(root: &Path, origin: &Origin, number: u64, timeout: Duration) -> Result<(Vec<Thread>, bool), ForgeError> {
    let host = host_of(origin);
    let Some((owner, name)) = github_slug(origin) else { return Err(ForgeError::Failed(format!("{} is not a GitHub repository", origin.repo_arg))) };
    let (mut threads, mut truncated, mut after) = (Vec::new(), false, None::<String>);
    for _ in 0..PAGES_MAX {
        let mut args = vec!["api".to_string()];
        if host != "github.com" {
            args.extend(["--hostname".to_string(), host.clone()]);
        }
        args.extend(["graphql", "-f", &format!("query={THREADS_QUERY}"), "-f", &format!("owner={owner}"), "-f", &format!("name={name}"), "-F", &format!("number={number}")].map(String::from));
        if let Some(cursor) = &after {
            args.extend(["-f".to_string(), format!("after={cursor}")]);
        }
        let page = parse_github(&tool(Forge::Github, &host, root, &args, timeout)?)?;
        threads.extend(page.threads);
        truncated |= page.cut;
        match page.next {
            Some(cursor) => after = Some(cursor),
            None => return Ok((threads, truncated)),
        }
    }
    Ok((threads, true))
}
