use rundr_explain::generator::llm::ModelCliError;
use rundr_explain::generator::Plan;
use rundr_explain::generator::{tmp_in};
use rundr_settings::ExplainCli;
pub mod machine;

use machine::{Shown, State};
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
    pub next: u64,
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
