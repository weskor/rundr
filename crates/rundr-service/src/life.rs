//! The engine's own life, as one explicit machine: running, draining (taking no new run while it finishes the ones in flight), done.
//!
//! A **handover** (a newer build is taking over) lets the runs in flight finish, up to [`HANDOVER_GRACE`], then releases the lease and exits; a stop from a signal (`hc kill` and `hc server stop` send
//! SIGHUP) or `engine stop` waits only [`STOP_GRACE`]: what is still in flight then is left to the journal, which settles it as "may have been sent" at the next start. Losing the lease (another engine
//! holds it) is the end at once and releases nothing.
//!
//! Pure: the clock and how many runs are in flight are in the events.

use rundr_automations::model::Ms;

/// How long a handover waits for the runs in flight (a send may wait for a person's draft up to a minute, then for the agent).
pub const HANDOVER_GRACE: Ms = 120_000;
/// How long a stop waits.
pub const STOP_GRACE: Ms = 3_000;

/// How the engine ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// Stopped (a signal, `engine stop`).
    Stopped,
    /// Handed over to a newer build.
    Handover,
    /// Another engine holds the lease.
    LeaseLost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Running,
    /// No new run begins; what is in flight is finished. `handover`: a newer build will start when this one is gone.
    Draining { since: Ms, handover: bool },
    Done(Exit),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// `engine stop`, `engine stop --handover`, or a signal (`handover: false`).
    StopAsked { now: Ms, handover: bool },
    /// Time passes: how many runs are in flight.
    Tick { now: Ms, in_flight: usize },
    /// A renewal or a confirmation found the lease with another owner.
    LeaseLost,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Release the lease (only the engine that holds it can).
    Release,
    /// A line for the log.
    Said(String),
    /// Look again at this time.
    Wake(Ms),
}

impl Phase {
    /// Whether a run may begin.
    pub fn takes_runs(&self) -> bool {
        matches!(self, Phase::Running)
    }

    pub fn is_done(&self) -> bool {
        matches!(self, Phase::Done(_))
    }

    pub fn exit(&self) -> Option<Exit> {
        match self {
            Phase::Done(e) => Some(*e),
            _ => None,
        }
    }
}

pub fn step(phase: &mut Phase, event: Event) -> Vec<Effect> {
    let (next, effects) = match (*phase, event) {
        (Phase::Running, Event::StopAsked { now, handover }) => {
            let grace = if handover { HANDOVER_GRACE } else { STOP_GRACE };
            (Phase::Draining { since: now, handover }, vec![Effect::Said(if handover { "handing over to a newer engine: finishing the runs in flight, taking no new one".to_owned() } else { "stopping".to_owned() }), Effect::Wake(now + grace)])
        }
        // A handover asked while a stop is draining: the longer wait is the handover's, but never longer than it was.
        (Phase::Draining { since, .. }, Event::StopAsked { handover: true, .. }) => (Phase::Draining { since, handover: true }, Vec::new()),
        (Phase::Draining { since, handover }, Event::Tick { now, in_flight }) => {
            let grace = if handover { HANDOVER_GRACE } else { STOP_GRACE };
            let exit = if handover { Exit::Handover } else { Exit::Stopped };
            if in_flight == 0 {
                (Phase::Done(exit), vec![Effect::Release, Effect::Said("stopped".to_owned())])
            } else if now.saturating_sub(since) >= grace {
                (Phase::Done(exit), vec![Effect::Release, Effect::Said(format!("stopped with {in_flight} run(s) still in flight: the journal settles them at the next start as \"may have been sent\""))])
            } else {
                (Phase::Draining { since, handover }, vec![Effect::Wake(since + grace)])
            }
        }
        (Phase::Running | Phase::Draining { .. }, Event::LeaseLost) => (Phase::Done(Exit::LeaseLost), vec![Effect::Said("the lease passed to another engine: standing down".to_owned())]),
        (other, _) => (other, Vec::new()),
    };
    *phase = next;
    effects
}
