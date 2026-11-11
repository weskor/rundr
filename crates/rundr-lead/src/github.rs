//! GitHub through `gh`: `gh pr view --json …` for the request and `gh api graphql` for its review threads
//! (`gh pr view` does not offer them). The parsing is pure; the calls are at the bottom.

use crate::exec::{self, TIMEOUT};
use crate::feedback::{Note, Thread, ThreadSide};
use crate::remote::Remote;
use crate::review::{Approval, Checks, Facts, Lifecycle, Mergeable, Review};
use serde::Deserialize;
use std::path::Path;

/// The fields asked of `gh pr view --json`.
pub const VIEW_FIELDS: &str =
    "number,title,url,state,isDraft,reviewDecision,mergeable,mergeStateStatus,statusCheckRollup,latestReviews,baseRefName,headRefName,isCrossRepository,headRefOid,mergedAt,closedAt,autoMergeRequest";

const THREADS_QUERY: &str = "query($owner:String!,$name:String!,$number:Int!,$endCursor:String){repository(owner:$owner,name:$name){pullRequest(number:$number){reviewThreads(first:100,after:$endCursor){pageInfo{hasNextPage endCursor}nodes{isResolved isOutdated path line originalLine diffSide comments(first:30){nodes{author{login} body diffHunk}}}}}}}";

#[derive(Deserialize)]
struct View {
    number: u64,
    title: String,
    url: String,
    state: String,
    #[serde(rename = "isDraft", default)]
    is_draft: bool,
    #[serde(rename = "reviewDecision")]
    review_decision: Option<String>,
    mergeable: Option<String>,
    #[serde(rename = "mergeStateStatus")]
    merge_state_status: Option<String>,
    #[serde(rename = "statusCheckRollup", default)]
    rollup: Vec<Check>,
    #[serde(rename = "latestReviews", default)]
    latest_reviews: Vec<LatestReview>,
    #[serde(rename = "baseRefName", default)]
    base: String,
    #[serde(rename = "headRefName", default)]
    head_ref: String,
    #[serde(rename = "isCrossRepository", default)]
    cross_repository: bool,
    #[serde(rename = "headRefOid", default)]
    head_oid: String,
    #[serde(rename = "mergedAt")]
    merged_at: Option<String>,
    #[serde(rename = "closedAt")]
    closed_at: Option<String>,
    #[serde(rename = "autoMergeRequest")]
    auto_merge: Option<serde_json::Value>,
}

/// A check run (`status`, `conclusion`) or a commit status (`state`) in the rollup.
#[derive(Deserialize)]
struct Check {
    status: Option<String>,
    conclusion: Option<String>,
    state: Option<String>,
}

#[derive(Deserialize)]
struct LatestReview {
    author: Option<Author>,
    #[serde(default)]
    body: String,
    state: String,
}

#[derive(Deserialize)]
struct Author {
    login: String,
}

/// Counts the rollup: (passed, failed, pending). Skipped and neutral runs pass; a cancelled, timed-out or
/// action-required one did not.
fn count_checks(rollup: &[Check]) -> Checks {
    let (mut passed, mut failed, mut pending) = (0, 0, 0);
    for c in rollup {
        let word = |s: &Option<String>| s.as_deref().unwrap_or("").to_ascii_uppercase();
        let verdict = if let Some(state) = &c.state {
            // A commit status.
            match state.to_ascii_uppercase().as_str() {
                "SUCCESS" => 1,
                "PENDING" | "EXPECTED" => 2,
                _ => 0,
            }
        } else if word(&c.status) != "COMPLETED" {
            2
        } else {
            match word(&c.conclusion).as_str() {
                "SUCCESS" | "NEUTRAL" | "SKIPPED" => 1,
                _ => 0,
            }
        };
        match verdict {
            1 => passed += 1,
            2 => pending += 1,
            _ => failed += 1,
        }
    }
    Checks::from_counts(passed, failed, pending)
}

