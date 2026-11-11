//! GitLab through `glab api`: the merge requests of a source branch, one request in full, and its
//! discussions. The shapes are GitLab's documented REST ones (merge requests API, discussions API); `glab
//! api` prints them unchanged. The project is always the one of the item's `origin` URL, named in the endpoint.
//!
//! NOT RUN AGAINST A LIVE GITLAB: `glab` is not installed where this was written. The parsing is tested on
//! documented example shapes only.

use crate::exec::{self, TIMEOUT};
use crate::feedback::{Note, Thread, ThreadSide};
use crate::remote::Remote;
use crate::review::{Approval, CheckState, Checks, Facts, Lifecycle, Mergeable, Review};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
struct Mr {
    iid: u64,
    title: String,
    state: String,
    #[serde(default)]
    draft: bool,
    /// The older name of `draft`.
    #[serde(default)]
    work_in_progress: bool,
    web_url: String,
    detailed_merge_status: Option<String>,
    merge_status: Option<String>,
    has_conflicts: Option<bool>,
    head_pipeline: Option<Pipeline>,
    pipeline: Option<Pipeline>,
    #[serde(default)]
    target_branch: String,
}

#[derive(Deserialize)]
struct Pipeline {
    status: String,
}

/// The iid of the request to follow among the requests of one source branch: an open one, else the latest.
/// Requests from forks are not the item's: they list under the target project too, with another source
/// project (`source_project_id != target_project_id`), and may use the same branch name. `None`: the branch has none.
pub fn pick_request(list: &str) -> Result<Option<u64>, String> {
    #[derive(Deserialize)]
    struct Row {
        iid: u64,
        state: String,
        source_project_id: Option<u64>,
        target_project_id: Option<u64>,
    }
    let rows: Vec<Row> = serde_json::from_str(list).map_err(|e| format!("unexpected `glab api` output for the merge request list: {e}"))?;
    // The list is newest first (`order_by=updated_at`).
    let own = |r: &&Row| r.source_project_id.is_none() || r.source_project_id == r.target_project_id;
    Ok(rows.iter().filter(own).find(|r| r.state == "opened").or(rows.iter().find(own)).map(|r| r.iid))
}

/// The pipeline's status as a check state; a request has one pipeline, so there are no counts.
fn checks_of(status: Option<&str>) -> Checks {
    let state = match status {
        None => CheckState::None,
        Some("success" | "skipped" | "manual") => CheckState::Passing,
        Some("failed" | "canceled" | "canceling") => CheckState::Failing,
        Some(_) => CheckState::Pending,
    };
    Checks { state, passed: 0, failed: 0, pending: 0 }
}

/// A review from one merge request (`GET /projects/:id/merge_requests/:iid`) and its unresolved thread count.
pub fn parse_review(mr: &str, unresolved: u32) -> Result<Review, String> {
    let m: Mr = serde_json::from_str(mr).map_err(|e| format!("unexpected `glab api` output for the merge request: {e}"))?;
    // `locked` is the moment while GitLab is merging it: not closed, and not yet merged.
    let lifecycle = match m.state.as_str() {
        "merged" => Lifecycle::Merged,
        "closed" => Lifecycle::Closed,
        _ => Lifecycle::Open,
    };
    let detailed = m.detailed_merge_status.as_deref();
    let mergeable = match (detailed, m.merge_status.as_deref()) {
        _ if m.state == "locked" => Mergeable::Unknown,
        (Some("mergeable"), _) => Mergeable::Yes,
        (Some("checking" | "unchecked" | "preparing"), _) => Mergeable::Unknown,
        (Some(_), _) => Mergeable::No,
        // Older GitLab: no detailed status.
        (None, _) if m.has_conflicts == Some(true) => Mergeable::No,
        (None, Some("can_be_merged")) => Mergeable::Yes,
        (None, Some("checking" | "unchecked")) | (None, None) => Mergeable::Unknown,
        (None, Some(_)) => Mergeable::No,
    };
    let approval = match detailed {
        Some("not_approved") => Approval::Needed,
        Some("requested_changes") => Approval::ChangesRequested,
        _ => Approval::Clear,
    };
    let pipeline = m.head_pipeline.as_ref().or(m.pipeline.as_ref()).map(|p| p.status.as_str());
    Ok(Review::from_facts(Facts {
        lifecycle,
        number: m.iid,
        title: m.title,
        url: m.web_url,
        draft: m.draft || m.work_in_progress || detailed == Some("draft_status"),
        unresolved,
        checks: checks_of(pipeline),
        approval,
        approved_by: Vec::new(),
        mergeable,
        target: m.target_branch,
    }))
}

