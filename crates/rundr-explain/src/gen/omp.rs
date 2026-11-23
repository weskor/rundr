//! omp (oh-my-pi) as the model CLI: `omp -p --no-tools ... --mode json`, the prompt on stdin, in an empty scratch directory, with the
//! environment from [`super::env::omp_env`]. omp is harder to run safely than `claude`, so what keeps it safe is checked, not assumed:
//!
//! - **Its own agent directory.** `--no-tools` leaves every MCP server of the user's `mcp.json` on (they can write and delete notes), and
//!   omp reads its settings, extensions and `.env` files from the agent directory and from `~`. Each omp call therefore gets a scratch
//!   directory of its own (`home/`, `agent/`, `cwd/`) and `PI_CODING_AGENT_DIR` and `HOME` point into it. `agent/` holds symlinks to the
//!   login and model catalogue (`agent.db` and `models.db` with their `-wal` and `-shm` files) and one settings overlay, [`OVERLAY`], passed
//!   with `--config`: it turns off what would still declare a tool or talk to a server of omp's own (the auto-QA reporter, the goal tool,
//!   project MCP servers, memory, telemetry). Nothing is copied and nothing from `mcp.json` or `config.yml` is linked.
//! - **Tools off is verified.** The installed omp must list `--no-tools`, `--mode` and `--config`; a probe run with the same flags and a
//!   fixed prompt that holds no repository data must report that the request declared no tool (`requestControls.tools` of the assistant
//!   message in the `--mode json` event stream); and the answer of the real run is held to the same: any declared tool, any tool call or
//!   an event stream that does not say what was declared is discarded. A passing probe is remembered in `omp-preflight.json` under the
//!   version, the flags and the overlay, so it costs one model call per omp version.
//! - **Subscription only.** omp's order of credentials is: `--api-key`, a `models.yml` key, a stored OAuth login, other stored keys, then
//!   the environment. The run passes no `--api-key`, has no `models.yml` and no key in its environment, so a stored OAuth login for the
//!   model's provider is what it uses. `omp token <provider> --list` says whether there is one without printing a secret (one numbered line
//!   per account; only the count is read); none, or an answer that cannot be read, is `not-subscription`. The one case this cannot see:
//!   every OAuth account of the provider being unusable at that moment, when omp falls back to a stored API key for that provider.
//! - **The model is the caller's, or the user's own default.** The scratch directory has no `config.yml`, so omp would have no default
//!   model of its own: the caller names one as `provider/name`, or the generator reads the user's `modelRoles.default` with
//!   `omp config get modelRoles --json` ([`default_model`]: the cleaned environment, the real agent directory, an empty working directory,
//!   no file read by us), accepts only `provider/name` with an optional `:level` that is one of omp's thinking levels (passed on as
//!   `--thinking=<level>`), and passes the result as `--model`. The answer must come from that provider.

use std::fs::{self, DirBuilder};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::Cli;
use crate::store::write_json_atomic;

use super::llm::{
    Cancel, MAX_STDOUT_BYTES, ModelAnswer, ModelCliError, PREFLIGHT_MAX_BYTES, PREFLIGHT_TIMEOUT, Reason, RunOptions, RunResult, Scratch, describe_exit,
    env_value, find_on_path, lists_flag, run, tail,
};

const LOGIN_FIX: &str = "Log in with `omp login` and choose a subscription, not an API key.";

/// Everything but the model and the overlay path, in the order they are passed. The probe cache is keyed by this list.
pub const OMP_ARGS: [&str; 14] = [
    "-p",
    "--no-tools",
    "--no-session",
    "--no-extensions",
    "--no-skills",
    "--no-rules",
    "--no-context-files",
    "--no-title",
    "--no-lsp",
    "--offline",
    "--no-judge",
    "--no-spotlight",
    "--mode",
    "json",
];

/// What omp's help must list as flag lines for the run to mean what it says.
pub const REQUIRED_FLAGS: [&str; 3] = ["--no-tools", "--mode", "--config"];

