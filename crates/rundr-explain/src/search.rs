//! Reading the repository at a commit: the file list and one file, through the object database. The search over files is [`crate::find`].
//! Port of `tools/explain-mr/src/core/search.ts` without the fuzzy scorer (the UI uses rune's).

use std::collections::HashSet;
use std::error::Error;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::change::is_sha;
use crate::git::{GitError, MB, Overflow, RunOptions, run_git};
use crate::model::Sha;

const BLOB_CAP: usize = 2 * MB;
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
