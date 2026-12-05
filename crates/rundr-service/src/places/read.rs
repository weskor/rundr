//! The git reads of one checkout, and what they say. **No file of a worktree is read, and no command is run that hashes what a worktree holds** (so none can refresh the index, run a filter
//! or a textconv from the repository's config, or read an untracked file without bound). The names come from
//!
//! * the commits of the branch against the base: `diff-tree` of two trees (the only source of line counts);
//! * the staged changes: `diff-index --cached` against `HEAD` (index against tree);
//! * the unstaged changes by stat: `diff-files`, which lists a tracked file whose size or time differs from the index without looking at its content;
//! * the untracked names: `ls-files --others --exclude-standard`, at most [`UNTRACKED`] of them.
//!
//! Every command carries `--no-optional-locks`; the three diffs also carry `--attr-source=<the empty tree>` and `core.attributesFile=/dev/null` (no `.gitattributes` of the worktree, none of the user's),
//! `--no-ext-diff --no-textconv --ignore-submodules=all`, and an empty `clean` and `process` command for every filter the repository's config names: git compares the content of an entry whose
//! time equals the index's (a "racily clean" one), and a filter would run there. Names are bytes, as git printed them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rundr_core::git::RanBytes;

use super::compute::Probe;

/// A path as git prints it: bytes, not necessarily UTF-8.
pub(crate) type Name = Vec<u8>;

/// How many untracked names one folder gives; past it `more_untracked` says so.
pub(crate) const UNTRACKED: usize = 2_000;

/// The branches a task is compared with, in the order they are tried: a local branch may be ahead of its remote's, so each pair is asked together, and the commit nearest to HEAD wins.
pub(crate) const BASES: [[&str; 2]; 2] = [["refs/remotes/origin/main", "refs/heads/main"], ["refs/remotes/origin/master", "refs/heads/master"]];

const LOCKLESS: &str = "--no-optional-locks";

/// Why a folder has no answer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    /// Git said no, in its own words.
    Said(String),
    /// Git did not answer: it did not start, or it was stopped at its deadline.
    Silent,
    /// The refresh's time was used up before this command.
    Late,
}

/// What a checkout changed.
pub(crate) struct Look {
    pub top: Name,
    pub common: Name,
    /// `core.ignorecase`: names are compared without regard to case.
    pub fold: bool,
    pub base: String,
    pub files: u32,
    pub insertions: u32,
    pub deletions: u32,
    pub uncommitted: u32,
    pub more_untracked: bool,
    /// Every name that changed: a rename counts both.
    pub names: BTreeSet<Name>,
}

/// Git, within the refresh's deadline.
pub(crate) struct Git<'a> {
    pub probe: &'a dyn Probe,
    pub deadline: Instant,
}

impl Git<'_> {
    fn run(&self, cwd: &Path, args: &[&str]) -> Result<RanBytes, Stop> {
        let left = self.deadline.checked_duration_since(Instant::now()).filter(|d| *d > Duration::ZERO).ok_or(Stop::Late)?;
        self.probe.git(cwd, args, left).ok_or(Stop::Silent)
    }

    /// Stdout of a run that exited 0.
    fn ok(&self, cwd: &Path, args: &[&str]) -> Result<Vec<u8>, Stop> {
        let ran = self.run(cwd, args)?;
        if ran.code == Some(0) {
            return Ok(ran.stdout);
        }
        Err(Stop::Said(ran.stderr.lines().rev().find(|l| !l.trim().is_empty()).map_or_else(|| "git failed".into(), |l| l.trim().to_owned())))
    }
}

/// The checkout's top and repository, as git names them (`rev-parse` answers one thing per call: a path may hold any byte but NUL, and a line break is one).
pub(crate) fn locate(git: &Git, folder: &Path) -> Result<(Name, Name), Stop> {
    let common = line(git.ok(folder, &[LOCKLESS, "rev-parse", "--path-format=absolute", "--git-common-dir"])?)?;
    let top = line(git.ok(folder, &[LOCKLESS, "rev-parse", "--show-toplevel"])?)?;
    Ok((top, common))
}

