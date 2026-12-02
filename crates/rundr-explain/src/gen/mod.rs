//! One generator run: diff, prompt, model call, checks, at most one retry, then a write or none. Port of
//! `tools/explain-mr/src/core/gen/generate.ts` with the rules of ARCHITECTURE.md sections 4 and 11.
//!
//! What can reach the disk, and when (there are two writes, both in [`generate`]):
//! - a checked walkthrough: only after [`llm::call_model`] returned (a clean exit 0 with a non-error envelope) and
//!   [`validate::validate`] passed; over an existing file only with `force`;
//! - the fallback summary: only after two such clean answers both failed the checks (one when the change has no
//!   hunk to quote), and only where no file exists; with a file present the run ends as
//!   [`Status::KeptExisting`], `force` or not. Both end the CLI with exit 4 ([`Outcome::is_invalid_output`]).
//!
//! A model CLI failure of any kind returns out of `preflight` or `call_model` before either write.
//!
//! - [`env`]: the child environment. [`llm`]: the model call. [`prompt`]: the prompt. [`validate`]: the checks.
//! - [`fallback`]: the summary written when the checks fail twice.

pub mod env;
pub mod catalogue;
pub mod custom;
pub mod fallback;
pub mod llm;
pub mod loopback;
pub mod omp;
pub mod prompt;
pub mod rest;
pub mod rich;
pub mod validate;

use std::error::Error;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use crate::diff;
use crate::instructions::Instructions;
use crate::kinds::{self, KindRule};
use crate::model::{Cli, ResolvedChange, ToolsOff, Version, Walkthrough, WalkthroughKind, WalkthroughMeta};
use crate::paths::{self, data_home, resolve_path};
use crate::store::{StoreError, WALKTHROUGH_FILE, now_iso, present, write_json_atomic, write_json_new};

use self::fallback::{SummaryMeta, build_summary};
use self::llm::{CallOptions, Cancel, ModelCliError, Reason, call_model, preflight};
use self::prompt::{BuiltPrompt, PromptOptions, build_prompt, build_retry_prompt, random_token};
use self::validate::{Partial, extract_json, validate};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Resolve,
    Diff,
    /// The model CLI was chosen in a way the person should be told of (a fallback, a model setting that went unused); `detail` says how.
    Select,
    Call,
    Validate,
    Retry,
    Write,
}

/// One progress event; the CLI prints each as a JSON line on stderr.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub phase: Phase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// 1 or 2, on `call`, `validate` and `retry`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt: Option<u32>,
}

impl Progress {
    pub fn phase(phase: Phase) -> Self {
        Progress { phase, detail: None, attempt: None }
    }

    fn attempt(phase: Phase, attempt: u32) -> Self {
        Progress { phase, detail: None, attempt: Some(attempt) }
    }
}

pub struct GenOpts {
    pub change: ResolvedChange,
    /// Target file; default `<sessions root>/<repoKey>/<base12>..<head12>/walkthrough.json`.
    pub out: Option<PathBuf>,
    /// Allows a checked walkthrough to replace an existing file. Never allows anything else to.
    pub force: bool,
    /// An optional model. With an explicit CLI it must be that CLI's kind: omp's is `provider/name`, claude's has no `/`. With
    /// [`CliChoice::Auto`] a name with a `/` is omp's and one without is claude's, and the other CLI is not given it. `None` is omp's own
    /// default model (read with `omp config get`) and claude's.
    pub model: Option<String>,
    /// Which CLI runs the model. See [`CliChoice`].
    pub cli: CliChoice,
    /// Per attempt.
    pub timeout: Duration,
    pub cancel: Cancel,
    /// The parent environment: where `claude` and `omp` are looked up and what their own is built from.
    pub env: Vec<(String, String)>,
    /// The explain data root (see [`paths::data_home`]) the default target lives under.
    pub home: PathBuf,
    /// The directory every scratch directory of the run is made in (`explain-mr-*`, mode 0700, always removed): this process's temp directory.
    pub tmp: PathBuf,
    /// The `explain_env` setting: names of extra environment variables passed to omp when the model is a custom provider's (see [`env::omp_custom_env`]).
    pub explain_env: Vec<String>,
    /// The person's own instructions for this run (see [`crate::instructions`]): put in the prompt before the fixed rules, and recorded in the
    /// walkthrough as `meta.instructions` (where they came from and the SHA-256 of the text, never the text). The caller chooses which apply.
    pub instructions: Option<Instructions>,
    /// The person's own rules for what kind a file is (`settings.json`'s `change_kinds`), which put a kind in the prompt's table of changed files before the
    /// built-in rules do (see [`crate::kinds`]).
    pub kind_rules: Vec<KindRule>,
    /// The prompt offers the model one generated `ui` block a step (see [`rich`]): the setting "Rich blocks in walkthroughs", off by default. The checks drop
    /// an invalid block whatever this says.
    pub rich_blocks: bool,
}

