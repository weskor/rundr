use machine::{Effect, Event, State};
use rundr_explain::generator::llm::{Cancel, Reason};
use rundr_explain::generator::{GenError, Outcome, Phase, Progress};
use std::sync::mpsc::{self, RecvTimeoutError};
use crate::{Change, Views};
use rundr_explain::generator::llm::{ModelCliError};
use rundr_explain::generator::{GenOpts, tmp_in};
use rundr_explain::model::Cli;
use rundr_settings::Settings;
pub mod machine;

use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::Duration;


/// Set (to a folder), it is the whole `PATH` and `HOME` the generator looks for `claude` in. Read by tests and scenes only.
pub const CLAUDE_DIR_VAR: &str = "RUNDR_TEST_CLAUDE_DIR";

/// How often the poll looks at a run that is going on.
pub const LOOK_EVERY: Duration = Duration::from_millis(100);

/// How long a poll of a headless run waits for the worker (see [`Rundr::change_generate_pump`]).
const HEADLESS_WAIT: Duration = Duration::from_millis(40);

/// How long quitting waits for a stopped model's process group to be gone.
pub const QUIT_WAIT: Duration = Duration::from_secs(4);

/// What the worker says.
pub enum Msg {
    Progress(Progress),
    Done(Result<Outcome, GenError>),
}

/// A worker making a walkthrough: the flag that stops it and the channel it says things on. The machine (`machine`) holds it while a run is going on, and dropping it stops
/// the model.
pub struct Worker {
    pub cancel: Cancel,
    pub rx: Receiver<Msg>,
    /// A scene's run has no worker: this keeps its channel open, and a raised flag ends it at the next look.
    pub simulated: Option<Sender<Msg>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// What a look at a worker found.
pub enum Look {
    Said(Progress),
    Ended(Result<Outcome, GenError>),
    Nothing,
}

impl Worker {
    /// The next thing the worker said, if it said one; `wait` gives it a moment (a headless run steps its clock faster than a worker runs, so the poll waits for it).
    pub fn look(&self, wait: bool) -> Look {
        let next = if wait {
            self.rx.recv_timeout(HEADLESS_WAIT).map_err(|e| match e {
                RecvTimeoutError::Timeout => TryRecvError::Empty,
                RecvTimeoutError::Disconnected => TryRecvError::Disconnected,
            })
        } else {
            self.rx.try_recv()
        };
        match next {
            Ok(Msg::Progress(p)) => Look::Said(p),
            Ok(Msg::Done(result)) => Look::Ended(result),
            Err(TryRecvError::Empty) if self.simulated.is_some() && self.cancel.is_cancelled() => Look::Ended(Err(GenError::Model(ModelCliError::cancelled()))),
            Err(TryRecvError::Empty) => Look::Nothing,
            // A worker that is gone without an end (it panicked, or there never was one): the run is over.
            Err(TryRecvError::Disconnected) => Look::Ended(Err(if self.cancel.is_cancelled() { GenError::Model(ModelCliError::cancelled()) } else { GenError::Other("The generator stopped without an answer.".to_owned()) })),
        }
    }
}

/// A view's generation: one explicit state machine (`machine`), so a view has one run at most and what the last one left to say is the state it ended in.
pub struct Gen {
    pub state: State<Worker>,
}

impl Default for Gen {
    fn default() -> Gen {
        Gen { state: State::Idle }
    }
}

impl Gen {
    pub fn running(&self) -> bool {
        self.state.running()
    }

    /// What the run going on has said so far, in order; `None` with no run.
    pub fn seen(&self) -> Option<&[Progress]> {
        match &self.state {
            State::Starting { .. } => Some(&[]),
            State::Running { seen, .. } => Some(seen),
            _ => None,
        }
    }

    /// Hears `event`; what it asks for.
    pub fn send(&mut self, event: Event<Worker>) -> Vec<Effect<Worker>> {
        machine::step(&mut self.state, event)
    }

    /// Raises the stop flag of the worker that is making it (the library kills the model's process group).
    pub fn stop(&self) {
        if let State::Running { worker, .. } = &self.state {
            worker.cancel.cancel();
        }
    }

