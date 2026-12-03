//! Making a walkthrough from inside the window: `change.generate` (the palette, and the "Generate walkthrough" buttons) runs
//! [`rundr_explain::generator::generate`], the library and not a subprocess, on a worker thread for the view's pinned change.
//!
//! - **Rules are the library's.** Preflight (a subscription login, no API key), the stripped child environment, the checks,
//!   the one retry, the atomic write and "never overwrite on failure" are all in `generate`; this module passes no key and
//!   skips no step. The only things it decides are `force`, which is true only after the "Replace walkthrough" dialog, and the model
//!   CLI and model, which are the Settings page's (`explain_cli`, `explain_model`).
//! - **Where `claude` and `omp` are looked up.** The process's `PATH`, as the command line does. The one seam is
//!   [`CLAUDE_DIR_VAR`] (`RUNDR_TEST_CLAUDE_DIR`): when set, `PATH` and `HOME` of the generator's environment are that
//!   folder and nothing else (omp's login is looked for under its `.omp/agent`), which is how the tests and the scenes put a fake
//!   `claude` or `omp` in front of it. It is honoured only for a scene (`--scene`) or in this crate's tests; a normal launch
//!   ignores it, and nothing in the app sets it.
//! - **One worker per view.** It reports on a channel ([`Msg`]) that the window's poll drains (and the worker also posts a wake,
//!   so a window that is idle draws the next phase). Dropping a [`Run`] raises its [`Cancel`], so closing the view, closing the
//!   space or loading the view again stops the model; quitting stops every run and waits for the library to kill the group
//!   ([`Rundr::change_generate_stop_all`]).
//! - **Outcomes.** A written walkthrough replaces what the view plays and the player opens on step 1, and a quiet toast names the CLI and the
//!   model that made it (and says so when a model setting did not reach the CLI that ran, or omp could not be used and claude ran: the
//!   library's `notes`). A summary (or an existing file kept) after two answers that failed the checks is a toast naming who answered and a
//!   notice in the view with the reasons, muted. Any failure of the model CLI is a toast naming the cause in a line and giving the library's whole
//!   text (who was tried, why, what to do), and the view keeps that text (`State::Failed`) for the card to show, selectable, with "Try again" and
//!   "Choose model…"; the file is not touched and what the view shows stays.

pub mod machine;

use super::{ChangeView, Mode};
use crate::settings::Settings;
use crate::state::{Overlay, Rundr};
use machine::{Effect, Ending, Event, State};
use rune::Tx;
use rundr_explain::generator::llm::{Cancel, ModelCliError, Reason};
use rundr_explain::generator::{GenError, GenOpts, Outcome, Phase, Progress, Status, tmp_in};
use rundr_explain::model::Cli;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::time::{Duration, Instant};

/// Set (to a folder), it is the whole `PATH` and `HOME` the generator looks for `claude` in. Read by tests and scenes only.
pub const CLAUDE_DIR_VAR: &str = "RUNDR_TEST_CLAUDE_DIR";

/// How often the poll looks at a run that is going on.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// How long a poll of a headless run waits for the worker (see [`Rundr::change_generate_pump`]).
const HEADLESS_WAIT: Duration = Duration::from_millis(40);

/// How long quitting waits for a stopped model's process group to be gone.
const QUIT_WAIT: Duration = Duration::from_secs(4);

/// What the worker says.
pub enum Msg {
    Progress(Progress),
    Done(Result<Outcome, GenError>),
}

