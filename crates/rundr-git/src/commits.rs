//! The commits of a change, for reviewing them one at a time: [`list`] reads them with one `git log`, [`parse_log`] is its
//! parser (pure), and [`change_of`] makes the [`ResolvedChange`] of one of them (its diff is against its first parent),
//! which opens a session like any other through [`rundr_explain::store::open_session`].

use std::path::Path;

use crate::change::{EMPTY_TREE, is_sha};
use crate::git::{GitError, MB, RunOptions, run_git};
use crate::model::{Commit, ResolvedChange, Sha};

/// The most commits [`list`] returns: the newest ones, a picker has no use for more.
pub const PICKER_MAX: usize = 100;

/// Cap on the output of the one `git log`: `--numstat` prints a line per file of every commit.
const LOG_MAX_BYTES: usize = 64 * MB;

/// One commit of a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitInfo {
    pub sha: Sha,
    /// The first parent; `None` for a root commit.
    pub parent: Option<Sha>,
    /// More than one parent. Its diff is still the one against the first parent.
    pub merge: bool,
    pub subject: String,
    /// Committer time, unix seconds.
    pub time: i64,
    /// Lines added and removed against the first parent (`--numstat`; a binary file adds 0 to both).
    pub additions: u32,
    pub deletions: u32,
}

/// The first byte of a record in [`list`]'s output: a record is `\x1e<sha>\x1f<parents>\x1f<time>\x1f<subject>\n` followed by the
/// commit's numstat lines.
const RECORD: char = '\x1e';
const FIELD: char = '\x1f';
const FORMAT: &str = "--format=%x1e%H%x1f%P%x1f%ct%x1f%s";

/// Where each record of `text` starts: a record separator followed by a full commit id and a field separator. A separator
/// inside a subject (git does not forbid control characters there) is not followed by that, so it does not split a record.
fn record_starts(text: &str) -> Vec<usize> {
    text.match_indices(RECORD)
        .map(|(at, _)| at)
        .filter(|at| {
            let rest = &text.as_bytes()[at + 1..];
            rest.len() > 40 && rest[40] == FIELD as u8 && std::str::from_utf8(&rest[..40]).is_ok_and(is_sha)
        })
        .collect()
}

/// `12` or `-` (a binary file) as the count a numstat line carries; `None` when the text is neither.
fn numstat_count(field: &str) -> Option<u32> {
    if field == "-" {
        return Some(0);
    }
    if field.is_empty() || !field.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(field.parse().unwrap_or(u32::MAX))
}

fn parse_record(record: &str) -> Option<CommitInfo> {
    let (head, stats) = record.split_once('\n').unwrap_or((record, ""));
    let mut fields = head.splitn(4, FIELD);
    let sha = fields.next()?;
    let parents = fields.next()?;
    let time = fields.next()?;
    let subject = fields.next()?;
    if !is_sha(sha) {
        return None;
    }
    let parents: Vec<&str> = parents.split(' ').filter(|p| !p.is_empty()).collect();
    let (mut additions, mut deletions) = (0u32, 0u32);
    for line in stats.lines() {
        let mut cols = line.splitn(3, '\t');
        let (Some(added), Some(removed), Some(_path)) = (cols.next(), cols.next(), cols.next()) else { continue };
        let (Some(added), Some(removed)) = (numstat_count(added), numstat_count(removed)) else { continue };
        additions = additions.saturating_add(added);
        deletions = deletions.saturating_add(removed);
    }
    Some(CommitInfo {
        sha: sha.to_string(),
        parent: parents.first().filter(|p| is_sha(p)).map(|p| p.to_string()),
        merge: parents.len() > 1,
        subject: subject.to_string(),
        time: time.parse().unwrap_or(0),
        additions,
        deletions,
    })
}

/// The commits in the output [`list`] reads, in the order given (newest first), at most `cap` of them. Pure. Text that is not
/// a record (anything before the first one, a record with no valid commit id) is skipped.
pub fn parse_log(text: &str, cap: usize) -> Vec<CommitInfo> {
    let starts = record_starts(text);
    let mut out = Vec::new();
    for (i, &start) in starts.iter().enumerate() {
        if out.len() >= cap {
            break;
        }
        let end = starts.get(i + 1).copied().unwrap_or(text.len());
        out.extend(parse_record(&text[start + RECORD.len_utf8()..end]));
    }
    out
}

/// The commits of `base..head` (only `head` and what it reaches when `base` is [`EMPTY_TREE`]), newest first, at most
/// [`PICKER_MAX`], each with its first parent and its size against that parent. The same walk as `ResolvedChange.commits`
/// (`git log --reverse` of the same range), so this is that list reversed, for as many as it holds. A merge is measured against
/// its first parent (`--diff-merges=first-parent`, which does not limit the walk to the first-parent line).
pub fn list(repo: &Path, base: &Sha, head: &Sha) -> Result<Vec<CommitInfo>, GitError> {
    if !is_sha(base) || !is_sha(head) {
        return Err(GitError::bad_input("list needs two full commit ids"));
    }
    let range = if base == EMPTY_TREE { head.clone() } else { format!("{base}..{head}") };
    let max = format!("--max-count={PICKER_MAX}");
    let args = [
        "log",
        "--no-show-signature",
        "--no-ext-diff",
        "--no-textconv",
        "--root",
        "--diff-merges=first-parent",
        "-M",
        "--numstat",
        max.as_str(),
        FORMAT,
        range.as_str(),
        "--",
    ];
    let out = run_git(&args, RunOptions::new(repo).max_bytes(LOG_MAX_BYTES))?;
    Ok(parse_log(&String::from_utf8_lossy(&out.stdout), PICKER_MAX))
}

/// The change that is `commit` alone: its diff against its first parent (the empty tree for a root commit), titled with its
/// subject, no description, the repository and label of `range`. Not a pull request, so no `pr` and no `forge`.
pub fn change_of(range: &ResolvedChange, commit: &CommitInfo) -> ResolvedChange {
    ResolvedChange {
        repo_root: range.repo_root.clone(),
        repo_key: range.repo_key.clone(),
        base: commit.parent.clone().unwrap_or_else(|| EMPTY_TREE.to_string()),
        head: commit.sha.clone(),
        title: commit.subject.clone(),
        description: String::new(),
        commits: vec![Commit { sha: commit.sha.clone(), subject: commit.subject.clone(), body: String::new() }],
        pr: None,
        forge: None,
        label: range.label.clone(),
        against: None,
        branch: None,
        worktree: false,
    }
}