/// The settings overlay of every run (`--config`). Each key was found by running the probe until the request declared nothing: `dev.autoqa`
/// is the auto-QA tool (`report_issue`, which can push reports to a server), `goal.enabled` the deferred `goal` tool, `mcp.enableProjectConfig`
/// project MCP servers, `memory.backend` the memory backends' tools and requests, `telemetry.otlpExportEnabled` the telemetry export.
pub const OVERLAY: &str = "# Written by rundr for one explain run. Nothing that declares a tool or talks to a server of omp's own.
dev:
  autoqa: false
goal:
  enabled: false
mcp:
  enableProjectConfig: false
memory:
  backend: \"off\"
telemetry:
  otlpExportEnabled: false
";

/// The prompt of the probe: it holds no repository data, so nothing of the user's is sent before the tool list is known.
pub const PROBE_PROMPT: &str = "Reply with exactly: ok";

/// The probe's cache, in the explain data root.
pub const PROBE_CACHE: &str = "omp-preflight.json";

const PROBE_TIMEOUT: Duration = Duration::from_secs(60);

/// The files of the agent directory that hold the login and the model catalogue (SQLite, so `-wal` and `-shm` beside each).
const LINKED: [&str; 6] = ["agent.db", "agent.db-shm", "agent.db-wal", "models.db", "models.db-shm", "models.db-wal"];

/// `provider/name`: a lower-case provider id, then a name of letters, digits and `. _ : -` (slashes inside it for gateways such as
/// `openrouter/anthropic/claude-x`), never starting with `-` so it cannot pass for an option, at most 100 characters.
pub fn is_selector(value: &str) -> bool {
    let Some((provider, name)) = value.split_once('/') else { return false };
    let alnum = |c: char| c.is_ascii_alphanumeric();
    provider.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && provider.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && name.chars().next().is_some_and(alnum)
        && value.chars().count() <= 100
        && !name.contains("//")
        && !name.contains("..")
        && !name.ends_with('/')
        && name.chars().all(|c| alnum(c) || matches!(c, '.' | '_' | ':' | '-' | '/'))
}

fn provider_of(selector: &str) -> &str {
    selector.split_once('/').map_or(selector, |(provider, _)| provider)
}

fn failure(reason: Reason, detail: impl Into<String>) -> ModelCliError {
    ModelCliError::of(Cli::Omp, reason, detail)
}

/// A profile or config directory name: one path component of plain characters.
fn plain_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value != "."
        && value != ".."
        && value.chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '.')
        && value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// omp's config root: `~/.omp`, or `~/<PI_CONFIG_DIR>`.
fn config_root(parent: &[(String, String)]) -> Result<PathBuf, ModelCliError> {
    let home = env_value(parent, "HOME").filter(|h| Path::new(h).is_absolute()).ok_or_else(|| {
        failure(Reason::NotSubscription, format!("HOME is not set, so omp's login cannot be found. {LOGIN_FIX}"))
    })?;
    let dir = match env_value(parent, "PI_CONFIG_DIR").filter(|d| !d.is_empty()) {
        Some(dir) if plain_name(dir) => dir,
        Some(dir) => {
            return Err(failure(Reason::NotSubscription, format!("PI_CONFIG_DIR={} is not a plain directory name, so omp's login cannot be found.", tail(dir, 40))));
        }
        None => ".omp",
    };
    Ok(Path::new(home).join(dir))
}

/// The agent directory omp itself would use in the parent's environment: `<root>/profiles/<name>/agent` for a profile (`OMP_PROFILE`, which
/// wins over `PI_PROFILE` even when empty), else `PI_CODING_AGENT_DIR` (omp honours it for the default profile only), else `<root>/agent`.
/// Pure: it reads nothing but `parent` (running omp to ask would create the profile's files). The directory must hold `agent.db`.
pub fn login_dir(parent: &[(String, String)]) -> Result<PathBuf, ModelCliError> {
    let root = config_root(parent)?;
    let profile = env_value(parent, "OMP_PROFILE").or_else(|| env_value(parent, "PI_PROFILE")).filter(|p| !p.is_empty());
    let dir = match profile {
        Some(name) if plain_name(name) => root.join("profiles").join(name).join("agent"),
        Some(name) => {
            return Err(failure(
                Reason::NotSubscription,
                format!("The omp profile {} is not a plain name, so its login cannot be found. Unset OMP_PROFILE and PI_PROFILE.", tail(name, 40)),
            ));
        }
        None => match env_value(parent, "PI_CODING_AGENT_DIR").filter(|d| !d.is_empty()) {
            Some(dir) if Path::new(dir).is_absolute() => PathBuf::from(dir),
            Some(dir) => {
                return Err(failure(Reason::NotSubscription, format!("PI_CODING_AGENT_DIR={} is not an absolute path, so omp's login cannot be found.", tail(dir, 80))));
            }
            None => root.join("agent"),
        },
    };
    if !dir.join("agent.db").is_file() {
        return Err(failure(Reason::NotSubscription, format!("No omp login was found in {} (there is no agent.db there). {LOGIN_FIX}", dir.display())));
    }
    Ok(dir)
}

