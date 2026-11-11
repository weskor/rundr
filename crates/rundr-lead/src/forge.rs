//! Asking a work item's forge about its request. Blocking and slow (one to three process runs, each up to
//! [`crate::exec::TIMEOUT`]): call it from a worker thread, never from the UI thread.

use crate::feedback::Thread;
use crate::registry::WorkItem;
use crate::remote::{self, Forge, Remote};
use crate::review::{Review, ReviewState};
use crate::{github, gitlab};

/// The forge and remote of an item: as recorded when it started, else read from the worktree's `origin` now.
fn locate(item: &WorkItem) -> Result<(Forge, Remote), String> {
    if !item.worktree.is_dir() {
        return Err(format!("the worktree {} is gone", item.worktree.display()));
    }
    let origin = item.origin.clone().or_else(|| remote::origin_url(&item.worktree)).ok_or_else(|| format!("{} has no `origin` remote, so its review cannot be found", item.worktree.display()))?;
    let remote = remote::parse_remote(&origin).ok_or_else(|| format!("cannot tell the forge from the origin URL {origin:?}"))?;
    let forge = item.forge.unwrap_or_else(|| remote::detect(&remote));
    Ok((forge, remote))
}

/// Everything one look at the forge found out about an item's request.
struct Snapshot {
    review: Review,
    /// The unresolved review threads: what `Review::unresolved` counts.
    feedback: Vec<Thread>,
    /// A pending change request's own text (GitHub): no file, no line, not a thread.
    changes: Vec<Thread>,
    /// The head commit that was looked at.
    head: String,
    /// Auto-merge, a merge queue or a merge train is armed on the request.
    armed: bool,
}

/// A merged or closed request that ended before the item was started belongs to an earlier use of the branch
/// name, not to this item: a branch name reused for a new piece of work would otherwise show "merged" at once.
/// An open request is always the item's own.
fn is_stale(state: ReviewState, ended: Option<u64>, item_created: u64) -> bool {
    state.is_final() && ended.is_some_and(|e| e < item_created)
}

/// One look: `None` when the branch has no request that is this item's.
fn fetch(item: &WorkItem, forge: Forge, remote: &Remote) -> Result<Option<Snapshot>, String> {
    match forge {
        Forge::Github => {
            let Some(view) = github::view(&item.worktree, remote, &item.branch)? else { return Ok(None) };
            let meta = github::parse_meta(&view)?;
            let first = github::parse_review(&view, 0)?;
            if !meta.is_for(&item.branch) || is_stale(first.state, meta.ended, item.created) {
                return Ok(None);
            }
            let threads = github::threads(&item.worktree, &first.url, first.number.unwrap_or_default())?;
            let mut review = github::parse_review(&view, threads.len() as u32)?;
            review.head = meta.head.clone();
            Ok(Some(Snapshot { review, feedback: threads, changes: github::change_requests(&view), head: meta.head, armed: meta.auto_merge }))
        }
        Forge::Gitlab => {
            let Some(mr) = gitlab::request(&item.worktree, remote, &item.branch)? else { return Ok(None) };
            let meta = gitlab::parse_meta(&mr)?;
            let first = gitlab::parse_review(&mr, 0)?;
            if is_stale(first.state, meta.ended, item.created) {
                return Ok(None);
            }
            let threads = gitlab::threads(&item.worktree, remote, first.number.unwrap_or_default(), &meta.head)?;
            let mut review = gitlab::parse_review(&mr, threads.len() as u32)?;
            review.head = meta.head.clone();
            Ok(Some(Snapshot { review, feedback: threads, changes: Vec::new(), head: meta.head, armed: meta.auto_merge }))
        }
    }
}

/// The live review of an item. `Ok` with state `NoRequest` when the branch has no request yet; `Err` is a
/// sentence for the user (missing tool, not signed in, no network) and is never a state.
pub fn review(item: &WorkItem) -> Result<Review, String> {
    let (forge, remote) = locate(item)?;
    Ok(fetch(item, forge, &remote)?.map_or_else(Review::none, |s| s.review))
}

