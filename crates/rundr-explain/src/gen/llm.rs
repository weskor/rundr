//! The place `claude` is run: `claude -p` with every tool, MCP server, slash command and setting source off,
//! the prompt on stdin, in an empty scratch directory, with the stripped environment from [`super::env`]. The child
//! leads its own process group so a timeout, a cancel or a runaway answer takes down everything it started (the
//! `claude` on PATH may be a wrapper script). Port of `tools/explain-mr/src/core/gen/llm.ts`. The pieces that run any
//! CLI (`run`, the scratch directory, the error type) are shared with [`super::omp`], which runs omp.
//!
//! Everything blocks. A run polls its [`Cancel`] and its deadline every few milliseconds, so the cancelling side is
//! another thread (or a signal handler's watcher) that calls [`Cancel::cancel`].

use std::error::Error;
use std::fmt;
use std::fs::{self, DirBuilder};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, Once, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::model::Cli;

use super::env::child_env;

/// Why the model CLI failed. The CLI maps each to exit code 2 (`NoModel` to exit code 1: it is a usage error).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    NotFound,
    Spawn,
    Timeout,
    Exit,
    Envelope,
    Empty,
    TooLarge,
    NoToolsFlag,
    NotSubscription,
    /// omp only: the probe (or the run itself) found the request offering a tool, so no prompt was sent or no answer was kept.
    ToolsNotOff,
    /// omp only: the check of what omp sends (the loopback probe, see [`super::loopback`]) could not be made, so tools-off could not be shown and
    /// nothing was sent: a local port could not be opened, omp did not use the local endpoint, or it rejected the probe's configuration.
    ProbeUnavailable,
    /// The model setting cannot be used: omp has no default model and none was given, the one given or found is not `provider/name`, or it is of
    /// the other CLI's kind (an explicit CLI with a model that has, or lacks, a `/`).
    NoModel,
    Cancelled,
}

impl Reason {
    /// The word the JSON error line carries.
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::NotFound => "not-found",
            Reason::Spawn => "spawn",
            Reason::Timeout => "timeout",
            Reason::Exit => "exit",
            Reason::Envelope => "envelope",
            Reason::Empty => "empty",
            Reason::TooLarge => "too-large",
            Reason::NoToolsFlag => "no-tools-flag",
            Reason::NotSubscription => "not-subscription",
            Reason::ToolsNotOff => "tools-not-off",
            Reason::ProbeUnavailable => "probe-unavailable",
            Reason::NoModel => "no-model",
            Reason::Cancelled => "cancelled",
        }
    }
}

/// Any failure of the model CLI itself. The generator writes nothing for any of them.
///
/// Every failure says three things, and [`ModelCliError::explain`] puts them in one text: who was tried (the CLI, its provider and the model), the
/// precise reason (`detail`: what was looked at and not found, no remedy in it), and the fix, one sentence ([`ModelCliError::fix_text`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelCliError {
    pub reason: Reason,
    /// The precise reason: what failed and where it was looked for. It holds no remedy; the fix is [`ModelCliError::fix_text`].
    pub detail: String,
    /// Which CLI failed; [`Cli::None`] for a cancel and for the error that says neither CLI could be used.
    pub cli: Cli,
    /// The provider that was tried: omp's (`anthropic`); `Anthropic` for claude. `None` where it was not known when this failed.
    pub provider: Option<String>,
    /// The model that was tried: omp's `provider/name`, claude's alias. `None` for the user's own default that was not read yet, and for claude's.
    pub model: Option<String>,
    /// A fix that is not the one the reason and CLI have by default.
    pub fix: Option<String>,
}

/// What a fix ends with: the way out that is always there.
const OTHER_MODEL: &str = "pick another model in Settings or with --cli and --model";

/// `omp · anthropic/claude-sonnet-5-5`, `omp · your default model`, `claude · Anthropic · sonnet`, `claude · Anthropic · its default model`:
/// who is tried, as the card says it before a run and an error says it after.
pub fn label(cli: Cli, model: Option<&str>) -> String {
    match (cli, model.filter(|m| !m.is_empty())) {
        (Cli::Omp, Some(model)) => format!("omp \u{b7} {model}"),
        (Cli::Omp, None) => "omp \u{b7} your default model".to_string(),
        (Cli::Claude, Some(model)) => format!("claude \u{b7} Anthropic \u{b7} {model}"),
        (Cli::Claude, None) => "claude \u{b7} Anthropic \u{b7} its default model".to_string(),
        (Cli::None, _) => "the model CLI".to_string(),
    }
}

/// `text` as a sentence: ended with a full stop unless it ends with another mark.
fn ended(text: &str) -> String {
    let text = text.trim();
    if text.ends_with(['.', '!', '?']) { text.to_string() } else { format!("{text}.") }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_lowercase().chain(chars).collect())
}