fn mergeable_of(mergeable: Option<&str>, status: Option<&str>) -> Mergeable {
    match (mergeable.unwrap_or("UNKNOWN"), status.unwrap_or("UNKNOWN")) {
        ("MERGEABLE", "CLEAN" | "UNSTABLE" | "HAS_HOOKS") => Mergeable::Yes,
        ("UNKNOWN", _) | (_, "UNKNOWN") => Mergeable::Unknown,
        _ => Mergeable::No,
    }
}

/// A review from `gh pr view --json` output and the number of unresolved review threads.
pub fn parse_review(view: &str, unresolved: u32) -> Result<Review, String> {
    let v: View = serde_json::from_str(view).map_err(|e| format!("unexpected `gh pr view` output: {e}"))?;
    let lifecycle = match v.state.as_str() {
        "MERGED" => Lifecycle::Merged,
        "CLOSED" => Lifecycle::Closed,
        _ => Lifecycle::Open,
    };
    // `reviewDecision` is empty when the branch needs no review at all.
    let approval = match v.review_decision.as_deref().unwrap_or("") {
        "APPROVED" => Approval::Approved,
        "CHANGES_REQUESTED" => Approval::ChangesRequested,
        "REVIEW_REQUIRED" => Approval::Needed,
        _ => Approval::Clear,
    };
    let approved_by = v.latest_reviews.iter().filter(|r| r.state == "APPROVED").filter_map(|r| r.author.as_ref().map(|a| a.login.clone())).collect();
    Ok(Review::from_facts(Facts {
        lifecycle,
        number: v.number,
        title: v.title,
        url: v.url,
        draft: v.is_draft,
        unresolved,
        checks: count_checks(&v.rollup),
        approval,
        approved_by,
        mergeable: mergeable_of(v.mergeable.as_deref(), v.merge_state_status.as_deref()),
        target: v.base,
    }))
}

/// What the view says about which request it is, beyond what a review shows.
pub struct Meta {
    /// The head commit, to pin a merge to what was looked at.
    pub head: String,
    /// Unix seconds when a merged or closed request ended; `None` while open.
    pub ended: Option<u64>,
    /// Auto-merge (or a merge queue entry) is armed on it.
    pub auto_merge: bool,
    head_ref: String,
    cross_repository: bool,
}

impl Meta {
    /// Whether this is the request of `branch` in this repository. `gh pr view <arg>` reads an argument that looks
    /// like a number (`123`, `#123`: valid branch names) as a request number, and finds fork requests that happen to be
    /// numbered so; only a head branch of the same name in the same repository is the item's own.
    pub fn is_for(&self, branch: &str) -> bool {
        self.head_ref == branch && !self.cross_repository
    }
}

pub fn parse_meta(view: &str) -> Result<Meta, String> {
    let v: View = serde_json::from_str(view).map_err(|e| format!("unexpected `gh pr view` output: {e}"))?;
    let ended = match v.state.as_str() {
        "MERGED" => v.merged_at.as_deref().and_then(crate::time::parse_unix),
        "CLOSED" => v.closed_at.as_deref().and_then(crate::time::parse_unix),
        _ => None,
    };
    Ok(Meta { head: v.head_oid, ended, auto_merge: v.auto_merge.is_some(), head_ref: v.head_ref, cross_repository: v.cross_repository })
}

/// A change request's own text, as a thread without a file.
pub fn change_requests(view: &str) -> Vec<Thread> {
    let Ok(v) = serde_json::from_str::<View>(view) else { return Vec::new() };
    v.latest_reviews
        .into_iter()
        .filter(|r| r.state == "CHANGES_REQUESTED" && !r.body.trim().is_empty())
        .map(|r| Thread::summary(vec![Note { author: r.author.map(|a| a.login).unwrap_or_default(), body: r.body }]))
        .collect()
}

