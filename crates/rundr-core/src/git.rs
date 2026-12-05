//! What git says about a terminal's folder, for the sidebar: the branch and how far it is from its upstream
//! (`git status --porcelain=v2 --branch`, as herdr-app's spaces list reads it) and which repository the folder
//! belongs to (`git rev-parse`), so a worktree's space nests under its main checkout's.
//!
//! Git runs off the UI thread (`folders`): in this process for a folder of this computer, through the
//! core's `machine.exec` for another machine's. A local repository is also watched (by `folders`, on its own thread): `repo_stamp`
//! changes when a commit, a checkout or a fetch touches it, and the folder is asked again then.

use crate::hc::Core;
use crate::model::FolderInfo;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

/// How long a git run may take before it is stopped.
pub const TIMEOUT: Duration = Duration::from_secs(20);

/// Settings every `git` run here carries: no filesystem monitor and no `ext::` transport (both are programs the
/// repository's own config could name). No flag newer than git 2.5: remote machines run older gits.
pub const BASE: [&str; 4] = ["-c", "core.fsmonitor=false", "-c", "protocol.ext.allow=never"];

/// The branch line of a status: only the headers are read, so untracked files are not looked for.
pub const STATUS: [&str; 4] = ["status", "--porcelain=v2", "--branch", "--untracked-files=no"];

/// The checkout's repository (its common git directory), its top folder and its own git directory (a linked
/// worktree's lives inside the repository's). Git may answer with paths relative to the folder asked.
pub const PLACE: [&str; 4] = ["rev-parse", "--git-common-dir", "--show-toplevel", "--git-dir"];

/// How a git run ended: whether it exited 0, its stdout and stderr.
pub struct Ran {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Why a command gave no answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Stopped {
    /// It could not be started.
    NotRun,
    /// It was still running at the deadline and was killed.
    TimedOut,
}

/// Runs `cmd` (stdin closed, stdout and stderr read) to its end, or kills it at `timeout`: its exit code and what it printed.
pub fn capture(cmd: std::process::Command, timeout: Duration) -> Result<(Option<i32>, String, String), Stopped> {
    let (code, out, err) = capture_bytes(cmd, timeout)?;
    Ok((code, String::from_utf8_lossy(&out).into_owned(), err))
}

/// [`capture`] with stdout as the bytes git wrote: a file name that is not UTF-8 stays what it is.
pub fn capture_bytes(mut cmd: std::process::Command, timeout: Duration) -> Result<(Option<i32>, Vec<u8>, String), Stopped> {
    use std::io::Read;
    use std::process::Stdio;
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|_| Stopped::NotRun)?;
    let drain = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            bytes
        })
    };
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(Stopped::NotRun);
    };
    let (out, err) = (drain(Box::new(stdout)), drain(Box::new(stderr)));
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Stopped::TimedOut);
            }
        }
    };
    Ok((status.code(), out.join().unwrap_or_default(), String::from_utf8_lossy(&err.join().unwrap_or_default()).into_owned()))
}

/// Variables that would point a `git -C <folder>` at another repository than the folder's: the runner never passes them on.
pub const REPOSITORY_ENV: [&str; 6] = ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR", "GIT_NAMESPACE", "GIT_OBJECT_DIRECTORY"];

/// `git args…` in `cwd`, as every run here starts it.
fn command(cwd: &std::ffi::OsStr, args: &[&str]) -> std::process::Command {
    let mut cmd = crate::spawn::command("git");
    cmd.args(BASE).arg("-C").arg(cwd).args(args);
    for var in REPOSITORY_ENV {
        cmd.env_remove(var);
    }
    // `status` takes no index lock: a look at a repository must not touch the files that are watched for changes.
    cmd.env("GIT_TERMINAL_PROMPT", "0").env("GIT_PAGER", "cat").env("GIT_OPTIONAL_LOCKS", "0");
    cmd
}

