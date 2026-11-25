//! Reading the repository at a commit: the file list, one file, and grep. All through the object database. The one exception is
//! [`grep_worktree`], which the uncommitted changes of a worktree use (see [`crate::worktree`], which reads the working tree and never writes to it).
//! Port of `tools/explain-mr/src/core/search.ts` without the fuzzy scorer (the UI uses rune's).

use std::collections::HashSet;
use std::error::Error;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::change::is_sha;
use crate::git::{Flow, GitError, GitErrorCode, MB, Overflow, RunOptions, run_git};
use crate::model::Sha;

const BLOB_CAP: usize = 2 * MB;
const GREP_CAP: usize = 8 * MB;
const GREP_TEXT_CAP: usize = 400;
const TREE_CACHE_SIZE: usize = 8;

#[derive(Debug)]
pub enum SearchError {
    /// The revision or the path is not something to hand to git.
    BadArgument(String),
    /// The path is not a file at that commit.
    NotAFile(String),
    Git(GitError),
}

impl fmt::Display for SearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SearchError::BadArgument(m) | SearchError::NotAFile(m) => f.write_str(m),
            SearchError::Git(e) => write!(f, "{e}"),
        }
    }
}

impl Error for SearchError {}

impl From<GitError> for SearchError {
    fn from(e: GitError) -> Self {
        SearchError::Git(e)
    }
}

type Files = (Arc<Vec<String>>, Arc<HashSet<String>>);

struct Tree {
    key: (String, String),
    files: Arc<Vec<String>>,
    set: Arc<HashSet<String>>,
}

/// Keyed by repo and commit, oldest first. A commit's tree never changes, so entries only leave by eviction.
static TREES: Mutex<Vec<Tree>> = Mutex::new(Vec::new());

fn require_sha(rev: &str) -> Result<(), SearchError> {
    if is_sha(rev) { Ok(()) } else { Err(SearchError::BadArgument("A full commit id is needed.".to_string())) }
}

fn load_tree(repo: &Path, rev: &str) -> Result<Files, SearchError> {
    let key = (repo.to_string_lossy().into_owned(), rev.to_string());
    if let Ok(trees) = TREES.lock()
        && let Some(hit) = trees.iter().find(|t| t.key == key)
    {
        return Ok((Arc::clone(&hit.files), Arc::clone(&hit.set)));
    }
    let out = run_git(&["ls-tree", "-r", "--name-only", "-z", rev, "--"], RunOptions::new(repo).max_bytes(32 * MB))?;
    let files: Vec<String> = out
        .stdout
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect();
    let set: HashSet<String> = files.iter().cloned().collect();
    let (files, set) = (Arc::new(files), Arc::new(set));
    if let Ok(mut trees) = TREES.lock() {
        if !trees.iter().any(|t| t.key == key) {
            trees.push(Tree { key, files: Arc::clone(&files), set: Arc::clone(&set) });
        }
        if trees.len() > TREE_CACHE_SIZE {
            trees.remove(0);
        }
    }
    Ok((files, set))
}

