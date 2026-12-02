//! Every child process this crate starts goes through [`run_git`] or [`run_tool`]: `std::process::Command` with an
//! argument array (never a shell), a cleaned environment, a byte cap on stdout and a timeout that kills the child.
//! Port of `tools/explain-mr/src/core/git.ts`.

use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const MB: usize = 1024 * 1024;
const DEFAULT_MAX_BYTES: usize = 8 * MB;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
const STDERR_CAP: usize = 64 * 1024;
const CHUNK: usize = 64 * 1024;
const POLL: Duration = Duration::from_millis(5);
/// How often a call that can be cancelled looks at its flag while the child is silent.
pub const CANCEL_POLL: Duration = Duration::from_millis(40);

/// Exit status of the child, or the reason it never produced one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitErrorCode {
    /// The child exited with this non-zero status.
    Exit(i32),
    /// The program is not installed or not on PATH.
    NotFound,
    /// The program could not be started for another reason.
    Spawn,
    /// The timeout passed and the child was killed.
    Timeout,
    /// Stdout passed the cap and the child was killed.
    MaxBytes,
    /// The child was ended by a signal this side did not send.
    Signal,
    /// The caller gave an argument that was refused before anything ran.
    BadInput,
}

#[derive(Debug)]
pub struct GitError {
    pub message: String,
    pub code: GitErrorCode,
    pub stderr: String,
    /// What the child had printed before it failed.
    pub stdout: Vec<u8>,
}

impl GitError {
    /// An error for input refused before any process was started.
    pub fn bad_input(message: impl Into<String>) -> Self {
        GitError { message: message.into(), code: GitErrorCode::BadInput, stderr: String::new(), stdout: Vec::new() }
    }
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for GitError {}

/// What a callback of [`RunOptions::on_data`] decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    /// Kill the child and return what has arrived.
    Stop,
}

/// What to do when stdout passes `max_bytes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    /// Kill the child and fail with [`GitErrorCode::MaxBytes`].
    Reject,
    /// Kill the child and return the first `max_bytes` bytes.
    Truncate,
}

/// Called with each chunk of stdout as it arrives.
pub type OnData<'a> = Box<dyn FnMut(&[u8]) -> Flow + 'a>;

pub struct RunOptions<'a> {
    pub cwd: PathBuf,
    /// Cap on stdout, default 8 MB.
    pub max_bytes: usize,
    /// Default 120 s. The child is killed and the call fails with [`GitErrorCode::Timeout`].
    pub timeout: Duration,
    /// Written to stdin, which is then closed. Without it stdin is closed at once.
    pub input: Option<Vec<u8>>,
    pub overflow: Overflow,
    /// Called per stdout chunk.
    pub on_data: Option<OnData<'a>>,
    /// Set in the child's environment after the cleaned parent's (a value may be empty: the variable is then present and blank).
    pub env: Vec<(OsString, OsString)>,
    /// Set from another thread to end the call: the child is killed and what has arrived is returned as cut (`Output::truncated`), as `Flow::Stop` does. It is looked at
    /// every [`CANCEL_POLL`], so a child that prints nothing is ended too.
    pub cancel: Option<Arc<AtomicBool>>,
}

impl<'a> RunOptions<'a> {
    pub fn new(cwd: impl Into<PathBuf>) -> Self {
        RunOptions {
            cwd: cwd.into(),
            max_bytes: DEFAULT_MAX_BYTES,
            timeout: DEFAULT_TIMEOUT,
            input: None,
            overflow: Overflow::Reject,
            on_data: None,
            env: Vec::new(),
            cancel: None,
        }
    }