/// omp's compiled add-on, when there is one that only the user can change: `<root>/natives`.
fn natives_dir(parent: &[(String, String)]) -> Option<PathBuf> {
    let dir = config_root(parent).ok()?.join("natives");
    let meta = fs::metadata(&dir).ok()?;
    // SAFETY: geteuid(2) takes no arguments and cannot fail.
    let me = unsafe { libc::geteuid() };
    (meta.is_dir() && meta.uid() == me && meta.mode() & 0o022 == 0).then_some(dir)
}

/// One omp call's scratch directory: `home/` (omp's `~`), `agent/` (its agent directory: the links and the overlay) and `cwd/` (empty).
struct Layout {
    _scratch: Scratch,
    home: PathBuf,
    agent: PathBuf,
    cwd: PathBuf,
}

impl Layout {
    fn new(tmp: &Path, cancel: &Cancel, login: &Path) -> Result<Layout, ModelCliError> {
        let scratch = Scratch::create(tmp, cancel, Cli::Omp)?;
        let (home, agent, cwd) = (scratch.path.join("home"), scratch.path.join("agent"), scratch.path.join("cwd"));
        let set_up = || -> std::io::Result<()> {
            for dir in [&home, &agent, &cwd] {
                DirBuilder::new().mode(0o700).create(dir)?;
            }
            for name in LINKED {
                let target = login.join(name);
                if fs::symlink_metadata(&target).is_ok() {
                    symlink(&target, agent.join(name))?;
                }
            }
            let mut overlay = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(agent.join("overlay.yml"))?;
            std::io::Write::write_all(&mut overlay, OVERLAY.as_bytes())
        };
        set_up().map_err(|err| failure(Reason::Spawn, format!("Could not set up a scratch directory for omp: {err}")))?;
        Ok(Layout { _scratch: scratch, home, agent, cwd })
    }
}

/// What every omp call needs.
struct Ctx<'a> {
    omp: &'a Path,
    /// The parent environment: [`super::env::omp_env`] builds the child's from it.
    env: &'a [(String, String)],
    login: &'a Path,
    natives: Option<&'a Path>,
    cancel: &'a Cancel,
    /// Where scratch directories are made.
    tmp: &'a Path,
}

enum Task<'a> {
    /// `omp <args>`, no prompt: help, version, the credential list.
    Plain(&'a [&'a str]),
    /// The prompt run: [`OMP_ARGS`], the model and the overlay, the prompt on stdin.
    Prompt { model: &'a str, thinking: Option<&'a str>, prompt: &'a str },
}

fn invoke(ctx: &Ctx<'_>, task: Task<'_>, timeout: Duration, max_bytes: usize) -> Result<RunResult, ModelCliError> {
    let layout = Layout::new(ctx.tmp, ctx.cancel, ctx.login)?;
    let env = super::env::omp_env(ctx.env, &layout.home, &layout.agent, ctx.natives);
    let (args, stdin): (Vec<String>, &str) = match task {
        Task::Plain(args) => (args.iter().map(|a| (*a).to_string()).collect(), ""),
        Task::Prompt { model, thinking, prompt } => {
            let mut args: Vec<String> = OMP_ARGS.iter().map(|a| (*a).to_string()).collect();
            args.push(format!("--model={model}"));
            if let Some(level) = thinking {
                args.push(format!("--thinking={level}"));
            }
            args.push(format!("--config={}", layout.agent.join("overlay.yml").display()));
            (args, prompt)
        }
    };
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run(
        ctx.omp,
        &RunOptions { cli: Cli::Omp, args: &refs, cwd: &layout.cwd, stdin, timeout, max_bytes, env: &env, cancel: ctx.cancel },
    )
}