/// Runs `git args…` in `cwd`; `None` when it could not be run at all or did not finish in time.
pub fn run(cwd: &str, args: &[&str]) -> Option<Ran> {
    let (code, stdout, stderr) = capture(command(cwd.as_ref(), args), TIMEOUT).ok()?;
    Some(Ran { ok: code == Some(0), stdout, stderr })
}

/// How a git run ended, with stdout as bytes.
pub struct RanBytes {
    /// The exit code; `None` when a signal ended it.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

/// [`run`] for a folder that is a path (not necessarily UTF-8), stopped at `within` (at most [`TIMEOUT`]), with stdout as bytes.
pub fn run_bytes(cwd: &std::path::Path, args: &[&str], within: Duration) -> Option<RanBytes> {
    let (code, stdout, stderr) = capture_bytes(command(cwd.as_os_str(), args), within.min(TIMEOUT)).ok()?;
    Some(RanBytes { code, stdout, stderr })
}

/// The branch, and commits ahead and behind, from a status's `# branch.…` headers.
pub fn parse_status(out: &str) -> (Option<String>, u32, u32) {
    let (mut branch, mut ahead, mut behind) = (None, 0, 0);
    for line in out.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            branch = Some(head.trim().to_owned()).filter(|h| h != "(detached)");
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            let mut numbers = ab.split_whitespace().map(|n| n.trim_start_matches(['+', '-']).parse::<u32>().unwrap_or(0));
            ahead = numbers.next().unwrap_or(0);
            behind = numbers.next().unwrap_or(0);
        }
    }
    (branch, ahead, behind)
}

/// The commit HEAD is at, from a status's `# branch.oid` header: empty before the first commit (git prints `(initial)`).
pub fn parse_head(out: &str) -> String {
    out.lines().find_map(|l| l.strip_prefix("# branch.oid ")).map(str::trim).filter(|h| *h != "(initial)").unwrap_or_default().to_owned()
}

/// The repository's name, its common git directory's: the folder that holds `.git`, else the bare directory's own
/// name without `.git`.
fn repo_name(common: &str) -> String {
    let common = common.trim_end_matches('/');
    let base = |path: &str| path.rsplit('/').find(|s| !s.is_empty()).unwrap_or(path).to_owned();
    match common.strip_suffix("/.git") {
        Some(top) => base(top),
        None => base(common).trim_end_matches(".git").to_owned(),
    }
}

/// `path` made absolute against `cwd` and cleaned of `.` and `..` (lexically: the folder may be on another machine); a
/// folder of this computer also resolves links, as git's own `--show-toplevel` does.
fn absolute(cwd: &str, path: &str, local: bool) -> String {
    let joined = if path.starts_with('/') || path.chars().nth(1) == Some(':') { path.to_owned() } else { format!("{}/{path}", cwd.trim_end_matches('/')) };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    let clean = format!("{}{}", if joined.starts_with('/') { "/" } else { "" }, parts.join("/"));
    if local { std::fs::canonicalize(&clean).map_or(clean, |p| p.to_string_lossy().into_owned()) } else { clean }
}

/// A folder's facts from what git printed for `STATUS` and `PLACE` there, and whether it is a repository (or git
/// could not say: asked again later). Only git's own "not a git repository" is remembered as no repository; a run that
/// failed, timed out, or a repository git won't read is asked again.
pub fn facts(cwd: &str, status: Option<&Ran>, place: Option<&Ran>, local: bool) -> (FolderInfo, bool) {
    let none = FolderInfo { top: cwd.into(), ..Default::default() };
    let (Some(status), Some(place)) = (status, place) else {
        return (none, true);
    };
    if !status.ok || !place.ok {
        let no = [status, place].iter().any(|r| !r.ok && r.stderr.to_lowercase().contains("not a git repository"));
        return (none, !no);
    }
    let mut lines = place.stdout.lines();
    let (Some(common), Some(top), Some(git_dir)) = (lines.next(), lines.next(), lines.next()) else {
        return (none, true);
    };
    let (common, git_dir) = (absolute(cwd, common, local), absolute(cwd, git_dir, local));
    let top = if local { absolute(cwd, top, true) } else { top.to_owned() };
    let (branch, ahead, behind) = parse_status(&status.stdout);
    let head = parse_head(&status.stdout);
    let linked = common != git_dir;
    (FolderInfo { name: repo_name(&common), top, branch, head, ahead, behind, repo: common, git_dir, linked }, true)
}