impl ModelCliError {
    /// A failure of the `claude` CLI.
    pub(super) fn new(reason: Reason, detail: impl Into<String>) -> Self {
        ModelCliError::of(Cli::Claude, reason, detail)
    }

    pub fn of(cli: Cli, reason: Reason, detail: impl Into<String>) -> Self {
        ModelCliError { reason, detail: detail.into(), cli, provider: None, model: None, fix: None }
    }

    /// The error of a run stopped by its [`Cancel`].
    pub fn cancelled() -> Self {
        ModelCliError::of(Cli::None, Reason::Cancelled, "Generation was cancelled.")
    }

    /// Says which provider and model were tried, unless the failure already said.
    pub fn tried(mut self, provider: Option<&str>, model: Option<&str>) -> Self {
        if self.provider.is_none() {
            self.provider = provider.map(str::to_string);
        }
        if self.model.is_none() {
            self.model = model.filter(|m| !m.is_empty()).map(str::to_string);
        }
        self
    }

    /// [`ModelCliError::tried`] for omp's `provider/name`.
    pub fn tried_selector(self, selector: Option<&str>) -> Self {
        let provider = selector.and_then(|s| s.split_once('/')).map(|(provider, _)| provider);
        self.tried(provider, selector)
    }

    pub fn with_fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }

    /// Who was tried: [`label`] of the CLI and the model.
    pub fn subject(&self) -> String {
        label(self.cli, self.model.as_deref())
    }

    /// Who was tried and why it failed, with no fix: one part of a text that joins several failures.
    pub(super) fn said(&self) -> String {
        format!("{}: {}", self.subject(), ended(&self.detail))
    }

    /// What to do, lower case and with no end: the part of the fix that is this failure's own, for [`ModelCliError::fix_text`] and for a text that
    /// joins the fixes of several.
    pub fn fix_fragment(&self) -> String {
        if let Some(fix) = &self.fix {
            // Whatever it ends with, a fragment ends with no full stop: a text that joins fragments puts its own.
            let bare = fix.trim().trim_end_matches('.');
            return if self.complete_fix() { lower_first(bare) } else { bare.to_string() };
        }
        let name = match self.cli {
            Cli::Omp => "omp",
            Cli::Claude => "claude",
            Cli::None => "the model CLI",
        };
        match (self.cli, self.reason) {
            (_, Reason::Cancelled) => String::new(),
            (Cli::Omp, Reason::NotFound) => "install oh-my-pi so that `omp` is on PATH".to_string(),
            (_, Reason::NotFound) => "install Claude Code so that `claude` is on PATH".to_string(),
            (Cli::Omp, Reason::NotSubscription) => match self.provider.as_deref() {
                Some(provider) => format!("run `omp login {provider}` and sign in with a subscription, not an API key"),
                None => "run `omp login` and sign in with a subscription, not an API key".to_string(),
            },
            (_, Reason::NotSubscription) => "run `claude login` and sign in with your Claude subscription, not an API key".to_string(),
            (Cli::Omp, Reason::NoToolsFlag | Reason::ToolsNotOff) => "update omp (`omp update`)".to_string(),
            (_, Reason::NoToolsFlag | Reason::ToolsNotOff) => "update Claude Code (`claude update`)".to_string(),
            (_, Reason::ProbeUnavailable) => "check that a local port can be opened and that the temp folder can be written".to_string(),
            (_, Reason::Timeout) => "try again, or run `rundr explain generate --timeout=900` in a terminal".to_string(),
            (_, Reason::Exit) => format!("run `{name}` in a terminal to see what it says"),
            (_, Reason::Envelope | Reason::Empty | Reason::TooLarge) => "try again".to_string(),
            (_, Reason::Spawn) => format!("check that `{name}` starts in a terminal and that the temp folder can be written"),
            (_, Reason::NoModel) => "choose a model in Settings or pass --model".to_string(),
        }
    }

    /// The one fix of a failure that joins the failures of several CLIs: their fragments ([`ModelCliError::fix_fragment`], the empty ones left out)
    /// as one sentence with the way out that is always there, capital and full stop included, so it is shown as it is. `None` where none has a fix.
    pub(super) fn joined_fix(fragments: impl IntoIterator<Item = String>) -> Option<String> {
        let joined = fragments.into_iter().filter(|f| !f.is_empty()).collect::<Vec<_>>().join("; or ");
        (!joined.is_empty()).then(|| format!("{}; or {OTHER_MODEL}.", capital(&joined)))
    }

    /// Whether the fix was written as a whole sentence (a capital first letter and a full stop), which says everything and is not followed by the way out
    /// that is always there: the one fix of a custom provider's failure, whose remedy is in the user's own omp configuration.
    fn complete_fix(&self) -> bool {
        self.fix.as_deref().is_some_and(|fix| fix.ends_with('.') && fix.chars().next().is_some_and(char::is_uppercase))
    }

    /// The fix as one sentence: this failure's own remedy, then the way out that is always there. Empty for a cancel.
    pub fn fix_text(&self) -> String {
        let own = self.fix_fragment();
        match self.reason {
            Reason::Cancelled => String::new(),
            _ if own.is_empty() => String::new(),
            _ if self.complete_fix() => self.fix.clone().unwrap_or_default(),
            Reason::NoModel if self.fix.is_none() => format!("{}.", capital(&own)),
            _ => format!("{}; or {OTHER_MODEL}.", capital(&own)),
        }
    }

    /// Everything a person needs, in one text: who was tried and why it failed (a line for each CLI where several were tried), then, after a blank
    /// line, what to do. This is what [`fmt::Display`] prints.
    pub fn explain(&self) -> String {
        let fix = self.fix_text();
        let head = match (self.cli, self.reason) {
            (_, Reason::Cancelled) => return self.detail.clone(),
            (Cli::None, _) => self.detail.trim().to_string(),
            _ => format!("{} could not be used: {}", self.subject(), ended(&self.detail)),
        };
        if fix.is_empty() { head } else { format!("{head}\n\n{fix}") }
    }
}

