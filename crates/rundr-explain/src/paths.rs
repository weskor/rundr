//! Where sessions live: `<data_home>/sessions/<repoKey>/<base12>..<head12>/`; a worktree's uncommitted changes (see [`crate::worktree`]) are at
//! `<repoKey>/<head12>..worktree`, which no pair of commit ids can be named. Nothing is ever written into the
//! reviewed repository. Port of `tools/explain-mr/src/core/paths.ts`, with rundr's own home as the root.

use std::error::Error;
use std::ffi::OsStr;
use std::fmt;
use std::path::{Component, Path, PathBuf};

use crate::change::is_sha;
use crate::model::ResolvedChange;

/// A change whose `repo_key`, `base` or `head` is unusable as a directory name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyError(pub String);

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for KeyError {}

/// rundr's own folder: `$RUNDR_HOME`, else `~/.config/rundr` (the same rule as the app's settings).
pub fn rundr_home_from(rundr_home: Option<&OsStr>, home: &Path) -> PathBuf {
    match rundr_home.filter(|h| !h.is_empty()) {
        Some(h) => PathBuf::from(h),
        None => home.join(".config").join("rundr"),
    }
}

/// `$RUNDR_HOME/explain`. Read at call time.
pub fn data_home() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    rundr_home_from(std::env::var_os("RUNDR_HOME").as_deref(), &home).join("explain")
}

/// A repo key becomes a directory name, and a session file can come from outside.
pub(crate) fn is_repo_key(key: &str) -> bool {
    !key.is_empty()
        && key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        && !key.chars().all(|c| c == '.')
}

fn span(change: &ResolvedChange) -> Result<(String, String), KeyError> {
    if !is_repo_key(&change.repo_key) {
        return Err(KeyError("Invalid repository key.".to_string()));
    }
    if !is_sha(&change.base) || !is_sha(&change.head) {
        return Err(KeyError("A session needs two full commit ids.".to_string()));
    }
    if change.worktree {
        // The uncommitted state has the commit HEAD is at for both ends; what is read against a snapshot (see `crate::snapshot`) has the snapshot's id as its
        // base, and its session is named by that alone (the commit HEAD moves on while an agent works).
        let span = if change.base == change.head { format!("{}..worktree", &change.head[..12]) } else { format!("{}..since", &change.base[..12]) };
        return Ok((change.repo_key.clone(), span));
    }
    Ok((change.repo_key.clone(), format!("{}..{}", &change.base[..12], &change.head[..12])))
}

/// `<repoKey>/<base12>..<head12>`: what a UI keeps instead of paths and revisions.
pub fn session_id(change: &ResolvedChange) -> Result<String, KeyError> {
    let (key, span) = span(change)?;
    Ok(format!("{key}/{span}"))
}

/// `<root>/sessions/<repoKey>/<base12>..<head12>`.
pub fn session_dir_in(root: &Path, change: &ResolvedChange) -> Result<PathBuf, KeyError> {
    let (key, span) = span(change)?;
    Ok(root.join("sessions").join(key).join(span))
}

/// `<data_home>/sessions/<repoKey>/<base12>..<head12>`.
pub fn session_dir(change: &ResolvedChange) -> Result<PathBuf, KeyError> {
    session_dir_in(&data_home(), change)
}

/// `base` joined with `path` (which may be absolute), with `.` and `..` folded away without touching the disk.
pub(crate) fn resolve_path(base: &Path, path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in base.join(path).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(component);
                }
            }
            other => out.push(other),
        }
    }
    out
}
