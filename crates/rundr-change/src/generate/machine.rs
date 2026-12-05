//! Making a walkthrough as one explicit state machine (the rule in `docs/architecture.md`): one instance per view, so a view has at most one run, and what the last
//! one left to say is the state it ended in, not a second field beside a run.
//!
//! The states a person can see: **Idle** (nothing is being made and nothing is left to say), **Starting** (asked for, the worker not yet started), **Running** (a worker is
//! making it: the phases it has said so far, and whether Cancel was pressed), and what a run that did not end in a walkthrough left: **Summary** (two answers failed their
//! checks and a summary was written), **Kept** (the same over a walkthrough that was there: it was kept as it was) and **Failed** (the model CLI could not be used, whole
//! text for the card). What is made, and the toast that says so, are the effects of the transition that ends a run.
//!
//! What is unrepresentable now, and was not when a run and its last outcome were two fields:
//!
//! - a run going on beside an outcome of the one before (a new run clears the outcome as it starts);
//! - a second run for a view that has one (an `Ask` while Starting or Running is refused, it does not start a worker);
//! - "kept" with no walkthrough to keep (`Kept` is reached only from a run that replaces; the library saying it kept one that was not there is a failure);
//! - a Cancel after the run ended (nothing to stop), or twice (the flag is raised once);
//! - a worker whose run is no longer wanted: one that arrives when the state is not Starting is dropped, and dropping a worker stops it.
//!
//! `W` is the worker the driver starts (a channel and a stop flag): the machine only holds it, so it has the one place it can be.

use rundr_explain::generator::Progress;
use rundr_explain::generator::llm::ModelCliError;

#[derive(Clone, Debug)]
pub enum State<W> {
    Idle,
    /// A run was asked for and the worker is being started. `replacing`: a walkthrough is there and its replacement was agreed.
    Starting { replacing: bool },
    /// A worker is making it: what it has said, in order, and whether Cancel was pressed (the library is stopping the model).
    Running { worker: W, replacing: bool, seen: Vec<Progress>, stopping: bool },
    /// Two answers failed the checks and there was no walkthrough: a summary was written. The reasons are the last answer's failed checks.
    Summary { reasons: Vec<String> },
    /// Two answers failed the checks over a walkthrough that was there: it was kept as it was.
    Kept { reasons: Vec<String> },
    /// The model CLI could not be used or failed: who was tried, why and what to do, whole (the card shows it, selectable).
    Failed(ModelCliError),
}

impl<W> State<W> {
    /// Whether a run is going on (asked for, or a worker making it).
    pub fn running(&self) -> bool {
        matches!(self, State::Starting { .. } | State::Running { .. })
    }
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// A walkthrough was written: it replaces what the view plays.
    Written,
    /// Two answers failed their checks and a summary was written.
    Summary(Vec<String>),
    /// Two answers failed their checks and the walkthrough that was there was kept.
    Kept(Vec<String>),
    /// The model CLI failed, a cancel not counted.
    Model(ModelCliError),
    /// The model was stopped.
    Cancelled,
    /// A walkthrough file appeared since the view looked: it is read and the person is asked, as they are for any file.
    Existing,
    /// The diff could not be read or the file written.
    Other,
}

#[derive(Clone, Debug)]
pub enum Event<W> {
    /// `change.generate`: a walkthrough is `existing` (replacing it needs the person's say, which is `confirmed`).
    Ask { existing: bool, confirmed: bool },
    /// The worker was started.
    Spawned(W),
    /// The worker said which phase it is in.
    Said(Progress),
    /// The worker ended (or is gone without an end).
    Ended(Ending),
    /// "Cancel".
    Cancel,
    /// The notice's Dismiss.
    Dismiss,
    /// The view was loaded again, refreshed, left, or the window quits: a run is let go of (its worker handed back to be dropped, which stops it, or waited for).
    Dropped,
}