/// A worker making a walkthrough: the flag that stops it and the channel it says things on. The machine (`machine`) holds it while a run is going on, and dropping it stops
/// the model.
pub struct Worker {
    pub cancel: Cancel,
    rx: Receiver<Msg>,
    /// A scene's run has no worker: this keeps its channel open, and a raised flag ends it at the next look.
    simulated: Option<Sender<Msg>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// What a look at a worker found.
enum Look {
    Said(Progress),
    Ended(Result<Outcome, GenError>),
    Nothing,
}

impl Worker {
    /// The next thing the worker said, if it said one; `wait` gives it a moment (a headless run steps its clock faster than a worker runs, so the poll waits for it).
    fn look(&self, wait: bool) -> Look {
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

/// What the process says about where `claude` is looked for: `RUNDR_TEST_CLAUDE_DIR` names the one folder that is the generator's whole `PATH`
/// and `HOME`; without it the library's own default (this process's environment) is used. Read only for a scene or a test
/// ([`crate::scenes::seam`]): a normal launch ignores it.
pub fn env_from_process() -> Option<Vec<(String, String)>> {
    env_from(crate::scenes::seam(CLAUDE_DIR_VAR))
}

/// `PATH` and `HOME` are `dir`; where `dir/tmp` is a folder it is `TMPDIR` too, so the run's scratch folders are made there and a test can see
/// that none is left.
pub(crate) fn env_from(dir: Option<String>) -> Option<Vec<(String, String)>> {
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
pub(super) fn options(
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
    let who = if err.cli == Cli::Omp { "omp" } else { "claude" };
    let title: String = match (err.cli, err.reason) {
        (_, Reason::Cancelled) => return ("Generation cancelled".to_owned(), format!("{} The walkthrough is unchanged.", err.explain())),
        (_, Reason::NoModel) => "The model setting cannot be used".to_owned(),
        (Cli::None, Reason::NotFound) => "Neither omp nor claude is on PATH".to_owned(),
        (Cli::None, _) => "No model CLI can be used".to_owned(),
        (_, Reason::NotFound) => format!("{who} is not on PATH"),
        (Cli::Omp, Reason::NotSubscription) => "omp is not logged in with a subscription".to_owned(),
        (_, Reason::NotSubscription) => "claude is not signed in with a subscription".to_owned(),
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
    (title, err.explain())
}

/// Who a run asks, as the library said it on the model call (`omp (provider/name)`, `claude (default model)`): "the model" where an event names no one.
pub fn asked(p: &Progress) -> &str {
    p.detail.as_deref().unwrap_or("the model")
}

/// The CLI as a person writes it.
pub fn cli_word(cli: Cli) -> &'static str {
    match cli {
        Cli::Omp => "omp",
        Cli::Claude => "claude",
        Cli::None => "the model",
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
        Phase::Call if p.attempt.unwrap_or(1) > 1 => format!("Ask {} again", asked(p)),
        Phase::Call => format!("Ask {}", asked(p)),
        Phase::Validate => "Check the answer".to_owned(),
        Phase::Retry => format!("Retry: {}", p.detail.as_deref().unwrap_or("the answer failed its checks")),
        Phase::Write => "Write the walkthrough".to_owned(),
    }
}

impl ChangeView {
    /// Whether a walkthrough file (a summary included) is what the view plays: replacing it needs the person's say.
    pub fn has_walkthrough(&self) -> bool {
        self.walkthrough.is_some()
    }

    /// Whether the card of a state with nothing to play shows the progress; the player and Review show it in the header.
    pub fn gen_in_card(&self) -> bool {
        self.mode == Mode::Walkthrough && self.steps().is_empty()
    }
}

impl Rundr {
    /// `change.generate`: the front view's walkthrough is made. With a file already there the dialog asks first (`confirmed` is what
    /// its Danger button passes); without one the run starts at once.
    pub fn change_generate(&mut self, confirmed: bool) -> Result<(), String> {
        let id = self.change_front().map(str::to_owned).ok_or("no Change view is shown")?;
        let Some(v) = self.changes.get(&id) else { return Err("the change is not loaded yet".into()) };
        if v.is_local_tree() {
            return Err("walkthroughs cover committed changes: choose All changes (space c) to make one".into());
        }
        if v.is_commit() {
            return Err("the walkthrough covers all changes: choose All changes (space c) to make one".into());
        }
        let (Some(change), true) = (v.change.clone(), v.ready_to_read()) else { return Err("there is no change to make a walkthrough of".into()) };
        let existing = v.has_walkthrough();
        for effect in self.generation_send(&id, Event::Ask { existing, confirmed }) {
            match effect {
                Effect::Confirm => {
                    // The `next` view names what happens to the file ("Replace"): the classic view keeps its words.
                    let next = self.changes_next();
                    self.open_overlay(Overlay::Confirm {
                        title: if next { "Replace walkthrough?" } else { "Regenerate walkthrough?" }.into(),
                        detail: "The current walkthrough is replaced only if the new one passes its checks. If it does not, or the model fails, the current one stays as it is.".into(),
                        action: if next { "Replace" } else { "Regenerate" }.into(),
                        command: "change.generate".into(),
                        args: serde_json::json!({ "confirmed": true }),
                    });
                }
                Effect::Spawn { replacing } => self.start_generation(&id, change.clone(), replacing),
                Effect::Refuse => return Err("a walkthrough is already being generated".into()),
                // The rest is what the other events ask for.
                _ => {}
            }
        }
        Ok(())
    }

    /// The view `id`'s generation hears `event`.
    fn generation_send(&mut self, id: &str, event: Event<Worker>) -> Vec<Effect<Worker>> {
        self.change_all_mut(id).map(|v| v.generation.send(event)).unwrap_or_default()
    }

    fn start_generation(&mut self, id: &str, change: rundr_explain::model::ResolvedChange, force: bool) {
        let root = crate::settings::home_dir().join("explain");
        self.instructions_read(&change.repo_key);
        let cancel = Cancel::new();
        let opts = options(change, &root, force, cancel.clone(), self.generate_env.clone(), &self.settings);
        let (send, rx) = mpsc::channel();
        self.host.spawn("rundr-generate", move |host| {
            let say = |msg: Msg| {
                let _ = send.send(msg);
                host.post(|s: &mut Rundr, tx: &mut Tx| {
                    s.change_generate_pump(tx);
                });
            };
            say(Msg::Progress(Progress::phase(Phase::Resolve)));
            let result = rundr_explain::generator::generate(opts, &|p: Progress| say(Msg::Progress(p)));
            say(Msg::Done(result));
        });
        // A worker the machine does not take (the view let go of the run meanwhile) comes back as a `Release` and is dropped here, which stops it.
        drop(self.generation_send(id, Event::Spawned(Worker { cancel, rx, simulated: None })));
    }

    /// "Cancel": the model is stopped (the library kills its process group) and the run ends with a toast saying so.
    pub fn change_generate_cancel(&mut self) {
        let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.change_all_mut(&id)) else { return };
        if v.generation.send(Event::Cancel).iter().any(|e| matches!(e, Effect::Stop)) {
            v.generation.stop();
        }
    }

    /// Takes what the workers have said: progress is kept, an end is applied. True when something changed. Keeps the poll coming while a run
    /// is going on.
    pub fn change_generate_pump(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        let running: Vec<String> = self.changes.iter().filter(|(_, v)| v.all_ref().generation.running()).map(|(id, _)| id.clone()).collect();
        for id in running {
            let mut ended = None;
            // A headless run (a scene) steps its clock faster than a worker runs, so the poll gives the worker a moment to say something
            // before it goes on: what a script presses and `--at` stops at is then where the run really is.
            let mut wait = crate::scenes::requested() && self.change_all_mut(&id).is_some_and(|v| matches!(&v.generation.state, State::Running { worker, .. } if worker.simulated.is_none()));
            while let Some(v) = self.change_all_mut(&id) {
                let State::Running { worker, .. } = &v.generation.state else { break };
                match worker.look(std::mem::take(&mut wait)) {
                    Look::Said(p) => {
                        changed = true;
                        v.generation.send(Event::Said(p));
                    }
                    Look::Ended(result) => {
                        changed = true;
                        ended = Some(result);
                        break;
                    }
                    Look::Nothing => break,
                }
            }
            match ended {
                Some(result) => self.generation_ended(&id, result),
                None => tx.wake_after(LOOK_EVERY),
            }
        }
        changed
    }

    /// What `walkthrough.json` in `dir` holds, held to the diff of view `id` (the store's read: steps that do not fit it are dropped).
    fn walkthrough_in(&self, id: &str, dir: Option<&Path>) -> std::io::Result<Option<rundr_explain::model::Walkthrough>> {
        let (Some(dir), Some(index)) = (dir, self.changes.get(id).map(ChangeView::all_ref).and_then(|v| v.index.as_ref())) else { return Ok(None) };
        rundr_explain::store::read_walkthrough(dir, index)
    }

    /// A run ended with `result`: the machine says what it left, and what it asks for is done here: what the view shows, and the toast.
    fn generation_ended(&mut self, id: &str, result: Result<Outcome, GenError>) {
        let ending = match &result {
            Ok(outcome) => match outcome.status {
                Status::Walkthrough => Ending::Written,
                Status::Summary => Ending::Summary(outcome.reasons.clone()),
                Status::KeptExisting => Ending::Kept(outcome.reasons.clone()),
            },
            Err(GenError::Existing { .. }) => Ending::Existing,
            Err(GenError::Model(err)) if err.reason == Reason::Cancelled => Ending::Cancelled,
            Err(GenError::Model(err)) => Ending::Model(err.clone()),
            Err(GenError::Other(_)) => Ending::Other,
        };
        for effect in self.generation_send(id, Event::Ended(ending)) {
            match (effect, &result) {
                (Effect::Install, Ok(outcome)) => {
                    let written = self.walkthrough_in(id, Path::new(&outcome.path).parent()).ok().flatten();
                    let Some(v) = self.change_all_mut(id) else { return };
                    v.install_walkthrough(written);
                    v.mode = Mode::Walkthrough;
                    v.seq.reset();
                    v.search.open = false;
                    v.reset_layers();
                    v.unwatch();
                    if let Some(ui) = self.ui.change.get_mut(id) {
                        ui.mode = Mode::Walkthrough;
                    }
                    self.save_ui();
                    // The player opens by itself; the toast says who made it (the title is one line and cut, so the CLI is there and the model, which
                    // can be long, is the body's first words) and, with the model setting, what did not reach it.
                    let notes = outcome.notes.join(" ");
                    let body = [outcome.model.as_ref().map(|m| format!("Model {m}.")), Some(notes).filter(|n| !n.is_empty())].into_iter().flatten().collect::<Vec<_>>().join(" ");
                    self.toast(format!("Walkthrough made with {}", cli_word(outcome.cli)), body, false, None);
                }
                (Effect::SaySummary, Ok(outcome)) => {
                    let written = self.walkthrough_in(id, Path::new(&outcome.path).parent()).ok().flatten();
                    if let Some(v) = self.change_all_mut(id) {
                        v.install_walkthrough(written);
                    }
                    let body = format!("The answer of {} failed its checks twice, so there are no steps. The reasons are in the view. {}", ran_with(outcome), outcome.notes.join(" "));
                    self.toast("Only a walkthrough summary was made", body.trim_end().to_owned(), true, None);
                }
                (Effect::SayKept, Ok(outcome)) => {
                    let body = format!("The new answer of {} failed its checks twice, so the current walkthrough was kept. The reasons are in the view. {}", ran_with(outcome), outcome.notes.join(" "));
                    self.toast("The walkthrough is unchanged", body.trim_end().to_owned(), true, None);
                }
                (Effect::SayContradiction, _) => self.toast("Could not generate a walkthrough", "The generator said it kept a walkthrough that was not there, so nothing was changed.", true, None),
                (Effect::SayFailed, Err(GenError::Model(err))) => {
                    let (title, body) = failure_words(err);
                    self.toast(title, body, true, None);
                    // The toast goes in a few seconds and its title is one line: the view keeps the whole reason (`State::Failed`), with the way to the fix. What the
                    // card said it would use may be what failed, so it is found again.
                    self.forget_walk_plan();
                }
                (Effect::SayCancelled, Err(GenError::Model(err))) => {
                    let (title, body) = failure_words(err);
                    self.toast(title, body, false, None);
                }
                (Effect::SayOther, Err(GenError::Other(message))) => self.toast("Could not generate a walkthrough", message.clone(), true, None),
                // A file appeared since the view looked: the view takes it up, and the person is asked, as they are for any file. A run is
                // never started again from here: only a walkthrough that was read and installed goes back to `change_generate`, which then
                // asks (a view with a walkthrough never starts without the person's say). A file that cannot be read (a link to nothing, a
                // folder, no permission, or one that was set aside as damaged) says so, naming it, and stops.
                (Effect::Adopt, Err(GenError::Existing { path, .. })) => match self.walkthrough_in(id, path.parent()) {
                    Ok(Some(found)) => {
                        if let Some(v) = self.change_all_mut(id) {
                            v.install_walkthrough(Some(found));
                        }
                        if self.change_front() == Some(id) {
                            let _ = self.change_generate(false);
                        }
                    }
                    Ok(None) => self.toast("A walkthrough file is there but could not be used", format!("{} could not be read as a walkthrough (it may have been set aside as damaged). Press Generate walkthrough again to make a new one.", path.display()), true, None),
                    Err(e) => self.toast("A walkthrough file is there but could not be read", format!("{}: {e}. Remove or fix it, then generate again.", path.display()), true, None),
                },
                // The machine asks for each of these only with the outcome it was told of, and the other effects belong to other events.
                _ => {}
            }
        }
    }

    /// Quitting: every run of this window is stopped, and the library is given a few seconds to kill the model's process group before the
    /// process goes (a worker thread does not outlive it); whatever group of these runs is left after that is killed. Runs of another
    /// window in the process (the tests have many) are not touched.
    pub fn change_generate_stop_all(&mut self) {
        let deadline = Instant::now() + QUIT_WAIT;
        for v in self.changes.values_mut().map(ChangeView::all_mut) {
            for effect in v.generation.send(Event::Dropped) {
                let Effect::Release(worker) = effect else { continue };
                worker.cancel.cancel();
                if worker.simulated.is_some() {
                    continue;
                }
                loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    match worker.rx.recv_timeout(left) {
                        Ok(Msg::Progress(_)) => {}
                        Ok(Msg::Done(_)) | Err(RecvTimeoutError::Disconnected | RecvTimeoutError::Timeout) => break,
                    }
                }
                worker.cancel.kill_and_clean();
            }
        }
    }
}
