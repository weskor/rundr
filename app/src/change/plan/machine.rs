//! Which model a walkthrough run will use, found before the run, as one explicit state machine (the rule in `docs/architecture.md`): what the Walkthrough card says
//! ("Uses omp · anthropic/claude-sonnet-5-5", a spinner while it is found, why none can be used).
//!
//! The states: **Idle** (nothing asked yet), **Loading** (the first look for these settings: a spinner), **Redo** (that first look is asked again at the next look, because
//! something it may be wrong about happened while it was out), **Found** (what a look said: a plan, or why none can be used), **Stale** (found, but something happened that it
//! may be wrong about: a person logged in, a run failed; it stays on show and is asked again at the next look) and **Looking** (asking again for the same settings: what was
//! found stays on show until the answer lands). The answer a look gives is for the look that asked it: one for an older look is dropped, so a person who changes the model
//! settings is never shown the answer to the settings before.
//!
//! The flag this replaced was `stale: bool` beside the state: it could be true with nothing found, or while a first look was out, and then asked again for no reason.

use crate::settings::ExplainCli;
use rundr_explain::generator::Plan;
use rundr_explain::generator::llm::ModelCliError;

/// The model settings a plan was made for: `(explain_cli, explain_model)`.
pub type Key = (ExplainCli, String);

/// What a look said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    Ready(Plan),
    /// No CLI can be used: the same failure a run would end with.
    Failed(ModelCliError),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    /// The first look for `key`, `id` being the look that is waited for.
    Loading { key: Key, id: u64 },
    /// The first look for `key` is to be asked again at the next look (something it may be wrong about happened while it was out): the card still shows a spinner.
    Redo { key: Key },
    Found { key: Key, shown: Shown },
    /// Found for `key`, and to be asked again at the next look.
    Stale { key: Key, shown: Shown },
    /// Asked again for `key`, `id` being the look that is waited for; `shown` is what the card says meanwhile.
    Looking { key: Key, id: u64, shown: Shown },
}

#[derive(Clone, Debug)]
pub enum Event {
    /// The Walkthrough mode is in front and the plan for `key` is wanted. `id` is the look to start, if one is needed.
    Wanted { key: Key, id: u64 },
    /// The worker of the look `id` answered.
    Answered { id: u64, result: Result<Plan, ModelCliError> },
    /// Something happened that what was found may be wrong about (a run failed, the model settings were saved, a person logged in).
    Forget,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Start a worker that finds the plan for `key`; its answer is `Answered` with this `id`.
    Look { id: u64, key: Key },
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (std::mem::take(state), event) {
        (State::Idle | State::Redo { .. }, Event::Wanted { key, id }) => look(state, key, id),
        (State::Stale { key: found, shown }, Event::Wanted { key, id }) if found == key => {
            *state = State::Looking { key: key.clone(), id, shown };
            vec![Effect::Look { id, key }]
        }
        // Other settings: what was found is for the settings before, so the card shows a spinner again.
        (State::Stale { .. }, Event::Wanted { key, id }) => look(state, key, id),
        (was @ (State::Loading { .. } | State::Found { .. } | State::Looking { .. }), Event::Wanted { key, id }) => {
            if held(&was) == Some(&key) {
                // The same settings, and a look is out or its answer is on show: nothing to do.
                *state = was;
                Vec::new()
            } else {
                look(state, key, id)
            }
        }
        (State::Loading { key, id: asked } | State::Looking { key, id: asked, .. }, Event::Answered { id, result }) if id == asked => {
            *state = State::Found { key, shown: result.map_or_else(Shown::Failed, Shown::Ready) };
            Vec::new()
        }
        (State::Found { key, shown } | State::Looking { key, shown, .. }, Event::Forget) => {
            *state = State::Stale { key, shown };
            Vec::new()
        }
        // A first look that is out when something is forgotten is asked again from the start: its answer may be what was wrong.
        (State::Loading { key, .. }, Event::Forget) => {
            *state = State::Redo { key };
            Vec::new()
        }
        (was, _) => {
            *state = was;
            Vec::new()
        }
    }
}

/// A first look for `key`: the card shows a spinner.
fn look(state: &mut State, key: Key, id: u64) -> Vec<Effect> {
    *state = State::Loading { key: key.clone(), id };
    vec![Effect::Look { id, key }]
}

/// The settings a state holds a look or an answer for.
fn held(state: &State) -> Option<&Key> {
    match state {
        State::Loading { key, .. } | State::Found { key, .. } | State::Looking { key, .. } => Some(key),
        State::Idle | State::Redo { .. } | State::Stale { .. } => None,
    }
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