impl fmt::Display for ModelCliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.explain())
    }
}

impl Error for ModelCliError {}

/// A flag one side sets and the other polls. Clones share the flag. It also names the run: the process groups and scratch
/// directories a run registers are its own, so [`Cancel::kill_and_clean`] reaches only those.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Self {
        Cancel::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// The run's key in the registries: the shared flag's address, unique while any clone lives (the caller holds one).
    fn owner(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }

    /// SIGKILLs the process groups of the runs this flag (or a clone) was given that are still running, and removes
    /// their scratch directories. Other runs in the process are left alone. For a caller that has waited long enough.
    pub fn kill_and_clean(&self) {
        let owner = self.owner();
        for (_, pgid) in locked(&LIVE_GROUPS).iter().filter(|(o, _)| *o == owner) {
            signal_group(*pgid, libc::SIGKILL);
        }
        for (_, dir) in locked(&SCRATCH_DIRS).iter().filter(|(o, _)| *o == owner) {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

pub struct CallOptions<'a> {
    pub prompt: &'a str,
    pub model: Option<&'a str>,
    /// Per call. Once it passes the call has failed, whatever the child then prints or exits with.
    pub timeout: Duration,
    /// The parent environment: `PATH` is searched for `claude` and [`child_env`] builds the child's from it.
    pub env: &'a [(String, String)],
    pub cancel: &'a Cancel,
    /// The directory the call's scratch directory is made in (see [`super::GenOpts::tmp`]).
    pub tmp: &'a Path,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelAnswer {
    pub text: String,
    /// Model name(s) from the envelope's `modelUsage`, or `None` when it lists none.
    pub model: Option<String>,
}

/// Tools, MCP servers, slash commands, customisations, settings and session files all off.
pub const CLAUDE_PRINT_ARGS: [&str; 11] = [
    "-p",
    "--tools",
    "",
    "--strict-mcp-config",
    "--disable-slash-commands",
    "--safe-mode",
    "--setting-sources",
    "",
    "--no-session-persistence",
    "--output-format",
    "json",
];

pub const MAX_STDOUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 64 * 1024;
pub(super) const PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(20);
pub(super) const PREFLIGHT_MAX_BYTES: usize = 1024 * 1024;
/// SIGTERM to the group first; SIGKILL to whatever is left after this long.
const KILL_GRACE: Duration = Duration::from_secs(3);
/// What [`set_kill_grace`] put in place of [`KILL_GRACE`], in milliseconds; 0: nothing.
static KILL_GRACE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How long a process group that was sent SIGTERM has before SIGKILL: 3 s, unless [`set_kill_grace`] or the environment variable `RUNDR_EXPLAIN_KILL_GRACE_MS` (milliseconds) says
/// otherwise. A test that waits out a model that ignores SIGTERM sets 200 ms and does not sit through three seconds each time; it changes only how long the group is given.
pub fn kill_grace() -> Duration {
    match KILL_GRACE_MS.load(std::sync::atomic::Ordering::Relaxed) {
        0 => std::env::var("RUNDR_EXPLAIN_KILL_GRACE_MS").ok().and_then(|v| v.parse::<u64>().ok()).filter(|ms| *ms > 0).map_or(KILL_GRACE, Duration::from_millis),
        ms => Duration::from_millis(ms),
    }
}

/// Sets the grace of [`kill_grace`] for this process (`None`: the default again).
pub fn set_kill_grace(grace: Option<Duration>) {
    KILL_GRACE_MS.store(grace.map_or(0, |d| d.as_millis().max(1) as u64), std::sync::atomic::Ordering::Relaxed);
}
/// After SIGKILL, how long to wait for the pipes before giving up on a process that left the group.
const PIPE_GRACE: Duration = Duration::from_millis(500);
const POLL: Duration = Duration::from_millis(10);
/// Where a CLI was looked for, for a not-found message: how many folders of PATH were searched (the folders themselves are the person's business).
pub(super) fn path_note(env: &[(String, String)]) -> String {
    let folders = env_value(env, "PATH").unwrap_or("").split(':').filter(|d| Path::new(d).is_absolute()).count();
    match folders {
        0 => "PATH holds no folder to look in".to_string(),
        1 => "its one folder was searched".to_string(),
        n => format!("its {n} folders were searched"),
    }
}

// Whatever is still alive or on disk when a run is given up on (a quitting app's deadline, the signal watcher's hard
// deadline) is found here, each entry under the [`Cancel::owner`] of its run.
static LIVE_GROUPS: Mutex<Vec<(usize, i32)>> = Mutex::new(Vec::new());
static SCRATCH_DIRS: Mutex<Vec<(usize, PathBuf)>> = Mutex::new(Vec::new());

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// SIGKILLs every model process group still running and removes every scratch directory still on disk, whichever run
/// they belong to. For a process that is about to leave without unwinding.
pub fn kill_all_and_clean() {
    for (_, pgid) in locked(&LIVE_GROUPS).iter() {
        signal_group(*pgid, libc::SIGKILL);
    }
    for (_, dir) in locked(&SCRATCH_DIRS).iter() {
        let _ = fs::remove_dir_all(dir);
    }
}

fn signal_group(pgid: i32, signal: i32) {
    // SAFETY: kill(2) with a negative pid signals the process group `pgid` and touches no memory of ours. A group
    // that is already gone gives ESRCH, which is exactly the outcome wanted, so the result is ignored.
    unsafe {
        libc::kill(-pgid, signal);
    }
}

/// The first executable file called `name` in the absolute directories of `path_var`.
pub fn find_on_path(name: &str, path_var: Option<&str>) -> Option<PathBuf> {
    for dir in path_var.unwrap_or("").split(':') {
        // An empty or relative entry means "the current directory": never run a CLI from there.
        if !Path::new(dir).is_absolute() {
            continue;
        }
        let candidate = Path::new(dir).join(name);
        if let Ok(meta) = fs::metadata(&candidate)
            && meta.is_file()
            && meta.permissions().mode() & 0o111 != 0
        {
            return Some(candidate);
        }
    }
    None
}

pub(super) fn env_value<'a>(env: &'a [(String, String)], name: &str) -> Option<&'a str> {
    env.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
}

