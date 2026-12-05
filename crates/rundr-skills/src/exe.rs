//! How to call this binary in text an agent reads: `rundr` when that is on `PATH` and is this binary, else this binary's absolute path.

use std::path::{Path, PathBuf};

/// `rundr` when `on_path("rundr")` (the lookup is injected; both paths resolved, as `this_binary` does) is `current`, else `current` itself, quoted when it holds a space.
pub fn exe_to_call(current: &Path, on_path: impl Fn(&str) -> Option<PathBuf>) -> String {
    if on_path("rundr").is_some_and(|p| p == current) {
        return "rundr".to_owned();
    }
    let path = current.to_string_lossy();
    if path.contains(char::is_whitespace) { format!("'{path}'") } else { path.into_owned() }
}

/// The first executable called `name` in the directories of `path` (the `PATH` variable's text), resolved.
pub fn lookup(name: &str, path: &std::ffi::OsStr) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(path).map(|d| d.join(name)).find(|p| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)).and_then(|p| p.canonicalize().ok())
}

/// How to call the running binary: `exe_to_call` over this process's executable and the real `PATH`. Reads the disk; not for the window's thread.
pub fn this_binary() -> Option<String> {
    let current = std::env::current_exe().ok()?.canonicalize().ok()?;
    let path = std::env::var_os("PATH").unwrap_or_default();
    Some(exe_to_call(&current, |name| lookup(name, &path)))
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
        assert_eq!(exe_to_call(Path::new("/Applications/My App/rundr"), |_| None), "'/Applications/My App/rundr'");
    }
}
