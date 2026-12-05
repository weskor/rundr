//! Which binary this is, in text an agent reads and in a record: its absolute path (quoted for a shell when it needs it), how it is called (`rundr` when that is on `PATH` and is this binary, else the quoted
//! path) and its build, the pair (version, when its executable was written). Read **once**, at process start ([`init`]) and kept: a binary replaced under a running process (a package upgrade, a rebuild)
//! must not make it forget what it is.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// `text` as one word of a POSIX shell: as it is when it holds only `[A-Za-z0-9/._+-]`, else in single quotes with each `'` written `'\''`.
pub fn shell_quote(text: &str) -> String {
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "/._+-".contains(c)) {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// `rundr` when `on_path("rundr")` (the lookup is injected; both paths resolved, as `read` does) is `current`, else `current` itself, shell-quoted.
pub fn exe_to_call(current: &Path, on_path: impl Fn(&str) -> Option<PathBuf>) -> String {
    if on_path("rundr").is_some_and(|p| p == current) {
        return "rundr".to_owned();
    }
    shell_quote(&current.to_string_lossy())
}

/// The first executable called `name` in the directories of `path` (the `PATH` variable's text), resolved.
pub fn lookup(name: &str, path: &std::ffi::OsStr) -> Option<PathBuf> {
    std::env::split_paths(path).map(|d| d.join(name)).find(|p| p.metadata().is_ok_and(|m| m.is_file() && executable(&m))).and_then(|p| p.canonicalize().ok())
}

#[cfg(unix)]
fn executable(m: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn executable(_: &std::fs::Metadata) -> bool {
    true
}

/// A code span that holds `text` whatever it holds.
pub fn code(text: &str) -> String {
    if text.contains('`') { format!("`` {text} ``") } else { format!("`{text}`") }
}

/// Which build a binary is: its version and when its executable was written, in milliseconds since 1970 (0 when it cannot be told). The later pair is the newer build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Build {
    pub version: String,
    pub time: u64,
}

impl Build {
    fn key(&self) -> ((u64, u64, u64), u64) {
        let mut parts = self.version.trim().split(['.', '-', '+']).map(|n| n.parse::<u64>().unwrap_or(0));
        ((parts.next().unwrap_or(0), parts.next().unwrap_or(0), parts.next().unwrap_or(0)), self.time)
    }

    /// Whether `self` is a strictly later build than `other`.
    pub fn newer_than(&self, other: &Build) -> bool {
        self.key() > other.key()
    }

    /// As a record keeps it: `<version> <time>`.
    pub fn text(&self) -> String {
        format!("{} {}", self.version, self.time)
    }

    pub fn parse(text: &str) -> Option<Build> {
        let (version, time) = text.trim().split_once(' ')?;
        Some(Build { version: version.to_owned(), time: time.parse().ok()? })
    }
}

/// This binary: where it is, how it is called in what an agent reads, and which build it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct This {
    /// Its absolute path, resolved.
    pub path: PathBuf,
    /// The same, quoted for a shell when it needs it: what an installed copy names.
    pub quoted: String,
    /// `rundr` when that is on `PATH` and is this binary, else `quoted`: what the launch note and `skill show` say.
    pub call: String,
    pub build: Build,
}

impl This {
    /// `current` (resolved) as it is called when `on_path` (the lookup of `PATH`, injected) finds `rundr` at it, and the build `build`.
    pub fn new(current: PathBuf, on_path: impl Fn(&str) -> Option<PathBuf>, build: Build) -> This {
        let quoted = shell_quote(&current.to_string_lossy());
        let call = exe_to_call(&current, on_path);
        This { path: current, quoted, call, build }
    }
}

static THIS: OnceLock<Option<This>> = OnceLock::new();

/// Reads what this binary is, for good: the first thing a process does (window, engine and command line alike), before anything can replace the file it runs from.
pub fn init() {
    let _ = this();
}

/// This binary, as [`init`] read it. None on Windows (rundr does not teach agents there yet) and when it cannot be told. The first call reads the disk, so a process calls [`init`] at its start.
pub fn this() -> Option<&'static This> {
    THIS.get_or_init(read).as_ref()
}

fn read() -> Option<This> {
    if cfg!(windows) {
        return None;
    }
    let current = std::env::current_exe().ok()?.canonicalize().ok()?;
    let time = current.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
    let path = std::env::var_os("PATH").unwrap_or_default();
    Some(This::new(current, |name| lookup(name, &path), Build { version: env!("CARGO_PKG_VERSION").to_owned(), time }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rundr_only_when_the_one_on_path_is_this_binary() {
        let me = Path::new("/opt/rundr/bin/rundr");
        assert_eq!(exe_to_call(me, |_| Some(me.to_path_buf())), "rundr");
        assert_eq!(exe_to_call(me, |_| Some(PathBuf::from("/usr/bin/rundr"))), "/opt/rundr/bin/rundr");
        assert_eq!(exe_to_call(me, |_| None), "/opt/rundr/bin/rundr");
    }

    /// A path with anything a shell reads is one word again: a space, a quote, `$`, a backtick, a newline.
    #[test]
    fn a_path_is_quoted_whenever_a_shell_could_read_more_in_it() {
        for (path, quoted) in [
            ("/Applications/My App/rundr", "'/Applications/My App/rundr'"),
            ("/o'brien/rundr", "'/o'\\''brien/rundr'"),
            ("/a$HOME/rundr", "'/a$HOME/rundr'"),
            ("/a`id`/rundr", "'/a`id`/rundr'"),
            ("/a\"b/rundr", "'/a\"b/rundr'"),
            ("/a\nb/rundr", "'/a\nb/rundr'"),
            ("/opt/r-1.2_x+y/rundr", "/opt/r-1.2_x+y/rundr"),
        ] {
            assert_eq!(exe_to_call(Path::new(path), |_| None), quoted, "{path:?}");
        }
    }
}