impl GenOpts {
    /// Defaults for `change`: no force, 300 s per attempt, this process's environment and data home.
    pub fn new(change: ResolvedChange) -> Self {
        GenOpts {
            change,
            out: None,
            force: false,
            model: None,
            cli: CliChoice::Auto,
            timeout: DEFAULT_TIMEOUT,
            cancel: Cancel::new(),
            env: std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect(),
            home: data_home(),
            tmp: std::env::temp_dir(),
            explain_env: Vec::new(),
            instructions: None,
            kind_rules: Vec::new(),
            rich_blocks: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Walkthrough,
    Summary,
    KeptExisting,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Outcome {
    pub status: Status,
    /// The file written (or kept).
    pub path: String,
    /// Model calls made.
    pub attempts: u32,
    /// The failed checks of the last answer; empty for `walkthrough`.
    pub reasons: Vec<String>,
    /// The CLI that ran the model.
    pub cli: Cli,
    /// The model that answered last, as the CLI reported it (`provider/name` for omp); `None` when it named none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// How it was shown that omp sent no tools (`reported`, or `loopback` where omp does not report them for the provider); `None` for claude.
    #[serde(skip_serializing_if = "Option::is_none", rename = "toolsOff")]
    pub tools_off: Option<ToolsOff>,
    /// What the person should know about the choice of CLI and model: omp could not be used and why, or a model setting that did not reach the CLI.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl Outcome {
    /// True when the model's answer failed the checks on both attempts (the CLI exits 4). A change with no hunk to
    /// quote gets one attempt, can never pass, and ends in its summary without being a failure; `generate` makes
    /// two attempts in every other case, so a single attempt that is not a walkthrough means exactly that.
    pub fn is_invalid_output(&self) -> bool {
        self.status != Status::Walkthrough && self.attempts > 1
    }
}

#[derive(Debug)]
pub enum GenError {
    /// A walkthrough file is already there and `force` was not given. The CLI exits 3 on it. `carried_from` is the short head of the range it was
    /// written for when the file is a stale walkthrough carried into this session ([`crate::lineage`]): replacing it is a rewrite.
    Existing { path: PathBuf, carried_from: Option<String> },
    /// The model CLI failed in any way (a cancel included). The CLI exits 2.
    Model(ModelCliError),
    /// The diff could not be read, the prompt could not be fenced, or the file could not be written.
    Other(String),
}

impl fmt::Display for GenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GenError::Existing { path, carried_from: None } => {
                write!(f, "A walkthrough already exists at {}. Pass --force to replace it.", path.display())
            }
            GenError::Existing { path, carried_from: Some(head) } => write!(
                f,
                "The walkthrough at {} is a stale one carried over from an earlier range (written for {head}): it was not written for this change. Pass --force to rewrite it.",
                path.display()
            ),
            GenError::Model(err) => err.fmt(f),
            GenError::Other(message) => f.write_str(message),
        }
    }
}

impl Error for GenError {}

impl From<ModelCliError> for GenError {
    fn from(err: ModelCliError) -> Self {
        GenError::Model(err)
    }
}

/// The model's answer as a [`validate::Checked`], or why not.
fn check(answer: &str, diff: &crate::model::DiffIndex, built: &BuiltPrompt) -> Result<validate::Checked, validate::Rejected> {
    match extract_json(answer) {
        None => Err(validate::Rejected {
            reasons: vec!["no JSON object was found in the answer".to_string()],
            partial: Partial::default(),
        }),
        Some(parsed) => validate(&parsed, diff, &built.included_refs),
    }
}

