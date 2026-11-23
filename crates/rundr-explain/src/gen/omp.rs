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
//!   per account; only the count is read, and the identity on the line is never kept, logged or shown); none, or an answer that cannot be read, is
//!   `not-subscription`, and the error says which provider and model, which agent directory and profile were looked in, and `omp login <provider>`.
//!   The one case this cannot see: every OAuth account of the provider being unusable at that moment, when omp falls back to a stored API key for
//!   that provider. A login omp keeps where the run does not look (the logins are `agent.db` of the agent directory, which the run links: an auth
//!   broker, `OMP_AUTH_BROKER_URL` or `auth.broker.url`, holds them at the broker; `XDG_DATA_HOME` with an `omp` folder moves `agent.db` there) is
//!   named as exactly that, not as "not logged in". On macOS omp 19.1.0 keeps its logins in `~/.omp/agent/agent.db` as on Linux.
//! - **The model is the caller's, or the user's own default, or, for `Auto`, another provider's.** The scratch directory has no `config.yml`, so omp
//!   would have no default model of its own: the caller names one as `provider/name`, or the generator reads the user's `modelRoles.default` with
//!   `omp config get modelRoles --json` ([`default_model`]: the cleaned environment, the real agent directory, an empty working directory,
//!   no file read by us), accepts only `provider/name` with an optional `:level` that is one of omp's thinking levels (passed on as
//!   `--thinking=<level>`), and passes the result as `--model`. The answer must come from that provider. With `auto` and a default that cannot be
//!   used (its provider has no login, or there is none) [`choose_model`] goes on with the first provider `omp models --json` lists that has a login,
//!   and its first model ([`catalogue::provider_default`]).

use std::fs::{self, DirBuilder};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::Cli;
use crate::store::write_json_atomic;

use super::catalogue;
use super::llm::{
    Cancel, MAX_STDOUT_BYTES, ModelAnswer, ModelCliError, PREFLIGHT_MAX_BYTES, PREFLIGHT_TIMEOUT, Reason, RunOptions, RunResult, Scratch, describe_exit,
    env_value, find_on_path, lists_flag, path_note, run, tail,
};

/// How long `omp token <provider> --list` may take.
pub(super) const TOKEN_TIMEOUT: Duration = Duration::from_secs(10);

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
        failure(Reason::NotSubscription, "HOME is not set, so omp's login cannot be found")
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
        let place = place(parent, &dir);
        // omp 19 moves its databases to `<XDG_DATA_HOME>/omp` (`/profiles/<name>` for a profile) when that folder exists; the generator's isolated run links
        // the agent directory's own files only, and no XDG variable reaches it.
        if let Some(moved) = xdg_data_dir(parent, profile).filter(|moved| moved.join("agent.db").is_file()) {
            return Err(failure(
                Reason::NotSubscription,
                format!("omp keeps its login in {} because XDG_DATA_HOME is set, not in {place}, and the isolated run the generator uses does not read that folder", moved.display()),
            )
            .with_fix("choose Claude Code in Settings, as rundr cannot read a login that omp keeps under XDG_DATA_HOME"));
        }
        if env_value(parent, "OMP_AUTH_BROKER_URL").is_some_and(|url| !url.is_empty()) {
            return Err(failure(
                Reason::NotSubscription,
                format!("omp has no agent.db in {place}, and OMP_AUTH_BROKER_URL names an auth broker: omp keeps its logins there, which the isolated run the generator uses cannot see"),
            )
            .with_fix("choose Claude Code in Settings, or unset OMP_AUTH_BROKER_URL and run `omp login`"));
        }
        return Err(failure(Reason::NotSubscription, format!("omp has no login in {place}: there is no agent.db there")));
    }
    Ok(dir)
}

/// Where omp's databases are when `XDG_DATA_HOME` holds an `omp` folder (omp 19's own rule): `<XDG_DATA_HOME>/omp`, `/profiles/<name>` for a profile.
fn xdg_data_dir(parent: &[(String, String)], profile: Option<&str>) -> Option<PathBuf> {
    let base = Path::new(env_value(parent, "XDG_DATA_HOME").filter(|d| !d.is_empty())?).join("omp");
    let dir = match profile {
        Some(name) => base.join("profiles").join(name),
        None => base,
    };
    dir.is_dir().then_some(dir)
}

/// The profile omp runs as in the parent's environment (`OMP_PROFILE` wins over `PI_PROFILE`), when it is not the default one.
pub(super) fn profile_name(parent: &[(String, String)]) -> Option<String> {
    env_value(parent, "OMP_PROFILE").or_else(|| env_value(parent, "PI_PROFILE")).filter(|p| !p.is_empty() && plain_name(p)).map(str::to_string)
}

