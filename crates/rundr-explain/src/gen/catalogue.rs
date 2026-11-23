//! What omp and claude offer, for the Settings window's choosers and for `rundr explain models` (the support tool): the providers omp lists
//! with how each can be used ([`ProviderKind`]: an OAuth login, a custom provider of the user's own omp configuration, or not at all), their chat
//! models, the user's own default model, and whether `claude` could be used. Nothing is cached and nothing is stored; every call asks again.
//!
//! - **omp's list** is `omp models --json` (chat models only, which is its default listing), run like `omp config get`: the cleaned environment
//!   ([`super::env::omp_config_env`]), the real agent directory, an empty scratch working directory, `--no-extensions`, nothing written by us.
//! - **Logged in** is `omp token <provider> --list` printing at least one numbered account line, in the isolated run's own view of the agent
//!   directory ([`omp::has_login`]), so it says what a run will find. At most four are asked at once, each for at most ten seconds. The line holds
//!   the account's identity: only whether there is one is read, and nothing of it is kept.
//! - **Custom** is a provider with no OAuth login whose id the user's own `models.yml` defines with models of its own ([`super::custom`]), decided
//!   from that file's provider ids and never from a name. Its credential is the user's arrangement and nothing is asked of it here.
//! - **The provider's default model** ([`provider_default`]) is the user's own omp default when it is on that provider, else the first model omp
//!   lists for it. omp 19.1.0 prints no default or newest flag per model, so there is nothing else to go by; it prints a provider's models
//!   sorted by id.
//! - **claude** is [`super::llm::preflight`]: on PATH, `--tools` listed, logged in with a subscription. No model is called.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::model::{Cli, ToolsOff};

use super::custom;
use super::llm::{Cancel, ModelCliError, PREFLIGHT_MAX_BYTES, PREFLIGHT_TIMEOUT, Reason, RunOptions, Scratch, describe_exit, find_on_path, env_value, preflight as claude_preflight, run, tail};
use super::omp::{self, Ctx, Found, Task};

/// How many `omp token` calls are in flight at once.
const IN_FLIGHT: usize = 4;
/// `omp models` may fetch its catalogue.
const LIST_TIMEOUT: Duration = Duration::from_secs(30);
const LIST_MAX_BYTES: usize = 4 * 1024 * 1024;

/// One chat model of a provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    /// `provider/name`: what `--model` and `settings.json` take.
    pub id: String,
    /// What omp calls it (`Claude Sonnet 5.5`).
    pub name: String,
    /// The user's own default model in omp.
    pub default: bool,
}

/// How a provider omp lists can be used for a walkthrough: through an OAuth login, as a custom provider the user defined in their own omp configuration
/// (whose credential is their own arrangement), or not at all (a built-in provider without an OAuth login: the generator never uses an API key).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    /// `omp token <id> --list` printed an account.
    Oauth,
    /// Defined with its own models in `models.yml` ([`super::custom`]) and has no OAuth login.
    Custom,
    NotLoggedIn,
}

impl ProviderKind {
    /// Whether a run can use the provider.
    pub fn usable(self) -> bool {
        self != ProviderKind::NotLoggedIn
    }

    /// The word the JSON carries: `oauth`, `custom`, `not logged in`.
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderKind::Oauth => "oauth",
            ProviderKind::Custom => "custom",
            ProviderKind::NotLoggedIn => "not logged in",
        }
    }
}

/// A provider omp lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderEntry {
    pub id: String,
    pub kind: ProviderKind,
    /// Why `omp token <id> --list` could not be asked, for a provider that is not custom (so [`ProviderKind::NotLoggedIn`] may be wrong).
    pub problem: Option<String>,
    /// For a custom provider: how the tools of its requests are shown to be off, from the last run that verified it with this configuration file, else
    /// as omp 19.1.0's rule gives it for what the file says ([`custom::reports_tools`]). A run asks omp itself, so this is what it is expected to be.
    pub tools_off: Option<ToolsOff>,
    pub models: Vec<Model>,
}

/// What `rundr explain models` says about how a custom provider's tools are shown to be off.
pub fn tools_words(how: ToolsOff) -> &'static str {
    match how {
        ToolsOff::Reported => "omp reports its tools",
        ToolsOff::Loopback => "checked through a local probe",
    }
}

/// The user's `modelRoles.default`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultModel {
    pub model: String,
    pub thinking: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OmpCatalogue {
    /// `omp --version`, when it answered.
    pub version: Option<String>,
    /// Where the login was looked for, and the profile (none: the default one).
    pub agent_dir: PathBuf,
    pub profile: Option<String>,
    pub default: Option<DefaultModel>,
    /// Why there is no default: omp has none set, or it is not written as `provider/name`.
    pub default_problem: Option<String>,
    /// Why the providers the user's own omp configuration defines could not be told (`models.yml` cannot be read): none is then called custom.
    pub custom_problem: Option<String>,
    /// In the order omp lists them.
    pub providers: Vec<ProviderEntry>,
}