/// Which CLI runs the model (`--cli=auto|claude|omp`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CliChoice {
    /// omp when it is on PATH and passes its preflight (its flags, the tools-off probe, a usable provider, a model: the one named, else the user's
    /// own default if its provider is usable (an OAuth login, or a custom provider of the user's own omp configuration), else the first provider
    /// that has an OAuth login, with its first model), else `claude` when it is on PATH and passes its own. What the skipped candidates said is
    /// shown only if none works.
    #[default]
    Auto,
    Claude,
    Omp,
}

impl CliChoice {
    pub fn parse(text: &str) -> Option<CliChoice> {
        match text {
            "auto" => Some(CliChoice::Auto),
            "claude" => Some(CliChoice::Claude),
            "omp" => Some(CliChoice::Omp),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            CliChoice::Auto => "auto",
            CliChoice::Claude => "claude",
            CliChoice::Omp => "omp",
        }
    }
}

/// The CLI a run uses, once its preflight has passed.
enum Provider {
    Claude { model: Option<String> },
    Omp(omp::Ready),
}

impl Provider {
    fn cli(&self) -> Cli {
        match self {
            Provider::Claude { .. } => Cli::Claude,
            Provider::Omp(_) => Cli::Omp,
        }
    }

    /// How it was shown that this CLI's request carries no tools: only omp's is verified ([`omp::Ready::tools_off`]).
    fn tools_off(&self) -> Option<ToolsOff> {
        match self {
            Provider::Claude { .. } => None,
            Provider::Omp(ready) => Some(ready.tools_off),
        }
    }

    /// What the progress event of a model call says: `claude (model)` (`claude (default model)` where none was named) or `omp (provider/name)`
    /// (with `, <level> thinking` where the default model carried one).
    fn describe(&self) -> String {
        match self {
            Provider::Claude { model: None } => "claude (default model)".to_string(),
            Provider::Claude { model: Some(model) } => format!("claude ({model})"),
            Provider::Omp(ready) => match &ready.thinking {
                Some(level) => format!("omp ({}, {level} thinking)", ready.model),
                None => format!("omp ({})", ready.model),
            },
        }
    }

    /// A failure of this CLI's model call, saying which provider and model it was.
    fn named(&self, error: ModelCliError) -> ModelCliError {
        match self {
            Provider::Claude { model } => error.tried(Some(CLAUDE_PROVIDER), model.as_deref()),
            Provider::Omp(ready) => error.tried_selector(Some(&ready.model)),
        }
    }
}

/// Whether a model setting is omp's: `provider/name` has a `/`, a Claude name (`sonnet`, `claude-opus-4-5`) has none.
pub fn is_omp_model(model: &str) -> bool {
    model.contains('/')
}

/// Whether `model` can go to the CLI `choice` names. With `Auto` every model fits (each CLI is given only the one of its shape, see
/// [`select`]); an explicit CLI never gets a model of the other shape, which would be a setting silently ignored or misread.
pub fn model_fits(choice: CliChoice, model: Option<&str>) -> Result<(), ModelCliError> {
    match (choice, model) {
        (CliChoice::Omp, Some(model)) if !is_omp_model(model) => Err(ModelCliError::of(
            Cli::Omp,
            Reason::NoModel,
            format!("{} is a Claude model name, not a model for omp. Write omp's as provider/name, or leave the model empty for omp's own default.", llm::tail(model, 60)),
        )),
        (CliChoice::Claude, Some(model)) if is_omp_model(model) => Err(ModelCliError::new(
            Reason::NoModel,
            format!("{} is a model for omp (provider/name), not a Claude model name. Use a name such as sonnet, or leave the model empty for Claude's own default.", llm::tail(model, 60)),
        )),
        _ => Ok(()),
    }
}

/// The one error of an `Auto` run where neither CLI could be used: it says who was tried and why for each, omp first, and one fix sentence that
/// joins both. It carries the more telling reason: omp's, unless it is simply not installed (or has no model) and claude has a reason of its own.
fn neither(omp: ModelCliError, claude: ModelCliError) -> ModelCliError {
    let reason = if !matches!(omp.reason, Reason::NotFound | Reason::NoModel) {
        omp.reason
    } else if claude.reason != Reason::NotFound {
        claude.reason
    } else {
        omp.reason
    };
    let fix = ModelCliError::joined_fix([omp.fix_fragment(), claude.fix_fragment()]);
    let error = ModelCliError::of(Cli::None, reason, format!("Neither omp nor claude can be used.\n{}\n{}", omp.said(), claude.said()));
    match fix {
        Some(fix) => error.with_fix(fix),
        None => error,
    }
}