fn require_claude(env: &[(String, String)]) -> Result<PathBuf, ModelCliError> {
    find_on_path("claude", env_value(env, "PATH")).ok_or_else(|| {
        ModelCliError::new(
            Reason::NotFound,
            format!("`claude` is not on PATH ({}; an app started from the Dock or Finder has a shorter PATH than a terminal)", path_note(env)),
        )
    })
}

/// The CLI's name as a person writes it.
pub(super) fn cli_name(cli: Cli) -> &'static str {
    match cli {
        Cli::Claude => "claude",
        Cli::Omp => "omp",
        Cli::None => "the model CLI",
    }
}

/// A fresh empty directory (no CLAUDE.md, no settings, no repo in reach), removed when dropped, by [`Cancel::kill_and_clean`] and
/// [`kill_all_and_clean`], and, for a process that leaves while a run is still going on, by the hook [`Scratch::create`] installs
/// (`atexit`, so every ordinary way out of the process: `main` returning, `std::process::exit`).
pub(super) struct Scratch {
    pub(super) path: PathBuf,
}

impl Scratch {
    /// `explain-mr-<pid>-<time>-<n>` under `tmp` (an absolute, existing directory), mode 0700.
    pub(super) fn create(tmp: &Path, cancel: &Cancel, cli: Cli) -> Result<Scratch, ModelCliError> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        static EXIT_HOOK: Once = Once::new();
        extern "C" fn at_exit() {
            kill_all_and_clean();
        }
        let refused = |why: String| ModelCliError::of(cli, Reason::Spawn, format!("Could not create a scratch directory for {}: {why}", cli_name(cli)));
        if !tmp.is_absolute() {
            return Err(refused(format!("{} is not an absolute path", tmp.display())));
        }
        // SAFETY: `at_exit` is a plain `extern "C" fn()` that only takes the registries' locks, kills process groups and removes directories.
        EXIT_HOOK.call_once(|| unsafe {
            libc::atexit(at_exit);
        });
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let mut last = None;
        for _ in 0..8 {
            let name = format!("explain-mr-{}-{nanos:x}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed));
            let path = tmp.join(name);
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => {
                    locked(&SCRATCH_DIRS).push((cancel.owner(), path.clone()));
                    return Ok(Scratch { path });
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => last = Some(err),
                Err(err) => {
                    last = Some(err);
                    break;
                }
            }
        }
        Err(refused(last.map(|e| e.to_string()).unwrap_or_default()))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
        locked(&SCRATCH_DIRS).retain(|(_, p)| *p != self.path);
    }
}