/// The model `provider` starts with when none is chosen: `default` (the user's own omp default, `provider/name`) when it is one of `models`, else
/// the first of them.
pub fn provider_default<'a>(models: &'a [Model], default: Option<&str>) -> Option<&'a Model> {
    default.and_then(|default| models.iter().find(|m| m.id == default)).or_else(|| models.first())
}

impl OmpCatalogue {
    pub fn provider(&self, id: &str) -> Option<&ProviderEntry> {
        self.providers.iter().find(|p| p.id == id)
    }

    /// Whether `selector` (`provider/name`) is a chat model omp lists.
    pub fn model(&self, selector: &str) -> Option<&Model> {
        self.providers.iter().flat_map(|p| &p.models).find(|m| m.id == selector)
    }

    /// [`provider_default`] of `id`, with the user's default taken into account.
    pub fn provider_default(&self, id: &str) -> Option<&Model> {
        let provider = self.provider(id)?;
        provider_default(&provider.models, self.default.as_ref().map(|d| d.model.as_str()))
    }

    /// The model an `Auto` run starts with: the user's default when its provider is usable (logged in, or custom), else the first provider with an OAuth
    /// login (never a custom provider that is not the default), and its default model. The run's own rule ([`omp::plan`]), read off this list.
    pub fn auto_model(&self) -> Option<&Model> {
        let default = self.default.as_ref().and_then(|d| self.model(&d.model)).filter(|m| self.provider(m.id.split('/').next().unwrap_or("")).is_some_and(|p| p.kind.usable()));
        default.or_else(|| self.providers.iter().find(|p| p.kind == ProviderKind::Oauth).and_then(|p| provider_default(&p.models, None)))
    }
}

/// claude: whether it is on PATH and what its preflight said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaudeState {
    pub on_path: bool,
    /// `Ok`: it lists `--tools` and is logged in with a subscription.
    pub ready: Result<(), ModelCliError>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalogue {
    /// `Err`: omp cannot be used at all (not on PATH, no login file, its list did not read).
    pub omp: Result<OmpCatalogue, ModelCliError>,
    pub claude: ClaudeState,
}

pub struct CatalogueOptions<'a> {
    /// The parent environment: `PATH` is searched for both CLIs, omp's login is looked for under `HOME` (see [`omp::login_dir`]).
    pub env: &'a [(String, String)],
    /// Where scratch directories are made (see [`super::GenOpts::tmp`]).
    pub tmp: &'a Path,
    /// The explain data root, where the tools-off probes of custom providers are remembered (what each custom provider is said to need comes from there).
    pub home: &'a Path,
    pub cancel: &'a Cancel,
}

/// A provider id `omp token` can be given: lower-case letters, digits and `-`, never a first `-`.
fn is_provider(id: &str) -> bool {
    !id.contains('/') && omp::is_selector(&format!("{id}/x"))
}

fn chat(item: &Value) -> bool {
    item.get("kind").and_then(Value::as_str).is_none_or(|kind| kind == "chat")
}

/// The providers of `omp models --json`, in its order, with their chat models in its order and nobody logged in yet.
fn parse_models(stdout: &str) -> Result<Vec<ProviderEntry>, ModelCliError> {
    let Ok(Value::Object(answer)) = serde_json::from_str::<Value>(stdout) else {
        return Err(ModelCliError::of(Cli::Omp, Reason::Envelope, format!("`omp models --json` did not print a JSON object: {}", tail(stdout, 200))));
    };
    let Some(Value::Array(items)) = answer.get("models") else {
        return Err(ModelCliError::of(Cli::Omp, Reason::Envelope, "`omp models --json` printed no `models` list"));
    };
    let mut providers: Vec<ProviderEntry> = Vec::new();
    for item in items.iter().filter(|item| chat(item)) {
        let (Some(provider), Some(id)) = (item.get("provider").and_then(Value::as_str), item.get("id").and_then(Value::as_str)) else { continue };
        let selector = format!("{provider}/{id}");
        if !is_provider(provider) || !omp::is_selector(&selector) {
            continue;
        }
        let name = item.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).unwrap_or(id);
        let model = Model { id: selector, name: tail(name, 80), default: false };
        match providers.iter_mut().find(|p| p.id == provider) {
            Some(entry) => entry.models.push(model),
            None => providers.push(ProviderEntry { id: provider.to_string(), kind: ProviderKind::NotLoggedIn, problem: None, tools_off: None, models: vec![model] }),
        }
    }
    Ok(providers)
}