/// What the request says about which one it is, beyond what a review shows.
pub struct Meta {
    /// The head commit, to pin a merge to what was looked at.
    pub head: String,
    /// Unix seconds when a merged or closed request ended; `None` while open.
    pub ended: Option<u64>,
    /// Merge-when-pipeline-succeeds, auto-merge or a merge train entry is armed on it.
    pub auto_merge: bool,
}

pub fn parse_meta(mr: &str) -> Result<Meta, String> {
    #[derive(Deserialize)]
    struct M {
        #[serde(default)]
        sha: String,
        state: String,
        merged_at: Option<String>,
        closed_at: Option<String>,
        #[serde(default)]
        merge_when_pipeline_succeeds: bool,
        #[serde(default)]
        auto_merge_enabled: bool,
    }
    let m: M = serde_json::from_str(mr).map_err(|e| format!("unexpected `glab api` output for the merge request: {e}"))?;
    let ended = match m.state.as_str() {
        "merged" => m.merged_at.as_deref().and_then(crate::time::parse_unix),
        "closed" => m.closed_at.as_deref().and_then(crate::time::parse_unix),
        _ => None,
    };
    Ok(Meta { head: m.sha, ended, auto_merge: m.merge_when_pipeline_succeeds || m.auto_merge_enabled })
}

/// The unresolved threads in the output of `glab api --paginate …/discussions`: one array, or one per page.
/// A thread is unresolved when one of its resolvable notes is; system notes ("added 2 commits") are skipped.
///
/// `head` is the request's head commit now. GitLab's API says where a note was written (`position`, with the head commit
/// of the request at that time) and not whether the code has moved since, so a note written on another head is
/// `outdated`: its line number is of an older push. A note on a removed line has only an old line number: it is on
/// the old side. GitLab gives no text of the commented line, so there is no anchor.
pub fn parse_discussions(pages: &str, head: &str) -> Result<Vec<Thread>, String> {
    #[derive(Deserialize)]
    struct Discussion {
        notes: Vec<N>,
    }
    #[derive(Deserialize)]
    struct N {
        #[serde(default)]
        body: String,
        author: Option<Author>,
        #[serde(default)]
        system: bool,
        #[serde(default)]
        resolvable: bool,
        resolved: Option<bool>,
        position: Option<Position>,
    }
    #[derive(Deserialize)]
    struct Author {
        username: String,
    }
    #[derive(Deserialize)]
    struct Position {
        new_path: Option<String>,
        old_path: Option<String>,
        new_line: Option<u32>,
        old_line: Option<u32>,
        head_sha: Option<String>,
    }
    let mut out = Vec::new();
    for page in serde_json::Deserializer::from_str(pages).into_iter::<Vec<Discussion>>() {
        for d in page.map_err(|e| format!("unexpected `glab api` output for the discussions: {e}"))? {
            if !d.notes.iter().any(|n| n.resolvable && n.resolved != Some(true)) {
                continue;
            }
            let at = d.notes.iter().find_map(|n| n.position.as_ref());
            let old_only = at.is_some_and(|p| p.new_line.is_none() && p.old_line.is_some());
            let written_on = at.and_then(|p| p.head_sha.as_deref()).unwrap_or_default();
            out.push(Thread {
                path: at.and_then(|p| if old_only { p.old_path.clone() } else { p.new_path.clone().or_else(|| p.old_path.clone()) }),
                line: at.and_then(|p| p.new_line.or(p.old_line)),
                side: if old_only { ThreadSide::Old } else { ThreadSide::New },
                outdated: !written_on.is_empty() && !head.is_empty() && written_on != head,
                anchor: None,
                notes: d.notes.into_iter().filter(|n| !n.system).map(|n| Note { author: n.author.map(|a| a.username).unwrap_or_else(|| "ghost".into()), body: n.body }).collect(),
            });
        }
    }
    Ok(out)
}

