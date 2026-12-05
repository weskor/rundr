//! How to call this binary in text an agent reads: `rundr` when that is on `PATH` and is this binary, else this binary's absolute path, quoted for a shell when it needs it.

use std::path::{Path, PathBuf};

/// `text` as one word of a POSIX shell: as it is when it holds only `[A-Za-z0-9/._+-]`, else in single quotes with each `'` written `'\''`.
pub fn shell_quote(text: &str) -> String {
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "/._+-".contains(c)) {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// `rundr` when `on_path("rundr")` (the lookup is injected; both paths resolved, as `this_binary` does) is `current`, else `current` itself, shell-quoted.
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

/// How to call the running binary: `exe_to_call` over this process's executable and the real `PATH`. None on Windows (rundr does not teach agents there yet) and when it cannot be told.
/// Reads the disk; not for the window's thread.
pub fn this_binary() -> Option<String> {
    if cfg!(windows) {
        return None;
    }
    let current = std::env::current_exe().ok()?.canonicalize().ok()?;
    let path = std::env::var_os("PATH").unwrap_or_default();
    Some(exe_to_call(&current, |name| lookup(name, &path)))
}

/// Which build this is: when its executable was last written, in seconds since 1970 (0 when it cannot be told). A text written by a later build is not replaced by an earlier one's.
pub fn this_build() -> u64 {
    let modified = std::env::current_exe().and_then(|p| p.metadata()).and_then(|m| m.modified());
    modified.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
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
