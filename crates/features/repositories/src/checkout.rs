//! A request's branch as a checkout of its own: fetched from `origin`, then a worktree beside the repository's others (`rundr_core::worktree`: `~/.herdr/worktrees/<repository>/<branch>`).
//!
//! - A checkout that is already on the branch is used as it is: nothing is fetched into it and nothing in it moves.
//! - A local branch that is behind the request is brought forward in its new worktree, by a fast-forward only. One with commits of its own is left alone, and that is said.
//! - A request from a fork is a local branch `pr-12` (GitHub) or `mr-12` (GitLab): its own branch name may be one of yours.
//!
//! Nothing is deleted, reset or forced, and nothing is pushed. Runs git, off the UI thread.

use rundr_core::model::FolderInfo;
use rundr_core::worktree::{self, Kind, Plan};
use rundr_explain::forge::open_requests::OpenRequest;
use rundr_explain::forge::validate_branch;
use rundr_explain::git::{RunOptions, run_git};
use rundr_explain::model::Forge;
use std::path::Path;
use std::time::Duration;

const FETCH_TIMEOUT: Duration = Duration::from_secs(180);

/// Where a request can be read.
#[derive(Clone, Debug, PartialEq)]
pub struct Ready {
    pub folder: String,
    /// What git will say of a worktree that was just made; none for a checkout that was there.
    pub info: Option<FolderInfo>,
    /// What the person should know of it.
    pub note: Option<String>,
}

/// The local branch a request is read on.
pub fn local_branch(q: &OpenRequest) -> String {
    match (q.fork, q.info.forge) {
        (false, _) => q.branch.clone(),
        (true, Forge::Github) => format!("pr-{}", q.info.number),
        (true, Forge::Gitlab) => format!("mr-{}", q.info.number),
    }
}

/// The checkout of `q` in the repository `top` is a checkout of; new worktrees go under `root`.
pub fn prepare(top: &str, q: &OpenRequest, root: &str, home: &str) -> Result<Ready, String> {
    validate_branch(&q.branch).map_err(|e| e.to_string())?;
    let facts = worktree::inspect(top, root, home).map_err(|r| r.words(top, home))?;
    let branch = local_branch(q);
    if let Some(there) = facts.checkouts.iter().find(|c| c.branch.as_deref() == Some(branch.as_str())) {
        if there.gone {
            return Err(format!("{branch} was checked out in {}, which is not there any more. Run git worktree prune in the repository and try again.", worktree::tilde(&there.path, home)));
        }
        return Ok(Ready { folder: there.path.clone(), info: None, note: None });
    }
    // The request's own ref on the forge for a fork, whose branch origin does not have.
    let (from, to) = match (q.fork, q.info.forge) {
        (false, _) => (format!("refs/heads/{branch}"), format!("refs/remotes/origin/{branch}")),
        (true, Forge::Github) => (format!("refs/pull/{}/head", q.info.number), format!("refs/rundr/requests/{}", q.info.number)),
        (true, Forge::Gitlab) => (format!("refs/merge-requests/{}/head", q.info.number), format!("refs/rundr/requests/{}", q.info.number)),
    };
    let git = |at: &str, args: &[&str]| run_git(args, RunOptions::new(Path::new(at)).timeout(FETCH_TIMEOUT)).map_err(|e| worktree::first_lines(&e.message, 3));
    git(&facts.top, &["fetch", "--quiet", "--no-tags", "--no-recurse-submodules", "origin", &format!("+{from}:{to}")]).map_err(|e| format!("The branch could not be fetched: {e}"))?;
    let local = facts.locals.iter().any(|b| b.name == branch);
    let kind = match (local, q.fork) {
        (true, _) => Kind::Existing { branch: branch.clone() },
        (false, false) => Kind::Track { branch: branch.clone(), remote: format!("origin/{branch}") },
        (false, true) => Kind::New { branch: branch.clone(), base: to.clone() },
    };
    let slug = worktree::slug(&branch);
    let folder = [slug.clone(), format!("{slug}-{}", q.info.number)].into_iter().find(|f| !facts.taken.contains(f)).ok_or_else(|| format!("The folder for {branch} is taken: {root}/{}/{slug}", facts.name))?;
    let plan = Plan { top: facts.top.clone(), path: format!("{}/{}/{folder}", root.trim_end_matches('/'), facts.name), kind };
    if worktree::inside(&plan.path, &facts.top) {
        return Err(format!("Its worktree would be inside the repository: {}", worktree::tilde(&plan.path, home)));
    }
    worktree::add(&plan).map_err(|f| worktree::first_lines(&f.message, 3))?;
    let behind = local && git(&plan.path, &["merge", "--quiet", "--ff-only", &to]).is_err();
    let note = behind.then(|| format!("Your local branch {branch} has commits the request does not have, so it was left as it is."));
    Ok(Ready { folder: plan.path.clone(), info: Some(worktree::folder_info(&facts, &plan)), note })
}