/// A query-string value with everything but unreserved characters percent-encoded (`feat/x` → `feat%2Fx`).
pub fn encode(s: &str) -> String {
    s.bytes().fold(String::new(), |mut out, b| {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out += &format!("%{b:02X}");
        }
        out
    })
}

/// `projects/<url-encoded path>`: the project of the remote the item was started from. Never `:id`, which is
/// whatever `glab` picks as the base repository of the folder (it prefers an `upstream` or `gitlab` remote to `origin`).
fn project(remote: &Remote) -> String {
    format!("projects/{}", encode(&remote.path))
}

fn api(worktree: &Path, remote: &Remote, endpoint: &str, paginate: bool) -> Result<String, String> {
    let mut args = vec!["api", "--hostname", remote.host.as_str()];
    if paginate {
        args.push("--paginate");
    }
    args.push(endpoint);
    exec::run_ok("glab", &args, Some(worktree), TIMEOUT)
}

/// The merge request to follow for a source branch, as `GET …/merge_requests/:iid` printed it; `None`: no
/// request. Two calls: the list finds the iid, and only the single request carries the pipeline.
pub fn request(worktree: &Path, remote: &Remote, branch: &str) -> Result<Option<String>, String> {
    let list = api(worktree, remote, &format!("{}/merge_requests?source_branch={}&order_by=updated_at&sort=desc&per_page=20", project(remote), encode(branch)), false)?;
    let Some(iid) = pick_request(&list)? else { return Ok(None) };
    api(worktree, remote, &format!("{}/merge_requests/{iid}", project(remote)), false).map(Some)
}

/// The unresolved threads of a request.
pub fn threads(worktree: &Path, remote: &Remote, iid: u64, head: &str) -> Result<Vec<Thread>, String> {
    parse_discussions(&api(worktree, remote, &format!("{}/merge_requests/{iid}/discussions?per_page=100", project(remote)), true)?, head)
}