/// What an event stream said, before it is judged.
#[derive(Default)]
struct Seen {
    /// Every tool name any assistant message's `requestControls.tools` listed as declared, deferred or active.
    tools: Vec<String>,
    /// A tool call: a `tool_*` event, a `toolCall` block or a stop for tool use.
    tool_call: bool,
    /// The first error: an `error` event or an assistant message that stopped on an error.
    error: Option<String>,
    last: Option<Last>,
}

/// The last assistant message that ended.
struct Last {
    text: String,
    provider: String,
    model: String,
    /// Whether the message said which tools the request declared.
    reported: bool,
}

/// The tool names of a message's `requestControls`, or `None` when it does not say.
fn tools_of(message: &Value) -> Option<Vec<String>> {
    let tools = message.get("requestControls")?.get("tools")?;
    let mut names = Vec::new();
    for (key, needed) in [("declared", true), ("deferred", false), ("active", true)] {
        match tools.get(key) {
            Some(Value::Array(list)) => {
                for item in list {
                    names.push(item.as_str().map_or_else(|| item.to_string(), str::to_string));
                }
            }
            None if !needed => {}
            _ => return None,
        }
    }
    Some(names)
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks.iter().filter(|b| b.get("type").and_then(Value::as_str) == Some("text")).filter_map(|b| b.get("text").and_then(Value::as_str)).collect(),
        _ => String::new(),
    }
}

fn parse_events(stdout: &str) -> Result<Seen, ModelCliError> {
    let mut seen = Seen::default();
    for line in stdout.lines().filter(|l| !l.trim().is_empty()) {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            return Err(failure(Reason::Envelope, format!("omp did not print JSON events: {}", tail(line, 200))));
        };
        let kind = event.get("type").and_then(Value::as_str).unwrap_or("");
        if kind.starts_with("tool_") {
            seen.tool_call = true;
        }
        if kind == "error" && seen.error.is_none() {
            let said = event.get("message").or_else(|| event.get("error")).map(|m| m.as_str().map_or_else(|| m.to_string(), str::to_string));
            seen.error = Some(tail(&said.unwrap_or_else(|| "no message".to_string()), 400));
        }
        let Some(message) = event.get("message").filter(|m| m.get("role").and_then(Value::as_str) == Some("assistant")) else { continue };
        if !matches!(kind, "message_start" | "message_end") {
            continue;
        }
        let reported = tools_of(message);
        for name in reported.iter().flatten() {
            if !seen.tools.contains(name) {
                seen.tools.push(name.clone());
            }
        }
        if let Some(blocks) = message.get("content").and_then(Value::as_array)
            && blocks.iter().any(|b| matches!(b.get("type").and_then(Value::as_str), Some("toolCall" | "tool_use")))
        {
            seen.tool_call = true;
        }
        match message.get("stopReason").and_then(Value::as_str) {
            Some("toolUse") => seen.tool_call = true,
            Some(reason @ ("error" | "aborted")) if seen.error.is_none() => {
                let said = message.get("errorMessage").and_then(Value::as_str).unwrap_or("no message");
                seen.error = Some(format!("the answer stopped ({reason}): {}", tail(said, 400)));
            }
            _ => {}
        }
        if kind == "message_end" {
            let text_of_field = |field: &str| message.get(field).and_then(Value::as_str).unwrap_or("").to_string();
            seen.last = Some(Last {
                text: message.get("content").map(text_of).unwrap_or_default(),
                provider: text_of_field("provider"),
                model: text_of_field("model"),
                reported: reported.is_some(),
            });
        }
    }
    Ok(seen)
}