/// Every file in the repository at `rev`, not just the changed ones. Cached per repo and commit: the same `Arc` comes
/// back while the entry lives.
pub fn list_files(repo: &Path, rev: &Sha) -> Result<Arc<Vec<String>>, SearchError> {
    require_sha(rev)?;
    Ok(load_tree(repo, rev)?.0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileContent {
    pub text: String,
    pub binary: bool,
    pub truncated: bool,
}

/// One file at `rev`. `path` must be an entry of [`list_files`]. At most 2 MB is read; a file with a NUL byte near
/// its start is reported as binary with no text.
pub fn read_at(repo: &Path, rev: &Sha, path: &str) -> Result<FileContent, SearchError> {
    require_sha(rev)?;
    if path.is_empty() || path.starts_with('/') || path.split('/').any(|s| s == "..") {
        return Err(SearchError::BadArgument("Not a path inside the repository.".to_string()));
    }
    let (_, set) = load_tree(repo, rev)?;
    if !set.contains(path) {
        return Err(SearchError::NotAFile(format!("{path} is not a file at {}.", &rev[..7])));
    }
    let out = run_git(
        &["cat-file", "blob", &format!("{rev}:{path}")],
        RunOptions::new(repo).max_bytes(BLOB_CAP).overflow(Overflow::Truncate),
    )?;
    if out.stdout.iter().take(8000).any(|b| *b == 0) {
        return Ok(FileContent { text: String::new(), binary: true, truncated: out.truncated });
    }
    Ok(FileContent { text: out.text(), binary: false, truncated: out.truncated })
}

#[derive(Clone, Copy, Debug)]
pub struct GrepOptions {
    pub regex: bool,
    pub ignore_case: bool,
    pub max: usize,
}

impl Default for GrepOptions {
    fn default() -> Self {
        GrepOptions { regex: false, ignore_case: false, max: 2000 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrepMatch {
    pub path: String,
    pub line: u32,
    pub col: u32,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GrepResult {
    pub matches: Vec<GrepMatch>,
    pub truncated: bool,
}

/// What a person typed in the grep panel as a pattern and its options: a fixed string, or an extended regular expression
/// after the prefix `re:`. Smart case: a pattern with no capital letter ignores case, one with a capital is exact (in a
/// regular expression a letter after a backslash is an escape, `\S` or `\W`, not a capital). `None` when there is
/// nothing to look for.
pub fn parse_query(typed: &str) -> Option<(String, GrepOptions)> {
    let (regex, pattern) = match typed.strip_prefix("re:") {
        Some(rest) => (true, rest.trim_start()),
        None => (false, typed),
    };
    let pattern = pattern.trim_end_matches(['\r', '\n']);
    if pattern.trim().is_empty() {
        return None;
    }
    let mut capital = false;
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if regex && c == '\\' {
            chars.next();
        } else if c.is_uppercase() {
            capital = true;
        }
    }
    Some((pattern.to_string(), GrepOptions { regex, ignore_case: !capital, ..GrepOptions::default() }))
}

fn index_of(haystack: &[u8], byte: u8, from: usize) -> Option<usize> {
    haystack.get(from..)?.iter().position(|b| *b == byte).map(|p| p + from)
}

/// Searches every text file at `head`: a fixed string, or an extended regular expression with `opts.regex`. Stops the
/// child once `opts.max` matches have arrived and says so in `truncated`. A pattern git refuses fails with a
/// [`GitError`] whose message is git's own.
pub fn grep(repo: &Path, head: &Sha, query: &str, opts: GrepOptions) -> Result<GrepResult, SearchError> {
    require_sha(head)?;
    grep_in(repo, Some(head), query, opts)
}

/// [`grep`] in the working tree: the tracked files as they are on disk and the untracked files that are not ignored (`git grep --untracked`, which
/// takes no index lock, does not follow a symbolic link out of the repository and does not enter a submodule). Only for the uncommitted changes of
/// a worktree (see [`crate::worktree`]).
pub fn grep_worktree(repo: &Path, query: &str, opts: GrepOptions) -> Result<GrepResult, SearchError> {
    grep_in(repo, None, query, opts)
}

fn grep_in(repo: &Path, head: Option<&Sha>, query: &str, opts: GrepOptions) -> Result<GrepResult, SearchError> {
    let max = opts.max;
    if query.is_empty() || query.contains('\0') || max == 0 {
        return Ok(GrepResult::default());
    }
    let mut args = vec!["--no-optional-locks", "grep", "--no-color", "-n", "-I", "--column", "-z", "--no-recurse-submodules", if opts.regex { "-E" } else { "-F" }];
    if opts.ignore_case {
        args.push("-i");
    }
    match head {
        Some(head) => args.extend(["-e", query, head, "--"]),
        None => args.extend(["--untracked", "-e", query, "--"]),
    }
    // One record per line: "<head>:<path> NUL <line> NUL <column> NUL <text> LF" (no "<head>:" in the working tree).
    let mut newlines = 0usize;
    let run = RunOptions::new(repo).max_bytes(GREP_CAP).overflow(Overflow::Truncate).on_data(|chunk| {
        newlines += chunk.iter().filter(|b| **b == b'\n').count();
        if newlines > max { Flow::Stop } else { Flow::Continue }
    });
    let out = match run_git(&args, run) {
        Ok(out) => out,
        // Exit 1 with nothing printed is "no match".
        Err(err) if err.code == GitErrorCode::Exit(1) && err.stderr.trim().is_empty() => return Ok(GrepResult::default()),
        Err(err) => return Err(err.into()),
    };

    let stdout = &out.stdout;
    let prefix = head.map(|head| format!("{head}:")).unwrap_or_default();
    let mut matches = Vec::new();
    let mut truncated = out.truncated;
    let mut at = 0;
    while at < stdout.len() {
        let path_end = index_of(stdout, 0, at);
        let line_end = path_end.and_then(|p| index_of(stdout, 0, p + 1));
        let col_end = line_end.and_then(|p| index_of(stdout, 0, p + 1));
        let text_end = col_end.and_then(|p| index_of(stdout, b'\n', p + 1));
        let (Some(path_end), Some(line_end), Some(col_end), Some(text_end)) = (path_end, line_end, col_end, text_end) else {
            break; // the record the kill cut in half
        };
        if matches.len() == max {
            truncated = true;
            break;
        }
        let name = String::from_utf8_lossy(&stdout[at..path_end]);
        let line = std::str::from_utf8(&stdout[path_end + 1..line_end]).ok().and_then(|s| s.parse::<u32>().ok());
        let col = std::str::from_utf8(&stdout[line_end + 1..col_end]).ok().and_then(|s| s.parse::<u32>().ok());
        let text = String::from_utf8_lossy(&stdout[col_end + 1..text_end]);
        let text = text.strip_suffix('\r').unwrap_or(&text);
        at = text_end + 1;
        let (Some(line), Some(col)) = (line, col) else { continue };
        let text = if text.chars().count() > GREP_TEXT_CAP {
            format!("{}…", text.chars().take(GREP_TEXT_CAP).collect::<String>())
        } else {
            text.to_string()
        };
        matches.push(GrepMatch { path: name.strip_prefix(prefix.as_str()).unwrap_or(&name).to_string(), line, col, text });
    }
    Ok(GrepResult { matches, truncated })
}