/// The facts of a folder of this computer (runs git).
pub fn local(cwd: &str) -> (FolderInfo, bool) {
    let status = run(cwd, &STATUS);
    let place = run(cwd, &PLACE);
    facts(cwd, status.as_ref(), place.as_ref(), true)
}

/// The facts of a folder of another machine: git runs there, through the core.
pub fn remote(core: &Core, machine: &str, cwd: &str) -> (FolderInfo, bool) {
    use base64::Engine;
    let decoded = |v: &Value, k: &str| base64::engine::general_purpose::STANDARD.decode(v[k].as_str().unwrap_or_default()).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
    let ask = |args: &[&str]| -> Option<Ran> {
        let argv: Vec<&str> = ["git"].into_iter().chain(BASE).chain(["-C", cwd]).chain(args.iter().copied()).collect();
        let r = core.call_timeout("machine.exec", json!({ "argv": argv, "on": machine, "timeout": 20 }), Duration::from_secs(30)).ok().filter(|r| r["timed_out"] != true)?;
        Some(Ran { ok: r["code"] == 0, stdout: decoded(&r, "stdout")?, stderr: decoded(&r, "stderr")? })
    };
    let (status, place) = (ask(&STATUS), ask(&PLACE));
    facts(cwd, status.as_ref(), place.as_ref(), false)
}