/// What one CLI's step of a selection came to, and what to say about it.
struct Picked<T> {
    value: T,
    /// omp's `provider/name`.
    model: String,
    note: Option<String>,
}

/// Picks the CLI, whatever `T` is made of (a preflight that passed for a run; the model it would use for the card): the choice, the model
/// setting and `Auto`'s order are this one function's, so the card says what the run does.
///
/// A model with a `/` is omp's, one without is claude's ([`is_omp_model`]). An explicit CLI refuses a model of the other shape and fails with its
/// own failure. `Auto` tries omp (with the model if it is omp's; else its own default, or, when that cannot be used because its provider is neither
/// logged in with OAuth nor a custom provider, the first provider that has an OAuth login: see [`omp::preflight`]), then claude (the model if it is claude's, else its default). Notes say whenever
/// the setting did not reach the CLI that ran, a model other than the default was used, or omp could not be used. When nothing works the one error
/// says who was tried and why, for both.
fn pick<T>(
    choice: CliChoice,
    model: Option<&str>,
    omp: impl FnOnce(Option<&str>, bool) -> Result<Picked<T>, ModelCliError>,
    claude: impl FnOnce(Option<&str>) -> Result<T, ModelCliError>,
) -> Result<(T, Vec<String>), ModelCliError> {
    model_fits(choice, model)?;
    match choice {
        CliChoice::Claude => claude(model).map(|value| (value, Vec::new())),
        CliChoice::Omp => omp(model, false).map(|picked| (picked.value, picked.note.into_iter().collect())),
        CliChoice::Auto => {
            let (for_omp, for_claude) = (model.filter(|m| is_omp_model(m)), model.filter(|m| !is_omp_model(m)));
            let first = match omp(for_omp, true) {
                Ok(picked) => {
                    let mut notes: Vec<String> = picked.note.into_iter().collect();
                    if let Some(setting) = for_claude {
                        notes.push(format!("omp used its default model ({}); the model setting {} applies to claude.", picked.model, llm::tail(setting, 60)));
                    }
                    return Ok((picked.value, notes));
                }
                Err(err) if err.reason == Reason::Cancelled => return Err(err),
                Err(err) => err,
            };
            match claude(for_claude) {
                Ok(value) => {
                    // An omp that is not installed is no news; one that is there and could not be used is.
                    let mut notes = Vec::new();
                    if first.reason != Reason::NotFound {
                        notes.push(format!("omp could not be used, so claude was used instead: {}", first.said()));
                    }
                    if for_omp.is_some() {
                        notes.push("claude used its default model; the model setting applies to omp.".to_string());
                    }
                    Ok((value, notes))
                }
                Err(second) if second.reason != Reason::Cancelled => Err(neither(first, second)),
                Err(cancelled) => Err(cancelled),
            }
        }
    }
}

/// What [`select`] chose, and what it says to the person about it: a setting that went to the other CLI, a fallback and why.
struct Selected {
    provider: Provider,
    notes: Vec<String>,
}

/// What claude's models are made by: it is the provider of every model `claude` runs.
const CLAUDE_PROVIDER: &str = "Anthropic";

/// Runs the preflight of the chosen CLI (of each in turn for `Auto`, see [`pick`]; a cancel is never tried against the other).
fn select(
    choice: CliChoice,
    model: Option<&str>,
    env: &[(String, String)],
    explain_env: &[String],
    home: &Path,
    tmp: &Path,
    cancel: &Cancel,
) -> Result<Selected, ModelCliError> {
    let omp = |model: Option<&str>, auto: bool| {
        omp::preflight(&omp::PreflightOptions { model, auto, env, explain_env, home, tmp, cancel }).map(|ready| {
            let (model, note) = (ready.model.clone(), ready.note.clone());
            Picked { value: Provider::Omp(ready), model, note }
        })
    };
    let claude = |model: Option<&str>| {
        preflight(env, tmp, cancel).map(|()| Provider::Claude { model: model.map(str::to_string) }).map_err(|err| err.tried(Some(CLAUDE_PROVIDER), model))
    };
    pick(choice, model, omp, claude).map(|(provider, notes)| Selected { provider, notes })
}

