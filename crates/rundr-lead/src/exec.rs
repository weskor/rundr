//! Running `git`, `hc`, `gh` and `glab`: no prompts, no console window, a deadline, and
//! errors that name the tool when it is missing.

use rundr_core::spawn;
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long a forge or git call may take before it is killed; a poller must never hang on a dead network.
pub const TIMEOUT: Duration = Duration::from_secs(45);

pub struct Output {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
    /// Stdout was longer than the limit given and the tool was stopped; `stdout` holds the first bytes, `ok` is false.
    pub truncated: bool,
}

impl Output {
    /// stderr, else stdout: what a failed tool said.
    pub fn said(&self) -> String {
        let text = if self.stderr.trim().is_empty() { &self.stdout } else { &self.stderr };
        text.trim().to_owned()
    }
}

/// Where to get a tool, for the error when it is not installed.
fn install_hint(program: &str) -> &'static str {
    match program {
        "gh" => " (needed for GitHub reviews: https://cli.github.com, then `gh auth login`)",
        "glab" => " (needed for GitLab reviews: https://gitlab.com/gitlab-org/cli, then `glab auth login`)",
        "git" => " (needed to create worktrees)",
        "hc" => " (herdr-core: needed to start and talk to workers)",
        _ => "",
    }
}

/// Settings every `git` run here carries, whatever the repository's config says: no filesystem monitor (it is a
/// program the config names, run by `status`, `diff` and `ls-files`), no `ext::` transport (a command as a URL).
pub const GIT_BASE: [&str; 4] = ["-c", "core.fsmonitor=false", "-c", "protocol.ext.allow=never"];

/// What stops a run early: it is dropped by whoever no longer wants the answer.
pub type Cancel = Arc<AtomicBool>;

/// How a run is bounded beyond its deadline.
#[derive(Clone, Copy, Default)]
pub struct Limits<'a> {
    /// Stdout is read up to this many bytes; past it the tool is killed and [`Output::truncated`] says so.
    pub stdout_cap: Option<usize>,
    /// Set from another thread to kill the tool and give up (`Err`).
    pub cancel: Option<&'a AtomicBool>,
}

/// Runs `program args…` in `cwd` and waits at most `timeout`. `Err` is a sentence for the user: the tool
/// is missing, could not start, or did not finish. A nonzero exit is not an error here: see [`Output::ok`].
/// `git` is always run with [`GIT_BASE`] and without a program for an external diff or a pager.
pub fn run<S: AsRef<OsStr>>(program: impl AsRef<OsStr>, args: &[S], cwd: Option<&Path>, timeout: Duration) -> Result<Output, String> {
    run_limited(program, args, cwd, timeout, Limits::default())
}

/// [`run`] with a cap on what is read and a way to stop it.
pub fn run_limited<S: AsRef<OsStr>>(program: impl AsRef<OsStr>, args: &[S], cwd: Option<&Path>, timeout: Duration, limits: Limits) -> Result<Output, String> {
    let program = program.as_ref();
    let name = Path::new(program).file_stem().and_then(OsStr::to_str).unwrap_or("tool").to_owned();
    let mut cmd = spawn::command(program);
    if name == "git" {
        cmd.args(GIT_BASE);
        // Whatever the person's environment names: no program for a diff, no pager, no index rewrite behind a read.
        cmd.env_remove("GIT_EXTERNAL_DIFF").env("GIT_PAGER", "cat").env("GIT_OPTIONAL_LOCKS", "0");
    }
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Nothing here may stop to ask a question nobody is there to answer.
    cmd.env("GIT_TERMINAL_PROMPT", "0").env("GH_PROMPT_DISABLED", "1").env("NO_PROMPT", "1").env("NO_COLOR", "1");
    cmd.env("GH_NO_UPDATE_NOTIFIER", "1").env("GLAB_CHECK_UPDATE", "false");
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    let mut child = cmd.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound if cwd.is_some_and(|c| !c.is_dir()) => format!("cannot run `{name}`: the folder {} does not exist", cwd.unwrap().display()),
        std::io::ErrorKind::NotFound => format!("`{name}` is not installed or not on PATH{}", install_hint(&name)),
        _ => format!("cannot run `{name}`: {e}"),
    })?;
    let over = Arc::new(AtomicBool::new(false));
    // Reads a pipe to its end, or up to `cap` bytes: past that `over` is set, so the wait below kills the tool.
    let drain = |mut pipe: Box<dyn Read + Send>, cap: Option<usize>| {
        let over = over.clone();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let mut chunk = [0u8; 64 * 1024];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let room = cap.map_or(n, |c| c.saturating_sub(bytes.len()).min(n));
                        bytes.extend_from_slice(&chunk[..room]);
                        if room < n {
                            over.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                }
            }
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let out = drain(Box::new(child.stdout.take().expect("piped")), limits.stdout_cap);
    let err = drain(Box::new(child.stderr.take().expect("piped")), None);
    let deadline = Instant::now() + timeout;
    let mut truncated = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if limits.cancel.is_some_and(|c| c.load(Ordering::Relaxed)) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("`{name}` was stopped: the answer is not wanted any more"));
            }
            Ok(None) if over.load(Ordering::Relaxed) => {
                // More than the cap was written: stop it, the rest is not read.
                truncated = true;
                let _ = child.kill();
                break child.wait().map_err(|e| format!("cannot wait for `{name}`: {e}"))?;
            }
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("`{name}` did not finish in {} s and was stopped", timeout.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(e) => return Err(format!("cannot wait for `{name}`: {e}")),
        }
    };
    let truncated = truncated || over.load(Ordering::Relaxed);
    Ok(Output { ok: status.success() && !truncated, stdout: out.join().unwrap_or_default(), stderr: err.join().unwrap_or_default(), truncated })
}