/// `omp models --json`: the providers it lists and their chat models.
pub(super) fn list_models(ctx: &Ctx<'_>) -> Result<Vec<ProviderEntry>, ModelCliError> {
    let scratch = Scratch::create(ctx.tmp, ctx.cancel, Cli::Omp)?;
    let env = super::env::omp_config_env(ctx.env, ctx.login);
    let args = ["models", "--json", "--no-extensions"];
    let result = run(
        ctx.omp,
        &RunOptions { cli: Cli::Omp, args: &args, cwd: &scratch.path, stdin: "", timeout: LIST_TIMEOUT, max_bytes: LIST_MAX_BYTES, env: &env, cancel: ctx.cancel },
    )?;
    if result.code != Some(0) {
        return Err(ModelCliError::of(Cli::Omp, Reason::Exit, format!("`omp models --json` {}. {}", describe_exit(&result), tail(&result.stderr, 400))));
    }
    parse_models(&result.stdout)
}

/// Whether each provider has a login, at most [`IN_FLIGHT`] asked at once, in the order given.
fn logins(ctx: &Ctx<'_>, providers: &[ProviderEntry]) -> Vec<Result<bool, ModelCliError>> {
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<Option<Result<bool, ModelCliError>>>> = Mutex::new((0..providers.len()).map(|_| None).collect());
    thread::scope(|scope| {
        for _ in 0..IN_FLIGHT.min(providers.len()) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some(provider) = providers.get(i) else { return };
                    let answer = omp::has_login(ctx, &provider.id);
                    done.lock().unwrap_or_else(std::sync::PoisonError::into_inner)[i] = Some(answer);
                }
            });
        }
    });
    done.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner).into_iter().map(|answer| answer.unwrap_or(Ok(false))).collect()
}

fn omp_part(o: &CatalogueOptions<'_>) -> Result<OmpCatalogue, ModelCliError> {
    let found = Found::find(o.env)?;
    let ctx = found.ctx(o.env, o.tmp, o.cancel);
    let version = match omp::invoke(&ctx, Task::Plain(&["--version"]), PREFLIGHT_TIMEOUT, PREFLIGHT_MAX_BYTES) {
        Ok(answer) if answer.code == Some(0) => Some(answer.stdout.lines().next().unwrap_or("").trim().to_string()).filter(|v| !v.is_empty() && v.chars().count() <= 100),
        Err(error) if error.reason == Reason::Cancelled => return Err(error),
        _ => None,
    };
    let mut providers = list_models(&ctx)?;
    let (default, default_problem) = match omp::default_model(&ctx) {
        Ok((model, thinking)) => (Some(DefaultModel { model, thinking }), None),
        Err(error) if error.reason == Reason::Cancelled => return Err(error),
        Err(error) => (None, Some(error.detail)),
    };
    if let Some(default) = &default {
        for model in providers.iter_mut().flat_map(|p| p.models.iter_mut()).filter(|m| m.id == default.model) {
            model.default = true;
        }
    }
    let (custom, custom_problem) = match custom::defined_in(&found.login) {
        Ok(ids) => (ids, None),
        Err(why) => (Vec::new(), Some(why)),
    };
    let config = custom::config_file(&found.login).and_then(|path| custom::ConfigFile::read(&path).ok());
    let answers = logins(&ctx, &providers);
    for (provider, answer) in providers.iter_mut().zip(answers) {
        let defined = custom.contains(&provider.id);
        match answer {
            Ok(true) => provider.kind = ProviderKind::Oauth,
            Ok(false) if defined => provider.kind = ProviderKind::Custom,
            Ok(false) => {}
            Err(error) if error.reason == Reason::Cancelled => return Err(error),
            Err(_) if defined => provider.kind = ProviderKind::Custom,
            Err(error) => provider.problem = Some(error.detail),
        }
        if provider.kind == ProviderKind::Custom
            && let Some(config) = &config
        {
            let remembered = version.as_deref().and_then(|version| omp::cached_tools_off(o.home, version, &provider.id, &config.fingerprint()));
            provider.tools_off = Some(remembered.unwrap_or_else(|| {
                if custom::reports_tools(&custom::models_of(&config.text, &provider.id)) { ToolsOff::Reported } else { ToolsOff::Loopback }
            }));
        }
    }
    Ok(OmpCatalogue { version, agent_dir: found.login.clone(), profile: omp::profile_name(o.env), default, default_problem, custom_problem, providers })
}

fn claude_part(o: &CatalogueOptions<'_>) -> ClaudeState {
    let on_path = find_on_path("claude", env_value(o.env, "PATH")).is_some();
    let ready = claude_preflight(o.env, o.tmp, o.cancel).map_err(|error| error.tried(Some("Anthropic"), None));
    ClaudeState { on_path, ready }
}