/// What a run will use, from the same choice the run makes ([`pick`]) but without calling a model: the Walkthrough card says it before a run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub cli: Cli,
    /// omp's `provider/name`, or claude's alias; `None` for claude's own default.
    pub model: Option<String>,
    /// The `--thinking` level of omp's default model, when that is the model.
    pub thinking: Option<String>,
    /// Whether `Auto` chose.
    pub auto: bool,
    pub notes: Vec<String>,
}

impl Plan {
    /// `omp · anthropic/claude-sonnet-5-5`, `Auto: omp · anthropic/claude-opus-5-5 (medium thinking)`, `claude · Anthropic · its default model`.
    pub fn label(&self) -> String {
        let who = llm::label(self.cli, self.model.as_deref());
        let who = match &self.thinking {
            Some(level) => format!("{who} ({level} thinking)"),
            None => who,
        };
        if self.auto { format!("Auto: {who}") } else { who }
    }
}

pub struct PlanOptions<'a> {
    pub cli: CliChoice,
    pub model: Option<&'a str>,
    pub env: &'a [(String, String)],
    pub tmp: &'a Path,
    pub cancel: &'a Cancel,
}

/// What a run with these settings would use: omp's step is [`omp::plan`] (on PATH, a login, the model: no help, version or probe run), claude's is
/// its whole preflight (no model is called by it either). The error is the run's own: who was tried, why not, and what to do.
pub fn plan(o: &PlanOptions<'_>) -> Result<Plan, ModelCliError> {
    let omp = |model: Option<&str>, auto: bool| {
        omp::plan(&omp::PlanOptions { model, auto, env: o.env, tmp: o.tmp, cancel: o.cancel }).map(|chosen| {
            let (model, note) = (chosen.model.clone(), chosen.note.clone());
            Picked { value: (Cli::Omp, Some(chosen.model), chosen.thinking), model, note }
        })
    };
    let claude = |model: Option<&str>| {
        preflight(o.env, o.tmp, o.cancel).map(|()| (Cli::Claude, model.map(str::to_string), None)).map_err(|err| err.tried(Some(CLAUDE_PROVIDER), model))
    };
    let ((cli, model, thinking), notes) = pick(o.cli, o.model, omp, claude)?;
    Ok(Plan { cli, model, thinking, auto: o.cli == CliChoice::Auto, notes })
}

/// Where a run's scratch directories go for a parent environment `env`: its `TMPDIR` when that is an absolute path, else this process's temp
/// directory ([`GenOpts::tmp`]'s default).
pub fn tmp_in(env: &[(String, String)]) -> PathBuf {
    env.iter().find(|(k, _)| k == "TMPDIR").map(|(_, v)| PathBuf::from(v)).filter(|p| p.is_absolute()).unwrap_or_else(std::env::temp_dir)
}

/// `None` for an empty list, so a clean run writes no key.
fn non_empty(list: Vec<String>) -> Option<Vec<String>> {
    if list.is_empty() { None } else { Some(list) }
}

fn plural(n: usize, word: &str) -> String {
    format!("{n} failed {word}{}", if n == 1 { "" } else { "s" })
}

/// [`GenError::Existing`] for a file at `path`: naming the range it was written for when it is a carried, stale walkthrough.
fn existing(path: PathBuf) -> GenError {
    let carried_from = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|v| v.pointer("/meta/staleFrom/head")?.as_str().map(|head| head.chars().take(7).collect()));
    GenError::Existing { path, carried_from }
}

