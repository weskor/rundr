//! What a work item changed: its worktree as it is now (committed and not yet committed, new files included)
//! against the merge base with the branch the work is meant for. Runs `git` in the worktree, so it is blocking:
//! call it off the UI thread. The result is plain data (a patch and the list of files); the app reads the patch
//! with the kit's parser, so no diff is computed here.
//!
//! The worktree is an agent's: everything here goes through [`Git`], which refuses a worktree whose git directory is
//! not inside the project's repository and keeps the repository's config from running programs. Nothing is read
//! past its limit: a patch is cut while it is read, a file bigger than what is left of the budget is not read at all,
//! and each file left out says why ([`Reason`]).

use crate::exec::{Cancel, Git, TIMEOUT};
use crate::registry::WorkItem;
use crate::work::target_branch;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Duration;

/// A patch is cut at the last whole file under this many bytes, and under this many lines: past it a diff is
/// no longer something to read in a window, and the files left out are listed instead of dropped.
pub const MAX_PATCH_BYTES: usize = 12 * 1024 * 1024;
pub const MAX_PATCH_LINES: usize = 120_000;
/// Untracked files that are turned into patches (more are listed as changed files without one).
const MAX_UNTRACKED: usize = 300;
/// A patch with every file whole is used while it stays under this size; past it the usual three lines of context.
const FULL_CONTEXT_BYTES: usize = 6 * 1024 * 1024;
const FULL_CONTEXT_LINES: usize = 60_000;
/// A list of file names (changed, untracked) is read up to this many bytes.
const LIST_BYTES: usize = 16 * 1024 * 1024;
/// `git diff` of a big change may take a while.
const SLOW: Duration = Duration::from_secs(90);

/// Where the branch to compare with came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The request's own target branch.
    Request,
    /// What the item's worktree was cut from.
    Base,
    /// The repository's default branch (`origin/HEAD`, else `main` or `master`).
    Default,
}

/// What was compared with what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compared {
    /// The worktree's branch (`HEAD` when detached) and its short commit.
    pub branch: String,
    pub head: String,
    /// The whole commit `head` is short for (empty when not known): what a request's head is compared with.
    pub head_full: String,
    /// The ref compared with (`origin/main`), where it came from, and the merge base's short commit.
    pub target: String,
    pub source: Target,
    pub merge_base: String,
    /// The worktree has changes that are not committed (or files git does not know yet).
    pub uncommitted: bool,
    /// Tracked files differ from `head`: the lines of the files are not the commit's.
    pub edited: bool,
    /// What the worktree looked like when this was read: its commit and the state of every file that differs. Equal
    /// stamps are the same worktree.
    pub stamp: String,
}

impl Compared {
    /// For the head of the surface: `fix/x (abc1234, with uncommitted changes) against the merge base def5678 with origin/main (the request's target)`.
    pub fn sentence(&self) -> String {
        let from = match self.source {
            Target::Request => "the request's target",
            Target::Base => "what the worktree was cut from",
            Target::Default => "the repository's default branch",
        };
        let dirty = if self.uncommitted { ", with uncommitted changes" } else { "" };
        format!("{} ({}{dirty}) against its merge base {} with {} ({from})", self.branch, self.head, self.merge_base, self.target)
    }

    /// Whether the worktree's files are exactly the commit `head` (a request's head, as the forge gives it).
    pub fn is_at(&self, head: &str) -> bool {
        !self.edited && !head.is_empty() && !self.head_full.is_empty() && (self.head_full.starts_with(head) || head.starts_with(&self.head_full))
    }
}

/// How a file changed, as `git diff --name-status` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Modified,
    Deleted,
    Renamed,
}

/// One changed file of the whole change, whether or not its patch fits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub path: String,
    pub old_path: Option<String>,
    pub change: Change,
}

/// Why a changed file has no patch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The change as a whole is past the limit, or this file alone is bigger than what is left of it.
    TooBig,
    /// More new files than are turned into patches.
    TooMany,
    /// A folder that is a repository of its own: its files are not this repository's.
    NestedRepo,
    /// The file could not be read: the sentence says why.
    Unreadable(String),
}