/// Registers a process group under its run's [`Cancel`] while it lives.
struct LiveGroup(Option<i32>);

impl LiveGroup {
    fn new(cancel: &Cancel, pgid: Option<i32>) -> Self {
        if let Some(pgid) = pgid {
            locked(&LIVE_GROUPS).push((cancel.owner(), pgid));
        }
        LiveGroup(pgid)
    }
}

impl Drop for LiveGroup {
    fn drop(&mut self) {
        if let Some(pgid) = self.0 {
            locked(&LIVE_GROUPS).retain(|(_, g)| *g != pgid);
        }
    }
}

pub(super) struct RunOptions<'a> {
    pub(super) cli: Cli,
    pub(super) args: &'a [&'a str],
    pub(super) cwd: &'a Path,
    pub(super) stdin: &'a str,
    pub(super) timeout: Duration,
    pub(super) max_bytes: usize,
    /// The child's whole environment: whatever the caller built from [`child_env`] (and, for omp, [`super::env::omp_env`]).
    pub(super) env: &'a [(String, String)],
    pub(super) cancel: &'a Cancel,
}

pub(super) struct RunResult {
    pub(super) code: Option<i32>,
    pub(super) signal: Option<i32>,
    pub(super) stdout: String,
    pub(super) stderr: String,
}

fn spawn_error(cli: Cli, command: &Path, err: &dyn fmt::Display) -> ModelCliError {
    ModelCliError::of(cli, Reason::Spawn, format!("Could not start {}: {err}", command.display()))
}

fn timeout_text(timeout: Duration) -> String {
    let tenths = (timeout.as_millis() + 50) / 100;
    if tenths.is_multiple_of(10) { format!("{}", tenths / 10) } else { format!("{}.{}", tenths / 10, tenths % 10) }
}