/// Returns [`GenError::Existing`] before anything is spawned when the target exists and `force` is false, and
/// [`GenError::Model`] for every failure of the model CLI (cancel included).
pub fn generate(opts: GenOpts, on: &dyn Fn(Progress)) -> Result<Outcome, GenError> {
    let GenOpts { change, out, force, model, cli, timeout, cancel, env, home, tmp, explain_env, instructions, kind_rules, rich_blocks } = opts;
    let path = match out {
        Some(out) => resolve_path(&std::env::current_dir().unwrap_or_default(), &out),
        None => paths::session_dir_in(&home, &change)
            .map_err(|err| GenError::Other(err.to_string()))?
            .join(WALKTHROUGH_FILE),
    };
    let stop_if_cancelled = || -> Result<(), GenError> {
        if cancel.is_cancelled() { Err(ModelCliError::cancelled().into()) } else { Ok(()) }
    };

    if present(&path) && !force {
        return Err(existing(path));
    }
    stop_if_cancelled()?;

    on(Progress::phase(Phase::Diff));
    let (_, diff) = diff::load(std::path::Path::new(&change.repo_root), &change.base, &change.head)
        .map_err(|err| GenError::Other(err.message))?;
    stop_if_cancelled()?;
    let mut next_token = random_token;
    let paths: Vec<&str> = diff.files.iter().map(|f| f.path.as_str()).collect();
    let prompt_options = PromptOptions {
        instructions: instructions.as_ref().map(|i| i.text.clone()),
        kind_rules,
        rich_blocks,
        generated: kinds::generated_by_attrs(std::path::Path::new(&change.repo_root), &paths),
        ..PromptOptions::default()
    };
    let first = build_prompt(&change, &diff, &prompt_options, &mut next_token)
        .map_err(|err| GenError::Other(err.to_string()))?;
    let Selected { provider, notes } = select(cli, model.as_deref(), &env, &explain_env, &home, &tmp, &cancel)?;
    if !notes.is_empty() {
        on(Progress { phase: Phase::Select, detail: Some(notes.join(" ")), attempt: None });
    }

    // With no hunk to quote no answer can pass, so the one answer is asked for its summary only.
    let max_attempts: u32 = if first.included_refs.is_empty() { 1 } else { 2 };
    let mut prompt = first.prompt.clone();
    let mut attempts = 0;
    let mut reasons: Vec<String> = Vec::new();
    let mut partial = Partial::default();
    let mut answer_model: Option<String> = None;

    while attempts < max_attempts {
        attempts += 1;
        on(Progress { phase: Phase::Call, detail: Some(provider.describe()), attempt: Some(attempts) });
        let answer = match &provider {
            Provider::Claude { model } => call_model(&CallOptions { prompt: &prompt, model: model.as_deref(), timeout, env: &env, cancel: &cancel, tmp: &tmp }),
            Provider::Omp(ready) => omp::call_model(ready, &omp::CallOptions { prompt: &prompt, timeout, env: &env, cancel: &cancel, tmp: &tmp }),
        }
        .map_err(|error| provider.named(error))?;
        answer_model = answer.model.clone();

        on(Progress::attempt(Phase::Validate, attempts));
        match check(&answer.text, &diff, &first) {
            Ok(mut checked) => {
                let placed_before = checked.rest.len();
                checked.rest = rest::complete(checked.rest, &checked.steps, &diff, &first.included_refs);
                let mut appended: Vec<String> = checked.rest[placed_before..].iter().flat_map(|g| g.files.iter().cloned()).collect();
                appended.sort_by_key(|p| diff.files.iter().position(|f| f.path == *p));
                let walkthrough = Walkthrough {
                    version: Version,
                    kind: WalkthroughKind::Walkthrough,
                    title: checked.title,
                    summary: checked.summary,
                    nodes: checked.nodes,
                    edges: checked.edges,
                    steps: checked.steps,
                    rest: checked.rest,
                    meta: WalkthroughMeta {
                        generated_at: now_iso(),
                        cli: provider.cli(),
                        model: answer_model.clone(),
                        attempts,
                        base: change.base.clone(),
                        head: change.head.clone(),
                        tools_off: provider.tools_off(),
                        fallback_reasons: None,
                        omitted_hunks: non_empty(first.omitted.clone()),
                        cut_hunks: non_empty(first.cut.clone()),
                        appended_files: non_empty(appended),
                        stale_from: None,
                        instructions: instructions.as_ref().map(Instructions::meta),
                    },
                };
                stop_if_cancelled()?;
                // Checked again right before the write: a file may have appeared while the model ran.
                if present(&path) && !force {
                    return Err(existing(path));
                }
                on(Progress { phase: Phase::Write, detail: Some(path.display().to_string()), attempt: None });
                // Without `force` the write is published only where nothing is, in one step, so a file that appears between the
                // check above and here is not replaced either; with `force` the replace is atomic.
                let written = if force { write_json_atomic(&path, &walkthrough) } else { write_json_new(&path, &walkthrough) };
                match written {
                    Ok(()) => {}
                    Err(StoreError::Io(err)) if !force && err.kind() == io::ErrorKind::AlreadyExists => return Err(existing(path)),
                    Err(err) => return Err(GenError::Other(err.to_string())),
                }
                return Ok(Outcome {
                    status: Status::Walkthrough,
                    path: path.display().to_string(),
                    attempts,
                    reasons: Vec::new(),
                    cli: provider.cli(),
                    model: answer_model,
                    tools_off: provider.tools_off(),
                    notes,
                });
            }
            Err(rejected) => {
                reasons = rejected.reasons;
                partial.merge(rejected.partial);
                if attempts < max_attempts {
                    on(Progress {
                        phase: Phase::Retry,
                        detail: Some(plural(reasons.len(), "check")),
                        attempt: Some(attempts + 1),
                    });
                    prompt = build_retry_prompt(&first, &answer.text, &reasons, &mut next_token)
                        .map_err(|err| GenError::Other(err.to_string()))?;
                }
            }
        }
    }

    // Every answer came back cleanly and failed the checks. Invalid output replaces nothing.
    stop_if_cancelled()?;
    let kept = || {
        Ok(Outcome {
            status: Status::KeptExisting,
            path: path.display().to_string(),
            attempts,
            reasons: reasons.clone(),
            cli: provider.cli(),
            model: answer_model.clone(),
            tools_off: provider.tools_off(),
            notes: notes.clone(),
        })
    };
    if present(&path) {
        return kept();
    }
    on(Progress { phase: Phase::Write, detail: Some(path.display().to_string()), attempt: None });
    let mut summary = build_summary(
        &change,
        &diff,
        &partial,
        &reasons,
        SummaryMeta { cli: provider.cli(), model: answer_model.clone(), tools_off: provider.tools_off(), attempts, generated_at: now_iso(), instructions: instructions.as_ref().map(Instructions::meta) },
    );
    summary.meta.omitted_hunks = non_empty(first.omitted.clone());
    summary.meta.cut_hunks = non_empty(first.cut.clone());
    // Published only where nothing is: a file that appeared since the check above is kept, as the check would have kept it.
    match write_json_new(&path, &summary) {
        Ok(()) => Ok(Outcome { status: Status::Summary, path: path.display().to_string(), attempts, reasons, cli: provider.cli(), model: answer_model, tools_off: provider.tools_off(), notes }),
        Err(StoreError::Io(err)) if err.kind() == io::ErrorKind::AlreadyExists => kept(),
        Err(err) => Err(GenError::Other(err.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every way the two failures of an `Auto` run can combine says who was tried and why, then one sentence of fix, and ends with a full stop.
    #[test]
    fn the_combined_auto_error_always_ends_with_its_full_stop() {
        let own = "Check the credential helper of provider bol in your omp configuration; if it needs an environment variable, add its name to explain_env in Settings.";
        let omp_errors = [
            ModelCliError::of(Cli::Omp, Reason::Exit, "omp exited with code 1").with_fix(own),
            ModelCliError::of(Cli::Omp, Reason::ToolsNotOff, "omp still offers tools: bash").with_fix("Update omp (`omp update`), or choose another model."),
            ModelCliError::of(Cli::Omp, Reason::ProbeUnavailable, "no port").with_fix("Fix what is named above."),
            ModelCliError::of(Cli::Omp, Reason::NotSubscription, "no login"),
            ModelCliError::of(Cli::Omp, Reason::NotFound, "`omp` is not on PATH"),
            ModelCliError::of(Cli::Omp, Reason::NoModel, "omp has no default model"),
        ];
        let claude_errors = [
            ModelCliError::new(Reason::NotFound, "`claude` is not on PATH"),
            ModelCliError::new(Reason::NotSubscription, "claude is logged in through api_key"),
            ModelCliError::new(Reason::Exit, "`claude --help` exited with code 99"),
            ModelCliError::new(Reason::Exit, "x").with_fix("Run it by hand."),
        ];
        for omp in &omp_errors {
            for claude in &claude_errors {
                let text = neither(omp.clone(), claude.clone()).explain();
                assert!(text.ends_with('.'), "{:?} + {:?}: {text}", omp.reason, claude.reason);
                assert!(!text.contains(".;"), "{:?} + {:?}: a full stop inside the sentence: {text}", omp.reason, claude.reason);
            }
        }
    }
}