/// Everything the choosers and `rundr explain models` show. `Err` only for a cancel; a CLI that cannot be used is in its own half of the answer.
pub fn catalogue(o: &CatalogueOptions<'_>) -> Result<Catalogue, ModelCliError> {
    let (omp, claude) = thread::scope(|scope| {
        let claude = scope.spawn(|| claude_part(o));
        let omp = omp_part(o);
        (omp, claude.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    });
    let cancelled = |error: &ModelCliError| error.reason == Reason::Cancelled;
    match (&omp, &claude.ready) {
        (Err(error), _) | (_, Err(error)) if cancelled(error) => Err(ModelCliError::cancelled()),
        _ => Ok(Catalogue { omp, claude }),
    }
}

fn failure_json(error: &ModelCliError) -> Value {
    json!({ "reason": error.reason.as_str(), "message": error.explain() })
}

impl Catalogue {
    /// The `--json` of `rundr explain models`.
    pub fn to_json(&self) -> Value {
        let omp = match &self.omp {
            Err(error) => json!({ "available": false, "error": failure_json(error) }),
            Ok(omp) => json!({
                "available": true,
                "version": omp.version,
                "agentDir": omp.agent_dir.display().to_string(),
                "profile": omp.profile,
                "default": omp.default.as_ref().map(|d| json!({ "model": d.model, "thinking": d.thinking })),
                "defaultProblem": omp.default_problem,
                "customProblem": omp.custom_problem,
                "providers": omp.providers.iter().map(|p| json!({
                    "id": p.id,
                    "kind": p.kind.as_str(),
                    "toolsOff": p.tools_off.map(ToolsOff::as_str),
                    "problem": p.problem,
                    "models": p.models.iter().map(|m| json!({ "id": m.id, "name": m.name, "default": m.default })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            }),
        };
        let claude = json!({
            "onPath": self.claude.on_path,
            "ready": self.claude.ready.is_ok(),
            "error": self.claude.ready.as_ref().err().map(failure_json),
        });
        json!({ "omp": omp, "claude": claude })
    }

    /// The plain text of `rundr explain models`. `home` is shown as `~`.
    pub fn to_text(&self, home: Option<&Path>) -> String {
        let shown = |path: &Path| match home.and_then(|home| path.strip_prefix(home).ok()) {
            Some(rest) => format!("~/{}", rest.display()),
            None => path.display().to_string(),
        };
        let mut out = String::new();
        match &self.omp {
            Err(error) => out.push_str(&format!("omp: cannot be used\n  {}\n", error.explain())),
            Ok(omp) => {
                out.push_str(&format!("omp: {}\n", omp.version.as_deref().unwrap_or("version unknown")));
                match &omp.profile {
                    Some(profile) => out.push_str(&format!("  agent directory: {} (profile {profile})\n", shown(&omp.agent_dir))),
                    None => out.push_str(&format!("  agent directory: {} (the default profile)\n", shown(&omp.agent_dir))),
                }
                match (&omp.default, &omp.default_problem) {
                    (Some(d), _) => match &d.thinking {
                        Some(level) => out.push_str(&format!("  your default model: {} ({level} thinking)\n", d.model)),
                        None => out.push_str(&format!("  your default model: {}\n", d.model)),
                    },
                    (None, Some(problem)) => out.push_str(&format!("  your default model: none ({problem})\n")),
                    (None, None) => out.push_str("  your default model: none\n"),
                }
                if let Some(problem) = &omp.custom_problem {
                    out.push_str(&format!("  custom providers: could not be told ({problem})\n"));
                }
                if omp.providers.is_empty() {
                    out.push_str("  providers: none listed\n");
                }
                for provider in &omp.providers {
                    let state = match (&provider.problem, provider.kind) {
                        (_, ProviderKind::Custom) => match provider.tools_off {
                            Some(how) => format!("custom provider from your omp configuration; {}", tools_words(how)),
                            None => "custom provider from your omp configuration".to_string(),
                        },
                        (Some(problem), _) => format!("login could not be checked ({problem})"),
                        (None, ProviderKind::Oauth) => "logged in".to_string(),
                        (None, ProviderKind::NotLoggedIn) => "not logged in".to_string(),
                    };
                    out.push_str(&format!("  provider {}: {state}\n", provider.id));
                    for model in &provider.models {
                        let mark = if model.default { "  <- your default" } else { "" };
                        out.push_str(&format!("    {}  ({}){mark}\n", model.id, model.name));
                    }
                }
            }
        }
        match &self.claude.ready {
            Ok(()) => out.push_str("claude: on PATH, logged in with a subscription, ready\n"),
            Err(error) if !self.claude.on_path => out.push_str(&format!("claude: not on PATH\n  {}\n", error.explain())),
            Err(error) => out.push_str(&format!("claude: on PATH, cannot be used\n  {}\n", error.explain())),
        }
        out
    }
}