/// What git printed with the one line break it ends with removed.
fn line(mut out: Vec<u8>) -> Result<Name, Stop> {
    if out.last() == Some(&b'\n') {
        out.pop();
    }
    if out.is_empty() { Err(Stop::Said("git named no repository".into())) } else { Ok(out) }
}

pub(crate) fn path_of(bytes: &[u8]) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
    }
}

/// The reads of the checkout at `top`.
pub(crate) fn read(git: &Git, top: Name, common: Name) -> Result<Look, Stop> {
    let cwd = path_of(&top);
    let cwd = cwd.as_path();
    let fold = git.run(cwd, &[LOCKLESS, "config", "--type=bool", "--get", "core.ignorecase"])?.stdout.starts_with(b"true");
    let (sha, base) = base_of(git, cwd)?;
    let guard = guard(git, cwd)?;
    let diff = |rest: &[&str]| -> Result<Vec<u8>, Stop> {
        let mut argv: Vec<&str> = guard.iter().map(String::as_str).collect();
        argv.extend(rest);
        git.ok(cwd, &argv)
    };
    let mut look = Look { top, common, fold, base, files: 0, insertions: 0, deletions: 0, uncommitted: 0, more_untracked: false, names: BTreeSet::new() };
    let mut committed: BTreeSet<Name> = BTreeSet::new();
    let tree = diff(&["diff-tree", "-r", "--numstat", "-M", "-z", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all", &sha, "HEAD", "--"])?;
    for (insertions, deletions, paths) in numstat(&tree) {
        look.insertions = look.insertions.saturating_add(insertions);
        look.deletions = look.deletions.saturating_add(deletions);
        committed.extend(paths.last().cloned());
        look.names.extend(paths);
    }
    let staged = diff(&["diff-index", "--cached", "-r", "--name-status", "-M", "-z", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all", "HEAD", "--"])?;
    let unstaged = diff(&["diff-files", "--name-status", "-z", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all", "--"])?;
    let mut pending: BTreeSet<Name> = BTreeSet::new();
    for paths in name_status(&staged).into_iter().chain(name_status(&unstaged)) {
        pending.extend(paths.last().cloned());
        look.names.extend(paths);
    }
    let others = git.ok(cwd, &[LOCKLESS, "ls-files", "--others", "--exclude-standard", "-z"])?;
    let mut untracked = others.split(|b| *b == 0).filter(|p| !p.is_empty());
    for path in untracked.by_ref().take(UNTRACKED) {
        pending.insert(path.to_vec());
        look.names.insert(path.to_vec());
    }
    look.more_untracked = untracked.next().is_some();
    look.files = count(committed.union(&pending).count());
    look.uncommitted = count(pending.len());
    Ok(look)
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The commit the branch left its base at, and the name of the base that holds it.
fn base_of(git: &Git, top: &Path) -> Result<(String, String), Stop> {
    let all: Vec<&str> = BASES.iter().flatten().copied().collect();
    let mut asked = vec![LOCKLESS, "for-each-ref", "--format=%(refname)"];
    asked.extend(&all);
    let listed = git.ok(top, &asked)?;
    let have: BTreeSet<&[u8]> = listed.split(|b| *b == b'\n').collect();
    for group in BASES {
        let refs: Vec<&str> = group.iter().filter(|r| have.contains(r.as_bytes())).copied().collect();
        if refs.is_empty() {
            continue;
        }
        let mut argv = vec![LOCKLESS, "merge-base", "HEAD"];
        argv.extend(&refs);
        let ran = git.run(top, &argv)?;
        let sha = String::from_utf8_lossy(&ran.stdout).trim().to_owned();
        if ran.code != Some(0) || sha.is_empty() {
            continue;
        }
        let mut argv = vec![LOCKLESS, "for-each-ref", "--format=%(refname)", "--contains", sha.as_str()];
        argv.extend(&refs);
        let holders = git.ok(top, &argv)?;
        let holder = refs.iter().find(|r| holders.split(|b| *b == b'\n').any(|h| h == r.as_bytes())).unwrap_or(&refs[0]);
        return Ok((sha, holder.trim_start_matches("refs/heads/").trim_start_matches("refs/remotes/").to_owned()));
    }
    Err(Stop::Said(format!("no base: HEAD shares no history with {}", all.join(", "))))
}

/// The options the three diffs start with (after `--no-optional-locks`): see the module's doc.
fn guard(git: &Git, top: &Path) -> Result<Vec<String>, Stop> {
    let empty = String::from_utf8_lossy(&git.ok(top, &[LOCKLESS, "hash-object", "-t", "tree", "--stdin"])?).trim().to_owned();
    let mut argv = vec![LOCKLESS.to_owned(), format!("--attr-source={empty}"), "-c".into(), "core.attributesFile=/dev/null".into()];
    let ran = git.run(top, &[LOCKLESS, "config", "-z", "--name-only", "--get-regexp", "^filter\\."])?;
    if ran.code != Some(0) {
        return Ok(argv); // 1: the config names no filter
    }
    let mut seen = BTreeSet::new();
    for key in ran.stdout.split(|b| *b == 0).filter(|k| !k.is_empty()) {
        let name = std::str::from_utf8(key).ok().and_then(|k| k.strip_prefix("filter.")?.rsplit_once('.')).map(|(name, _)| name);
        // `-c name=value` cannot carry a name with an `=` or a line break: no read is better than one a filter can run in.
        let Some(name) = name.filter(|n| !n.contains(['=', '\n'])) else { return Err(Stop::Said("a filter in the config has a name git's -c cannot carry".into())) };
        if seen.insert(name) {
            for setting in ["clean=", "process=", "required=false"] {
                argv.extend(["-c".to_owned(), format!("filter.{name}.{setting}")]);
            }
        }
    }
    Ok(argv)
}

/// `diff --numstat -z -M`: `ins TAB del TAB path NUL`, and for a rename `ins TAB del TAB NUL old NUL new NUL`; `-` for a binary file's counts. One entry per file, with every name it has (the new one last).
pub(crate) fn numstat(out: &[u8]) -> Vec<(u32, u32, Vec<Name>)> {
    let mut entries = Vec::new();
    let mut tokens = out.split(|b| *b == 0);
    while let Some(token) = tokens.next() {
        let mut fields = token.splitn(3, |b| *b == b'\t');
        let (Some(ins), Some(del), Some(path)) = (fields.next(), fields.next(), fields.next()) else { continue };
        let number = |n: &[u8]| std::str::from_utf8(n).ok().and_then(|n| n.parse().ok()).unwrap_or(0);
        let paths = if path.is_empty() {
            let (Some(old), Some(new)) = (tokens.next(), tokens.next()) else { break };
            vec![old.to_vec(), new.to_vec()]
        } else {
            vec![path.to_vec()]
        };
        entries.push((number(ins), number(del), paths));
    }
    entries
}

/// `--name-status -z`: `status NUL path NUL`, and for a rename or copy `status NUL old NUL new NUL`. One entry per file, the new name last.
pub(crate) fn name_status(out: &[u8]) -> Vec<Vec<Name>> {
    let mut entries = Vec::new();
    let mut tokens = out.split(|b| *b == 0).filter(|t| !t.is_empty());
    while let Some(status) = tokens.next() {
        let wanted = if matches!(status[0], b'R' | b'C') { 2 } else { 1 };
        let paths: Vec<Name> = tokens.by_ref().take(wanted).map(<[u8]>::to_vec).collect();
        if paths.len() == wanted {
            entries.push(paths);
        }
    }
    entries
}