    /// A running state with `seen` said already and no worker behind it: what a scene draws.
    pub fn simulated(seen: Vec<Progress>) -> Gen {
        let (tx, rx) = mpsc::channel();
        Gen { state: State::Running { worker: Worker { cancel: Cancel::new(), rx, simulated: Some(tx) }, replacing: false, seen, stopping: false } }
    }
}

/// `PATH` and `HOME` are `dir`; where `dir/tmp` is a folder it is `TMPDIR` too, so the run's scratch folders are made there and a test can see
/// that none is left.
pub fn env_from(dir: Option<String>) -> Option<Vec<(String, String)>> {
    let dir = dir?;
    let mut env = vec![("PATH".to_owned(), dir.clone()), ("HOME".to_owned(), dir.clone())];
    let tmp = Path::new(&dir).join("tmp");
    if tmp.is_dir() {
        env.push(("TMPDIR".to_owned(), tmp.display().to_string()));
    }
    Some(env)
}

/// The generator's options for `change` in a session root: the library's defaults, the root the view's session is in, the model CLI and
/// model of the Settings page, the person's instructions that apply to the change's repository (its own, else the global ones, read from `root` now;
/// never a file inside the repository) and `env` (the test seam) when there is one.
pub fn options(
    change: rundr_explain::model::ResolvedChange,
    root: &Path,
    force: bool,
    cancel: Cancel,
    env: Option<Vec<(String, String)>>,
    settings: &Settings,
) -> GenOpts {
    let instructions = rundr_explain::instructions::applying(root, &change.repo_key, Some(&settings.explain_instructions));
    let mut opts = GenOpts::new(change);
    opts.instructions = instructions;
    opts.home = root.to_owned();
    opts.force = force;
    opts.cancel = cancel;
    opts.cli = settings.explain_cli.choice();
    opts.model = Some(settings.explain_model.clone()).filter(|m| !m.is_empty());
    opts.explain_env = settings.explain_env.clone();
    opts.kind_rules = settings.change_kinds.clone();
    if let Some(env) = env {
        opts.tmp = tmp_in(&env);
        opts.env = env;
    }
    opts
}

/// A toast's title and body for a model CLI failure: the cause in one line, and the library's whole text for it (who was tried, why, what to do).
pub fn failure_words(err: &ModelCliError) -> (String, String) {
    let who = if err.cli == Cli::Omp { "omp" } else { "Claude Code" };
    let title: String = match (err.cli, err.reason) {
        (_, Reason::Cancelled) => return ("Generation cancelled".to_owned(), format!("{} The walkthrough is unchanged.", err.explain())),
        (_, Reason::NoModel) => "The model setting cannot be used".to_owned(),
        (Cli::None, Reason::NotFound) => "Neither omp nor Claude Code is on PATH".to_owned(),
        (Cli::None, _) => "No model CLI can be used".to_owned(),
        (_, Reason::NotFound) => format!("{who} is not on PATH"),
        (Cli::Omp, Reason::NotSubscription) => "omp is not logged in with a subscription".to_owned(),
        (_, Reason::NotSubscription) => "Claude Code is not signed in with a subscription".to_owned(),
        (_, Reason::NoToolsFlag) => format!("This {who} is too old"),
        (_, Reason::ToolsNotOff) => format!("{who} still offers tools"),
        (_, Reason::ProbeUnavailable) => "The tools check could not run".to_owned(),
        (_, Reason::Timeout) => format!("{who} took too long"),
        (_, Reason::Exit) => format!("{who} stopped with an error"),
        (_, Reason::Envelope) => format!("{who} reported an error"),
        (_, Reason::Empty) => format!("{who} gave no answer"),
        (_, Reason::TooLarge) => format!("{who}\u{2019}s answer was too long"),
        (_, Reason::Spawn) => format!("{who} could not start"),
    };
    (title, product_words(&err.explain()))
}

/// Who a run asks, as the library said it on the model call (`omp (provider/name)`, `claude (default model)`): "the model" where an event names no one.
pub fn asked(p: &Progress) -> &str {
    p.detail.as_deref().unwrap_or("the model")
}

/// The CLI as a person writes it: the agent by its product name.
pub fn cli_word(cli: Cli) -> &'static str {
    match cli {
        Cli::Omp => "omp",
        Cli::Claude => "Claude Code",
        Cli::None => "the model",
    }
}

/// `text` with the program name `claude` written as the agent's product name, `Claude Code`: where it stands alone, not in a model's name (`anthropic/claude-sonnet-5-5`) nor as a
/// command in backticks. What a library wrote for a log, shown to a person.
pub fn product_words(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut at = 0;
    while let Some(i) = text[at..].find("claude") {
        let (start, end) = (at + i, at + i + "claude".len());
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        let alone = |c: Option<char>| c.is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '/' | '-' | '`' | '_' | '.')));
        out.push_str(&text[at..start]);
        out.push_str(if alone(before) && alone(after) { "Claude Code" } else { "claude" });
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// Whether `provider` is a plain provider name (letters, digits, `.`, `_` and `-`, not starting with a symbol, at most 64): the only kind that is put in a command a person copies.
fn plain_provider(provider: &str) -> bool {
    provider.len() <= 64 && provider.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) && provider.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The command that fixes a model's failure, built here from what rundr knows (the CLI, the reason, the provider's name if it is a plain one), never cut out of the library's sentence. `None` where rundr has no
/// command that fixes it: a missing program (installing is the person's own way), a failure that is not one of these, and a failure with a fix of its own, which says what to do in the person's own configuration
/// and is not a command.
pub fn fix_command(error: &ModelCliError) -> Option<String> {
    if error.fix.is_some() {
        return None;
    }
    match (error.cli, error.reason) {
        (Cli::Omp, Reason::NotSubscription) => Some(match error.provider.as_deref().filter(|p| plain_provider(p)) {
            Some(provider) => format!("omp login {provider}"),
            None => "omp login".to_owned(),
        }),
        (Cli::Claude, Reason::NotSubscription) => Some("claude login".to_owned()),
        (Cli::Omp, Reason::NoToolsFlag | Reason::ToolsNotOff) => Some("omp update".to_owned()),
        (Cli::Claude, Reason::NoToolsFlag | Reason::ToolsNotOff) => Some("claude update".to_owned()),
        _ => None,
    }
}

