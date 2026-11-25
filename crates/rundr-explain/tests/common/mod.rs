//! Shared by the integration tests: throwaway git repositories in temp dirs. Nothing here reads or writes a real
//! repository or the user's git config.
#![allow(dead_code)] // each test binary uses its own part of this module

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, Once, OnceLock};

pub mod fake;
pub mod fixtures;
pub mod hunks;
pub mod shim;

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

/// A fresh directory under the system temp dir (`std::env::temp_dir()`, so `TMPDIR` is honoured), named `rundr-explain-<random>`, removed when
/// dropped (also when the test panics). A directory that cannot be removed fails the test that owns it, naming the directory and the reason.
/// A process ended by SIGINT, SIGTERM or SIGHUP removes the directories of every guard that is alive before it goes; SIGKILL cannot be caught.
pub struct Temp {
    pub path: PathBuf,
    /// Held by a static (see [`temp_dir_until_exit`]): the guard's drop leaves it to the exit hook.
    until_exit: bool,
}

/// Every directory of a live guard, and whether it is one that lasts until exit: what the exit hook and a signal remove.
static LIVE: Mutex<Vec<(PathBuf, bool)>> = Mutex::new(Vec::new());

fn live() -> std::sync::MutexGuard<'static, Vec<(PathBuf, bool)>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn temp_dir() -> Temp {
    init();
    halt_if_signalled();
    install_cleanup();
    let dir = tempfile::Builder::new().prefix("rundr-explain-").tempdir().expect("temp dir");
    // From here the guard removes it, and says so when it cannot: the `TempDir` would drop the error.
    let path = dir.keep().canonicalize().expect("canonical temp dir");
    live().push((path.clone(), false));
    halt_if_signalled();
    Temp { path, until_exit: false }
}

impl Drop for Temp {
    fn drop(&mut self) {
        if self.until_exit {
            return;
        }
        let removed = remove(&self.path);
        live().retain(|(p, _)| *p != self.path);
        if let Err(why) = removed {
            // A panicking test already fails and a second panic would abort the process: the message goes to the real stderr, which the
            // harness does not capture.
            if std::thread::panicking() {
                use std::io::Write;
                let _ = writeln!(std::io::stderr(), "{why}");
            } else {
                panic!("{why}");
            }
        }
    }
}

/// Removes `dir` and everything in it. A test may have made a directory it cannot read or enter on purpose: every directory below is given
/// its owner's access first. A process the test started may still be closing its files, so a failure is tried again for a second before it
/// is reported. `Err` says which directory is left and why.
fn remove(dir: &Path) -> Result<(), String> {
    let mut last = None;
    for _ in 0..50 {
        reopen(dir);
        match std::fs::remove_dir_all(dir) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let why = last.map(|e| e.to_string()).unwrap_or_default();
    Err(format!("the temp directory {} could not be removed and is left behind: {why}", dir.display()))
}

/// Links are not followed, a dangling one is just removed.
fn reopen(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::symlink_metadata(dir) else { return };
    if !meta.is_dir() {
        return;
    }
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        reopen(&entry.path());
    }
}

/// The signal that ended the process, set by the handler (the one thing a handler may do) and read by the thread that does the removing.
static SIGNALLED: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

extern "C" fn on_signal(signal: libc::c_int) {
    SIGNALLED.store(signal, std::sync::atomic::Ordering::SeqCst);
}

/// A process that was signalled is on its way out (the thread below ends it): a test thread that goes on must not make a directory the sweep
/// would miss, so it waits here for the end.
fn halt_if_signalled() {
    while SIGNALLED.load(std::sync::atomic::Ordering::SeqCst) != 0 {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// SIGKILLs every process this one started and every process those started (found with `ps`, which Linux and macOS both have).
fn kill_descendants() {
    let Ok(listing) = Command::new("ps").args(["-A", "-o", "pid=,ppid="]).output() else { return };
    let mut parent_of: Vec<(i32, i32)> = Vec::new();
    for line in String::from_utf8_lossy(&listing.stdout).lines() {
        let mut numbers = line.split_whitespace().filter_map(|n| n.parse::<i32>().ok());
        if let (Some(pid), Some(ppid)) = (numbers.next(), numbers.next()) {
            parent_of.push((pid, ppid));
        }
    }
    let mut found = vec![std::process::id() as i32];
    let mut next = 0;
    while next < found.len() {
        let parent = found[next];
        next += 1;
        for &(pid, ppid) in &parent_of {
            if ppid == parent && !found.contains(&pid) {
                found.push(pid);
            }
        }
    }
    for &pid in &found[1..] {
        // SAFETY: SIGKILL to a process this one started; one that is gone already gives ESRCH, which is what is wanted.
        unsafe {
            libc::kill(pid, libc::SIGKILL);
        }
    }
}

/// The test harness ends the process with `exit`, which runs this hook: the directories that last until exit go now. A directory of an
/// ordinary guard that is still alive here was held by a static without [`temp_dir_until_exit`]: it is removed too, and named.
extern "C" fn remove_at_exit() {
    use std::io::Write;
    let dirs: Vec<(PathBuf, bool)> = std::mem::take(&mut *live());
    for (dir, until_exit) in dirs {
        if !until_exit {
            let _ = writeln!(std::io::stderr(), "the temp directory {} was still held when the tests ended (a guard in a static: use temp_dir_until_exit)", dir.display());
        }
        if let Err(why) = remove(&dir) {
            let _ = writeln!(std::io::stderr(), "{why}");
        }
    }
}

/// Once per process: the exit hook, and SIGINT, SIGTERM and SIGHUP removing every live directory and then ending the process the way the
/// signal would have.
fn install_cleanup() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: `remove_at_exit` is an `extern "C"` function that takes no arguments and does not unwind.
        unsafe {
            libc::atexit(remove_at_exit);
        }
        for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            // SAFETY: `action` is a fully initialised sigaction (zeroed, then the handler and an empty mask); `on_signal` only stores to an atomic.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
                libc::sigemptyset(&mut action.sa_mask);
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
        }
        std::thread::Builder::new()
            .name("temp-signal".into())
            .spawn(|| {
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    let signal = SIGNALLED.load(std::sync::atomic::Ordering::SeqCst);
                    if signal == 0 {
                        continue;
                    }
                    // What the tests started (a fake CLI, a model) would write into the directories being removed and make them again: it
                    // goes first, and once more after the directories in case a test thread started another meanwhile.
                    for _ in 0..2 {
                        kill_descendants();
                        let dirs: Vec<(PathBuf, bool)> = live().clone();
                        for (dir, _) in &dirs {
                            let _ = remove(dir);
                        }
                    }
                    // SAFETY: back to the default action, then the same signal again: the process ends as it would have, status included.
                    unsafe {
                        libc::signal(signal, libc::SIG_DFL);
                        libc::raise(signal);
                    }
                }
            })
            .expect("start the thread that cleans up on a signal");
    });
}

/// [`temp_dir`] for a fixture that lives in a `static`: nothing drops a static, so the directory is removed when the process exits instead.
pub fn temp_dir_until_exit() -> Temp {
    let mut temp = temp_dir();
    for entry in live().iter_mut() {
        if entry.0 == temp.path {
            entry.1 = true;
        }
    }
    temp.until_exit = true;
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
