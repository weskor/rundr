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
pub mod fallback;
pub mod llm;
pub mod prompt;
pub mod validate;

use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;

use crate::diff;
use crate::model::{Cli, ResolvedChange, Version, Walkthrough, WalkthroughKind, WalkthroughMeta};
use crate::paths::{self, data_home, resolve_path};
use crate::store::{StoreError, WALKTHROUGH_FILE, now_iso, present, write_json_atomic, write_json_new};

use self::fallback::{SummaryMeta, build_summary};
use self::llm::{CallOptions, Cancel, ModelCliError, call_model, preflight};
use self::prompt::{BuiltPrompt, PromptOptions, build_prompt, build_retry_prompt, random_token};
use self::validate::{Partial, extract_json, validate};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Resolve,
    Diff,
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
    pub model: Option<String>,
    /// Per attempt.
    pub timeout: Duration,
    pub cancel: Cancel,
    /// The parent environment: where `claude` is looked up and what its own is built from.
    pub env: Vec<(String, String)>,
    /// The explain data root (see [`paths::data_home`]) the default target lives under.
    pub home: PathBuf,
}

impl GenOpts {
    /// Defaults for `change`: no force, 300 s per attempt, this process's environment and data home.
    pub fn new(change: ResolvedChange) -> Self {
        GenOpts {
            change,
            out: None,
            force: false,
            model: None,
            timeout: DEFAULT_TIMEOUT,
            cancel: Cancel::new(),
            env: std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect(),
            home: data_home(),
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
    /// A walkthrough file is already there and `force` was not given. The CLI exits 3 on it.
    Existing { path: PathBuf },
    /// The model CLI failed in any way (a cancel included). The CLI exits 2.
    Model(ModelCliError),
    /// The diff could not be read, the prompt could not be fenced, or the file could not be written.
    Other(String),
}

impl fmt::Display for GenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GenError::Existing { path } => {
                write!(f, "A walkthrough already exists at {}. Pass --force to replace it.", path.display())
            }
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

fn plural(n: usize, word: &str) -> String {
    format!("{n} failed {word}{}", if n == 1 { "" } else { "s" })
}

/// Returns [`GenError::Existing`] before anything is spawned when the target exists and `force` is false, and
/// [`GenError::Model`] for every failure of the model CLI (cancel included).
pub fn generate(opts: GenOpts, on: &dyn Fn(Progress)) -> Result<Outcome, GenError> {
    let GenOpts { change, out, force, model, timeout, cancel, env, home } = opts;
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
        return Err(GenError::Existing { path });
    }
    stop_if_cancelled()?;

    on(Progress::phase(Phase::Diff));
    let (_, diff) = diff::load(std::path::Path::new(&change.repo_root), &change.base, &change.head)
        .map_err(|err| GenError::Other(err.message))?;
    stop_if_cancelled()?;
    let mut next_token = random_token;
    let first = build_prompt(&change, &diff, &PromptOptions::default(), &mut next_token)
        .map_err(|err| GenError::Other(err.to_string()))?;
    preflight(&env, &cancel)?;

    // With no hunk to quote no answer can pass, so the one answer is asked for its summary only.
    let max_attempts: u32 = if first.included_refs.is_empty() { 1 } else { 2 };
    let mut prompt = first.prompt.clone();
    let mut attempts = 0;
    let mut reasons: Vec<String> = Vec::new();
    let mut partial = Partial::default();
    let mut answer_model: Option<String> = None;

    while attempts < max_attempts {
        attempts += 1;
        on(Progress::attempt(Phase::Call, attempts));
        let answer = call_model(&CallOptions {
            prompt: &prompt,
            model: model.as_deref(),
            timeout,
            env: &env,
            cancel: &cancel,
        })?;
        answer_model = answer.model.clone();

        on(Progress::attempt(Phase::Validate, attempts));
        match check(&answer.text, &diff, &first) {
            Ok(checked) => {
                let walkthrough = Walkthrough {
                    version: Version,
                    kind: WalkthroughKind::Walkthrough,
                    title: checked.title,
                    summary: checked.summary,
                    nodes: checked.nodes,
                    edges: checked.edges,
                    steps: checked.steps,
                    meta: WalkthroughMeta {
                        generated_at: now_iso(),
                        cli: Cli::Claude,
                        model: answer_model,
                        attempts,
                        base: change.base.clone(),
                        head: change.head.clone(),
                        fallback_reasons: None,
                    },
                };
                stop_if_cancelled()?;
                // Checked again right before the write: a file may have appeared while the model ran.
                if present(&path) && !force {
                    return Err(GenError::Existing { path });
                }
                on(Progress { phase: Phase::Write, detail: Some(path.display().to_string()), attempt: None });
                // Without `force` the write is published only where nothing is, in one step, so a file that appears between the
                // check above and here is not replaced either; with `force` the replace is atomic.
                let written = if force { write_json_atomic(&path, &walkthrough) } else { write_json_new(&path, &walkthrough) };
                match written {
                    Ok(()) => {}
                    Err(StoreError::Io(err)) if !force && err.kind() == io::ErrorKind::AlreadyExists => return Err(GenError::Existing { path }),
                    Err(err) => return Err(GenError::Other(err.to_string())),
                }
                return Ok(Outcome { status: Status::Walkthrough, path: path.display().to_string(), attempts, reasons: Vec::new() });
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
    let kept = || Ok(Outcome { status: Status::KeptExisting, path: path.display().to_string(), attempts, reasons: reasons.clone() });
    if present(&path) {
        return kept();
    }
    on(Progress { phase: Phase::Write, detail: Some(path.display().to_string()), attempt: None });
    let summary = build_summary(
        &change,
        &diff,
        &partial,
        &reasons,
        SummaryMeta { model: answer_model, attempts, generated_at: now_iso() },
    );
    // Published only where nothing is: a file that appeared since the check above is kept, as the check would have kept it.
    match write_json_new(&path, &summary) {
        Ok(()) => Ok(Outcome { status: Status::Summary, path: path.display().to_string(), attempts, reasons }),
        Err(StoreError::Io(err)) if err.kind() == io::ErrorKind::AlreadyExists => kept(),
        Err(err) => Err(GenError::Other(err.to_string())),
    }
}
