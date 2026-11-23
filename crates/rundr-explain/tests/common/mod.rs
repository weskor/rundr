//! Shared by the integration tests: throwaway git repositories in temp dirs. Nothing here reads or writes a real
//! repository or the user's git config.
#![allow(dead_code)] // each test binary uses its own part of this module

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, Once, OnceLock};

pub mod fake;
pub mod fixtures;

use tempfile::TempDir;

static INIT: Once = Once::new();
static REAL_GIT: OnceLock<PathBuf> = OnceLock::new();

/// The code under test inherits this process's environment: keep the user's and the system's git config (signing,
/// aliases, diff settings) out of it. Call first in every test (cheap after the first time).
pub fn init() {
    INIT.call_once(|| {
        // Resolved before a test may put a shim in front of PATH.
        let path = std::env::var_os("PATH").unwrap_or_default();
        let found = std::env::split_paths(&path).map(|d| d.join("git")).find(|p| p.is_file());
        let _ = REAL_GIT.set(found.unwrap_or_else(|| PathBuf::from("git")));
        // SAFETY: runs once, before any test of this binary starts a process or reads these variables.
        unsafe {
            std::env::set_var("GIT_CONFIG_GLOBAL", "/dev/null");
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
            for key in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
                std::env::remove_var(key);
            }
        }
    });
}

pub fn real_git() -> &'static Path {
    init();
    REAL_GIT.get().map(PathBuf::as_path).unwrap_or(Path::new("git"))
}

/// A fresh directory under the system temp dir, named `rundr-explain-<random>`, removed when dropped (also when the test panics).
pub struct Temp {
    _dir: Option<TempDir>,
    pub path: PathBuf,
}

pub fn temp_dir() -> Temp {
    init();
    let dir = tempfile::Builder::new().prefix("rundr-explain-").tempdir().expect("temp dir");
    let path = dir.path().canonicalize().expect("canonical temp dir");
    Temp { _dir: Some(dir), path }
}

/// Folders that must outlive every test of the binary (a fixture in a `static`, which is never dropped); removed by [`remove_at_exit`].
static UNTIL_EXIT: Mutex<Vec<TempDir>> = Mutex::new(Vec::new());

extern "C" fn remove_at_exit() {
    // Dropping a `TempDir` removes it. The test harness ends the process with `exit`, which runs this hook.
    UNTIL_EXIT.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// [`temp_dir`] for a fixture that lives in a `static`: nothing drops a static, so the folder is removed when the process exits instead.
pub fn temp_dir_until_exit() -> Temp {
    static HOOK: Once = Once::new();
    let mut temp = temp_dir();
    HOOK.call_once(|| {
        // SAFETY: `remove_at_exit` is an `extern "C"` function that takes no arguments and does not unwind.
        unsafe {
            libc::atexit(remove_at_exit);
        }
    });
    if let Some(dir) = temp._dir.take() {
        UNTIL_EXIT.lock().unwrap_or_else(|e| e.into_inner()).push(dir);
    }
    temp
}

/// Test setup only: runs the real git with a throwaway identity. Returns trimmed stdout.
pub fn git(cwd: &Path, args: &[&str]) -> String {
    try_git(cwd, args).unwrap_or_else(|err| panic!("git {args:?} in {}: {err}", cwd.display()))
}

pub fn try_git(cwd: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new(real_git())
        .args([
            "-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false", "-c",
            "init.defaultBranch=main", "-c", "protocol.file.allow=always",
        ])
        .args(args)
        .current_dir(cwd)
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

pub fn make_repo() -> Temp {
    let repo = temp_dir();
    git(&repo.path, &["init", "-q"]);
    repo
}

pub fn write(repo: &Path, path: &str, content: impl AsRef<[u8]>) {
    let full = repo.join(path);
    if let Some(dir) = full.parent() {
        std::fs::create_dir_all(dir).expect("create dirs");
    }
    std::fs::write(full, content).expect("write file");
}

/// Stages everything, commits, returns the full commit id.
pub fn commit_all(repo: &Path, message: &str) -> String {
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-q", "--allow-empty", "-m", message]);
    git(repo, &["rev-parse", "HEAD"])
}

pub fn lines(prefix: &str, count: usize) -> String {
    (1..=count).map(|i| format!("{prefix} {i}\n")).collect()
}