/// The unresolved threads in the output of `gh api graphql --paginate` (one JSON object per page).
pub fn parse_threads(pages: &str) -> Result<Vec<Thread>, String> {
    #[derive(Deserialize)]
    struct Page {
        data: Option<Data>,
        #[serde(default)]
        errors: Vec<serde_json::Value>,
    }
    #[derive(Deserialize)]
    struct Data {
        repository: Option<Repo>,
    }
    #[derive(Deserialize)]
    struct Repo {
        #[serde(rename = "pullRequest")]
        pull_request: Option<Pr>,
    }
    #[derive(Deserialize)]
    struct Pr {
        #[serde(rename = "reviewThreads")]
        threads: Nodes<RawThread>,
    }
    #[derive(Deserialize)]
    struct Nodes<T> {
        nodes: Vec<T>,
    }
    #[derive(Deserialize)]
    struct RawThread {
        #[serde(rename = "isResolved")]
        resolved: bool,
        #[serde(rename = "isOutdated", default)]
        outdated: bool,
        path: Option<String>,
        line: Option<u32>,
        #[serde(rename = "originalLine")]
        original_line: Option<u32>,
        /// `LEFT` (the old side of the diff) or `RIGHT`.
        #[serde(rename = "diffSide")]
        diff_side: Option<String>,
        comments: Nodes<RawNote>,
    }
    #[derive(Deserialize)]
    struct RawNote {
        author: Option<Author>,
        body: String,
        /// The diff the comment was written on: its last line is the line commented.
        #[serde(rename = "diffHunk")]
        diff_hunk: Option<String>,
    }
    let mut out = Vec::new();
    for page in serde_json::Deserializer::from_str(pages).into_iter::<Page>() {
        let page = page.map_err(|e| format!("unexpected review thread output: {e}"))?;
        if let Some(e) = page.errors.first() {
            return Err(format!("GitHub refused the review thread query: {}", e["message"].as_str().unwrap_or("unknown error")));
        }
        let pr = page.data.and_then(|d| d.repository).and_then(|r| r.pull_request).ok_or("GitHub returned no pull request for the review thread query")?;
        for t in pr.threads.nodes.into_iter().filter(|t| !t.resolved) {
            let anchor = t.comments.nodes.first().and_then(|n| n.diff_hunk.as_deref()).and_then(hunk_last_line);
            out.push(Thread {
                path: t.path,
                // An outdated thread has no current line; its original one still says where it was.
                line: t.line.or(t.original_line),
                // `line` counts on the side the thread is on: the old file for `LEFT`.
                side: if t.diff_side.as_deref() == Some("LEFT") { ThreadSide::Old } else { ThreadSide::New },
                outdated: t.outdated,
                anchor,
                notes: t.comments.nodes.into_iter().map(|n| Note { author: n.author.map(|a| a.login).unwrap_or_else(|| "ghost".into()), body: n.body }).collect(),
            });
        }
    }
    Ok(out)
}

/// The line a comment was written on: the last line of its diff hunk, without the `+`, `-` or space that marks it.
fn hunk_last_line(hunk: &str) -> Option<String> {
    let last = hunk.lines().last()?;
    let mut chars = last.chars();
    matches!(chars.next()?, '+' | '-' | ' ').then(|| chars.as_str().to_owned())
}

/// `https://host/owner/repo/pull/12` → (host, owner, repo).
pub fn split_pr_url(url: &str) -> Option<(String, String, String)> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let mut parts = rest.split('/');
    let (host, owner, repo) = (parts.next()?, parts.next()?, parts.next()?);
    (parts.next() == Some("pull") && !owner.is_empty() && !repo.is_empty()).then(|| (host.to_owned(), owner.to_owned(), repo.to_owned()))
}

/// `gh`'s answer when the branch has no pull request.
fn no_request(said: &str) -> bool {
    said.contains("no pull requests found")
}