/// Runs the CLI to completion. Returns only for a child that closed on its own; a timeout, a cancel or too much
/// output marks the run failed at that moment, kills the process group and returns the error once the child is
/// gone, so nothing it prints or exits with afterwards can count.
pub(super) fn run(command: &Path, o: &RunOptions<'_>) -> Result<RunResult, ModelCliError> {
    if o.cancel.is_cancelled() {
        return Err(ModelCliError::cancelled());
    }
    let mut cmd = Command::new(command);
    cmd.args(o.args)
        .current_dir(o.cwd)
        .env_clear()
        .envs(o.env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = cmd.spawn().map_err(|err| spawn_error(o.cli, command, &err))?;
    let pgid = i32::try_from(child.id()).ok();
    let _live = LiveGroup::new(o.cancel, pgid);

    // The child may exit without reading its stdin; that shows up as its exit code, not here.
    if let Some(mut stdin) = child.stdin.take() {
        let input = o.stdin.as_bytes().to_vec();
        thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
    }
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    if let Some(mut pipe) = child.stdout.take() {
        thread::spawn(move || {
            loop {
                let mut buf = vec![0u8; 64 * 1024];
                match pipe.read(&mut buf) {
                    Ok(0) | Err(_) => return,
                    Ok(n) => {
                        buf.truncate(n);
                        if tx.send(buf).is_err() {
                            return;
                        }
                    }
                }
            }
        });
    }
    let stderr_buf = Arc::new(Mutex::new(Vec::<u8>::new()));
    let stderr_reader = child.stderr.take().map(|mut pipe| {
        let buf = Arc::clone(&stderr_buf);
        thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            // Keeps reading past the cap so the child never blocks on a full pipe.
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    return;
                }
                let mut held = locked(&buf);
                let room = MAX_STDERR_BYTES.saturating_sub(held.len());
                held.extend_from_slice(&chunk[..n.min(room)]);
            }
        })
    });

    let deadline = Instant::now() + o.timeout;
    let mut out: Vec<u8> = Vec::new();
    // Set the moment the run is given up on; decides the outcome once the child has gone.
    let mut failure: Option<ModelCliError> = None;
    let mut terminated_at: Option<Instant> = None;
    let mut killed_at: Option<Instant> = None;
    let mut stdout_closed = false;
    let mut status = None;
    loop {
        let now = Instant::now();
        if failure.is_none() {
            let why = if o.cancel.is_cancelled() {
                Some(ModelCliError::cancelled())
            } else if now >= deadline {
                Some(ModelCliError::of(
                    o.cli,
                    Reason::Timeout,
                    format!("{} did not answer within {} s and was stopped.", cli_name(o.cli), timeout_text(o.timeout)),
                ))
            } else if out.len() > o.max_bytes {
                Some(ModelCliError::of(
                    o.cli,
                    Reason::TooLarge,
                    format!("{} printed more than {} bytes and was stopped.", cli_name(o.cli), o.max_bytes),
                ))
            } else {
                None
            };
            if let Some(why) = why {
                failure = Some(why);
                out = Vec::new();
                if let Some(pgid) = pgid {
                    signal_group(pgid, libc::SIGTERM);
                }
                terminated_at = Some(now);
            }
        }
        if let Some(at) = terminated_at {
            if killed_at.is_none() && now >= at + kill_grace() {
                if let Some(pgid) = pgid {
                    signal_group(pgid, libc::SIGKILL);
                }
                killed_at = Some(now);
            }
            if killed_at.is_some_and(|at| now >= at + PIPE_GRACE) {
                break;
            }
        }
        if status.is_none() {
            status = child.try_wait().map_err(|err| spawn_error(o.cli, command, &err))?;
        }
        if stdout_closed && status.is_some() {
            break;
        }
        if stdout_closed {
            thread::sleep(POLL);
            continue;
        }
        match rx.recv_timeout(POLL) {
            Ok(chunk) => {
                if failure.is_none() {
                    out.extend_from_slice(&chunk);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => stdout_closed = true,
        }
    }

    if let Some(failure) = failure {
        // Whatever outlived SIGTERM without holding a pipe goes now.
        if let Some(pgid) = pgid {
            signal_group(pgid, libc::SIGKILL);
        }
        let _ = child.wait();
        return Err(failure);
    }
    // Both pipes close together in practice; give the stderr reader a moment to deliver its last chunk.
    if let Some(reader) = stderr_reader {
        let until = Instant::now() + PIPE_GRACE;
        while !reader.is_finished() && Instant::now() < until {
            thread::sleep(POLL);
        }
    }
    let status = match status {
        Some(status) => status,
        None => child.wait().map_err(|err| spawn_error(o.cli, command, &err))?,
    };
    let stderr = String::from_utf8_lossy(&locked(&stderr_buf)).into_owned();
    Ok(RunResult { code: status.code(), signal: status.signal(), stdout: String::from_utf8_lossy(&out).into_owned(), stderr })
}

/// One printable line from the end of some child output, for an error message.
pub(super) fn tail(text: &str, max: usize) -> String {
    let mut flat = String::with_capacity(text.len());
    let mut in_run = false;
    for c in text.chars() {
        if c <= '\u{1f}' || c == '\u{7f}' {
            if !in_run {
                flat.push(' ');
            }
            in_run = true;
        } else {
            flat.push(c);
            in_run = false;
        }
    }
    let flat = flat.trim();
    let count = flat.chars().count();
    if count > max {
        let rest: String = flat.chars().skip(count - max).collect();
        format!("…{rest}")
    } else {
        flat.to_string()
    }
}

const REDACTED: &str = "[redacted]";

/// Characters of a token, a key or a base64 or hex blob (and of a path, which [`redact_secrets`] tells apart).
fn is_secret_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '/' | '=' | '.' | '~' | '-')
}

/// Whether a run of [`is_secret_char`]s alone looks like a credential: a JWT (`eyJ…`), an `sk-…` key, or a long run of letters mixed with digits that
/// is not a path and not a hyphenated name.
fn looks_secret(run: &str) -> bool {
    let len = run.chars().count();
    if run.starts_with("eyJ") && len >= 20 {
        return true;
    }
    if (run.starts_with("sk-") || run.starts_with("sk_")) && len >= 12 {
        return true;
    }
    let path = run.starts_with(['/', '~', '.']) || run.contains("./") || run.contains("/.");
    let name = run.matches('-').count() >= 3 && run.split('-').all(|part| part.chars().count() <= 12);
    len >= 32 && !path && !name && run.chars().any(|c| c.is_ascii_digit()) && run.chars().any(|c| c.is_ascii_alphabetic())
}

