//! What a walkthrough run will use, found before the run and cached for the session: the Walkthrough card says it ("omp · anthropic/claude-sonnet-5-5",
//! "Auto: omp · …") and the generating view says it until the run has said it itself. It is the library's own choice
//! ([`rundr_explain::generator::plan`], the function [`rundr_explain::generator::generate`] picks the CLI with, minus the model call), so the card says
//! what the run does. It runs on a worker thread, never on the UI thread, and a person who logs in meanwhile is met by "Try again" (a run that fails, and
//! a change of the model settings, forget it).

use crate::settings::ExplainCli;
use crate::state::Rundr;
use rundr_explain::generator::llm::{Cancel, ModelCliError};
use rundr_explain::generator::{Plan, PlanOptions, plan, tmp_in};
use std::path::PathBuf;

/// What the library said, or that it has not yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanState {
    /// Nothing asked yet (or forgotten).
    Idle,
    /// A worker is finding out.
    Loading,
    Ready(Plan),
    /// No CLI can be used: the same failure a run would end with.
    Failed(ModelCliError),
}

/// The plan for the model settings it was made for: `(explain_cli, explain_model)`.
#[derive(Debug)]
pub struct WalkPlan {
    pub key: Option<(ExplainCli, String)>,
    pub state: PlanState,
    /// Which worker is waited for: an answer for an older one is dropped.
    pub load_id: u64,
    /// Found, but to be asked again at the next poll.
    pub stale: bool,
}

impl Default for WalkPlan {
    fn default() -> Self {
        WalkPlan { key: None, state: PlanState::Idle, load_id: 0, stale: false }
    }
}

impl WalkPlan {
    /// A fixed state, for a scene: no worker runs for it.
    pub fn fixed(cli: ExplainCli, model: &str, state: PlanState) -> WalkPlan {
        WalkPlan { key: Some((cli, model.to_owned())), state, load_id: 0, stale: false }
    }

    /// The plan, once it is known.
    pub fn ready(&self) -> Option<&Plan> {
        match &self.state {
            PlanState::Ready(plan) => Some(plan),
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

    /// Finds the plan for the current model settings off the UI thread when the Walkthrough mode is in front and it is not known yet. A scene calls
    /// no CLI (unless a test seam names the folder to look in), so it never starts one.
    pub fn poll_walk_plan(&mut self) {
        if (crate::scenes::requested() && self.generate_env.is_none()) || !self.plan_wanted() {
            return;
        }
        let key = (self.settings.explain_cli, self.settings.explain_model.clone());
        let same = self.walk_plan.key.as_ref() == Some(&key);
        if same && self.walk_plan.state != PlanState::Idle && !self.walk_plan.stale {
            return;
        }
        self.walk_plan.load_id += 1;
        let id = self.walk_plan.load_id;
        self.walk_plan.key = Some(key.clone());
        // The first look shows a spinner; looking again for the same settings leaves what was found on show until the new answer lands.
        if !same || self.walk_plan.state == PlanState::Idle {
            self.walk_plan.state = PlanState::Loading;
        }
        self.walk_plan.stale = false;
        let (env, tmp) = model_env(self.generate_env.as_deref());
        self.host.spawn("rundr-plan", move |host| {
            let model = Some(key.1.as_str()).filter(|m| !m.is_empty());
            let result = plan(&PlanOptions { cli: key.0.choice(), model, env: &env, tmp: &tmp, cancel: &Cancel::new() });
            host.post(move |s: &mut Rundr, _tx| s.walk_plan_found(id, result));
        });
    }

    fn walk_plan_found(&mut self, id: u64, result: Result<Plan, ModelCliError>) {
        if id != self.walk_plan.load_id {
            return;
        }
        self.walk_plan.state = match result {
            Ok(plan) => PlanState::Ready(plan),
            Err(error) => PlanState::Failed(error),
        };
    }

    /// The plan is asked again at the next poll, while what is shown stays until the answer comes: what a person did meanwhile (logged in, installed
    /// a CLI) is met.
    pub fn forget_walk_plan(&mut self) {
        self.walk_plan.stale = true;
    }
}
