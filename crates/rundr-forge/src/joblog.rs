//! The log of one CI job, read-only: what a failed check printed. One GET: `glab api --method GET projects/<project>/jobs/<id>/trace` or
//! `gh api repos/<owner>/<repo>/actions/jobs/<id>/logs`. The job is named by the address of its page (a check's `url`), never by anything typed.
//!
//! The text is the job's own output and untrusted: it is cut to its last [`LOG_MAX`] bytes (at a line start), and what to do with it (strip control
//! characters, keep the tail, put it in a data block) is the caller's.

use std::path::Path;
use std::time::Duration;

use super::{ForgeError, encode_path, gitlab_get, gitlab_place, host_of, origin_of, tool};
use rundr_git::change::Origin;
use rundr_git::model::Forge;

/// The most of a log kept, in bytes: the end of it, where a job says why it failed.
pub const LOG_MAX: usize = 256 * 1024;

/// The job a check's page address names: GitLab `…/-/jobs/<id>`, GitHub `…/actions/runs/<run>/job/<id>`.
pub fn job_id_of(url: &str) -> Option<u64> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let mut parts = path.rsplit('/');
    let id = parts.next()?;
    let kind = parts.next()?;
    matches!(kind, "jobs" | "job").then(|| id.parse().ok()).flatten()
}

fn gitlab_trace(origin: &Origin, id: u64) -> Vec<String> {
    let (host, path) = gitlab_place(origin);
    gitlab_get(&host, &format!("projects/{}/jobs/{id}/trace", encode_path(&path)))
}

fn github_logs(origin: &Origin, id: u64) -> Option<Vec<String>> {
    let parts: Vec<&str> = origin.repo_arg.split('/').collect();
    let (owner, name) = match parts.as_slice() {
        [owner, name] | [_, owner, name] => (*owner, *name),
        _ => return None,
    };
    let mut args = vec!["api".to_string()];
    let host = host_of(origin);
    if host != "github.com" {
        args.extend(["--hostname".to_string(), host]);
    }
    args.push(format!("repos/{owner}/{name}/actions/jobs/{id}/logs"));
    Some(args)
}

/// The end of the log of the job at `url` (a check's page), at most [`LOG_MAX`] bytes.
pub fn job_log(root: &Path, origin: &Origin, url: &str, timeout: Duration) -> Result<String, ForgeError> {
    let id = job_id_of(url).ok_or_else(|| ForgeError::Failed(format!("{url:?} is not the address of a job")))?;
    let host = host_of(origin);
    let raw = match origin.forge {
        Forge::Gitlab => tool(Forge::Gitlab, &host, root, &gitlab_trace(origin, id), timeout)?,
        Forge::Github => {
            let args = github_logs(origin, id).ok_or_else(|| ForgeError::Failed(format!("{} is not a GitHub repository", origin.repo_arg)))?;
            tool(Forge::Github, &host, root, &args, timeout)?
        }
    };
    Ok(tail_of_log(&raw))
}

/// [`job_log`] for the checkout at `root`: its origin is found from its remotes.
pub fn job_log_within(root: &Path, url: &str, timeout: Duration) -> Result<String, ForgeError> {
    let Some(origin) = origin_of(root, timeout)? else { return Err(ForgeError::Failed("this checkout has no GitHub or GitLab origin".to_string())) };
    job_log(root, &origin, url, timeout)
}

/// The last [`LOG_MAX`] bytes of `text`, from a line start.
pub fn tail_of_log(text: &str) -> String {
    if text.len() <= LOG_MAX {
        return text.to_owned();
    }
    let mut from = text.len() - LOG_MAX;
    while !text.is_char_boundary(from) {
        from += 1;
    }
    match text[from..].find('\n') {
        Some(i) => text[from + i + 1..].to_owned(),
        None => text[from..].to_owned(),
    }
}