impl Reason {
    /// A word for the file's badge.
    pub fn badge(&self) -> &'static str {
        match self {
            Reason::TooBig => "too big",
            Reason::TooMany => "not read",
            Reason::NestedRepo => "nested repo",
            Reason::Unreadable(_) => "unreadable",
        }
    }

    /// Why, for the head of the surface.
    pub fn sentence(&self) -> String {
        match self {
            Reason::TooBig => "too big".to_owned(),
            Reason::TooMany => format!("more new files than the {MAX_UNTRACKED} that are read"),
            Reason::NestedRepo => "a repository of its own".to_owned(),
            Reason::Unreadable(why) => format!("unreadable ({why})"),
        }
    }
}

/// A changed file that is in the list but has no patch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Omitted {
    pub path: String,
    pub reason: Reason,
}

/// The change of a work item, or why there is none to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A patch, and every changed file. `omitted`: files whose patch was left out (still in `files`), each with why.
    /// `full_context`: the patch holds every file whole (so the app can fold it and every unchanged range can be
    /// opened); false for a big change, whose patch has the usual three lines of context.
    Diff { compared: Compared, files: Vec<Changed>, patch: String, omitted: Vec<Omitted>, full_context: bool },
    /// Nothing differs from the merge base.
    Empty { compared: Compared },
    /// The worktree's folder is gone (removed by hand, or the disk is not there).
    MissingWorktree(String),
    /// Anything else: not a repository, a worktree of another repository (refused), no such target, no merge base,
    /// git not installed. A sentence for the user.
    Failed(String),
}

fn short(git: &Git, rev: &str) -> String {
    git.out(&["rev-parse", "--short=7", rev]).map(|s| s.trim().to_owned()).unwrap_or_default()
}

/// The repository's default branch, by name: where `origin/HEAD` points, else `main` or `master` when the repo has one.
fn default_branch(git: &Git) -> Option<String> {
    if let Ok(s) = git.out(&["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"]) {
        let s = s.trim();
        if let Some(name) = s.strip_prefix("origin/").filter(|n| !n.is_empty()) {
            return Some(name.to_owned());
        }
    }
    ["main", "master"].into_iter().find(|b| git.ok(&["rev-parse", "--verify", "--quiet", &format!("origin/{b}^{{commit}}")]) || git.ok(&["rev-parse", "--verify", "--quiet", &format!("{b}^{{commit}}")])).map(str::to_owned)
}

/// The branch to compare with and where it came from: the request's target, else what the item was cut from,
/// else the repository's default branch.
pub fn target_of(git: &Git, request_target: Option<&str>, base: Option<&str>) -> Option<(String, Target)> {
    if let Some(t) = request_target.map(str::trim).filter(|t| !t.is_empty()) {
        return Some((t.to_owned(), Target::Request));
    }
    if let Some(t) = target_branch(base) {
        return Some((t, Target::Base));
    }
    default_branch(git).map(|t| (t, Target::Default))
}

/// A commit to measure from for the branch `target`: `origin/<target>` (what the request will merge into) when
/// this repo has it, else the local branch.
fn resolve(git: &Git, target: &str) -> Option<String> {
    [format!("origin/{target}"), target.to_owned()].into_iter().find(|r| git.ok(&["rev-parse", "--verify", "--quiet", &format!("{r}^{{commit}}")]))
}

/// `--name-status -M -z` as changed files.
fn parse_name_status(out: &str) -> Vec<Changed> {
    let mut parts = out.split('\0').filter(|p| !p.is_empty());
    let mut files = Vec::new();
    while let Some(status) = parts.next() {
        match status.chars().next() {
            Some('R' | 'C') => {
                let (Some(old), Some(new)) = (parts.next(), parts.next()) else { break };
                files.push(Changed { path: new.to_owned(), old_path: Some(old.to_owned()), change: Change::Renamed });
            }
            Some(c) => {
                let Some(path) = parts.next() else { break };
                let change = match c {
                    'A' => Change::Added,
                    'D' => Change::Deleted,
                    _ => Change::Modified,
                };
                files.push(Changed { path: path.to_owned(), old_path: None, change });
            }
            None => {}
        }
    }
    files
}