/// Like [`run`], but a nonzero exit is an error carrying what the tool said.
pub fn run_ok<S: AsRef<OsStr>>(program: impl AsRef<OsStr>, args: &[S], cwd: Option<&Path>, timeout: Duration) -> Result<String, String> {
    let name = Path::new(program.as_ref()).file_stem().and_then(OsStr::to_str).unwrap_or("tool").to_owned();
    let out = run(program, args, cwd, timeout)?;
    if out.ok {
        return Ok(out.stdout);
    }
    let said = out.said();
    Err(if said.is_empty() { format!("`{name}` failed") } else { format!("`{name}` failed: {said}") })
}

/// `git args…` run in `dir`, stdout on success.
pub fn git<S: AsRef<OsStr>>(dir: &Path, args: &[S]) -> Result<String, String> {
    run_ok("git", args, Some(dir), TIMEOUT)
}

/// Git on a work item's worktree, for everything that only reads it. The worktree is the agent's: an agent that can
/// write files in it (and `git config` in it, which writes the repository's shared config) can name programs there.
/// So a `Git` is made only for a worktree whose git directory is inside the project's repository, and every command
/// it runs
/// - names that git directory itself (`--git-dir`), so a `.git` file swapped in later is never read again;
/// - has the filesystem monitor, hooks, external diff drivers, textconv and the `clean`/`smudge`/`process`
///   filter drivers of the repository's config switched off (the drivers by name, as the config lists them).
///
/// What this does not close is in the README: a partial clone's lazy fetch talks to the configured remote, and `gh`
/// and `glab` run their own `git`.
pub struct Git {
    git_dir: PathBuf,
    work: PathBuf,
    /// `-c filter.<name>.clean=` and the like, one set for every filter driver the config names.
    config: Vec<String>,
    cancel: Cancel,
}

impl Git {
    /// Opens `work`, which must be a worktree of the repository whose common git directory is `project`. `Err` is a
    /// sentence for the user; nothing has been run in the worktree that reads its index when it is refused.
    pub fn open(work: &Path, project: &Path, cancel: Cancel) -> Result<Git, String> {
        // Asked once, with no config but what git needs to find the directory: this is the call that reads `.git`.
        let said = run("git", &["rev-parse", "--absolute-git-dir", "--git-common-dir"], Some(work), TIMEOUT)?;
        if !said.ok {
            return Err(format!("{} is not a git worktree any more", work.display()));
        }
        let mut lines = said.stdout.lines();
        let (Some(git_dir), Some(common)) = (lines.next(), lines.next()) else { return Err(format!("git did not say where the git directory of {} is", work.display())) };
        let (git_dir, common) = (PathBuf::from(git_dir), work.join(common));
        let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let (git_dir, common, project) = (canon(&git_dir), canon(&common), canon(project));
        if common != project || !git_dir.starts_with(&common) {
            return Err(format!(
                "refused: the git directory of {} is {}, which is not inside this project's repository ({}). Nothing was run there: a worktree must belong to the repository it was started from.",
                work.display(),
                git_dir.display(),
                project.display()
            ));
        }
        let mut git = Git { git_dir, work: work.to_path_buf(), config: Vec::new(), cancel };
        git.config = git.filter_overrides();
        Ok(git)
    }