/// Who ran, for the outcome's toast: the CLI and the model that answered (`omp (anthropic/claude-opus-5-5)`, `claude (claude-opus-4-5)`), or just
/// the CLI where it named no model.
pub fn ran_with(outcome: &Outcome) -> String {
    let cli = cli_word(outcome.cli);
    outcome.model.as_deref().map_or_else(|| cli.to_owned(), |model| format!("{cli} ({model})"))
}

/// The label of one progress event, as the list says it.
pub fn phase_label(p: &Progress) -> String {
    match p.phase {
        Phase::Resolve => "Resolve the change".to_owned(),
        Phase::Diff => "Read the diff".to_owned(),
        Phase::Select => "Choose the model CLI".to_owned(),
        Phase::Call if p.attempt.unwrap_or(1) > 1 => format!("Ask {} again", product_words(asked(p))),
        Phase::Call => format!("Ask {}", product_words(asked(p))),
        Phase::Validate => "Check the answer".to_owned(),
        Phase::Retry => format!("Retry: {}", p.detail.as_deref().unwrap_or("the answer failed its checks")),
        Phase::Write => "Write the walkthrough".to_owned(),
    }
}

impl<V: Views> Change<V> {
    /// Whether a walkthrough file (a summary included) is what the view plays: replacing it needs the person's say.
    pub fn has_walkthrough(&self) -> bool {
        self.lesson.walkthrough.is_some()
    }
}

#[cfg(test)]
mod product_words_tests {
    use super::product_words;

    /// The program's name becomes the agent's; a model's name, a path and a command in backticks keep theirs.
    #[test]
    fn the_agent_is_named_by_its_product_and_nothing_else_changes() {
        assert_eq!(product_words("claude is not logged in"), "Claude Code is not logged in");
        assert_eq!(product_words("omp: x\nclaude \u{b7} Anthropic: y"), "omp: x\nClaude Code \u{b7} Anthropic: y");
        assert_eq!(product_words("omp \u{b7} anthropic/claude-sonnet-5-5"), "omp \u{b7} anthropic/claude-sonnet-5-5");
        assert_eq!(product_words("run `claude login` and (claude)."), "run `claude login` and (Claude Code).");
        assert_eq!(product_words("a claude, a claudex"), "a Claude Code, a claudex");
    }
}

#[cfg(test)]
mod fix_command_tests {
    use super::fix_command;
    use rundr_explain::generator::llm::{ModelCliError, Reason};
    use rundr_explain::model::Cli;

    /// The command a failure offers to copy is rundr's own, from the CLI, the reason and a plain provider name: none where rundr has none, and never a stranger's text.
    #[test]
    fn a_failure_offers_only_a_command_rundr_built_and_that_fixes_it() {
        let e = |cli, reason, provider: Option<&str>| ModelCliError::of(cli, reason, "x").tried(provider, None);
        let table = [
            (e(Cli::Omp, Reason::NotSubscription, Some("anthropic")), Some("omp login anthropic")),
            (e(Cli::Omp, Reason::NotSubscription, Some("openai-codex")), Some("omp login openai-codex")),
            (e(Cli::Omp, Reason::NotSubscription, None), Some("omp login")),
            // A provider that is not a plain name is not put in a command.
            (e(Cli::Omp, Reason::NotSubscription, Some("a b; rm -rf ~")), Some("omp login")),
            (e(Cli::Omp, Reason::NotSubscription, Some("$(id)")), Some("omp login")),
            (e(Cli::Omp, Reason::NotSubscription, Some("-x")), Some("omp login")),
            (e(Cli::Omp, Reason::NotSubscription, Some("")), Some("omp login")),
            (e(Cli::Claude, Reason::NotSubscription, Some("Anthropic")), Some("claude login")),
            (e(Cli::Omp, Reason::ToolsNotOff, None), Some("omp update")),
            (e(Cli::Claude, Reason::NoToolsFlag, None), Some("claude update")),
            // Where rundr has no command that fixes it: nothing is offered.
            (e(Cli::Omp, Reason::NotFound, None), None),
            (e(Cli::Claude, Reason::NotFound, None), None),
            (e(Cli::Omp, Reason::Timeout, None), None),
            (e(Cli::Claude, Reason::Exit, None), None),
            (e(Cli::Omp, Reason::NoModel, None), None),
            (e(Cli::Omp, Reason::ProbeUnavailable, None), None),
            (e(Cli::None, Reason::NotSubscription, None), None),
            // A fix of its own (a custom provider, a broker): a sentence about the person's configuration, not a command.
            (e(Cli::Omp, Reason::NotSubscription, Some("anthropic")).with_fix("Sign in to the broker first, then run `omp login anthropic`."), None),
        ];
        for (error, want) in table {
            assert_eq!(fix_command(&error).as_deref(), want, "{error:?}");
        }
    }
}
