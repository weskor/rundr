//! Finding herdr-core (`hc`) on this machine. The app doesn't carry one: it
//! uses the core people installed.
//!
//! Where it looks, in order: `HERDR_CORE_DIRS` (tests: replaces everything
//! below); this process's PATH and the usual install places (~/.local/bin,
//! Homebrew, ...); then the person's login shell's PATH (an app opened from
//! the Dock or a launcher doesn't get it). A candidate counts only if
//! `--version` says `hc …`: some window managers ship an unrelated `hc`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

static BIN: OnceLock<PathBuf> = OnceLock::new();

/// The person's home folder (the profile folder on Windows).
pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| "/".into())
}

/// The core the app runs: found on first use (`hc` if none is found, so
/// connecting reports the missing binary). Only one that was found is kept:
/// one that is installed while the app runs is found by the next try.
pub fn path() -> PathBuf {
    match BIN.get() {
        Some(bin) => bin.clone(),
        None => find(None).map_or_else(|| PathBuf::from("hc"), |bin| BIN.get_or_init(|| bin).clone()),
    }
}

/// Uses this core from now on, and puts its folder first on PATH so
/// anything the app runs finds the same one. Call before the first `path()`.
pub fn use_core(bin: PathBuf) {
    if let Some(dir) = bin.parent() {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs: Vec<PathBuf> = vec![dir.to_path_buf()];
        dirs.extend(std::env::split_paths(&path).filter(|d| d != dir));
        if let Ok(joined) = std::env::join_paths(dirs) {
            // SAFETY: set once at start, before other threads read the environment.
            unsafe { std::env::set_var("PATH", joined) };
        }
    }
    let _ = BIN.set(bin);
}

/// Finder and Dock launches don't inherit the person's shell PATH.
#[cfg(target_os = "macos")]
pub fn fill_path() {
    if std::os::unix::process::parent_id() != 1 {
        return;
    }
    let home = home();
    let current = std::env::var_os("PATH").unwrap_or_default();
    if let Some(path) = merged_path(login_shell_path().as_deref(), &usual_dirs(&home)[..3], &current) {
        // SAFETY: called at startup, before other threads read the environment.
        unsafe { std::env::set_var("PATH", path) };
    }
}

#[cfg(any(target_os = "macos", test))]
fn merged_path(login: Option<&std::ffi::OsStr>, usual: &[PathBuf], current: &std::ffi::OsStr) -> Option<std::ffi::OsString> {
    let mut dirs: Vec<PathBuf> = login.map(|path| dirs_on(path).collect()).unwrap_or_default();
    dirs.extend_from_slice(usual);
    dirs.extend(dirs_on(current));
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|dir| seen.insert(dir.clone()));
    std::env::join_paths(dirs).ok()
}

/// Where a core of this session listens, as herdr-core places it: `$HC_SOCKET`; else `$XDG_RUNTIME_DIR/herdr-core/<session>.sock`; else, in its state directory,
/// `$XDG_STATE_HOME/herdr-core/<session>/<session>.sock` (`~/.local/state` without `XDG_STATE_HOME`: macOS sets no `XDG_RUNTIME_DIR`). The session is `$HC_SESSION`, else `default`.
fn socket_path() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let session = var("HC_SESSION").map(|s| s.to_string_lossy().into_owned());
    socket_at(var("HC_SOCKET"), var("XDG_RUNTIME_DIR"), var("XDG_STATE_HOME"), &home(), session.as_deref().unwrap_or("default"))
}

fn socket_at(socket: Option<std::ffi::OsString>, runtime: Option<std::ffi::OsString>, state: Option<std::ffi::OsString>, home: &Path, session: &str) -> PathBuf {
    if let Some(socket) = socket {
        return socket.into();
    }
    let file = format!("{session}.sock");
    if let Some(run) = runtime {
        return PathBuf::from(run).join("herdr-core").join(file);
    }
    state.map_or_else(|| home.join(".local/state"), PathBuf::from).join("herdr-core").join(session).join(file)
}

/// Whether a herdr-core is serving, **without starting one**: `hc connect`, `hc ls` and `hc server status` each start a core when none runs (measured on 0.1.22), so a program that must not start one asks
/// here first. The core's socket is connected to and dropped. None: it cannot be told (not a Unix system).
pub fn listening() -> Option<bool> {
    #[cfg(unix)]
    {
        Some(std::os::unix::net::UnixStream::connect(socket_path()).is_ok())
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// `hc X.Y.Z` if this binary is herdr-core and runs.
pub fn version(bin: &Path) -> Option<String> {
    let out = crate::spawn::command(bin).arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && text.starts_with("hc ")).then_some(text)
}

/// The first herdr-core found, or None.
pub fn find(configured: Option<&str>) -> Option<PathBuf> {
    let home = home();
    let pick = |candidates: Vec<PathBuf>| candidates.into_iter().filter(|c| c.is_file()).find(|c| version(c).is_some());
    if let Some(found) = pick(configured.map(|c| vec![expand(c, &home)]).unwrap_or_default()) {
        return Some(found);
    }
    // Tests: HERDR_CORE_DIRS replaces every place Herdr would look.
    if let Some(dirs) = std::env::var_os("HERDR_CORE_DIRS") {
        return pick(std::env::split_paths(&dirs).flat_map(|d| names(&d)).collect());
    }
    // The quick places first; the login shell (slow) only if they have none.
    let path = std::env::var_os("PATH").unwrap_or_default();
    let quick: Vec<PathBuf> = dirs_on(&path).chain(usual_dirs(&home)).flat_map(|d| names(&d)).collect();
    pick(quick).or_else(|| pick(dirs_on(&login_shell_path()?).flat_map(|d| names(&d)).collect()))
}

fn expand(p: &str, home: &Path) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(p),
    }
}