    /// `-c filter.<name>.{clean,smudge,process}=` and `required=false` for each filter the repository's config
    /// defines: an empty command is no filter (`required=false`: a filter that is required but gives nothing is an error).
    fn filter_overrides(&self) -> Vec<String> {
        let listed = self.run(&["config", "--name-only", "--get-regexp", "^filter\\."], TIMEOUT, None).map(|o| o.stdout).unwrap_or_default();
        let mut names: Vec<&str> = listed.lines().filter_map(|k| k.strip_prefix("filter.")?.rsplit_once('.').map(|(n, _)| n)).filter(|n| !n.is_empty() && !n.contains(['=', '\n'])).collect();
        names.sort_unstable();
        names.dedup();
        names.iter().flat_map(|n| ["clean=", "smudge=", "process=", "required=false"].map(|k| format!("filter.{n}.{k}"))).collect()
    }

    /// The git directory commands run against.
    pub fn git_dir(&self) -> &Path {
        &self.git_dir
    }

    pub fn work(&self) -> &Path {
        &self.work
    }

    /// Runs `git args…` on the worktree. Config for `-c` is given as `args` do (`["-c", "core.quotepath=false", "diff", …]`).
    pub fn run(&self, args: &[&str], timeout: Duration, stdout_cap: Option<usize>) -> Result<Output, String> {
        let mut full: Vec<OsString> = vec![OsString::from("--git-dir"), self.git_dir.clone().into(), OsString::from("--work-tree"), self.work.clone().into()];
        full.extend(["-c", "core.hooksPath=/dev/null"].map(OsString::from));
        for c in &self.config {
            full.extend(["-c".into(), c.into()]);
        }
        full.extend(args.iter().map(OsString::from));
        run_limited("git", &full, Some(&self.work), timeout, Limits { stdout_cap, cancel: Some(&self.cancel) })
    }

    /// stdout on success, else what git said.
    pub fn out(&self, args: &[&str]) -> Result<String, String> {
        let out = self.run(args, TIMEOUT, None)?;
        if out.ok { Ok(out.stdout) } else { Err(format!("`git` failed: {}", out.said())) }
    }

    pub fn ok(&self, args: &[&str]) -> bool {
        self.run(args, TIMEOUT, None).is_ok_and(|o| o.ok)
    }
}

/// The herdr-core CLI the app itself uses (`HC_SESSION` and the rest of the environment pass through).
pub fn hc_bin() -> std::path::PathBuf {
    rundr_core::core_bin::path()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn output_is_cut_while_it_is_read_and_the_tool_is_stopped() {
        // 4 GB of zeros: held whole it would be the memory of the machine, read up to the cap it is nothing.
        let started = Instant::now();
        let out = run_limited("sh", &["-c", "head -c 4000000000 /dev/zero"], None, Duration::from_secs(30), Limits { stdout_cap: Some(1000), cancel: None }).unwrap();
        assert!(out.truncated && !out.ok && out.stdout.len() == 1000, "{} bytes, truncated {}", out.stdout.len(), out.truncated);
        assert!(started.elapsed() < Duration::from_secs(10), "the tool was killed, not waited for");
        let short = run_limited("sh", &["-c", "printf abc"], None, TIMEOUT, Limits { stdout_cap: Some(3), cancel: None }).unwrap();
        assert!(!short.truncated && short.ok && short.stdout == "abc", "exactly the cap is not past it");
    }

    #[test]
    fn a_run_that_is_cancelled_is_killed_at_once() {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            flag.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let err = run_limited("sh", &["-c", "sleep 30"], None, Duration::from_secs(60), Limits { stdout_cap: None, cancel: Some(&cancel) }).err().unwrap();
        assert!(err.contains("stopped") && started.elapsed() < Duration::from_secs(10), "{err}");
    }
}