/// What a look for the review threads of an item found.
#[derive(Clone, Debug, PartialEq)]
pub enum Feedback {
    /// The branch has no request (yet): there is nothing to read, and nothing went wrong.
    NoRequest { branch: String, request: &'static str },
    /// The request's head commit, its unresolved review threads (as many as `Review::unresolved` counts) and, on
    /// GitHub, the text of each pending change request (no file, no line, not counted).
    Threads { head: String, threads: Vec<Thread>, changes: Vec<Thread> },
}

/// The unresolved review threads of an item's request. `Err` is a sentence for the user (no origin, not signed in, no
/// network): it is never the same as there being no request.
pub fn feedback(item: &WorkItem) -> Result<Feedback, String> {
    let (forge, remote) = locate(item)?;
    Ok(match fetch(item, forge, &remote)? {
        Some(s) => Feedback::Threads { head: s.head, threads: s.feedback, changes: s.changes },
        None => Feedback::NoRequest { branch: item.branch.clone(), request: forge.request() },
    })
}

/// What asking for a merge came to.
#[derive(Debug, PartialEq, Eq)]
pub enum MergeOutcome {
    /// The forge reports the request merged.
    Merged(String),
    /// The forge took the request but it is not merged: a merge queue or train, auto-merge, or the forge is
    /// still working. The poller sends the `merged` event when it is.
    Pending(String),
}

impl MergeOutcome {
    pub fn message(&self) -> &str {
        match self {
            MergeOutcome::Merged(m) | MergeOutcome::Pending(m) => m,
        }
    }
}

/// Merges an item's request, but only if a fresh look says it is [`ReviewState::Ready`]: whatever the poller
/// saw a minute ago, a new comment or a failed check since stops it. The merge is pinned to the head commit
/// that was looked at, so a push in between is refused rather than merged unreviewed, and then the forge is
/// asked again what became of it. The permission to merge (`lead.merge_when_ready`, the UI's confirmation) is
/// the caller's to check first.
pub fn merge_outcome(item: &WorkItem) -> Result<MergeOutcome, String> {
    let (forge, remote) = locate(item)?;
    let Some(snap) = fetch(item, forge, &remote)? else { return Err(format!("not merging {}: it has no {} yet", item.branch, forge.request())) };
    let (number, now) = match (snap.review.state, snap.review.number) {
        (ReviewState::Ready, Some(n)) => (n, &snap.review),
        _ => return Err(format!("not merging {}: it is not ready ({})", item.branch, snap.review.line())),
    };
    if snap.head.is_empty() {
        return Err(format!("not merging {}: the forge did not say which commit is its head", item.branch));
    }
    let said = match forge {
        Forge::Github => github::merge(&item.worktree, &remote, number, &snap.head)?,
        Forge::Gitlab => gitlab::merge(&item.worktree, &remote, number, &snap.head)?,
    };
    let what = format!("{} {}{number} ({})", forge.request(), if forge == Forge::Github { "#" } else { "!" }, now.url);
    Ok(match fetch(item, forge, &remote) {
        Ok(Some(after)) if after.review.state == ReviewState::Merged => MergeOutcome::Merged(format!("merged {what}")),
        Ok(Some(after)) => MergeOutcome::Pending(format!(
            "asked for the merge of {what}, but it is not merged yet (state: {}{}). {said}",
            after.review.state.label(),
            if after.armed { "; a merge queue, merge train or auto-merge is armed" } else { "" }
        )),
        Ok(None) => MergeOutcome::Pending(format!("asked for the merge of {what}, but the forge shows no such request now. {said}")),
        Err(e) => MergeOutcome::Pending(format!("asked for the merge of {what}, but could not confirm it ({e}). {said}")),
    })
}

/// [`merge_outcome`] as one line for a toast or a terminal; the line says "merged" only if it is.
pub fn merge(item: &WorkItem) -> Result<String, String> {
    merge_outcome(item).map(|o| o.message().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_that_ended_before_the_item_began_is_not_the_items() {
        // Branch name reused: the old request merged yesterday, the item was started now.
        assert!(is_stale(ReviewState::Merged, Some(100), 200));
        assert!(is_stale(ReviewState::Closed, Some(100), 200));
        // Merged after the item began: it is this item's.
        assert!(!is_stale(ReviewState::Merged, Some(300), 200));
        // An open request is always the item's, even one that is older than the item (an existing branch continued).
        assert!(!is_stale(ReviewState::InReview, None, 200));
        assert!(!is_stale(ReviewState::Ready, Some(100), 200));
        // No end time known: do not hide it.
        assert!(!is_stale(ReviewState::Merged, None, 200));
    }
}