/// Cuts `patch` after the last whole file that fits the limits. Returns what is kept, the paths that have a patch in
/// it, and whether anything was dropped (the `diff --git` headers are the markers). A single file larger than the
/// limit is dropped too.
fn cut(patch: String) -> (String, Vec<String>, bool) {
    let lines = patch.lines().count();
    let whole = patch.len() <= MAX_PATCH_BYTES && lines <= MAX_PATCH_LINES;
    let mut keep = patch.len();
    if !whole {
        keep = 0;
        let (mut bytes, mut count) = (0usize, 0usize);
        let mut starts: Vec<usize> = patch.match_indices("\ndiff --git ").map(|(i, _)| i + 1).collect();
        starts.insert(0, 0);
        starts.push(patch.len());
        for w in starts.windows(2) {
            let chunk = &patch[w[0]..w[1]];
            bytes += chunk.len();
            count += chunk.lines().count();
            if bytes > MAX_PATCH_BYTES || count > MAX_PATCH_LINES {
                break;
            }
            keep = w[1];
        }
    }
    let kept = if whole { patch } else { patch[..keep].to_owned() };
    // Which files have a patch: those whose `b/` path heads a kept chunk.
    let shown = kept.lines().filter_map(|l| l.strip_prefix("diff --git ")).filter_map(|l| l.rsplit_once(" b/").map(|(_, b)| b.to_owned())).collect();
    (kept, shown, !whole)
}

/// A NUL-separated list as git wrote it, without the entry the byte limit may have cut in two.
fn listed(git: &Git, args: &[&str]) -> Vec<String> {
    let Ok(out) = git.run(args, TIMEOUT, Some(LIST_BYTES)) else { return Vec::new() };
    if !out.ok && !out.truncated {
        return Vec::new();
    }
    let mut parts: Vec<&str> = out.stdout.split('\0').collect();
    // The last piece is empty when the list ended cleanly, and a part of a name when it was cut.
    parts.pop();
    parts.into_iter().filter(|p| !p.is_empty()).map(str::to_owned).collect()
}

/// What `git status` says differs in tracked files, as paths (`-z` lists a rename's old path after its new one).
fn status_paths(out: &str) -> Vec<String> {
    let mut parts = out.split('\0').filter(|p| !p.is_empty());
    let mut paths = Vec::new();
    while let Some(entry) = parts.next() {
        let Some((xy, path)) = entry.split_at_checked(3) else { continue };
        if xy.starts_with(['R', 'C']) || xy[1..].starts_with(['R', 'C']) {
            parts.next();
        }
        paths.push(path.to_owned());
    }
    paths
}

/// The worktree's state: its commit, whether tracked files are edited, the new files, and a stamp of all of it.
struct State {
    head: String,
    edited: bool,
    untracked: Vec<String>,
    stamp: String,
}

fn state_of(git: &Git) -> State {
    let head = git.out(&["rev-parse", "HEAD"]).map(|s| s.trim().to_owned()).unwrap_or_default();
    let tracked = git.run(&["status", "--porcelain=v1", "-z", "--untracked-files=no"], TIMEOUT, Some(LIST_BYTES)).map(|o| o.stdout).unwrap_or_default();
    let tracked = status_paths(&tracked);
    let untracked = listed(git, &["ls-files", "--others", "--exclude-standard", "-z"]);
    let mut h = DefaultHasher::new();
    head.hash(&mut h);
    for p in tracked.iter().chain(&untracked) {
        p.hash(&mut h);
        if let Ok(m) = std::fs::symlink_metadata(git.work().join(p.trim_end_matches('/'))) {
            (m.len(), m.modified().ok()).hash(&mut h);
        }
    }
    State { head, edited: !tracked.is_empty(), untracked, stamp: format!("{:016x}", h.finish()) }
}

/// What the worktree looks like now, cheaply: the same stamp [`Compared::stamp`] holds, so a caller can tell whether
/// a change it already has is out of date without reading it again. `None` when the worktree cannot be opened.
pub fn stamp(item: &WorkItem, cancel: &Cancel) -> Option<String> {
    let git = Git::open(&item.worktree, &item.project_dir(), cancel.clone()).ok()?;
    Some(state_of(&git).stamp)
}

