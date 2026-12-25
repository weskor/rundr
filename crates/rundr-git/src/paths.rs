//! Paths and the names made of them, without touching the disk.

use std::path::{Component, Path, PathBuf};

/// A repo key becomes a directory name, and a session file can come from outside.
pub fn is_repo_key(key: &str) -> bool {
    !key.is_empty()
        && key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        && !key.chars().all(|c| c == '.')
}

/// `base` joined with `path` (which may be absolute), with `.` and `..` folded away without touching the disk.
pub fn resolve_path(base: &Path, path: &Path) -> PathBuf {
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