#[derive(Debug)]
pub enum Effect<W> {
    /// Ask first: "Regenerate walkthrough?".
    Confirm,
    /// Start a worker; it comes back as `Spawned`.
    Spawn { replacing: bool },
    /// A run is going on already: nothing was started.
    Refuse,
    /// The stop flag is raised (the library kills the model's process group).
    Stop,
    /// What the view plays is the walkthrough that was written, and the player opens on it.
    Install,
    /// Say what the run left (the toast, from the outcome the driver has): a summary was written.
    SaySummary,
    /// ... the walkthrough that was there was kept.
    SayKept,
    /// ... the model CLI failed: the toast, and the plan of what it would use is found again.
    SayFailed,
    /// ... it was stopped.
    SayCancelled,
    /// ... the generator failed otherwise.
    SayOther,
    /// ... the generator said it kept a walkthrough that was not there: a failure of the generator, not an outcome.
    SayContradiction,
    /// A walkthrough file is there that the view did not have: read it, take it up, ask again.
    Adopt,
    /// A worker nobody waits for any more: dropped (which stops it), or waited for by whoever is quitting.
    Release(W),
}

pub fn step<W>(state: &mut State<W>, event: Event<W>) -> Vec<Effect<W>> {
    match (std::mem::replace(state, State::Idle), event) {
        // ---- asking ----------------------------------------------------------------------------------------------------------------------
        // The person's say is needed to replace a walkthrough: nothing changes until they give it, and what the last run left stays on show.
        (was @ (State::Idle | State::Summary { .. } | State::Kept { .. } | State::Failed(_)), Event::Ask { existing: true, confirmed: false }) => {
            *state = was;
            vec![Effect::Confirm]
        }
        // A new run clears what the one before left.
        (State::Idle | State::Summary { .. } | State::Kept { .. } | State::Failed(_), Event::Ask { existing, .. }) => {
            *state = State::Starting { replacing: existing };
            vec![Effect::Spawn { replacing: existing }]
        }
        (was @ (State::Starting { .. } | State::Running { .. }), Event::Ask { .. }) => {
            *state = was;
            vec![Effect::Refuse]
        }
        (State::Starting { replacing }, Event::Spawned(worker)) => {
            *state = State::Running { worker, replacing, seen: Vec::new(), stopping: false };
            Vec::new()
        }
        // A worker for a run nobody wants (the view let go of it, or it was never asked for) is dropped, and that stops it.
        (was, Event::Spawned(worker)) => {
            *state = was;
            vec![Effect::Release(worker)]
        }
        // ---- going on --------------------------------------------------------------------------------------------------------------------
        (State::Running { worker, replacing, mut seen, stopping }, Event::Said(phase)) => {
            seen.push(phase);
            *state = State::Running { worker, replacing, seen, stopping };
            Vec::new()
        }
        (State::Running { worker, replacing, seen, stopping: false }, Event::Cancel) => {
            *state = State::Running { worker, replacing, seen, stopping: true };
            vec![Effect::Stop]
        }
        // ---- ending ----------------------------------------------------------------------------------------------------------------------
        (State::Running { replacing, .. }, Event::Ended(ending)) => match ending {
            Ending::Written => vec![Effect::Install],
            Ending::Summary(reasons) => {
                *state = State::Summary { reasons };
                vec![Effect::SaySummary]
            }
            Ending::Kept(reasons) if replacing => {
                *state = State::Kept { reasons };
                vec![Effect::SayKept]
            }
            Ending::Kept(_) => vec![Effect::SayContradiction],
            Ending::Model(error) => {
                *state = State::Failed(error);
                vec![Effect::SayFailed]
            }
            Ending::Cancelled => vec![Effect::SayCancelled],
            Ending::Existing => vec![Effect::Adopt],
            Ending::Other => vec![Effect::SayOther],
        },
        // ---- letting go ------------------------------------------------------------------------------------------------------------------
        (State::Running { worker, .. }, Event::Dropped) => vec![Effect::Release(worker)],
        (State::Starting { .. }, Event::Dropped) => Vec::new(),
        (State::Summary { .. } | State::Kept { .. } | State::Failed(_), Event::Dismiss) => Vec::new(),
        // Every pair that is left changes nothing: a phase, an end or a Cancel with no run (or a second Cancel), a Dismiss with nothing to dismiss, a Drop with no run.
        (was, _) => {
            *state = was;
            Vec::new()
        }
    }
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