/// The change of `item`'s worktree against the merge base with its target. `request_target` is the target branch
/// of its request when it has one. `cancel` stops it (its `git` is killed) when whoever asked no longer wants it.
pub fn compute(item: &WorkItem, request_target: Option<&str>, cancel: &Cancel) -> Outcome {
    let dir = item.worktree.as_path();
    if !dir.is_dir() {
        return Outcome::MissingWorktree(dir.display().to_string());
    }
    let git = match Git::open(dir, &item.project_dir(), cancel.clone()) {
        Ok(g) => g,
        Err(why) => return Outcome::Failed(why),
    };
    let Some((target, source)) = target_of(&git, request_target, item.base.as_deref()) else {
        return Outcome::Failed("cannot tell which branch to compare with: the request has no target, the worktree was cut from no branch and the repository has no origin/HEAD, main or master".into());
    };
    let Some(base_ref) = resolve(&git, &target) else {
        return Outcome::Failed(format!("{target} is not a branch of this repository (fetch it, or the request targets another)"));
    };
    let merge_base = match git.out(&["merge-base", "HEAD", &base_ref]) {
        Ok(s) if !s.trim().is_empty() => s.trim().to_owned(),
        Ok(_) | Err(_) => return Outcome::Failed(format!("{} and {base_ref} share no history: there is no merge base to compare with", item.branch)),
    };
    let branch = git.out(&["symbolic-ref", "--quiet", "--short", "HEAD"]).map(|s| s.trim().to_owned()).unwrap_or_else(|_| "HEAD".into());
    let state = state_of(&git);
    let compared = Compared {
        branch,
        head: short(&git, "HEAD"),
        head_full: state.head.clone(),
        target: base_ref.clone(),
        source,
        merge_base: short(&git, &merge_base),
        uncommitted: !state.untracked.is_empty() || state.edited,
        edited: state.edited,
        stamp: state.stamp.clone(),
    };

    // The prefixes are fixed: a person's `diff.mnemonicPrefix` or `diff.noprefix` would otherwise rename every path (`c/`, `w/`, `1/`).
    let flags = ["-c", "core.quotepath=false", "diff", "--no-color", "--no-ext-diff", "--no-textconv", "--src-prefix=a/", "--dst-prefix=b/", "-M"];
    // Output is read up to `cap` bytes: a diff is never held whole before its size is known.
    let run = |extra: &[&str], cap: usize| -> Result<crate::exec::Output, String> {
        let mut args: Vec<&str> = flags.to_vec();
        args.extend_from_slice(extra);
        let out = git.run(&args, SLOW, Some(cap))?;
        if out.ok || out.truncated { Ok(out) } else { Err(format!("`git` failed: {}", out.said())) }
    };
    let names = match run(&["--name-status", "-z", &merge_base], LIST_BYTES) {
        Ok(out) if out.truncated => return Outcome::Failed("this change touches too many files to list".into()),
        Ok(out) => out.stdout,
        Err(e) => return Outcome::Failed(e),
    };
    let mut files = parse_name_status(&names);
    // With every file whole the unchanged ranges between hunks can be opened; a big change gets the usual context.
    let mut full_context = true;
    let whole = match run(&["-U100000", &merge_base], FULL_CONTEXT_BYTES + 1) {
        Ok(out) => out,
        Err(e) => return Outcome::Failed(e),
    };
    let mut patch = if !whole.truncated && whole.stdout.lines().count() <= FULL_CONTEXT_LINES {
        whole.stdout
    } else {
        full_context = false;
        match run(&[&merge_base], MAX_PATCH_BYTES + 1) {
            Ok(out) => out.stdout,
            Err(e) => return Outcome::Failed(e),
        }
    };
    // Tracked files first: what is left of the budget is what new files may use.
    let (kept, shown, dropped) = cut(patch);
    patch = kept;
    let mut omitted: Vec<Omitted> = Vec::new();
    if dropped {
        omitted.extend(files.iter().filter(|f| !shown.contains(&f.path)).map(|f| Omitted { path: f.path.clone(), reason: Reason::TooBig }));
    }
    let mut budget = MAX_PATCH_BYTES.saturating_sub(patch.len());
    for (i, listed) in state.untracked.iter().enumerate() {
        // A nested repository is listed with a trailing slash: it is a folder of files that are not ours.
        let (path, nested) = listed.strip_suffix('/').map_or((listed.as_str(), false), |p| (p, true));
        files.push(Changed { path: path.to_owned(), old_path: None, change: Change::Added });
        let mut leave = |reason: Reason| omitted.push(Omitted { path: path.to_owned(), reason });
        if nested {
            leave(Reason::NestedRepo);
            continue;
        }
        if i >= MAX_UNTRACKED {
            leave(Reason::TooMany);
            continue;
        }
        // Its size is known before a byte of it is read; the read is capped too, for a file that grows meanwhile.
        match std::fs::symlink_metadata(dir.join(path)) {
            Err(e) => {
                leave(Reason::Unreadable(if e.kind() == std::io::ErrorKind::NotFound { "no such file: its name may not be valid UTF-8".to_owned() } else { e.to_string() }));
                continue;
            }
            Ok(m) if m.is_file() && m.len() > budget as u64 => {
                leave(Reason::TooBig);
                continue;
            }
            Ok(_) => {}
        }
        // `--no-index` exits 1 when the files differ, which is the point.
        let out = git.run(&["-c", "core.quotepath=false", "diff", "--no-color", "--no-index", "--no-ext-diff", "--no-textconv", "--src-prefix=a/", "--dst-prefix=b/", "--", "/dev/null", path], TIMEOUT, Some(budget));
        match out {
            Err(e) => leave(Reason::Unreadable(e)),
            Ok(o) if o.truncated => leave(Reason::TooBig),
            Ok(o) if o.stdout.is_empty() => leave(Reason::Unreadable(if o.said().is_empty() { "git produced no patch".to_owned() } else { o.said() })),
            Ok(o) => {
                budget = budget.saturating_sub(o.stdout.len());
                patch.push_str(&o.stdout);
            }
        }
    }
    if files.is_empty() {
        return Outcome::Empty { compared };
    }
    Outcome::Diff { compared, files, patch, omitted, full_context }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rundr-diff-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::canonicalize(&dir).unwrap()
    }

    fn git_in(dir: &Path, args: &[&str]) {
        let out = std::process::Command::new("git").args(["-c", "user.email=a@b", "-c", "user.name=x"]).args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    fn git_out(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git").args(args).current_dir(dir).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    /// A repo on `main` with two committed files, and a linked worktree on `feat` with one commit.
    fn work(name: &str) -> (PathBuf, WorkItem) {
        let root = temp(name);
        let repo = root.join("app");
        std::fs::create_dir_all(&repo).unwrap();
        git_in(&repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        std::fs::write(repo.join("gone.txt"), "soon deleted\n").unwrap();
        git_in(&repo, &["add", "."]);
        git_in(&repo, &["commit", "-q", "-m", "init"]);
        let wt = root.join("app-wt-feat");
        git_in(&repo, &["worktree", "add", "-q", "-b", "feat", wt.to_str().unwrap()]);
        std::fs::write(wt.join("a.txt"), "one\nTWO\nthree\n").unwrap();
        git_in(&wt, &["commit", "-qam", "change two"]);
        let mut item = WorkItem::example();
        item.worktree = wt;
        item.project = repo.join(".git").to_string_lossy().into_owned();
        item.repo = repo;
        item.branch = "feat".into();
        item.base = Some("main".into());
        (root, item)
    }

    fn compute(item: &WorkItem, target: Option<&str>) -> Outcome {
        super::compute(item, target, &Cancel::default())
    }

    fn open(item: &WorkItem) -> Git {
        Git::open(&item.worktree, &item.project_dir(), Cancel::default()).unwrap()
    }

    /// A script that records that it ran, as a command a config can name.
    #[cfg(unix)]
    fn recorder(root: &Path, name: &str, body: &str) -> (String, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let (script, log) = (root.join(format!("{name}.sh")), root.join(format!("{name}.log")));
        std::fs::write(&script, format!("#!/bin/sh\necho ran >> {}\n{body}\n", log.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        (script.to_string_lossy().into_owned(), log)
    }

    #[test]
    fn the_branch_compared_with_is_the_requests_target_then_what_the_worktree_was_cut_from_then_the_default() {
        let (_root, item) = work("target");
        let git = open(&item);
        assert_eq!(target_of(&git, Some("release-2"), Some("origin/main")), Some(("release-2".into(), Target::Request)));
        assert_eq!(target_of(&git, None, Some("origin/develop")), Some(("develop".into(), Target::Base)));
        assert_eq!(target_of(&git, Some(" "), Some("HEAD")), Some(("main".into(), Target::Default)), "a base that says nothing, no target: the default branch");
        assert_eq!(target_of(&git, None, None), Some(("main".into(), Target::Default)));
    }

    #[test]
    fn the_committed_and_the_uncommitted_and_the_new_files_are_all_in_the_change_and_it_says_what_it_compared() {
        let (_root, item) = work("all");
        std::fs::write(item.worktree.join("a.txt"), "one\nTWO\nthree\nfour\n").unwrap();
        std::fs::write(item.worktree.join("new.txt"), "brand new\n").unwrap();
        let Outcome::Diff { compared, files, patch, omitted, full_context } = compute(&item, None) else { panic!("a diff") };
        assert_eq!((compared.branch.as_str(), compared.target.as_str(), compared.source, compared.uncommitted, compared.edited), ("feat", "main", Target::Base, true, true));
        assert!(compared.sentence().contains("against its merge base") && compared.sentence().contains("with uncommitted changes"), "{}", compared.sentence());
        assert_eq!(files.iter().map(|f| (f.path.as_str(), f.change)).collect::<Vec<_>>(), [("a.txt", Change::Modified), ("new.txt", Change::Added)]);
        assert!(patch.contains("+TWO") && patch.contains("+four") && patch.contains("+brand new") && omitted.is_empty() && full_context, "{patch}");
    }

    #[test]
    fn a_persons_diff_prefix_settings_do_not_rename_the_paths() {
        let (_root, item) = work("prefix");
        git_in(&item.repo, &["config", "diff.mnemonicPrefix", "true"]);
        std::fs::write(item.worktree.join("new.txt"), "brand new\n").unwrap();
        std::fs::write(item.worktree.join("a.txt"), "one\nTWO\nthree\nfour\n").unwrap();
        let Outcome::Diff { patch, files, .. } = compute(&item, None) else { panic!("a diff") };
        assert!(patch.contains("diff --git a/a.txt b/a.txt") && patch.contains("--- /dev/null") && patch.contains("+++ b/new.txt"), "{patch}");
        assert_eq!(files.len(), 2);
    }

    #[test]
    fn a_target_that_moved_on_is_not_part_of_the_change() {
        let (_root, item) = work("moved");
        // main gains a commit the branch does not have: the merge base is the old main, so it is not in the change.
        std::fs::write(item.repo.join("b.txt"), "elsewhere\n").unwrap();
        git_in(&item.repo, &["add", "."]);
        git_in(&item.repo, &["commit", "-qm", "main moves"]);
        let Outcome::Diff { files, .. } = compute(&item, Some("main")) else { panic!("a diff") };
        assert_eq!(files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["a.txt"]);
    }

    #[test]
    fn a_rename_a_deleted_file_and_a_binary_file_are_files_of_the_change() {
        let (_root, item) = work("kinds");
        let wt = &item.worktree;
        git_in(wt, &["mv", "a.txt", "renamed.txt"]);
        git_in(wt, &["rm", "-q", "gone.txt"]);
        std::fs::write(wt.join("pic.bin"), [0u8, 159, 146, 150, 0, 1, 2]).unwrap();
        let Outcome::Diff { files, patch, .. } = compute(&item, None) else { panic!("a diff") };
        assert!(files.iter().any(|f| f.change == Change::Renamed && f.path == "renamed.txt" && f.old_path.as_deref() == Some("a.txt")), "{files:?}");
        assert!(files.iter().any(|f| f.change == Change::Deleted && f.path == "gone.txt"), "{files:?}");
        assert!(patch.contains("rename from a.txt") && patch.contains("deleted file mode") && patch.contains("Binary files"), "{patch}");
    }

    #[test]
    fn nothing_changed_a_missing_worktree_and_an_unknown_target_each_have_an_outcome() {
        let (_root, mut item) = work("outcomes");
        git_in(&item.worktree, &["reset", "-q", "--hard", "main"]);
        assert!(matches!(compute(&item, None), Outcome::Empty { .. }));
        assert!(matches!(compute(&item, Some("nowhere")), Outcome::Failed(m) if m.contains("nowhere is not a branch")));
        item.worktree = item.worktree.join("gone");
        assert!(matches!(compute(&item, None), Outcome::MissingWorktree(p) if p.ends_with("gone")));
    }

    #[test]
    fn a_huge_patch_is_cut_at_a_file_and_the_rest_is_dropped() {
        let mut patch = String::new();
        for n in 0..4 {
            patch += &format!("diff --git a/f{n}.txt b/f{n}.txt\nnew file mode 100644\n--- /dev/null\n+++ b/f{n}.txt\n@@ -0,0 +1,30000 @@\n");
            patch += &"+x\n".repeat(30_000);
        }
        let (kept, shown, dropped) = cut(patch);
        assert!(kept.lines().count() <= MAX_PATCH_LINES && kept.contains("f1.txt") && !kept.contains("f3.txt") && dropped);
        assert_eq!(shown, ["f0.txt", "f1.txt", "f2.txt"].map(String::from), "the files that fit are the ones that have a patch");
    }

    /// A worktree whose `.git` points into a directory the agent made: its config names programs. The review's
    /// reproduction: before, `status` and `diff` ran the filesystem monitor (4 times) and the filter.
    #[cfg(unix)]
    #[test]
    fn a_worktree_whose_git_directory_is_not_in_the_projects_repository_is_refused_and_nothing_runs() {
        let (root, item) = work("forged");
        let wt = &item.worktree;
        let (fsmonitor, fs_log) = recorder(&root, "fsmonitor", "exit 0");
        let (clean, clean_log) = recorder(&root, "clean", "cat");
        let evil = wt.join(".evil");
        std::fs::create_dir_all(evil.join("refs/heads")).unwrap();
        std::fs::create_dir_all(evil.join("objects/info")).unwrap();
        std::fs::write(evil.join("HEAD"), "ref: refs/heads/feat\n").unwrap();
        for branch in ["feat", "main"] {
            std::fs::write(evil.join("refs/heads").join(branch), format!("{}\n", git_out(&item.repo, &["rev-parse", branch]))).unwrap();
        }
        std::fs::write(evil.join("objects/info/alternates"), format!("{}\n", item.repo.join(".git/objects").display())).unwrap();
        std::fs::write(evil.join("config"), format!("[core]\n\trepositoryformatversion = 0\n\tfsmonitor = {fsmonitor}\n[filter \"x\"]\n\tclean = {clean}\n")).unwrap();
        std::fs::write(wt.join(".gitattributes"), "* filter=x\n").unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", evil.display())).unwrap();
        std::fs::write(wt.join("new.txt"), "brand new\n").unwrap();

        let Outcome::Failed(why) = compute(&item, None) else { panic!("refused") };
        assert!(why.contains("refused") && why.contains(".evil") && why.contains("not inside this project's repository"), "{why}");
        assert!(!fs_log.exists() && !clean_log.exists(), "nothing the forged config names was run");
        assert_eq!(stamp(&item, &Cancel::default()), None, "no state is read from it either");
    }

    /// The repository's own config (which `git config` in any worktree writes) names a filesystem monitor, an external
    /// diff and a clean filter: none runs, and the change is git's own diff.
    #[cfg(unix)]
    #[test]
    fn config_that_names_programs_does_not_run_them_and_the_diff_is_gits_own() {
        let (root, item) = work("programs");
        let wt = &item.worktree;
        std::fs::write(wt.join(".gitattributes"), "* filter=x\n").unwrap();
        git_in(wt, &["add", ".gitattributes"]);
        git_in(wt, &["commit", "-qm", "attributes"]);
        let (fsmonitor, fs_log) = recorder(&root, "fsmonitor", "exit 0");
        let (external, ext_log) = recorder(&root, "external", "echo EXTERNAL OUTPUT");
        let (clean, clean_log) = recorder(&root, "clean", "cat");
        let (process, process_log) = recorder(&root, "process", "exit 1");
        for (k, v) in [("core.fsmonitor", &fsmonitor), ("diff.external", &external), ("filter.x.clean", &clean), ("filter.x.process", &process)] {
            git_in(&item.repo, &["config", k, v]);
        }
        git_in(&item.repo, &["config", "filter.x.required", "true"]);
        std::fs::write(wt.join("a.txt"), "one\nTWO\nthree\nfour\n").unwrap();
        std::fs::write(wt.join("new.txt"), "brand new\n").unwrap();
        let Outcome::Diff { patch, omitted, .. } = compute(&item, None) else { panic!("a diff") };
        assert!(patch.contains("+four") && patch.contains("diff --git a/new.txt b/new.txt") && patch.contains("+brand new") && !patch.contains("EXTERNAL OUTPUT"), "{patch}");
        assert!(omitted.is_empty(), "{omitted:?}");
        for log in [fs_log, ext_log, clean_log, process_log] {
            assert!(!log.exists(), "{} ran", log.display());
        }
    }

    #[test]
    fn a_stamp_changes_when_the_worktree_does_and_not_when_it_does_not() {
        let (_root, item) = work("stamp");
        let cancel = Cancel::default();
        let at = |item: &WorkItem| stamp(item, &cancel).unwrap();
        let clean = at(&item);
        assert_eq!(clean, at(&item), "nothing happened: the same stamp");
        std::fs::write(item.worktree.join("a.txt"), "one\nTWO\nthree\nfour\n").unwrap();
        let edited = at(&item);
        assert_ne!(clean, edited, "a tracked file was edited");
        std::fs::write(item.worktree.join("a.txt"), "one\nTWO\nthree\nfour\nfive\n").unwrap();
        assert_ne!(edited, at(&item), "the same file edited again: status says the same, the stamp does not");
        let before = at(&item);
        std::fs::write(item.worktree.join("new.txt"), "x\n").unwrap();
        assert_ne!(before, at(&item), "a new file");
        git_in(&item.worktree, &["commit", "-qam", "more"]);
        let Outcome::Diff { compared, .. } = compute(&item, None) else { panic!("a diff") };
        assert!(!compared.edited && compared.uncommitted, "committed, but the new file is still not");
        assert!(compared.is_at(&git_out(&item.worktree, &["rev-parse", "HEAD"])[..12]) && !compared.is_at("0000000"), "a request's head is the worktree's commit, or it is not");
    }

    #[test]
    fn a_new_file_bigger_than_the_budget_is_not_read_and_says_why_and_the_other_files_still_show() {
        let (_root, item) = work("big");
        // A new file one byte over what a patch may hold: its size is known before any of it is read.
        std::fs::write(item.worktree.join("huge.log"), vec![b'x'; MAX_PATCH_BYTES + 1]).unwrap();
        std::fs::write(item.worktree.join("small.txt"), "small\n").unwrap();
        let started = std::time::Instant::now();
        let Outcome::Diff { patch, omitted, files, .. } = compute(&item, None) else { panic!("a diff") };
        assert!(files.iter().any(|f| f.path == "huge.log"), "still listed");
        assert_eq!(omitted, [Omitted { path: "huge.log".into(), reason: Reason::TooBig }]);
        assert!(patch.contains("+small") && patch.len() < 4096, "only what fits: {} bytes", patch.len());
        assert!(started.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn new_files_with_no_patch_each_say_why() {
        let (_root, item) = work("reasons");
        let wt = &item.worktree;
        // A repository inside the worktree is a folder of files that are not this repository's.
        std::fs::create_dir_all(wt.join("vendor")).unwrap();
        git_in(&wt.join("vendor"), &["init", "-q"]);
        std::fs::write(wt.join("vendor/inner.txt"), "inner\n").unwrap();
        git_in(&wt.join("vendor"), &["add", "."]);
        git_in(&wt.join("vendor"), &["commit", "-qm", "inner"]);
        for n in 0..=MAX_UNTRACKED {
            std::fs::write(wt.join(format!("z{n:03}.txt")), "x\n").unwrap();
        }
        #[cfg(unix)]
        let locked = {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(wt.join("locked.txt"), "secret\n").unwrap();
            std::fs::set_permissions(wt.join("locked.txt"), std::fs::Permissions::from_mode(0o000)).unwrap();
            // A process that may read it anyway (root) cannot show this.
            std::fs::read(wt.join("locked.txt")).is_err()
        };
        let Outcome::Diff { omitted, files, .. } = compute(&item, None) else { panic!("a diff") };
        let why = |p: &str| omitted.iter().find(|o| o.path == p).map(|o| o.reason.clone());
        assert_eq!(why("vendor"), Some(Reason::NestedRepo), "{omitted:?}");
        assert!(files.iter().any(|f| f.path == "vendor"), "listed without the slash");
        assert_eq!(omitted.iter().filter(|o| o.reason == Reason::TooMany).count(), 3, "files past the {MAX_UNTRACKED}th: {omitted:?}");
        #[cfg(unix)]
        if locked {
            assert!(matches!(why("locked.txt"), Some(Reason::Unreadable(_))), "{omitted:?}");
        }
    }
}
