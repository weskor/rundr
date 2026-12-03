//! What a walkthrough run will use, found before the run and cached for the session: the Walkthrough card says it ("omp · anthropic/claude-sonnet-5-5",
//! "Auto: omp · …") and the generating view says it until the run has said it itself. It is the library's own choice
//! ([`rundr_explain::generator::plan`], the function [`rundr_explain::generator::generate`] picks the CLI with, minus the model call), so the card says
//! what the run does. It runs on a worker thread, never on the UI thread, and a person who logs in meanwhile is met by "Try again" (a run that fails, and
//! a change of the model settings, forget it). When it is asked again and what it is asked is a state of its own: [`machine`].

pub mod machine;

use crate::settings::ExplainCli;
use crate::state::Rundr;
use machine::{Effect, Event, Shown, State};
use rundr_explain::generator::llm::{Cancel, ModelCliError};
use rundr_explain::generator::{Plan, PlanOptions, plan, tmp_in};
use std::path::PathBuf;

/// What the card says of the plan.
pub enum Card<'a> {
    /// Nothing before the first look (a scene).
    Idle,
    /// A look is out for settings nothing was found for yet: a spinner.
    Loading,
    Ready(&'a Plan),
    /// No CLI can be used: the same failure a run would end with.
    Failed(&'a ModelCliError),
}

/// The plan for the model settings it was made for.
#[derive(Debug, Default)]
pub struct WalkPlan {
    pub state: State,
    /// The id of the look the next poll would start; an answer for an older one is dropped.
    next: u64,
}

impl WalkPlan {
    /// A fixed state, for a scene: no worker runs for it.
    pub fn fixed(cli: ExplainCli, model: &str, shown: Shown) -> WalkPlan {
        WalkPlan { state: State::Found { key: (cli, model.to_owned()), shown }, next: 0 }
    }

    pub fn card(&self) -> Card<'_> {
        match &self.state {
            State::Idle => Card::Idle,
            State::Loading { .. } | State::Redo { .. } => Card::Loading,
            State::Found { shown, .. } | State::Stale { shown, .. } | State::Looking { shown, .. } => match shown {
                Shown::Ready(plan) => Card::Ready(plan),
                Shown::Failed(error) => Card::Failed(error),
            },
        }
    }

    /// The plan, once it is known.
    pub fn ready(&self) -> Option<&Plan> {
        match self.card() {
            Card::Ready(plan) => Some(plan),
            _ => None,
        }
    }
}

/// The environment the generator looks for its CLIs in, and where its scratch folders go: the test seam (`RUNDR_TEST_CLAUDE_DIR`, scenes and tests
/// only) when there is one, else this process's own, as [`rundr_explain::generator::GenOpts::new`] has it.
pub fn model_env(seam: Option<&[(String, String)]>) -> (Vec<(String, String)>, PathBuf) {
    match seam {
        Some(env) => (env.to_vec(), tmp_in(env)),
        None => (std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect(), std::env::temp_dir()),
    }
}

impl Rundr {
    /// Whether a view is showing the Walkthrough mode, which is where the plan is said.
    fn plan_wanted(&self) -> bool {
        self.change_front().and_then(|id| self.changes.get(id)).is_some_and(|v| v.mode == super::Mode::Walkthrough)
    }

    /// Finds the plan for the current model settings off the UI thread when the Walkthrough mode is in front and the machine asks for a look. A scene calls
    /// no CLI (unless a test seam names the folder to look in), so it never starts one.
    pub fn poll_walk_plan(&mut self) {
        if (crate::scenes::requested() && self.generate_env.is_none()) || !self.plan_wanted() {
            return;
        }
        let key = (self.settings.explain_cli, self.settings.explain_model.clone());
        self.walk_plan.next += 1;
        let id = self.walk_plan.next;
        for effect in machine::step(&mut self.walk_plan.state, Event::Wanted { key, id }) {
            let Effect::Look { id, key } = effect;
            let (env, tmp) = model_env(self.generate_env.as_deref());
            self.host.spawn("rundr-plan", move |host| {
                let model = Some(key.1.as_str()).filter(|m| !m.is_empty());
                let result = plan(&PlanOptions { cli: key.0.choice(), model, env: &env, tmp: &tmp, cancel: &Cancel::new() });
                host.post(move |s: &mut Rundr, _tx| s.walk_plan_found(id, result));
            });
        }
    }

    fn walk_plan_found(&mut self, id: u64, result: Result<Plan, ModelCliError>) {
        machine::step(&mut self.walk_plan.state, Event::Answered { id, result });
    }

    /// The plan is asked again at the next poll, while what is shown stays until the answer comes: what a person did meanwhile (logged in, installed
    /// a CLI) is met.
    pub fn forget_walk_plan(&mut self) {
        machine::step(&mut self.walk_plan.state, Event::Forget);
    }
}