/// Where the agent directory is, as a person is told: the folder, and the profile (or the default one).
fn place(parent: &[(String, String)], dir: &Path) -> String {
    match profile_name(parent) {
        Some(name) => format!("the agent directory {} (profile {name})", dir.display()),
        None => format!("the agent directory {} (the default profile)", dir.display()),
    }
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
pub(super) struct Ctx<'a> {
    pub(super) omp: &'a Path,
    /// The parent environment: [`super::env::omp_env`] builds the child's from it.
    pub(super) env: &'a [(String, String)],
    pub(super) login: &'a Path,
    natives: Option<&'a Path>,
    pub(super) cancel: &'a Cancel,
    /// Where scratch directories are made.
    pub(super) tmp: &'a Path,
}

pub(super) enum Task<'a> {
    /// `omp <args>`, no prompt: help, version, the credential list.
    Plain(&'a [&'a str]),
    /// The prompt run: [`OMP_ARGS`], the model and the overlay, the prompt on stdin.
    Prompt { model: &'a str, thinking: Option<&'a str>, prompt: &'a str },
}

pub(super) fn invoke(ctx: &Ctx<'_>, task: Task<'_>, timeout: Duration, max_bytes: usize) -> Result<RunResult, ModelCliError> {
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
    /// What the person should be told about the choice of model: the default could not be used and another was (see [`choose_model`]).
    pub note: Option<String>,
    provider: String,
    login: PathBuf,
}

pub struct PreflightOptions<'a> {
    /// `provider/name`; `None` is the user's own default model in omp ([`default_model`]).
    pub model: Option<&'a str>,
    /// With no model named and a default that cannot be used, go on with the first provider omp lists that has an OAuth login ([`choose_model`]);
    /// without it that is the failure.
    pub auto: bool,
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

/// The reason of a run that has no model: nothing was named and omp has no default of its own to use.
pub const NO_DEFAULT_MODEL: &str = "omp has no default model";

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

/// `omp config get <key> --json`, which prints one setting of `config.yml` (and the project's `.omp`, which an empty working directory leaves out) as a
/// JSON object whose `value` is absent for a setting that is not set. Run in the cleaned environment ([`super::env::omp_config_env`] plus the real
/// agent directory) so no credential of ours reaches it; nothing but this one value is read from the answer, and nothing else of the user's
/// configuration (`mcp.json`, the login) is opened by the generator.
fn config_value(ctx: &Ctx<'_>, key: &str) -> Result<Option<Value>, ModelCliError> {
    let scratch = Scratch::create(ctx.tmp, ctx.cancel, Cli::Omp)?;
    let env = super::env::omp_config_env(ctx.env, ctx.login);
    let args = ["config", "get", key, "--json"];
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
        return Err(failure(Reason::Exit, format!("`omp config get {key}` {}. {}", describe_exit(&result), tail(&result.stderr, 400))));
    }
    let Ok(Value::Object(mut answer)) = serde_json::from_str::<Value>(&result.stdout) else {
        return Err(failure(Reason::Envelope, format!("`omp config get {key} --json` did not print a JSON object: {}", tail(&result.stdout, 200))));
    };
    Ok(answer.remove("value"))
}

/// What the user's own omp would use when no model is named: the `default` role of `modelRoles`.
pub(super) fn default_model(ctx: &Ctx<'_>) -> Result<(String, Option<String>), ModelCliError> {
    let value = config_value(ctx, "modelRoles")?;
    let Some(value) = value.as_ref().and_then(|roles| roles.get("default")).and_then(Value::as_str).filter(|v| !v.trim().is_empty()) else {
        return Err(failure(Reason::NoModel, NO_DEFAULT_MODEL));
    };
    parse_default(value).map_err(|why| failure(Reason::NoModel, format!("omp has no usable default model ({} is not accepted: {why})", tail(value, 60))))
}

/// Whether omp is set to keep its logins at an auth broker (`OMP_AUTH_BROKER_URL`, or `auth.broker.url` in its settings) instead of in `agent.db`.
/// The generator's isolated run has neither, so it can only see what `agent.db` holds.
fn broker_configured(ctx: &Ctx<'_>) -> bool {
    if env_value(ctx.env, "OMP_AUTH_BROKER_URL").is_some_and(|url| !url.is_empty()) {
        return true;
    }
    config_value(ctx, "auth.broker.url").ok().flatten().and_then(|v| v.as_str().map(|url| !url.trim().is_empty())).unwrap_or(false)
}