/// The answer of a run whose events were `stdout`, or why it is discarded. The same judgement serves the probe and the real run.
fn judge(stdout: &str, provider: &str) -> Result<ModelAnswer, ModelCliError> {
    let seen = parse_events(stdout)?;
    if !seen.tools.is_empty() {
        return Err(failure(
            Reason::ToolsNotOff,
            format!("omp still offers tools: {}. The answer was discarded; the generator only runs a model with no tools at all.", seen.tools.join(", ")),
        ));
    }
    if seen.tool_call {
        return Err(failure(Reason::ToolsNotOff, "omp called a tool. The answer was discarded; the generator only runs a model with no tools at all."));
    }
    if let Some(error) = seen.error {
        return Err(failure(Reason::Envelope, format!("omp reported an error: {error}")));
    }
    let Some(last) = seen.last else {
        return Err(failure(Reason::Envelope, "omp printed no assistant message."));
    };
    if !last.reported {
        return Err(failure(
            Reason::ToolsNotOff,
            "omp did not say which tools the request declared (requestControls.tools), so it cannot be shown that there were none. The answer was discarded.",
        ));
    }
    if last.provider != provider {
        return Err(failure(
            Reason::Envelope,
            format!("omp answered through the provider {:?}, not {provider:?}, so the login that was checked is not the one it used.", tail(&last.provider, 40)),
        ));
    }
    if last.text.trim().is_empty() {
        return Err(failure(Reason::Empty, "omp returned an empty answer."));
    }
    Ok(ModelAnswer { text: last.text, model: Some(format!("{provider}/{}", tail(&last.model, 150))) })
}

/// What a failed run said, for an error message: the events' error when they have one, else the last `error:` line of stderr, else its tail.
fn said(result: &RunResult) -> String {
    if let Ok(Seen { error: Some(error), .. }) = parse_events(&result.stdout) {
        return error;
    }
    let line = result.stderr.lines().rev().find(|l| l.trim_start().starts_with("error:"));
    tail(line.unwrap_or(&result.stderr), 400)
}

/// The answer of a finished run: a clean exit 0 whose events declare no tool, call none and end in an assistant message with text.
fn answer_of(result: &RunResult, provider: &str, during: &str) -> Result<ModelAnswer, ModelCliError> {
    if result.code != Some(0) {
        return Err(failure(Reason::Exit, format!("omp {}{during}. {}", describe_exit(result), said(result)).trim().to_string()));
    }
    if result.stdout.trim().is_empty() {
        return Err(failure(Reason::Empty, format!("omp exited without printing anything{during}.")));
    }
    judge(&result.stdout, provider)
}

/// Whether the credential list printed one numbered line per account: `1. name (org)`. Only the count is used.
fn count_accounts(stdout: &str) -> usize {
    stdout
        .lines()
        .filter(|line| {
            let digits = line.trim_start().chars().take_while(char::is_ascii_digit).count();
            digits > 0 && line.trim_start()[digits..].starts_with(". ")
        })
        .count()
}

/// What the probe's cache holds: the one thing that was verified.
#[derive(Serialize, Deserialize, PartialEq, Eq)]
struct Verified {
    version: String,
    flags: Vec<String>,
    overlay: String,
}

impl Verified {
    fn of(version: &str) -> Verified {
        Verified { version: version.to_string(), flags: OMP_ARGS.iter().map(|a| (*a).to_string()).collect(), overlay: OVERLAY.to_string() }
    }

    fn is_cached(&self, home: &Path) -> bool {
        fs::read(home.join(PROBE_CACHE)).ok().and_then(|bytes| serde_json::from_slice::<Verified>(&bytes).ok()).is_some_and(|cached| cached == *self)
    }
}

/// An omp that passed [`preflight`]: what [`call_model`] needs.
#[derive(Clone, Debug)]
pub struct Ready {
    pub path: PathBuf,
    /// `omp --version`.
    pub version: String,
    /// `provider/name`.
    pub model: String,
    /// The `--thinking` level the default model carried (`:medium`), when it came from omp's own settings and had one.
    pub thinking: Option<String>,
    /// Whether the model is the user's own default in omp (not named by the caller).
    pub from_default: bool,
    provider: String,
    login: PathBuf,
}