    pub fn max_bytes(mut self, bytes: usize) -> Self {
        self.max_bytes = bytes;
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn input(mut self, input: impl Into<Vec<u8>>) -> Self {
        self.input = Some(input.into());
        self
    }

    pub fn overflow(mut self, overflow: Overflow) -> Self {
        self.overflow = overflow;
        self
    }

    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    pub fn cancel(mut self, flag: Arc<AtomicBool>) -> Self {
        self.cancel = Some(flag);
        self
    }

    pub fn on_data(mut self, f: impl FnMut(&[u8]) -> Flow + 'a) -> Self {
        self.on_data = Some(Box::new(f));
        self
    }
}

#[derive(Debug)]
pub struct Output {
    pub stdout: Vec<u8>,
    /// The output was cut by [`Overflow::Truncate`] or by `on_data` returning [`Flow::Stop`].
    pub truncated: bool,
}

impl Output {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
}

/// Variables that would point git at another repository, index or object store.
const REMOVED_ENV: [&str; 8] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];

/// The environment for git, gh and glab children. Pure.
pub fn clean_env(parent: impl IntoIterator<Item = (OsString, OsString)>) -> BTreeMap<OsString, OsString> {
    let mut env: BTreeMap<OsString, OsString> = parent.into_iter().collect();
    for key in REMOVED_ENV {
        env.remove(OsStr::new(key));
    }
    env.insert("GIT_TERMINAL_PROMPT".into(), "0".into());
    env.insert("GIT_OPTIONAL_LOCKS".into(), "0".into());
    env.insert("GH_PROMPT_DISABLED".into(), "1".into());
    env
}

/// Options placed before the subcommand on every git call.
pub const GIT_PREFIX_ARGS: [&str; 5] = ["--no-pager", "-c", "core.quotePath=false", "-c", "core.fsmonitor=false"];