fn names(dir: &Path) -> [PathBuf; 2] {
    let exe = std::env::consts::EXE_SUFFIX;
    [dir.join(format!("herdr-core{exe}")), dir.join(format!("hc{exe}"))]
}

fn dirs_on(path: &std::ffi::OsStr) -> impl Iterator<Item = PathBuf> + '_ {
    std::env::split_paths(path)
}

/// Where herdr-core gets installed: its own installer and Herdr 1.x's
/// (~/.local/bin), Homebrew, mise, Nix, cargo.
fn usual_dirs(home: &Path) -> Vec<PathBuf> {
    if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData/Local"));
        return vec![local.join("Programs/herdr-core"), home.join(".cargo/bin")];
    }
    vec![
        home.join(".local/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        home.join(".local/share/mise/shims"),
        home.join(".nix-profile/bin"),
        PathBuf::from("/run/current-system/sw/bin"),
        home.join(".cargo/bin"),
    ]
}

/// The PATH the person's login shell sets up, or None if it doesn't answer quickly.
fn login_shell_path() -> Option<std::ffi::OsString> {
    if cfg!(windows) {
        return None;
    }
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let mut child = Command::new(shell)
        .args(["-lc", "printf %s \"$PATH\""])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // A slow or interactive shell profile must not hold up the app.
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        if child.try_wait().ok()?.is_some() {
            break;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    Some(out.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_path_keeps_shell_order_and_falls_back_to_usual_dirs() {
        let usual = [PathBuf::from("/home/test/.local/bin"), PathBuf::from("/opt/homebrew/bin")];
        let current = std::env::join_paths(["/usr/bin", "/bin"]).unwrap();
        let login = std::env::join_paths(["/custom/bin", "/opt/homebrew/bin", "/usr/bin"]).unwrap();
        let merged = merged_path(Some(&login), &usual, &current).unwrap();
        assert_eq!(std::env::split_paths(&merged).collect::<Vec<_>>(), ["/custom/bin", "/opt/homebrew/bin", "/usr/bin", "/home/test/.local/bin", "/bin"].map(PathBuf::from));
        let fallback = merged_path(None, &usual, &current).unwrap();
        assert_eq!(std::env::split_paths(&fallback).collect::<Vec<_>>(), ["/home/test/.local/bin", "/opt/homebrew/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    }

    #[test]
    fn the_socket_is_where_herdr_core_puts_it() {
        let home = Path::new("/home/me");
        let os = |s: &str| Some(std::ffi::OsString::from(s));
        assert_eq!(socket_at(os("/x/hc.sock"), os("/run/user/1"), os("/s"), home, "default"), PathBuf::from("/x/hc.sock"));
        assert_eq!(socket_at(None, os("/run/user/1"), os("/s"), home, "work"), PathBuf::from("/run/user/1/herdr-core/work.sock"));
        assert_eq!(socket_at(None, None, os("/s"), home, "work"), PathBuf::from("/s/herdr-core/work/work.sock"));
        assert_eq!(socket_at(None, None, None, home, "default"), PathBuf::from("/home/me/.local/state/herdr-core/default/default.sock"));
    }

    // Fakes the binary with a shell script.
    #[cfg(unix)]
    #[test]
    fn only_a_binary_that_says_hc_counts() {
        let tmp = tempfile::Builder::new().prefix("rundr-core-find-").tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let fake = dir.join("hc");
        std::fs::write(&fake, "#!/bin/sh\necho 'herbstclient 0.9'\n").unwrap();
        std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        assert_eq!(version(&fake), None);
        let real = dir.join("herdr-core");
        std::fs::write(&real, "#!/bin/sh\necho 'hc 0.1.1'\n").unwrap();
        std::fs::set_permissions(&real, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        // A script just written can be refused with "text file busy" while another test thread's fork still holds its write handle: asked again, it runs.
        let mut said = version(&real);
        for _ in 0..40 {
            if said.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
            said = version(&real);
        }
        assert_eq!(said.as_deref(), Some("hc 0.1.1"));
        assert_eq!(find(Some(real.to_str().unwrap())), Some(real.clone()));
    }
}
