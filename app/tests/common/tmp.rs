//! Scratch folders for tests: one owned guard that removes its folder when it is dropped, panicking test or not.
//!
//! This file is the only place a test makes a folder under the system temp dir (`std::env::temp_dir()`, so `TMPDIR` is honoured; the
//! regression check `scripts/check-tmp-clean.sh` points it at a fresh folder and fails on anything left in it). It is shared by the
//! integration tests (`mod common`) and the unit tests (`#[path]` in `main.rs`), so both make and remove folders the same way. Folders are
//! named `rundr-<tag>-<random>`, so a leftover can be traced to the test that made it.
//!
//! A folder that cannot be removed fails the test that owns it, with the folder's name and the reason: it is never left silently. A process
//! that is ended by SIGINT, SIGTERM or SIGHUP (a run that is cancelled or timed out) removes the folders of every guard that is alive
//! before it goes; SIGKILL cannot be caught, and a run ended that way leaves the folders of the tests that were running.
//!
//! A test that hands the folder to a process it started (the headless app, a fake CLI) must end that process before the guard goes
//! out of scope: declare the guard first, so it is dropped last.
#![allow(dead_code)] // each test binary uses its own part of this module

use std::ffi::OsStr;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Mutex, Once};
use std::time::Duration;

pub struct Tmp {
    path: PathBuf,
}

/// The folder of every guard that is alive: what a signal that ends the process removes.
static LIVE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

impl Tmp {
    /// A new, empty folder named `rundr-<tag>-<random>`.
    pub fn new(tag: &str) -> Tmp {
        halt_if_signalled();
        let dir = tempfile::Builder::new().prefix(&format!("rundr-{tag}-")).tempdir().expect("make a scratch folder");
        // From here the guard removes it (and says so when it cannot): the `TempDir` would drop its errors.
        let path = dir.keep();
        install_signal_cleanup();
        locked().push(path.clone());
        halt_if_signalled();
        Tmp { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Deref for Tmp {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for Tmp {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<OsStr> for Tmp {
    fn as_ref(&self) -> &OsStr {
        self.path.as_os_str()
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let removed = remove(&self.path);
        locked().retain(|p| *p != self.path);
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

fn locked() -> std::sync::MutexGuard<'static, Vec<PathBuf>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Removes `dir` and everything in it. A test may have made a folder it cannot read or enter (mode 000) on purpose: every folder below is
/// given its owner's access first. A process the test started may still be closing its files, so a failure is tried again for a second
/// before it is reported. `Err` says which folder is left and why.
fn remove(dir: &Path) -> Result<(), String> {
    let mut last = None;
    for _ in 0..50 {
        reopen(dir);
        match std::fs::remove_dir_all(dir) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let why = last.map(|e| e.to_string()).unwrap_or_default();
    Err(format!("the scratch folder {} could not be removed and is left behind: {why}", dir.display()))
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
static SIGNALLED: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_signal(signal: libc::c_int) {
    SIGNALLED.store(signal, Ordering::SeqCst);
}

/// A process that was signalled is on its way out (the thread below ends it): a test thread that goes on must not make a folder the sweep
/// would miss, so it waits here for the end.
fn halt_if_signalled() {
    while SIGNALLED.load(Ordering::SeqCst) != 0 {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// SIGKILLs every process this one started and every process those started (found with `ps`, which Linux and macOS both have).
fn kill_descendants() {
    let Ok(listing) = std::process::Command::new("ps").args(["-A", "-o", "pid=,ppid="]).output() else { return };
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

/// Once per process: SIGINT, SIGTERM and SIGHUP remove every live folder, then end the process the way the signal would have.
fn install_signal_cleanup() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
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
            .name("scratch-signal".into())
            .spawn(|| {
                loop {
                    std::thread::sleep(Duration::from_millis(20));
                    let signal = SIGNALLED.load(Ordering::SeqCst);
                    if signal == 0 {
                        continue;
                    }
                    // What the test started (the headless app, a fake CLI) would write into the folders being removed and make them again:
                    // it goes first, and once more after the folders in case a test thread started another meanwhile.
                    for _ in 0..2 {
                        kill_descendants();
                        let folders: Vec<PathBuf> = locked().clone();
                        for dir in &folders {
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