/// What `gh pr view` printed for a branch; `None`: the branch has no pull request.
pub fn view(worktree: &Path, remote: &Remote, branch: &str) -> Result<Option<String>, String> {
    let repo = format!("{}/{}", remote.host, remote.path);
    let out = exec::run("gh", &["pr", "view", branch, "-R", &repo, "--json", VIEW_FIELDS], Some(worktree), TIMEOUT)?;
    if out.ok {
        return Ok(Some(out.stdout));
    }
    let said = out.said();
    if no_request(&said) {
        return Ok(None);
    }
    Err(format!("`gh pr view` failed: {said}"))
}

/// The unresolved review threads of the pull request at `url`.
pub fn threads(worktree: &Path, url: &str, number: u64) -> Result<Vec<Thread>, String> {
    let (host, owner, name) = split_pr_url(url).ok_or_else(|| format!("cannot tell the repository from the pull request address {url}"))?;
    // owner and name are strings even when they look like numbers: `-f`, not `-F`.
    let mut args: Vec<String> = ["api", "graphql", "--paginate", "-f"].map(String::from).into();
    args.extend([format!("query={THREADS_QUERY}"), "-f".into(), format!("owner={owner}"), "-f".into(), format!("name={name}"), "-F".into(), format!("number={number}")]);
    if host != "github.com" {
        args.extend(["--hostname".into(), host]);
    }
    let out = exec::run_ok("gh", &args, Some(worktree), TIMEOUT)?;
    parse_threads(&out)
}

/// The merge method the repository allows, preferring squash, then merge, then rebase.
pub fn merge_flag(repo_json: &str) -> Option<&'static str> {
    let v: serde_json::Value = serde_json::from_str(repo_json).ok()?;
    let on = |k: &str| v[k].as_bool() == Some(true);
    [("squashMergeAllowed", "--squash"), ("mergeCommitAllowed", "--merge"), ("rebaseMergeAllowed", "--rebase")].into_iter().find(|(k, _)| on(k)).map(|(_, f)| f)
}