/// What changes in a local repository when a commit, a checkout or a fetch happens: the newest modification of the
/// files git writes then (the checkout's HEAD and its reflog, the fetch record, the packed refs, the branch folders).
/// A push moves no file here, which the sidebar's periodic look catches.
pub fn repo_stamp(info: &FolderInfo) -> u128 {
    let (common, git_dir) = (PathBuf::from(&info.repo), PathBuf::from(&info.git_dir));
    let paths = [git_dir.join("HEAD"), git_dir.join("logs").join("HEAD"), common.join("FETCH_HEAD"), common.join("packed-refs"), common.join("refs").join("heads"), common.join("refs").join("remotes")];
    paths.iter().filter_map(|p| std::fs::metadata(p).ok()?.modified().ok()).filter_map(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ran(ok: bool, stdout: &str, stderr: &str) -> Ran {
        Ran { ok, stdout: stdout.into(), stderr: stderr.into() }
    }

    const STATUS_OUT: &str = "# branch.oid 9fceb02\n# branch.head fix/login\n# branch.upstream origin/fix/login\n# branch.ab +3 -71\n1 .M N... 100644 100644 100644 a b src/x.rs\n";

    #[test]
    fn a_status_gives_branch_and_distance_from_upstream() {
        assert_eq!(parse_status(STATUS_OUT), (Some("fix/login".into()), 3, 71));
        // No upstream: no `branch.ab` line, nothing ahead or behind. A detached head has no branch.
        assert_eq!(parse_status("# branch.oid abc\n# branch.head main\n"), (Some("main".into()), 0, 0));
        assert_eq!(parse_status("# branch.oid abc\n# branch.head (detached)\n"), (None, 0, 0));
    }

    #[test]
    fn the_head_is_the_commit_the_status_names_and_empty_before_the_first_commit() {
        assert_eq!(parse_head(STATUS_OUT), "9fceb02");
        assert_eq!(parse_head("# branch.oid (initial)\n# branch.head main\n"), "");
        assert_eq!(parse_head(""), "");
        let (info, _) = facts("/src/app", Some(&ran(true, STATUS_OUT, "")), Some(&ran(true, ".git\n/src/app\n.git\n", "")), false);
        assert_eq!(info.head, "9fceb02", "a commit or a checkout makes the folder's facts differ, so it is looked at again");
    }

    #[test]
    fn a_worktree_is_linked_and_the_repository_is_named_by_the_folder_with_its_git_directory() {
        let (main, repo) = facts("/src/app/lib", Some(&ran(true, STATUS_OUT, "")), Some(&ran(true, "../.git\n/src/app\n../.git\n", "")), false);
        assert!(repo);
        assert_eq!((main.name.as_str(), main.top.as_str(), main.linked, main.ahead, main.behind), ("app", "/src/app", false, 3, 71));
        let (wt, _) = facts("/src/app-wt", Some(&ran(true, STATUS_OUT, "")), Some(&ran(true, "/src/app/.git\n/src/app-wt\n/src/app/.git/worktrees/app-wt\n", "")), false);
        assert_eq!((wt.repo.as_str(), wt.name.as_str(), wt.linked), ("/src/app/.git", "app", true));
        let (bare, _) = facts("/srv/app.git/wt", Some(&ran(true, "# branch.head main\n", "")), Some(&ran(true, "/srv/app.git\n/srv/wt\n/srv/app.git/worktrees/wt\n", "")), false);
        assert_eq!((bare.name.as_str(), bare.linked), ("app", true));
    }

    #[test]
    fn relative_answers_are_made_absolute_against_the_folder_asked() {
        assert_eq!(absolute("/src/app/lib", "../.git", false), "/src/app/.git");
        assert_eq!(absolute("/src/app", ".git", false), "/src/app/.git");
        assert_eq!(absolute("/src/app", "/elsewhere/.git/", false), "/elsewhere/.git");
    }

    #[test]
    fn only_gits_own_no_means_no_repository() {
        let no = ran(false, "", "fatal: not a git repository (or any of the parent directories): .git");
        let (info, repo) = facts("/tmp", Some(&no), Some(&no), false);
        assert!(!repo && info.repo.is_empty() && info.top == "/tmp");
        // A run that failed for another reason, or never ran, is asked again.
        let (_, repo) = facts("/tmp", Some(&ran(false, "", "fatal: unsafe repository")), Some(&no), false);
        assert!(!repo);
        let (_, repo) = facts("/tmp", Some(&ran(false, "", "fatal: unsafe repository")), Some(&ran(false, "", "fatal: unsafe repository")), false);
        assert!(repo);
        assert!(facts("/tmp", None, None, false).1);
    }

    #[cfg(unix)]
    #[test]
    fn a_run_never_inherits_the_variables_that_name_another_repository() {
        let cmd = command("/folder".as_ref(), &["status"]);
        let removed: Vec<&str> = cmd.get_envs().filter(|(_, v)| v.is_none()).filter_map(|(k, _)| k.to_str()).collect();
        for var in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR", "GIT_NAMESPACE", "GIT_OBJECT_DIRECTORY"] {
            assert!(removed.contains(&var), "{var} would reach git: {removed:?}");
        }
    }

    #[test]
    fn stdout_keeps_the_bytes_git_wrote() {
        let mut printf = std::process::Command::new("printf");
        printf.arg("a\\377b");
        let (code, out, _) = capture_bytes(printf, Duration::from_secs(5)).unwrap();
        assert_eq!((code, out), (Some(0), vec![b'a', 0xff, b'b']));
    }

    #[test]
    fn a_command_is_stopped_at_its_deadline_and_a_missing_one_is_not_run() {
        let mut sleeper = std::process::Command::new("sleep");
        sleeper.arg("5");
        let began = Instant::now();
        assert_eq!(capture(sleeper, Duration::from_millis(150)).unwrap_err(), Stopped::TimedOut);
        assert!(began.elapsed() < Duration::from_secs(3));
        assert_eq!(capture(std::process::Command::new("rundr-no-such-program"), Duration::from_secs(1)).unwrap_err(), Stopped::NotRun);
        let mut echo = std::process::Command::new("sh");
        echo.args(["-c", "echo out; echo err >&2; exit 3"]);
        assert_eq!(capture(echo, Duration::from_secs(5)).unwrap(), (Some(3), "out\n".into(), "err\n".into()));
    }
}
