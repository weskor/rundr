//! What a walkthrough run will use, found before the run and cached for the session: the Walkthrough card says it ("omp · anthropic/claude-sonnet-5-5",
//! "Auto: omp · …") and the generating view says it until the run has said it itself. It is the library's own choice
//! ([`rundr_explain::generator::plan`], the function [`rundr_explain::generator::generate`] picks the CLI with, minus the model call), so the card says
//! what the run does. It runs on a worker thread, never on the UI thread, and a person who logs in meanwhile is met by "Try again" (a run that fails, and
//! a change of the model settings, forget it). When it is asked again and what it is asked is a state of its own: [`machine`].
use crate::prelude::*;
use rundr_change::plan::{model_env};


use rundr_change::plan::machine;
use machine::{Effect, Event};
use rundr_explain::generator::llm::{Cancel, ModelCliError};
use rundr_explain::generator::{Plan, PlanOptions, plan};

pub trait PlanActs: WalkHost {
    /// Whether a view is showing the Walkthrough mode, which is where the plan is said.
    fn plan_wanted(&self) -> bool {
        self.change_front().and_then(|id| self.view(id)).is_some_and(|v| v.mode == rundr_change::Mode::Walkthrough)
    }

    /// Finds the plan for the current model settings off the UI thread when the Walkthrough mode is in front and the machine asks for a look. A scene calls
    /// no CLI (unless a test seam names the folder to look in), so it never starts one.
    fn poll_walk_plan(&mut self) {
        if (self.around().scene && self.walk_mut().generate_env.is_none()) || !self.plan_wanted() {
            return;
        }
        let key = (self.settings().explain_cli, self.settings().explain_model.clone());
        self.walk_mut().plan.next += 1;
        let id = self.walk_mut().plan.next;
        for effect in machine::step(&mut self.walk_mut().plan.state, Event::Wanted { key, id }) {
            let Effect::Look { id, key } = effect;
            let (env, tmp) = model_env(self.walk_mut().generate_env.as_deref());
            self.spawn(
                "rundr-plan",
                Box::new(move |post| {
                    let model = Some(key.1.as_str()).filter(|m| !m.is_empty());
                    let result = plan(&PlanOptions { cli: key.0.choice(), model, env: &env, tmp: &tmp, cancel: &Cancel::new() });
                    post(Box::new(move |s: &mut Self, _tx| s.walk_plan_found(id, result)));
                }),
            );
        }
    }

    fn walk_plan_found(&mut self, id: u64, result: Result<Plan, ModelCliError>) {
        machine::step(&mut self.walk_mut().plan.state, Event::Answered { id, result });
    }

    /// The plan is asked again at the next poll, while what is shown stays until the answer comes: what a person did meanwhile (logged in, installed
    /// a CLI) is met.
    fn forget_walk_plan(&mut self) {
        machine::step(&mut self.walk_mut().plan.state, Event::Forget);
    }
}
impl<H: WalkHost> PlanActs for H {}
