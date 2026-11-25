//! The `rundr explain` command line: `generate` and `import`. Free of process globals (streams, environment, working
//! directory and the cancel flag live in [`Io`]) so tests run it in-process; [`Io::from_process`] binds it to the
//! real ones and to SIGTERM/SIGINT. Port of `tools/explain-mr/src/cli/run.ts`.
//!
//! Exit codes: 0 a walkthrough was written, or a change with no hunk to quote got its summary (and `import` copied
//! what it could); 1 usage or change-resolution error; 2 model CLI failure (cancel included); 3 a walkthrough
//! exists and `--force` was not given; 4 the answer failed the checks on both attempts (reason `invalid-output`):
//! the fallback summary was written when no file existed, an existing file was kept byte-identical, `--force` or
//! not. A run that ends in 4 still prints its result on stdout.
//!
//! stderr carries one JSON object per line: progress `{ phase, detail?, attempt? }`, and as the last line of any
//! failed run `{ phase: "error", code, reason, message }`. stdout carries the result: with `--json` exactly one line
//! (`{ status, path, attempts, reasons, cli, model?, notes? }` for `generate`: the CLI and model that ran, and what the choice of them
//! should tell the person; `{ copied, existing, ignored, sessions, to }` for `import`).

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use crate::args::{ParsedArgs, parse_change_args};
use crate::change;
use crate::generator::llm::{Cancel, Reason};
use crate::generator::env::{is_env_name, is_reserved};
use crate::generator::omp::is_selector;
use crate::generator::catalogue::{CatalogueOptions, catalogue};
use crate::generator::{CliChoice, GenError, GenOpts, Outcome, Phase, Progress, Status, generate, model_fits, tmp_in};
use crate::instructions::{self, Instructions};
use crate::paths::{resolve_path, rundr_home_from};
use crate::store::read_change_file;

pub const USAGE: &str = "rundr explain generate --repo=<path> (--ref=<commit | a..b | a...b> | --pr=<digits>)
                        [--title=<t>] [--description=<d>] [--cli=auto|claude|omp] [--model=<m>]
                        [--timeout=<seconds per attempt, default 300>] [--out=<file>] [--force] [--explain-env=<NAME,NAME>]
                        [--instructions-file=<path> | --no-instructions] [--json]
rundr explain generate --change=<session.json> [--cli=auto|claude|omp] [--model=<m>] [--timeout=<s>] [--out=<file>] [--force] [--explain-env=<NAME,NAME>]
                        [--instructions-file=<path> | --no-instructions] [--json]
rundr explain import <dir> [--json]
rundr explain models [--json]

--cli picks the model CLI: omp, claude, or auto (the default: omp when it is on PATH, passes its checks (tools off, an OAuth login or a custom
provider of your own omp configuration) and has a model, else claude when it is on PATH and logged in with a subscription). A model with a /
(--model=<provider/name>, for example anthropic/claude-sonnet-5-5) is omp's and one without (sonnet) is claude's; with --cli=omp or --cli=claude a
model of the other kind is an error, and with auto the CLI that cannot use it runs with its own default and the result says so. With no --model, omp
uses your own default model (`omp config get modelRoles`, its `default` role: provider/name with an optional :level, passed on as --thinking) and
claude its own. With auto, a default whose provider is neither logged in with OAuth nor a custom provider of yours is passed over for the first provider
with an OAuth login (its first model), then claude; a custom provider that is not your default is used only when you name it with --model.
Both run with tools off, never an API key: a subscription login, or the credential you configured for a custom provider in your own omp configuration
(models.yml; its helper command runs with your HOME and the variables --explain-env names). That omp sends no tools is verified before the diff is sent:
from omp's own events, or, for a custom provider whose events do not say, on a local endpoint that records the request (the result's toolsOff: reported or loopback).
--explain-env=<NAME,NAME> names extra environment variables passed to omp for a custom provider (the setting explain_env), besides AZURE_CONFIG_DIR,
AZURE_TENANT_ID, AZURE_CLIENT_ID, AZURE_SUBSCRIPTION_ID, AWS_PROFILE, AWS_REGION, AWS_CONFIG_FILE, AWS_SHARED_CREDENTIALS_FILE, CLOUDSDK_CONFIG,
GOOGLE_CLOUD_PROJECT, KUBECONFIG and SSH_AUTH_SOCK, which are passed when set.