/// `text` with anything that looks like a credential replaced by `[redacted]`: what follows `Bearer` or `Basic`, the value after a key whose name is
/// a token, key, secret, password or authorization (`token=…`, `"access_token": "…"`, `Authorization: …`), a JWT, an `sk-…` key, and any long run of
/// letters and digits that is not a path or a hyphenated name. It errs on the side of hiding: a long identifier with digits is hidden too. Idempotent.
pub fn redact_secrets(text: &str) -> String {
    const KEYS: [&str; 8] = ["apikey", "api_key", "api-key", "token", "secret", "password", "passwd", "authorization"];
    let mut spans: Vec<(usize, usize, bool)> = Vec::new();
    let mut start = 0;
    let mut in_run = false;
    for (at, c) in text.char_indices() {
        let run = is_secret_char(c);
        if at == 0 {
            in_run = run;
        } else if run != in_run {
            spans.push((start, at, in_run));
            start = at;
            in_run = run;
        }
    }
    if !text.is_empty() {
        spans.push((start, text.len(), in_run));
    }
    let mut out = String::with_capacity(text.len());
    let mut pending = false;
    for (n, &(from, to, run)) in spans.iter().enumerate() {
        let piece = &text[from..to];
        if !run {
            out.push_str(piece);
            continue;
        }
        let lower = piece.to_ascii_lowercase();
        let after = spans.get(n + 1).filter(|next| !next.2).map_or("", |next| &text[next.0..next.1]);
        let scheme = lower == "bearer" || lower == "basic";
        if pending && scheme {
            out.push_str(piece);
        } else if pending {
            pending = false;
            let done = piece == "redacted" && out.ends_with('[');
            out.push_str(if piece.chars().count() >= 4 && !done { REDACTED } else { piece });
        } else if scheme && !after.is_empty() && after.chars().all(char::is_whitespace) {
            pending = true;
            out.push_str(piece);
        } else if let Some((key, _)) = piece
            .split_once('=')
            .filter(|(key, value)| !key.is_empty() && value.chars().any(|c| c != '=') && KEYS.iter().any(|k| key.to_ascii_lowercase().contains(k)))
        {
            // `password=hunter22`: the `=` is part of the run (base64 padding ends with one), so the value is cut here.
            out.push_str(key);
            out.push('=');
            out.push_str(REDACTED);
        } else if looks_secret(piece) {
            out.push_str(REDACTED);
        } else {
            pending = KEYS.iter().any(|key| lower.contains(key)) && after.contains([':', '=']) && after.chars().all(|c| matches!(c, ':' | '=' | '"' | '\'' | ' ' | '\t'));
            out.push_str(piece);
        }
    }
    out
}

fn signal_name(signal: i32) -> String {
    let known = [
        (libc::SIGHUP, "SIGHUP"),
        (libc::SIGINT, "SIGINT"),
        (libc::SIGQUIT, "SIGQUIT"),
        (libc::SIGABRT, "SIGABRT"),
        (libc::SIGKILL, "SIGKILL"),
        (libc::SIGSEGV, "SIGSEGV"),
        (libc::SIGPIPE, "SIGPIPE"),
        (libc::SIGTERM, "SIGTERM"),
    ];
    known.iter().find(|(n, _)| *n == signal).map(|(_, name)| (*name).to_string()).unwrap_or_else(|| format!("signal {signal}"))
}

pub(super) fn describe_exit(result: &RunResult) -> String {
    match (result.signal, result.code) {
        (Some(signal), _) => format!("was killed by {}", signal_name(signal)),
        (None, Some(code)) => format!("exited with code {code}"),
        (None, None) => "ended without an exit code".to_string(),
    }
}

pub(super) fn parse_object(text: &str) -> Option<serde_json::Map<String, Value>> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => Some(map),
        _ => None,
    }
}

/// A stricter form of `/^\s+--flag\b/m`: the option itself on a line of its own, not `--flag-something` and not a mention in prose.
pub(super) fn lists_flag(help: &str, flag: &str) -> bool {
    help.split(['\n', '\r']).any(|line| {
        let rest = line.trim_start_matches([' ', '\t']);
        line.len() > rest.len()
            && rest.strip_prefix(flag).is_some_and(|after| after.chars().next().is_none_or(|c| matches!(c, ' ' | '\t' | ',' | '<' | '=')))
    })
}