/// Asks GitLab to merge the request now, and only if its head is still `head` (the commit that was looked at).
/// `glab` would otherwise turn the merge into auto-merge whenever a pipeline is running, which is not a merge;
/// the caller checks afterwards what happened. Returns what `glab` said.
pub fn merge(worktree: &Path, remote: &Remote, iid: u64, head: &str) -> Result<String, String> {
    let repo = format!("https://{}/{}", remote.host, remote.path);
    let out = exec::run("glab", &["mr", "merge", &iid.to_string(), "-R", &repo, "--sha", head, "--auto-merge=false", "--yes"], Some(worktree), TIMEOUT)?;
    let said = format!("{}\n{}", out.stdout.trim(), out.stderr.trim()).trim().to_owned();
    if out.ok { Ok(said) } else { Err(format!("`glab mr merge` failed: {said}")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::{CheckState, ReviewState};

    // The shape of GitLab's documented `GET /projects/:id/merge_requests/:iid` response, cut to what is read.
    fn mr(state: &str, detailed: &str, pipeline: &str) -> String {
        format!(
            r#"{{"id":155016530,"iid":12,"project_id":3,"title":"Fix login","state":"{state}","draft":false,"work_in_progress":false,
            "web_url":"https://gitlab.example.com/group/app/-/merge_requests/12","merge_status":"can_be_merged",
            "detailed_merge_status":"{detailed}","has_conflicts":false,"blocking_discussions_resolved":true,
            "head_pipeline":{{"id":1,"status":"{pipeline}"}},"user_notes_count":1}}"#
        )
    }

    // The documented discussions response: a resolved diff thread, an open one, a system note, a plain comment.
    const DISCUSSIONS: &str = r#"[
      {"id":"a1","individual_note":false,"notes":[
        {"id":1,"type":"DiffNote","body":"Resolved already","author":{"username":"ann"},"system":false,"resolvable":true,"resolved":true,
         "position":{"new_path":"src/old.rs","old_path":"src/old.rs","new_line":3,"old_line":null}}]},
      {"id":"b2","individual_note":false,"notes":[
        {"id":2,"type":"DiffNote","body":"Use `?` here.","author":{"username":"bob"},"system":false,"resolvable":true,"resolved":false,
         "position":{"new_path":"src/x.rs","old_path":"src/x.rs","new_line":42,"old_line":null,"head_sha":"h2"}},
        {"id":3,"type":"DiffNote","body":"Done, pushed.","author":{"username":"ann"},"system":false,"resolvable":true,"resolved":false,
         "position":{"new_path":"src/x.rs","old_path":"src/x.rs","new_line":42,"old_line":null,"head_sha":"h2"}}]},
      {"id":"e5","individual_note":false,"notes":[
        {"id":6,"type":"DiffNote","body":"Why delete this?","author":{"username":"bob"},"system":false,"resolvable":true,"resolved":false,
         "position":{"new_path":"src/gone.rs","old_path":"src/gone.rs","new_line":null,"old_line":9,"head_sha":"h2"}}]},
      {"id":"f6","individual_note":false,"notes":[
        {"id":7,"type":"DiffNote","body":"From an older push","author":{"username":"bob"},"system":false,"resolvable":true,"resolved":false,
         "position":{"new_path":"src/x.rs","old_path":"src/x.rs","new_line":5,"old_line":null,"head_sha":"h1"}}]},
      {"id":"c3","individual_note":true,"notes":[
        {"id":4,"type":null,"body":"added 2 commits","author":{"username":"ann"},"system":true,"resolvable":false,"resolved":null}]},
      {"id":"d4","individual_note":true,"notes":[
        {"id":5,"type":null,"body":"Nice work","author":{"username":"cy"},"system":false,"resolvable":false,"resolved":null}]}
    ]"#;

    #[test]
    fn only_resolvable_unresolved_discussions_are_threads_and_system_notes_are_dropped() {
        let t = parse_discussions(DISCUSSIONS, "h2").unwrap();
        assert_eq!(t.len(), 3);
        assert_eq!((t[0].path.as_deref(), t[0].line, t[0].side, t[0].outdated), (Some("src/x.rs"), Some(42), ThreadSide::New, false));
        assert_eq!(t[0].notes.iter().map(|n| n.author.as_str()).collect::<Vec<_>>(), vec!["bob", "ann"]);
        // Pages arrive as separate arrays when `glab` paginates.
        let two = format!("{DISCUSSIONS}{DISCUSSIONS}");
        assert_eq!(parse_discussions(&two, "h2").unwrap().len(), 6);
        assert!(parse_discussions("[]", "h2").unwrap().is_empty());
    }

    #[test]
    fn a_note_on_a_removed_line_is_on_the_old_side_and_one_written_on_another_push_is_outdated() {
        let t = parse_discussions(DISCUSSIONS, "h2").unwrap();
        assert_eq!((t[1].path.as_deref(), t[1].line, t[1].side), (Some("src/gone.rs"), Some(9), ThreadSide::Old), "an old line number is of the old file");
        assert_eq!((t[2].line, t[2].outdated), (Some(5), true), "its head commit is not the request's");
        assert!(parse_discussions(DISCUSSIONS, "").unwrap().iter().all(|t| !t.outdated), "the request's head not known: nothing is called outdated on a guess");
    }

    #[test]
    fn detailed_merge_status_decides_ready_and_what_blocks() {
        let state = |detailed: &str, pipeline: &str, threads: u32| parse_review(&mr("opened", detailed, pipeline), threads).unwrap().state;
        assert_eq!(state("mergeable", "success", 0), ReviewState::Ready);
        assert_eq!(state("not_approved", "success", 0), ReviewState::InReview);
        assert_eq!(state("ci_still_running", "running", 0), ReviewState::InReview);
        assert_eq!(state("conflict", "success", 0), ReviewState::InReview);
        assert_eq!(state("checking", "success", 0), ReviewState::InReview);
        assert_eq!(state("ci_must_pass", "failed", 0), ReviewState::ChecksFailing);
        assert_eq!(state("discussions_not_resolved", "success", 2), ReviewState::Comments);
        assert_eq!(state("requested_changes", "success", 0), ReviewState::Comments);
        assert_eq!(state("draft_status", "success", 0), ReviewState::Draft);
    }

    #[test]
    fn merged_closed_and_pipeline_less_requests() {
        assert_eq!(parse_review(&mr("merged", "not_open", "success"), 0).unwrap().state, ReviewState::Merged);
        assert_eq!(parse_review(&mr("closed", "not_open", "failed"), 0).unwrap().state, ReviewState::Closed);
        // No pipeline at all (head_pipeline is null) and no approval rule: mergeable means ready.
        let bare = r#"{"iid":3,"title":"t","state":"opened","web_url":"u","merge_status":"can_be_merged","head_pipeline":null}"#;
        let r = parse_review(bare, 0).unwrap();
        assert_eq!((r.state, r.checks.state), (ReviewState::Ready, CheckState::None));
        // GitLab before detailed_merge_status: conflicts block, and a draft is `work_in_progress`.
        let old = r#"{"iid":3,"title":"t","state":"opened","web_url":"u","merge_status":"cannot_be_merged","has_conflicts":true,"work_in_progress":true}"#;
        assert_eq!(parse_review(old, 0).unwrap().state, ReviewState::Draft);
        assert_eq!(parse_review(&old.replace("true}", "false}"), 0).unwrap().mergeable, Mergeable::No);
        // `has_conflicts` alone blocks: GitLab can still say can_be_merged while it recomputes.
        let conflicted = r#"{"iid":3,"title":"t","state":"opened","web_url":"u","merge_status":"can_be_merged","has_conflicts":true}"#;
        let r = parse_review(conflicted, 0).unwrap();
        assert_eq!((r.mergeable, r.state), (Mergeable::No, ReviewState::InReview));
        assert_eq!(parse_review(&conflicted.replace("true", "false"), 0).unwrap().state, ReviewState::Ready);
    }

    #[test]
    fn a_request_being_merged_is_not_closed() {
        // GitLab sets `locked` for the moment it is merging; a poll then must not announce "closed".
        let r = parse_review(&mr("locked", "mergeable", "success"), 0).unwrap();
        assert_eq!((r.state, r.mergeable), (ReviewState::InReview, Mergeable::Unknown));
        assert_eq!(parse_review(&mr("closed", "not_open", "success"), 0).unwrap().state, ReviewState::Closed);
    }

    #[test]
    fn a_forks_request_with_the_same_branch_name_is_not_followed() {
        // Project 7 is ours; 41 comes from a fork (project 99) and is newer.
        let list = r#"[{"iid":41,"state":"opened","source_project_id":99,"target_project_id":7},{"iid":40,"state":"opened","source_project_id":7,"target_project_id":7}]"#;
        assert_eq!(pick_request(list).unwrap(), Some(40));
        assert_eq!(pick_request(r#"[{"iid":41,"state":"opened","source_project_id":99,"target_project_id":7}]"#).unwrap(), None);
        // Without an open one of ours, the newest of ours, never a fork's.
        let closed = r#"[{"iid":41,"state":"opened","source_project_id":99,"target_project_id":7},{"iid":30,"state":"merged","source_project_id":7,"target_project_id":7}]"#;
        assert_eq!(pick_request(closed).unwrap(), Some(30));
    }

    #[test]
    fn the_project_and_host_are_named_not_left_to_glab() {
        let remote = Remote { host: "git.example.nl".into(), path: "group/sub/app".into() };
        assert_eq!(project(&remote), "projects/group%2Fsub%2Fapp");
    }

    #[test]
    fn the_head_commit_and_end_time_come_from_the_request() {
        let m = parse_meta(r#"{"sha":"abc123","state":"merged","merged_at":"2026-11-03T22:29:19.456+01:00","closed_at":null,"merge_when_pipeline_succeeds":false}"#).unwrap();
        assert_eq!((m.head.as_str(), m.ended, m.auto_merge), ("abc123", Some(1_793_741_359), false));
        let armed = parse_meta(r#"{"sha":"abc123","state":"opened","merge_when_pipeline_succeeds":true}"#).unwrap();
        assert_eq!((armed.ended, armed.auto_merge), (None, true));
    }

    #[test]
    fn an_open_request_is_followed_over_a_newer_closed_one() {
        let list = r#"[{"iid":9,"state":"closed"},{"iid":7,"state":"opened"},{"iid":2,"state":"merged"}]"#;
        assert_eq!(pick_request(list).unwrap(), Some(7));
        assert_eq!(pick_request(r#"[{"iid":9,"state":"merged"},{"iid":2,"state":"closed"}]"#).unwrap(), Some(9));
        assert_eq!(pick_request("[]").unwrap(), None);
    }

    #[test]
    fn branch_names_survive_a_query_string() {
        assert_eq!(encode("feat/fix-login_2.0"), "feat%2Ffix-login_2.0");
        assert_eq!(encode("a&b=c d#é"), "a%26b%3Dc%20d%23%C3%A9");
    }
}