/// Why `provider` has no usable login: none is stored where omp's run looks (named), or an auth broker holds them where the isolated run cannot
/// see. Never an account's name: only whether the list had any.
fn no_login(ctx: &Ctx<'_>, provider: &str, model: Option<&str>) -> ModelCliError {
    let place = place(ctx.env, ctx.login);
    let error = if broker_configured(ctx) {
        failure(
            Reason::NotSubscription,
            format!(
                "omp has no OAuth login for provider {provider} in {place}, and an auth broker is configured (OMP_AUTH_BROKER_URL or auth.broker.url): omp keeps its logins at the broker, which the isolated run the generator uses cannot see"
            ),
        )
        .with_fix(format!("choose Claude Code in Settings, or turn the broker off (`omp config reset auth.broker.url`) and run `omp login {provider}`"))
    } else {
        failure(Reason::NotSubscription, format!("omp has no OAuth login for provider {provider} in {place} (`omp token {provider} --list` lists no account)"))
    };
    error.tried(Some(provider), model)
}

/// Whether `provider` has an OAuth login: `omp token <provider> --list` printed an account, in the isolated run's own view of the agent directory
/// (so this is what a run will find). Only the count is read.
pub(super) fn has_login(ctx: &Ctx<'_>, provider: &str) -> Result<bool, ModelCliError> {
    let accounts = invoke(ctx, Task::Plain(&["token", provider, "--list"]), TOKEN_TIMEOUT, PREFLIGHT_MAX_BYTES)?;
    Ok(accounts.code == Some(0) && count_accounts(&accounts.stdout) > 0)
}

/// What [`choose_model`] settled on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// `provider/name`.
    pub model: String,
    pub thinking: Option<String>,
    pub from_default: bool,
    pub note: Option<String>,
}

/// The model of a run, and that its provider has an OAuth login. A model named by the caller is checked as it is. With none: the user's default
/// (`modelRoles.default`) when its provider has a login; with `auto`, else the first provider omp lists (in its order) that has one, with its
/// default model ([`catalogue::provider_default`]), and a note says so; without `auto`, or when no provider has a login, the failure of the
/// default (with `auto`, adding that no other provider has a login either).
fn choose_model(ctx: &Ctx<'_>, requested: Option<&str>, auto: bool) -> Result<Chosen, ModelCliError> {
    if let Some(model) = requested {
        if !has_login(ctx, provider_of(model))? {
            return Err(no_login(ctx, provider_of(model), Some(model)));
        }
        return Ok(Chosen { model: model.to_string(), thinking: None, from_default: false, note: None });
    }
    let skipped = match default_model(ctx) {
        Ok((model, level)) => {
            if has_login(ctx, provider_of(&model))? {
                return Ok(Chosen { model, thinking: level, from_default: true, note: None });
            }
            no_login(ctx, provider_of(&model), Some(&model))
        }
        Err(error) if error.reason == Reason::Cancelled => return Err(error),
        Err(error) => error,
    };
    if !auto {
        return Err(skipped);
    }
    let listed = match catalogue::list_models(ctx) {
        Ok(listed) => listed,
        Err(error) if error.reason == Reason::Cancelled => return Err(error),
        Err(_) => return Err(skipped),
    };
    for entry in listed.iter().filter(|entry| skipped.provider.as_deref() != Some(entry.id.as_str())) {
        match has_login(ctx, &entry.id) {
            Ok(true) => {
                let Some(model) = catalogue::provider_default(&entry.models, None) else { continue };
                let note = format!("omp's default model could not be used ({}); {} was used instead.", skipped.detail.trim_end_matches('.'), model.id);
                return Ok(Chosen { model: model.id.clone(), thinking: None, from_default: false, note: Some(note) });
            }
            Err(error) if error.reason == Reason::Cancelled => return Err(error),
            _ => {}
        }
    }
    let names = listed.iter().map(|entry| entry.id.as_str()).collect::<Vec<_>>().join(", ");
    if listed.is_empty() {
        return Err(failure(Reason::NoModel, "omp lists no model at all (`omp models --json` printed none)"));
    }
    if skipped.reason == Reason::NotSubscription {
        let mut error = skipped;
        error.detail = format!("{}; no other provider omp lists has one either (the providers it lists: {names})", error.detail);
        return Err(error);
    }
    Err(failure(Reason::NotSubscription, format!("{}, and none of the providers omp lists ({names}) has an OAuth login in {}", skipped.detail, place(ctx.env, ctx.login))))
}