/// Asks GitHub to merge the pull request, only if its head is still `head` (the commit that was looked at: a
/// push since then is not merged unreviewed). The caller has checked that it is ready. Returns what `gh` said,
/// which is not proof of a merge: a merge queue or armed auto-merge only accepts the request.
pub fn merge(worktree: &Path, remote: &Remote, number: u64, head: &str) -> Result<String, String> {
    let repo = format!("{}/{}", remote.host, remote.path);
    let allowed = exec::run_ok("gh", &["repo", "view", &repo, "--json", "mergeCommitAllowed,rebaseMergeAllowed,squashMergeAllowed"], Some(worktree), TIMEOUT)?;
    let flag = merge_flag(&allowed).ok_or_else(|| format!("{repo} allows no merge method that `gh pr merge` can use"))?;
    let n = number.to_string();
    let out = exec::run("gh", &["pr", "merge", &n, "-R", &repo, flag, "--match-head-commit", head], Some(worktree), TIMEOUT)?;
    let said = format!("{}\n{}", out.stdout.trim(), out.stderr.trim()).trim().to_owned();
    if out.ok { Ok(said) } else { Err(format!("`gh pr merge` failed: {said}")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::{CheckState, ReviewState};

    // Recorded from public pull requests of cli/cli with `gh pr view --json` (VIEW_FIELDS) and the graphql query.
    const IN_REVIEW: &str = include_str!("../tests/fixtures/github-pr-in-review.json");
    const DRAFT_FAILING: &str = include_str!("../tests/fixtures/github-pr-draft-failing.json");
    const MERGED: &str = include_str!("../tests/fixtures/github-pr-merged.json");
    const THREADS: &str = include_str!("../tests/fixtures/github-threads.json");

    #[test]
    fn a_real_open_request_with_threads_and_a_blocking_rule_is_comments() {
        let threads = parse_threads(THREADS).unwrap();
        assert_eq!(threads.len(), 2);
        assert_eq!(threads[0].path.as_deref(), Some("READ ME"));
        assert_eq!(threads[0].line, Some(1));
        assert!(!threads[0].notes[0].body.is_empty());
        let r = parse_review(IN_REVIEW, threads.len() as u32).unwrap();
        assert_eq!((r.number, r.unresolved), (Some(15003), 2));
        assert_eq!(r.state, ReviewState::Comments);
        assert_eq!(r.approval, Approval::Needed);
        assert_eq!(r.checks, Checks::from_counts(14, 0, 0));
        // The same request without the threads waits for its required review, it is not ready.
        assert_eq!(parse_review(IN_REVIEW, 0).unwrap().state, ReviewState::InReview);
    }

    #[test]
    fn a_failed_check_among_skipped_ones_fails_and_a_draft_stays_a_draft() {
        let r = parse_review(DRAFT_FAILING, 0).unwrap();
        assert_eq!(r.state, ReviewState::Draft);
        assert!(r.draft);
        assert_eq!(r.checks.state, CheckState::Failing);
        assert_eq!((r.checks.passed, r.checks.failed, r.checks.pending), (24, 1, 0));
    }

    #[test]
    fn a_merged_request_is_merged_whatever_it_looked_like() {
        let r = parse_review(MERGED, 0).unwrap();
        assert_eq!(r.state, ReviewState::Merged);
        assert_eq!(r.number, Some(9999));
        assert_eq!(r.approved_by, vec!["kommendorkapten"]);
    }

    #[test]
    fn running_and_odd_checks_are_counted_the_way_a_person_would() {
        let rollup = r#"[
            {"__typename":"CheckRun","status":"COMPLETED","conclusion":"SUCCESS"},
            {"__typename":"CheckRun","status":"COMPLETED","conclusion":"NEUTRAL"},
            {"__typename":"CheckRun","status":"IN_PROGRESS","conclusion":""},
            {"__typename":"CheckRun","status":"QUEUED"},
            {"__typename":"CheckRun","status":"COMPLETED","conclusion":"CANCELLED"},
            {"__typename":"StatusContext","state":"SUCCESS"},
            {"__typename":"StatusContext","state":"PENDING"},
            {"__typename":"StatusContext","state":"ERROR"}
        ]"#;
        let rollup: Vec<Check> = serde_json::from_str(rollup).unwrap();
        let c = count_checks(&rollup);
        assert_eq!((c.passed, c.failed, c.pending), (3, 2, 3));
        assert_eq!(c.state, CheckState::Failing);
        assert_eq!(count_checks(&[]).state, CheckState::None);
    }

    #[test]
    fn an_approved_green_clean_request_is_ready_and_a_conflict_or_unknown_is_not() {
        let base = r#"{"number":1,"title":"t","url":"https://github.com/o/r/pull/1","state":"OPEN","isDraft":false,"reviewDecision":"APPROVED","statusCheckRollup":[{"status":"COMPLETED","conclusion":"SUCCESS"}],"latestReviews":[{"author":{"login":"ann"},"state":"APPROVED","body":""}],"mergeable":"MERGEABLE","mergeStateStatus":"CLEAN"}"#;
        let r = parse_review(base, 0).unwrap();
        assert_eq!(r.state, ReviewState::Ready);
        assert_eq!(r.approved_by, vec!["ann"]);
        let with = |m: &str, s: &str| parse_review(&base.replace("MERGEABLE", m).replace("CLEAN", s), 0).unwrap().state;
        assert_eq!(with("CONFLICTING", "DIRTY"), ReviewState::InReview);
        assert_eq!(with("MERGEABLE", "BLOCKED"), ReviewState::InReview);
        assert_eq!(with("UNKNOWN", "UNKNOWN"), ReviewState::InReview);
        // No review rule on the branch: the decision is empty, not missing.
        assert_eq!(parse_review(&base.replace("\"APPROVED\",\"statusCheckRollup\"", "null,\"statusCheckRollup\""), 0).unwrap().state, ReviewState::Ready);
    }

    #[test]
    fn graphql_errors_and_pages_are_handled_and_resolved_threads_dropped() {
        let two_pages = r#"{"data":{"repository":{"pullRequest":{"reviewThreads":{"nodes":[{"isResolved":true,"isOutdated":false,"path":"a","line":1,"originalLine":1,"comments":{"nodes":[]}},{"isResolved":false,"isOutdated":true,"path":"b","line":null,"originalLine":9,"comments":{"nodes":[{"author":null,"body":"x"}]}}]}}}}}{"data":{"repository":{"pullRequest":{"reviewThreads":{"nodes":[{"isResolved":false,"isOutdated":false,"path":"c","line":3,"originalLine":3,"comments":{"nodes":[]}}]}}}}}"#;
        let t = parse_threads(two_pages).unwrap();
        assert_eq!(t.iter().map(|t| (t.path.clone().unwrap(), t.line)).collect::<Vec<_>>(), vec![("b".into(), Some(9)), ("c".into(), Some(3))]);
        assert!(t[0].outdated && t[0].notes[0].author == "ghost");
        let err = parse_threads(r#"{"data":null,"errors":[{"message":"Could not resolve to a Repository"}]}"#).unwrap_err();
        assert!(err.contains("Could not resolve"), "{err}");
    }

    #[test]
    fn the_repository_comes_from_the_request_address_and_the_merge_method_from_what_it_allows() {
        assert_eq!(split_pr_url("https://github.com/cli/cli/pull/15003"), Some(("github.com".into(), "cli".into(), "cli".into())));
        assert_eq!(split_pr_url("https://ghe.corp.com/team/app/pull/2"), Some(("ghe.corp.com".into(), "team".into(), "app".into())));
        assert_eq!(split_pr_url("https://github.com/cli/cli/issues/2"), None);
        assert_eq!(merge_flag(r#"{"squashMergeAllowed":true,"mergeCommitAllowed":true,"rebaseMergeAllowed":true}"#), Some("--squash"));
        assert_eq!(merge_flag(r#"{"squashMergeAllowed":false,"mergeCommitAllowed":false,"rebaseMergeAllowed":true}"#), Some("--rebase"));
        assert_eq!(merge_flag(r#"{"squashMergeAllowed":false,"mergeCommitAllowed":false,"rebaseMergeAllowed":false}"#), None);
    }

    // `gh pr view '#15003' -R cli/cli`: a branch named like a number finds the fork pull request with that number.
    const BY_NUMBER: &str = include_str!("../tests/fixtures/github-pr-by-number.json");

    #[test]
    fn a_branch_named_like_a_number_does_not_find_someone_elses_request() {
        let meta = parse_meta(BY_NUMBER).unwrap();
        assert!(!meta.is_for("#15003"), "its head is patch-1, in a fork");
        assert!(!meta.is_for("patch-1"), "a fork's request is not ours even with the right branch name");
        let own = parse_meta(DRAFT_FAILING).unwrap();
        assert!(own.is_for("williammartin-multiaccount-draft-05-attribution"));
        assert!(!own.is_for("williammartin-multiaccount-draft-05"));
    }

    #[test]
    fn the_head_commit_end_time_and_armed_merge_come_from_the_view() {
        let open = parse_meta(DRAFT_FAILING).unwrap();
        assert_eq!(open.head, "60bf3dea2782353f8a76b45f680fd11aca4e3c7a");
        assert_eq!((open.ended, open.auto_merge), (None, false));
        let merged = parse_meta(MERGED).unwrap();
        assert_eq!(merged.ended, crate::time::parse_unix("2024-12-12T22:10:52Z"));
        assert!(merged.ended.is_some());
        let armed = DRAFT_FAILING.replace("\"autoMergeRequest\":null", "\"autoMergeRequest\":{\"enabledBy\":{\"login\":\"x\"},\"mergeMethod\":\"SQUASH\"}");
        assert!(parse_meta(&armed).unwrap().auto_merge);
    }
}