/// Once per run, before any prompt is sent: the installed CLI must list `--tools` in its help (the generator never
/// runs a model with tools on) and must be logged in through a Claude subscription, not an API key. Its scratch directory is made in `tmp`.
pub fn preflight(env: &[(String, String)], tmp: &Path, cancel: &Cancel) -> Result<(), ModelCliError> {
    let claude = require_claude(env)?;
    let scratch = Scratch::create(tmp, cancel, Cli::Claude)?;
    let child_env = child_env(env);
    let base = |args: &'static [&'static str]| RunOptions {
        cli: Cli::Claude,
        args,
        cwd: &scratch.path,
        stdin: "",
        timeout: PREFLIGHT_TIMEOUT,
        max_bytes: PREFLIGHT_MAX_BYTES,
        env: &child_env,
        cancel,
    };

    let help = run(&claude, &base(&["--help"]))?;
    if help.code != Some(0) {
        return Err(ModelCliError::new(Reason::Exit, format!("`claude --help` {}. {}", describe_exit(&help), tail(&help.stderr, 400))));
    }
    if !lists_flag(&help.stdout, "--tools") {
        return Err(ModelCliError::new(Reason::NoToolsFlag, "`claude --help` does not list the --tools option, so the model cannot be run with tools off"));
    }

    let auth = run(&claude, &base(&["auth", "status"]))?;
    let Some(status) = parse_object(&auth.stdout) else {
        let said = if auth.code == Some(0) {
            "claude is not logged in (or is configured for another provider through settings), so it is not used".to_string()
        } else {
            format!("`claude auth status` printed no login report (it {}), so claude is not used", describe_exit(&auth))
        };
        return Err(ModelCliError::new(Reason::NotSubscription, said));
    };
    if status.get("loggedIn") != Some(&Value::Bool(true)) {
        return Err(ModelCliError::new(Reason::NotSubscription, "claude is not logged in"));
    }
    if status.get("authMethod").and_then(Value::as_str) != Some("claude.ai") {
        let method = status.get("authMethod").and_then(Value::as_str).map(|m| tail(m, 40)).unwrap_or_else(|| "unknown".to_string());
        return Err(ModelCliError::new(
            Reason::NotSubscription,
            format!("claude is logged in through \"{method}\", not with a Claude subscription, and the generator never uses an API key"),
        ));
    }
    Ok(())
}

fn parse_envelope(stdout: &str) -> Result<ModelAnswer, ModelCliError> {
    let Some(envelope) = parse_object(stdout) else {
        return Err(ModelCliError::new(Reason::Envelope, format!("claude did not print a JSON result: {}", tail(stdout, 200))));
    };
    if envelope.get("is_error") != Some(&Value::Bool(false)) {
        let subtype = envelope.get("subtype").and_then(Value::as_str).map(|s| format!(" ({})", tail(s, 60))).unwrap_or_default();
        let message = envelope.get("result").and_then(Value::as_str).map(|r| tail(r, 400)).unwrap_or_else(|| "no message".to_string());
        return Err(ModelCliError::new(Reason::Envelope, format!("claude reported an error{subtype}: {message}")));
    }
    let Some(result) = envelope.get("result").and_then(Value::as_str) else {
        return Err(ModelCliError::new(Reason::Envelope, "claude printed a result without any text."));
    };
    if result.trim().is_empty() {
        return Err(ModelCliError::new(Reason::Empty, "claude returned an empty answer."));
    }
    let names: Vec<&str> = envelope.get("modelUsage").and_then(Value::as_object).map(|m| m.keys().map(String::as_str).collect()).unwrap_or_default();
    let model = (!names.is_empty()).then(|| names.join(", ").chars().take(200).collect::<String>());
    Ok(ModelAnswer { text: result.to_string(), model })
}

/// One model call. Returns only for a clean exit 0 with a non-error envelope holding text; everything else is a
/// [`ModelCliError`].
pub fn call_model(options: &CallOptions<'_>) -> Result<ModelAnswer, ModelCliError> {
    let claude = require_claude(options.env)?;
    let model_arg = options.model.map(|m| format!("--model={m}"));
    let mut args: Vec<&str> = CLAUDE_PRINT_ARGS.to_vec();
    if let Some(arg) = &model_arg {
        args.push(arg);
    }
    let scratch = Scratch::create(options.tmp, options.cancel, Cli::Claude)?;
    let child_env = child_env(options.env);
    let result = run(
        &claude,
        &RunOptions {
            cli: Cli::Claude,
            args: &args,
            cwd: &scratch.path,
            stdin: options.prompt,
            timeout: options.timeout,
            max_bytes: MAX_STDOUT_BYTES,
            env: &child_env,
            cancel: options.cancel,
        },
    )?;
    drop(scratch);
    if result.code != Some(0) {
        let envelope = parse_object(&result.stdout);
        let said = envelope.as_ref().and_then(|e| e.get("result")).and_then(Value::as_str).unwrap_or(&result.stderr);
        return Err(ModelCliError::new(Reason::Exit, format!("claude {}. {}", describe_exit(&result), tail(said, 400)).trim().to_string()));
    }
    if result.stdout.trim().is_empty() {
        return Err(ModelCliError::new(Reason::Empty, "claude exited without printing anything."));
    }
    parse_envelope(&result.stdout)
}