/// omp is on PATH: its path, or why not.
fn find_omp(env: &[(String, String)]) -> Result<PathBuf, ModelCliError> {
    find_on_path("omp", env_value(env, "PATH")).ok_or_else(|| {
        failure(Reason::NotFound, format!("`omp` is not on PATH ({}; an app started from the Dock or Finder has a shorter PATH than a terminal)", path_note(env)))
    })
}

/// A model the caller named must be `provider/name`.
fn check_shape(model: Option<&str>) -> Result<(), ModelCliError> {
    match model.filter(|m| !is_selector(m)) {
        Some(model) => Err(failure(Reason::NoModel, format!("{} is not a model for omp: write it as provider/name, for example anthropic/claude-sonnet-5-5", tail(model, 60)))),
        None => Ok(()),
    }
}

/// Where omp is found, for the calls that only look: [`plan`] and the catalogue.
pub(super) struct Found {
    pub(super) path: PathBuf,
    pub(super) login: PathBuf,
    natives: Option<PathBuf>,
}

impl Found {
    pub(super) fn find(env: &[(String, String)]) -> Result<Found, ModelCliError> {
        let path = find_omp(env)?;
        let login = login_dir(env)?;
        Ok(Found { natives: natives_dir(env), path, login })
    }

    pub(super) fn ctx<'a>(&'a self, env: &'a [(String, String)], tmp: &'a Path, cancel: &'a Cancel) -> Ctx<'a> {
        Ctx { omp: &self.path, env, login: &self.login, natives: self.natives.as_deref(), cancel, tmp }
    }
}

pub struct PlanOptions<'a> {
    pub model: Option<&'a str>,
    pub auto: bool,
    pub env: &'a [(String, String)],
    pub tmp: &'a Path,
    pub cancel: &'a Cancel,
}

/// What [`preflight`] would run, with no model call and no help or version: omp is on PATH and has a login, and [`choose_model`] settles the model.
/// This is what the Walkthrough card says before a run.
pub fn plan(o: &PlanOptions<'_>) -> Result<Chosen, ModelCliError> {
    let planned = || -> Result<Chosen, ModelCliError> {
        check_shape(o.model)?;
        let found = Found::find(o.env)?;
        choose_model(&found.ctx(o.env, o.tmp, o.cancel), o.model, o.auto)
    };
    planned().map_err(|error| error.tried_selector(o.model))
}

/// Before any prompt with repository data is sent: omp is on PATH, a model is named or the user's default is found, the login is found,
/// omp's help lists the flags that switch things off, the login is a subscription's, and a probe with the run's own flags shows the request
/// declares no tool. Every failure says which provider and model were tried (what it knew when it failed).
pub fn preflight(o: &PreflightOptions<'_>) -> Result<Ready, ModelCliError> {
    let mut who = o.model.map(str::to_string);
    preflight_of(o, &mut who).map_err(|error| error.tried_selector(who.as_deref()))
}

fn preflight_of(o: &PreflightOptions<'_>, who: &mut Option<String>) -> Result<Ready, ModelCliError> {
    let omp = find_omp(o.env)?;
    check_shape(o.model)?;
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
            return Err(failure(Reason::NoToolsFlag, format!("`omp --help` does not list the {flag} option, so the model cannot be run with tools off")));
        }
    }

    let version = quick(&["--version"])?;
    let version_text = version.stdout.lines().next().unwrap_or("").trim().to_string();
    if version.code != Some(0) || version_text.is_empty() || version_text.chars().count() > 100 {
        return Err(failure(Reason::Exit, format!("`omp --version` {}. {}", describe_exit(&version), tail(&version.stderr, 400))));
    }

    let Chosen { model, thinking, from_default, note } = choose_model(&ctx, o.model, o.auto)?;
    *who = Some(model.clone());
    let provider = provider_of(&model);

    let verified = Verified::of(&version_text);
    if !verified.is_cached(o.home) {
        let probe = invoke(&ctx, Task::Prompt { model: &model, thinking: thinking.as_deref(), prompt: PROBE_PROMPT }, PROBE_TIMEOUT, PREFLIGHT_MAX_BYTES)?;
        answer_of(&probe, provider, " on the probe run")?;
        // Only a speed-up: where it cannot be written the probe simply runs again next time.
        let _ = fs::create_dir_all(o.home).and_then(|()| write_json_atomic(&o.home.join(PROBE_CACHE), &verified).map_err(std::io::Error::other));
    }
    let provider = provider.to_string();
    Ok(Ready { path: omp, version: version_text, model, thinking, from_default, note, provider, login })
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