--instructions-file=<path> gives the walkthrough your own instructions (what to show first, what to skip or group into the rest, tone and detail; never the
answer's shape, its checks, the number of steps or which files it covers): the file is read from your machine, must not be inside the repository being
reviewed (exit 1 if it is: repository content is not trusted) and is at most 2000 characters. Without it the repository's own instructions apply
($RUNDR_HOME/explain/instructions/<repoKey>.md, edited in the app), else the global ones (settings.json, explain_instructions); --no-instructions ignores all of
them. The walkthrough records where they came from and a SHA-256 of the text, never the text.

import copies the sessions of an Electron explain-mr data folder (<dir>/sessions/**) into rundr's own, and never
overwrites a file that is already there.

models prints what a run can use, for support: the providers omp lists (`omp models --json`) with how each can be used (oauth: `omp token <provider> --list`
lists an account, only whether there is one is read, never its name; custom: defined in your own models.yml, with how its tools are shown to be off:
omp reports its tools, or checked through a local probe; not logged in), their chat models as
provider/name with your own omp default marked, and whether claude is on PATH and ready. --json prints the same as one object.

Exit codes: 0 written (also a summary for a change with no hunk to quote); 1 usage or change error;
2 model CLI failure (or the run was cancelled); 3 a walkthrough exists and --force was not given;
4 the answer failed the checks twice (invalid-output): a plain summary was written when there was no walkthrough,
an existing walkthrough was kept as it was (--force or not). The result is still printed on stdout.
";

const MAX_TIMEOUT_SECS: u64 = 3600;
const DEFAULT_TIMEOUT_SECS: u64 = 300;

/// Everything the commands touch outside their arguments.
pub struct Io {
    pub stdout: Box<dyn Write>,
    pub stderr: Box<dyn Write>,
    /// The environment the model CLI is found in and its own is built from, and where `RUNDR_HOME` and `HOME` are read.
    pub env: Vec<(String, String)>,
    /// What relative paths in the arguments are relative to.
    pub cwd: PathBuf,
    /// Set by SIGTERM and SIGINT for an [`Io`] made by [`Io::from_process`]: the run stops, the model's process
    /// group is killed, the exit code is 2.
    pub cancel: Cancel,
}

impl Io {
    /// The process's own streams, environment and working directory, with SIGTERM and SIGINT wired to `cancel`.
    /// Call once, from `main`.
    pub fn from_process() -> Io {
        let cancel = Cancel::new();
        signals::install(cancel.clone());
        Io {
            stdout: Box::new(io::stdout()),
            stderr: Box::new(io::stderr()),
            env: std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect(),
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
            cancel,
        }
    }
}

/// SIGTERM and SIGINT: stop the run and leave.
mod signals {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use crate::generator::llm::{Cancel, kill_all_and_clean};

    static SIGNALLED: AtomicBool = AtomicBool::new(false);

    /// How long after a signal the process may still be alive. The model's process group gets SIGTERM at once and
    /// SIGKILL 3 s later, so a run normally ends well before this.
    const HARD_EXIT: Duration = Duration::from_millis(3_800);

    extern "C" fn on_signal(_: libc::c_int) {
        // Only an atomic store: nothing else is safe in a signal handler.
        SIGNALLED.store(true, Ordering::SeqCst);
    }

    pub fn install(cancel: Cancel) {
        for signal in [libc::SIGTERM, libc::SIGINT] {
            // SAFETY: `action` is a fully initialised sigaction (zeroed, then the handler, an empty mask and
            // SA_RESTART so a blocking read in another thread is not cut short); `on_signal` only stores to an atomic.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
                libc::sigemptyset(&mut action.sa_mask);
                action.sa_flags = libc::SA_RESTART;
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
        }
        // The handler cannot do more than set a flag; this thread turns it into the cancel, and into a hard exit
        // when the run does not end in time (a git call has no cancel to poll).
        thread::spawn(move || {
            loop {
                thread::sleep(Duration::from_millis(20));
                if !SIGNALLED.load(Ordering::SeqCst) {
                    continue;
                }
                cancel.cancel();
                let at = Instant::now();
                while at.elapsed() < HARD_EXIT {
                    thread::sleep(Duration::from_millis(20));
                }
                kill_all_and_clean();
                // SAFETY: _exit(2) ends the process at once and touches no memory; the work that matters (the model's
                // process group and scratch directories) was cleaned just above.
                unsafe { libc::_exit(2) }
            }
        });
    }
}

fn line<T: Serialize>(out: &mut dyn Write, value: &T) {
    // A reader that went away must not turn into a crash or change the exit code.
    if let Ok(json) = serde_json::to_string(value) {
        let _ = writeln!(out, "{json}");
    }
    let _ = out.flush();
}

fn text(out: &mut dyn Write, message: &str) {
    let _ = out.write_all(message.as_bytes());
    let _ = out.flush();
}

/// Reports a failure as the last stderr line and returns its exit code.
fn fail(io: &mut Io, code: i32, reason: &str, message: &str) -> i32 {
    line(&mut *io.stderr, &ErrorLine { phase: "error", code, reason, message });
    code
}

/// The last stderr line of a failed run.
#[derive(Serialize)]
struct ErrorLine<'a> {
    phase: &'a str,
    code: i32,
    reason: &'a str,
    message: &'a str,
}

/// What `import --json` prints.
#[derive(Serialize)]
struct ImportResult {
    copied: u64,
    existing: u64,
    ignored: u64,
    sessions: usize,
    to: String,
}

/// Runs one command line (without the program name and `explain`) and returns the exit code.
pub fn run(args: &[String], io: &mut Io) -> i32 {
    let Some(command) = args.first() else {
        text(&mut *io.stdout, USAGE);
        return 0;
    };
    if args.iter().any(|a| a == "--help" || a == "-h") {
        text(&mut *io.stdout, USAGE);
        return 0;
    }
    match command.as_str() {
        "generate" => run_generate(&args[1..], io),
        "import" => run_import(&args[1..], io),
        "models" => run_models(&args[1..], io),
        other => {
            let message = format!("unknown command {}. See `rundr explain --help`.", serde_json::to_string(other).unwrap_or_default());
            fail(io, 1, "usage", &message)
        }
    }
}

struct GenerateFlags {
    cli: CliChoice,
    model: Option<String>,
    timeout: Duration,
    out: Option<PathBuf>,
    force: bool,
    /// `--explain-env`: names of extra environment variables passed to omp for a custom provider.
    explain_env: Vec<String>,
    /// `--instructions-file`: the file the person named.
    instructions_file: Option<PathBuf>,
    /// `--no-instructions`: none apply, not even the repository's or the global ones.
    no_instructions: bool,
    /// What is left for the change flags.
    rest: Vec<String>,
}

/// `^[0-9]{1,5}(\.[0-9]{1,3})?$`, more than 0 and at most 3600 s.
fn parse_timeout(value: &str) -> Option<Duration> {
    let (whole, frac) = value.split_once('.').map_or((value, None), |(w, f)| (w, Some(f)));
    let digits = |s: &str, max: usize| !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole, 5) || frac.is_some_and(|f| !digits(f, 3)) {
        return None;
    }
    let seconds: f64 = value.parse().ok()?;
    if seconds <= 0.0 || seconds > MAX_TIMEOUT_SECS as f64 {
        return None;
    }
    Some(Duration::from_millis((seconds * 1000.0).round() as u64))
}

/// `^[A-Za-z0-9][A-Za-z0-9._:/@[\]-]{0,99}$`: a model name never starts with `-`, so it cannot pass for an option.
fn is_model_name(value: &str) -> bool {
    let mut chars = value.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && value.chars().count() <= 100
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '@' | '[' | ']' | '-'))
}

/// Takes the generator's own flags out of `args`. Values are written `--flag=value`.
fn read_generate_flags(args: &[String], cwd: &Path) -> Result<GenerateFlags, String> {
    let mut flags = GenerateFlags {
        cli: CliChoice::Auto,
        model: None,
        timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
        out: None,
        force: false,
        explain_env: Vec::new(),
        instructions_file: None,
        no_instructions: false,
        rest: Vec::new(),
    };
    for arg in args {
        if arg == "--force" {
            flags.force = true;
        } else if arg == "--json" {
            // Read by the caller before anything else.
        } else if arg == "--no-instructions" {
            flags.no_instructions = true;
        } else if arg == "--instructions-file" {
            return Err("--instructions-file needs the path of the file, written as --instructions-file=<path>.".to_string());
        } else if let Some(path) = arg.strip_prefix("--instructions-file=") {
            if path.is_empty() {
                return Err("--instructions-file needs the path of the file.".to_string());
            }
            flags.instructions_file = Some(resolve_path(cwd, Path::new(path)));
        } else if matches!(arg.as_str(), "--cli" | "--model" | "--timeout" | "--out" | "--explain-env") {
            return Err(format!("{arg} needs a value, written as {arg}=<value>."));
        } else if let Some(value) = arg.strip_prefix("--cli=") {
            flags.cli = CliChoice::parse(value).ok_or_else(|| format!("--cli takes auto, claude or omp, not {}.", serde_json::to_string(value).unwrap_or_default()))?;
        } else if let Some(model) = arg.strip_prefix("--model=") {
            if !is_model_name(model) {
                return Err(format!("--model={} is not a model name.", serde_json::to_string(model).unwrap_or_default()));
            }
            flags.model = Some(model.to_string());
        } else if let Some(value) = arg.strip_prefix("--timeout=") {
            flags.timeout = parse_timeout(value)
                .ok_or_else(|| format!("--timeout takes seconds, more than 0 and at most {MAX_TIMEOUT_SECS}."))?;
        } else if let Some(value) = arg.strip_prefix("--explain-env=") {
            for name in value.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                if !is_env_name(name) || is_reserved(name) {
                    return Err(format!(
                        "--explain-env takes exact variable names (letters, digits and _), none of HOME, PI_* or OMP_*; {} is not one.",
                        serde_json::to_string(name).unwrap_or_default()
                    ));
                }
                flags.explain_env.push(name.to_string());
            }
        } else if let Some(out) = arg.strip_prefix("--out=") {
            if out.is_empty() {
                return Err("--out needs the path of the file to write.".to_string());
            }
            flags.out = Some(resolve_path(cwd, Path::new(out)));
        } else if arg == "--" {
            return Err("Unknown argument \"--\".".to_string());
        } else {
            flags.rest.push(arg.clone());
        }
    }
    if let Some(model) = flags.model.as_deref() {
        model_fits(flags.cli, Some(model)).map_err(|err| err.detail)?;
        if flags.cli == CliChoice::Omp && !is_selector(model) {
            return Err(format!("--model={} is not a model for omp: write it as provider/name.", serde_json::to_string(model).unwrap_or_default()));
        }
    }
    if flags.no_instructions && flags.instructions_file.is_some() {
        return Err("Give either --instructions-file or --no-instructions, not both.".to_string());
    }
    Ok(flags)
}

/// The one sentence that says what the run did.
fn headline(outcome: &Outcome) -> String {
    let who = match (&outcome.cli, &outcome.model) {
        (cli, Some(model)) => format!("{}, model {model}", cli_word(*cli)),
        (cli, None) => cli_word(*cli).to_string(),
    };
    let calls = format!("{} model {} to {who}", outcome.attempts, if outcome.attempts == 1 { "call" } else { "calls" });
    match outcome.status {
        Status::Walkthrough => format!("Walkthrough written to {} ({calls}).", outcome.path),
        Status::Summary => {
            format!("The answer failed the checks after {calls}, so a plain summary was written to {}.", outcome.path)
        }
        Status::KeptExisting => {
            format!("The answer failed the checks after {calls}. The existing walkthrough at {} was kept.", outcome.path)
        }
    }
}

fn cli_word(cli: crate::model::Cli) -> &'static str {
    match cli {
        crate::model::Cli::Claude => "claude",
        crate::model::Cli::Omp => "omp",
        crate::model::Cli::None => "the model CLI",
    }
}

fn describe(outcome: &Outcome) -> String {
    let mut lines = vec![headline(outcome)];
    lines.extend(outcome.notes.iter().map(|note| format!("  {note}")));
    if outcome.status != Status::Walkthrough {
        lines.extend(outcome.reasons.iter().map(|reason| format!("  - {reason}")));
    }
    lines.join("\n")
}

/// `RUNDR_HOME`, else `~/.config/rundr`, then `explain`: [`crate::paths::data_home`] read from `env`.
fn data_home_in(env: &[(String, String)]) -> PathBuf {
    let get = |name: &str| env.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
    let home = get("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from);
    rundr_home_from(get("RUNDR_HOME").map(OsStr::new), &home).join("explain")
}

/// The instructions a run applies: the file the person named (read from outside the repository), else the repository's own, else the global text in
/// `settings.json`; none at all with `--no-instructions`. `home` is the explain data root.
fn chosen_instructions(file: Option<&Path>, none: bool, change: &crate::model::ResolvedChange, home: &Path) -> Result<Option<Instructions>, String> {
    if none {
        return Ok(None);
    }
    let from_file = match file {
        Some(path) => {
            let text = instructions::read_file(path, Path::new(&change.repo_root))?;
            if instructions::sanitize(&text).is_empty() {
                return Err(format!("The instructions file {} has no text in it.", path.display()));
            }
            Some(text)
        }
        None => None,
    };
    let global = home.parent().and_then(instructions::global_from_settings);
    let repo = instructions::read_repo(home, &change.repo_key);
    Ok(instructions::choose(from_file.as_deref(), repo.as_deref(), global.as_deref()))
}

/// `models [--json]`: what a run can use ([`catalogue`]). Informational: exit 0 whatever is or is not available; 2 only for a cancel.
fn run_models(args: &[String], io: &mut Io) -> i32 {
    if let Some(other) = args.iter().find(|a| *a != "--json") {
        let message = format!("unexpected argument {}. See `rundr explain --help`.", serde_json::to_string(other).unwrap_or_default());
        return fail(io, 1, "usage", &message);
    }
    let tmp = tmp_in(&io.env);
    let data = data_home_in(&io.env);
    let result = catalogue(&CatalogueOptions { env: &io.env, tmp: &tmp, home: &data, cancel: &io.cancel });
    let home = io.env.iter().find(|(k, _)| k == "HOME").map(|(_, v)| PathBuf::from(v)).filter(|h| h.is_absolute());
    match result {
        Ok(found) if args.is_empty() => {
            text(&mut *io.stdout, &found.to_text(home.as_deref()));
            0
        }
        Ok(found) => {
            line(&mut *io.stdout, &found.to_json());
            0
        }
        Err(err) => fail(io, 2, err.reason.as_str(), &err.explain()),
    }
}

fn run_generate(args: &[String], io: &mut Io) -> i32 {
    let flags = match read_generate_flags(args, &io.cwd) {
        Ok(flags) => flags,
        Err(message) => return fail(io, 1, "usage", &message),
    };
    let parsed = match parse_change_args(&flags.rest, &io.cwd) {
        Ok(parsed) => parsed,
        Err(message) => return fail(io, 1, "usage", &message),
    };
    let json = args.iter().any(|a| a == "--json");

    let result = {
        let stderr = RefCell::new(&mut io.stderr);
        let on = |progress: Progress| line(&mut **stderr.borrow_mut(), &progress);
        on(Progress::phase(Phase::Resolve));
        let resolved = match parsed {
            ParsedArgs::ChangeFile(file) => read_change_file(&file),
            ParsedArgs::Spec(spec) => change::resolve(&spec),
        };
        match resolved {
            Err(err) => Err(Failed { code: 1, reason: "change".to_string(), message: err.message().to_string() }),
            Ok(change) => {
                let mut opts = GenOpts::new(change);
                let home = data_home_in(&io.env);
                match chosen_instructions(flags.instructions_file.as_deref(), flags.no_instructions, &opts.change, &home) {
                    Err(message) => Err(Failed { code: 1, reason: "instructions".to_string(), message }),
                    Ok(chosen) => {
                        opts.instructions = chosen;
                        opts.out = flags.out;
                        opts.force = flags.force;
                        opts.model = flags.model;
                        opts.cli = flags.cli;
                        opts.explain_env = flags.explain_env;
                        opts.timeout = flags.timeout;
                        opts.cancel = io.cancel.clone();
                        opts.env = io.env.clone();
                        opts.home = home;
                        opts.tmp = tmp_in(&io.env);
                        generate(opts, &on).map_err(Failed::from)
                    }
                }
            }
        }
    };
    match result {
        Ok(outcome) => {
            if json {
                line(&mut *io.stdout, &outcome);
            } else {
                text(&mut *io.stdout, &format!("{}\n", describe(&outcome)));
            }
            if outcome.is_invalid_output() {
                fail(io, 4, "invalid-output", &headline(&outcome))
            } else {
                0
            }
        }
        Err(failed) => fail(io, failed.code, &failed.reason, &failed.message),
    }
}

/// A failed run: the exit code and the words of the last stderr line.
struct Failed {
    code: i32,
    reason: String,
    message: String,
}

impl From<GenError> for Failed {
    fn from(err: GenError) -> Self {
        let message = err.to_string();
        match err {
            GenError::Existing { .. } => Failed { code: 3, reason: "exists".to_string(), message },
            GenError::Model(err) if err.reason == Reason::NoModel => Failed { code: 1, reason: "usage".to_string(), message },
            GenError::Model(err) => Failed { code: 2, reason: err.reason.as_str().to_string(), message },
            GenError::Other(_) => Failed { code: 1, reason: "error".to_string(), message },
        }
    }
}

/// What `import` did.
#[derive(Default)]
struct Imported {
    copied: u64,
    existing: u64,
    ignored: u64,
    /// `<repoKey>/<span>` of every session that received a file.
    sessions: BTreeSet<PathBuf>,
}

/// Copies every regular file under `from` to the same relative place under `to`, creating folders as needed and never
/// replacing a file. Symlinks and other special files are counted and left alone.
fn copy_tree(from: &Path, to: &Path, relative: &Path, done: &mut Imported) -> io::Result<()> {
    for entry in fs::read_dir(from.join(relative))? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let rel = relative.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(from, to, &rel, done)?;
        } else if kind.is_file() {
            let dest = to.join(&rel);
            if let Some(dir) = dest.parent() {
                fs::create_dir_all(dir)?;
            }
            // create_new fails when anything (even a dangling link) is already there: that is the no-overwrite rule.
            match File::create_new(&dest) {
                Ok(mut file) => {
                    let copy = File::open(entry.path()).and_then(|mut src| io::copy(&mut src, &mut file)).and_then(|_| file.sync_all());
                    if let Err(err) = copy {
                        let _ = fs::remove_file(&dest);
                        return Err(io::Error::new(err.kind(), format!("{}: {err}", rel.display())));
                    }
                    done.copied += 1;
                    done.sessions.insert(rel.components().take(2).collect());
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => done.existing += 1,
                Err(err) => return Err(io::Error::new(err.kind(), format!("{}: {err}", rel.display()))),
            }
        } else {
            done.ignored += 1;
        }
    }
    Ok(())
}

fn run_import(args: &[String], io: &mut Io) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let operands: Vec<&String> = args.iter().filter(|a| *a != "--json").collect();
    let [dir] = operands.as_slice() else {
        return fail(io, 1, "usage", "import takes one folder: rundr explain import <dir>.");
    };
    if dir.starts_with('-') {
        return fail(io, 1, "usage", &format!("Unknown argument {}.", serde_json::to_string(dir).unwrap_or_default()));
    }
    let source = resolve_path(&io.cwd, Path::new(dir.as_str())).join("sessions");
    if !source.is_dir() {
        return fail(io, 1, "import", &format!("{} is not a folder with a sessions folder in it.", Path::new(dir.as_str()).display()));
    }
    let target = data_home_in(&io.env).join("sessions");
    let mut done = Imported::default();
    if let Err(err) = copy_tree(&source, &target, Path::new(""), &mut done) {
        let message = format!("Import stopped after {} files: {err}.", done.copied);
        return fail(io, 1, "import", &message);
    }
    if json {
        let result = ImportResult {
            copied: done.copied,
            existing: done.existing,
            ignored: done.ignored,
            sessions: done.sessions.len(),
            to: target.display().to_string(),
        };
        line(&mut *io.stdout, &result);
    } else {
        let message = format!(
            "Copied {} files of {} sessions into {} ({} already there and left as they were, {} not regular files ignored).\n",
            done.copied,
            done.sessions.len(),
            target.display(),
            done.existing,
            done.ignored
        );
        text(&mut *io.stdout, &message);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeouts_follow_the_documented_shape() {
        assert_eq!(parse_timeout("1.5"), Some(Duration::from_millis(1500)));
        assert_eq!(parse_timeout("300"), Some(Duration::from_secs(300)));
        assert_eq!(parse_timeout("3600"), Some(Duration::from_secs(3600)));
        for bad in ["0", "0.0", "3601", "soon", "-1", "1e3", "", ".5", "1.", "1.2345", "123456"] {
            assert_eq!(parse_timeout(bad), None, "{bad}");
        }
    }

    #[test]
    fn model_names_cannot_pass_for_options() {
        assert!(is_model_name("sonnet"));
        assert!(is_model_name("claude-opus-4-5"));
        assert!(is_model_name("anthropic/claude:3.5@x[1m]"));
        assert!(!is_model_name("--dangerously-skip-permissions"));
        assert!(!is_model_name(""));
        assert!(!is_model_name("a b"));
        assert!(!is_model_name(&"a".repeat(101)));
    }
}