pub struct PreflightOptions<'a> {
    /// `provider/name`; `None` is the user's own default model in omp ([`default_model`]).
    pub model: Option<&'a str>,
    /// The parent environment: `PATH` is searched for `omp`, its login is looked for under `HOME`, and [`super::env::omp_env`] builds the child's.
    pub env: &'a [(String, String)],
    /// The explain data root, where the probe's result is remembered.
    pub home: &'a Path,
    /// Where scratch directories are made (see [`super::GenOpts::tmp`]).
    pub tmp: &'a Path,
    pub cancel: &'a Cancel,
}

/// The levels `omp --help` documents for `--thinking`.
pub const THINKING_LEVELS: [&str; 8] = ["off", "minimal", "low", "medium", "high", "xhigh", "max", "auto"];

/// The one sentence for a run that has no model: nothing was named and omp has no default of its own to use.
pub const NO_DEFAULT_MODEL: &str = "omp has no default model: set one in Settings or with --model.";

/// The user's default model out of `modelRoles.default`, `provider/name` with an optional `:level` of [`THINKING_LEVELS`]: the model and the level.
/// Anything else (a name with another kind of suffix, a value that is not `provider/name`) is why it cannot be used.
fn parse_default(value: &str) -> Result<(String, Option<String>), String> {
    let (model, level) = match value.rsplit_once(':') {
        Some((model, level)) if THINKING_LEVELS.contains(&level) => (model, Some(level.to_string())),
        Some((_, suffix)) => return Err(format!("its suffix {:?} is not one of omp's thinking levels ({})", tail(suffix, 20), THINKING_LEVELS.join(", "))),
        None => (value, None),
    };
    if is_selector(model) && !model.contains(':') { Ok((model.to_string(), level)) } else { Err("it is not written as provider/name".to_string()) }
}

/// What the user's own omp would use when no model is named: `omp config get modelRoles --json`, which prints the roles of `config.yml` (and the
/// project's `.omp`, which an empty working directory leaves out) as one JSON object. Run in the cleaned environment ([`super::env::omp_config_env`]
/// plus the real agent directory) so no credential of ours reaches it; the only thing read from its answer is the `default` role, and nothing
/// else of the user's configuration (`mcp.json`, the login) is opened by the generator.
fn default_model(ctx: &Ctx<'_>) -> Result<(String, Option<String>), ModelCliError> {
    let scratch = Scratch::create(ctx.tmp, ctx.cancel, Cli::Omp)?;
    let env = super::env::omp_config_env(ctx.env, ctx.login);
    let args = ["config", "get", "modelRoles", "--json"];
    let result = run(
        ctx.omp,
        &RunOptions {
            cli: Cli::Omp,
            args: &args,
            cwd: &scratch.path,
            stdin: "",
            timeout: PREFLIGHT_TIMEOUT,
            max_bytes: PREFLIGHT_MAX_BYTES,
            env: &env,
            cancel: ctx.cancel,
        },
    )?;
    if result.code != Some(0) {
        return Err(failure(Reason::Exit, format!("`omp config get modelRoles` {}. {}", describe_exit(&result), tail(&result.stderr, 400))));
    }
    let Ok(Value::Object(answer)) = serde_json::from_str::<Value>(&result.stdout) else {
        return Err(failure(Reason::Envelope, format!("`omp config get modelRoles --json` did not print a JSON object: {}", tail(&result.stdout, 200))));
    };
    let Some(value) = answer.get("value").and_then(|roles| roles.get("default")).and_then(Value::as_str).filter(|v| !v.trim().is_empty()) else {
        return Err(failure(Reason::NoModel, NO_DEFAULT_MODEL));
    };
    parse_default(value).map_err(|why| {
        failure(Reason::NoModel, format!("omp has no usable default model ({} is not accepted: {why}): set one in Settings or with --model.", tail(value, 60)))
    })
}