fn first_line(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).map(str::trim).unwrap_or("");
    for prefix in ["fatal: ", "error: "] {
        if let Some(rest) = line.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    line.to_string()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Forced {
    Cut,
    Timeout,
    MaxBytes,
}

fn command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn fail(message: String, code: GitErrorCode, stderr: String, stdout: Vec<u8>) -> GitError {
    GitError { message, code, stderr, stdout }
}

fn run(program: &str, args: Vec<OsString>, shown: String, mut opts: RunOptions<'_>) -> Result<Output, GitError> {
    let mut cmd = command(program);
    cmd.args(&args)
        .current_dir(&opts.cwd)
        .env_clear()
        .envs(clean_env(std::env::vars_os()))
        .envs(opts.env.iter().map(|(k, v)| (k, v)))
        .stdin(if opts.input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(fail(
                format!("{program} is not installed or not on PATH"),
                GitErrorCode::NotFound,
                String::new(),
                Vec::new(),
            ));
        }
        Err(err) => {
            return Err(fail(format!("{shown}: could not start: {err}"), GitErrorCode::Spawn, String::new(), Vec::new()));
        }
    };

    // A child that exits without reading its stdin must not take this process down: errors are ignored.
    if let (Some(mut stdin), Some(input)) = (child.stdin.take(), opts.input.take()) {
        thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
    }

    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let stdout_pipe = child.stdout.take();
    let stdout_reader = thread::spawn(move || {
        let Some(mut pipe) = stdout_pipe else { return };
        loop {
            let mut buf = vec![0u8; CHUNK];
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
    let stderr_buf = Arc::new(Mutex::new(Vec::<u8>::new()));
    let stderr_pipe = child.stderr.take();
    let stderr_reader = {
        let buf = Arc::clone(&stderr_buf);
        thread::spawn(move || {
            let Some(mut pipe) = stderr_pipe else { return };
            let mut chunk = [0u8; 4096];
            // Keeps reading past the cap so the child never blocks on a full pipe.
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    return;
                }
                if let Ok(mut held) = buf.lock() {
                    let room = STDERR_CAP.saturating_sub(held.len());
                    held.extend_from_slice(&chunk[..n.min(room)]);
                }
            }
        })
    };
    let stderr_now = |buf: &Mutex<Vec<u8>>| -> String {
        buf.lock().map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
    };

    let deadline = Instant::now() + opts.timeout;
    let mut out: Vec<u8> = Vec::new();
    let mut forced: Option<Forced> = None;
    loop {
        let now = Instant::now();
        if now >= deadline {
            forced = Some(Forced::Timeout);
            break;
        }
        if opts.cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
            forced = Some(Forced::Cut);
            break;
        }
        let wait = if opts.cancel.is_some() { (deadline - now).min(CANCEL_POLL) } else { deadline - now };
        match rx.recv_timeout(wait) {
            Ok(chunk) => {
                let stop = opts.on_data.as_mut().map(|f| f(&chunk)) == Some(Flow::Stop);
                if out.is_empty() {
                    out = chunk;
                } else {
                    out.extend_from_slice(&chunk);
                }
                if stop {
                    forced = Some(Forced::Cut);
                } else if out.len() > opts.max_bytes {
                    forced = Some(if opts.overflow == Overflow::Truncate { Forced::Cut } else { Forced::MaxBytes });
                }
                if forced.is_some() {
                    break;
                }
            }
            // A wait that ended with nothing: the deadline and the cancel flag are looked at on the next turn.
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    out.truncate(opts.max_bytes);

    let status: Option<ExitStatus> = if forced.is_some() {
        // After a kill, do not wait for a helper (ssh under fetch) that still holds the pipes open.
        let _ = child.kill();
        let _ = child.wait();
        None
    } else {
        // Stdout is closed; the child normally exits at once.
        loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if Instant::now() < deadline => thread::sleep(POLL),
                Ok(None) => {
                    forced = Some(Forced::Timeout);
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Err(err) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(fail(format!("{shown}: {err}"), GitErrorCode::Spawn, stderr_now(&stderr_buf), out));
                }
            }
        }
    };
    if forced.is_none() {
        let _ = stdout_reader.join();
        let _ = stderr_reader.join();
    }
    let stderr = stderr_now(&stderr_buf);

    match (forced, status) {
        (Some(Forced::Cut), _) => Ok(Output { stdout: out, truncated: true }),
        (Some(Forced::Timeout), _) => Err(fail(
            format!("{shown}: timed out after {} s", opts.timeout.as_secs()),
            GitErrorCode::Timeout,
            stderr,
            out,
        )),
        (Some(Forced::MaxBytes), _) => Err(fail(
            format!("{shown}: output is larger than {} MB", opts.max_bytes / MB),
            GitErrorCode::MaxBytes,
            stderr,
            out,
        )),
        (None, Some(status)) => match status.code() {
            Some(0) => Ok(Output { stdout: out, truncated: false }),
            Some(code) => {
                let why = first_line(&stderr);
                let why = if why.is_empty() { format!("exit {code}") } else { why };
                Err(fail(format!("{shown}: {why}"), GitErrorCode::Exit(code), stderr, out))
            }
            None => Err(fail(format!("{shown}: killed by a signal"), GitErrorCode::Signal, stderr, out)),
        },
        (None, None) => Err(fail(format!("{shown}: no exit status"), GitErrorCode::Spawn, stderr, out)),
    }
}

/// Runs `git <args>` in `opts.cwd`. Fails with a [`GitError`] on a non-zero exit, a missing binary, a timeout or
/// output over the cap.
pub fn run_git<S: AsRef<OsStr>>(args: &[S], opts: RunOptions<'_>) -> Result<Output, GitError> {
    // The subcommand, after any global option (`--no-optional-locks`).
    let shown = match args.iter().find(|a| !a.as_ref().to_string_lossy().starts_with('-')) {
        Some(first) => format!("git {}", first.as_ref().to_string_lossy()),
        None => "git".to_string(),
    };
    let mut all: Vec<OsString> = GIT_PREFIX_ARGS.iter().map(OsString::from).collect();
    all.extend(args.iter().map(|a| a.as_ref().to_os_string()));
    run("git", all, shown, opts)
}

/// Runs a forge CLI (`gh`, `glab`) or any other program under the same rules as [`run_git`].
pub fn run_tool<S: AsRef<OsStr>>(program: &str, args: &[S], opts: RunOptions<'_>) -> Result<Output, GitError> {
    let mut shown = program.to_string();
    for arg in args.iter().take(2) {
        shown.push(' ');
        shown.push_str(&arg.as_ref().to_string_lossy());
    }
    run(program, args.iter().map(|a| a.as_ref().to_os_string()).collect(), shown, opts)
}