/// Before any prompt with repository data is sent: omp is on PATH, a model is named or the user's default is found, the login is found,
/// omp's help lists the flags that switch things off, the login is a subscription's, and a probe with the run's own flags shows the request
/// declares no tool.
pub fn preflight(o: &PreflightOptions<'_>) -> Result<Ready, ModelCliError> {
    let omp = find_on_path("omp", env_value(o.env, "PATH"))
        .ok_or_else(|| failure(Reason::NotFound, format!("The omp CLI was not found on PATH. Install oh-my-pi first. {LOGIN_FIX}")))?;
    if let Some(model) = o.model.filter(|m| !is_selector(m)) {
        return Err(failure(Reason::NoModel, format!("{} is not a model for omp: write it as provider/name, for example anthropic/claude-sonnet-5-5.", tail(model, 60))));
    }
    let login = login_dir(o.env)?;
    let natives = natives_dir(o.env);
    let ctx = Ctx { omp: &omp, env: o.env, login: &login, natives: natives.as_deref(), cancel: o.cancel, tmp: o.tmp };
    let quick = |args: &[&str]| invoke(&ctx, Task::Plain(args), PREFLIGHT_TIMEOUT, PREFLIGHT_MAX_BYTES);

    let help = quick(&["--help"])?;
    if help.code != Some(0) {
        return Err(failure(Reason::Exit, format!("`omp --help` {}. {}", describe_exit(&help), tail(&help.stderr, 400))));
    }
    for flag in REQUIRED_FLAGS {
        if !lists_flag(&help.stdout, flag) {
            return Err(failure(
                Reason::NoToolsFlag,
                format!("`omp --help` does not list the {flag} option, so the model cannot be run with tools off. Update omp (`omp update`) and try again."),
            ));
        }
    }

    let version = quick(&["--version"])?;
    let version_text = version.stdout.lines().next().unwrap_or("").trim().to_string();
    if version.code != Some(0) || version_text.is_empty() || version_text.chars().count() > 100 {
        return Err(failure(Reason::Exit, format!("`omp --version` {}. {}", describe_exit(&version), tail(&version.stderr, 400))));
    }

    let (model, thinking) = match o.model {
        Some(model) => (model.to_string(), None),
        None => default_model(&ctx)?,
    };
    let provider = provider_of(&model);
    let accounts = quick(&["token", provider, "--list"])?;
    if accounts.code != Some(0) || count_accounts(&accounts.stdout) == 0 {
        return Err(failure(
            Reason::NotSubscription,
            format!("omp is not logged in with a subscription for {provider}. {LOGIN_FIX} The generator never uses an API key."),
        ));
    }

    let verified = Verified::of(&version_text);
    if !verified.is_cached(o.home) {
        let probe = invoke(&ctx, Task::Prompt { model: &model, thinking: thinking.as_deref(), prompt: PROBE_PROMPT }, PROBE_TIMEOUT, PREFLIGHT_MAX_BYTES)?;
        answer_of(&probe, provider, " on the probe run")?;
        // Only a speed-up: where it cannot be written the probe simply runs again next time.
        let _ = fs::create_dir_all(o.home).and_then(|()| write_json_atomic(&o.home.join(PROBE_CACHE), &verified).map_err(std::io::Error::other));
    }
    let (provider, from_default) = (provider.to_string(), o.model.is_none());
    Ok(Ready { path: omp, version: version_text, model, thinking, from_default, provider, login })
}

pub struct CallOptions<'a> {
    pub prompt: &'a str,
    /// Per call. Once it passes the call has failed, whatever the child then prints or exits with.
    pub timeout: Duration,
    /// The parent environment, as for [`preflight`].
    pub env: &'a [(String, String)],
    pub cancel: &'a Cancel,
    /// Where scratch directories are made.
    pub tmp: &'a Path,
}

/// One model call. Returns only for a clean exit 0 whose events declare no tool, call none and end in an assistant message with text.
pub fn call_model(ready: &Ready, options: &CallOptions<'_>) -> Result<ModelAnswer, ModelCliError> {
    let natives = natives_dir(options.env);
    let ctx = Ctx { omp: &ready.path, env: options.env, login: &ready.login, natives: natives.as_deref(), cancel: options.cancel, tmp: options.tmp };
    let task = Task::Prompt { model: &ready.model, thinking: ready.thinking.as_deref(), prompt: options.prompt };
    let result = invoke(&ctx, task, options.timeout, MAX_STDOUT_BYTES)?;
    answer_of(&result, &ready.provider, "")
}
