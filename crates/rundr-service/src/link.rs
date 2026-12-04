//! The engine's connection to herdr-core, as one explicit machine: away (and why, and when it looks again), connecting, up.
//!
//! **The engine never starts the core.** `hc connect` starts one when none runs (measured on 0.1.22), so the driver probes the core's socket first ([`rundr_core::core_bin::listening`]) and only connects
//! when something listens. Why: an engine has nothing to do without agents; starting a core on login is a decision (`hc server start`, a unit that `Wants=` it), and `hc server stop` is the person's way
//! to end everything, which an engine that started the core again would undo. When the core goes away (stop, restart, a crash) the engine keeps its state and looks again with a capped back-off; a run that
//! was being made when it went is settled by the journal, not by a retry.
//!
//! Pure: the clock and the probe's answer are in the events.

use rundr_automations::model::Ms;

/// The first wait before looking again, doubling to [`WAIT_MAX`].
pub const WAIT_FIRST: Ms = 2_000;
pub const WAIT_MAX: Ms = 30_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// No connection: why, since when, how many tries failed in a row, and when the next is.
    Away { why: String, since: Ms, failures: u32, next: Ms },
    /// A worker is connecting.
    Connecting { since: Ms, failures: u32 },
    /// Connected to the core `id` (version `version`).
    Up { id: String, version: String, since: Ms },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Time passes. `listening`: whether a core listens, asked only when the machine wanted to know ([`State::wants_probe`]); none: it cannot be told.
    Tick { now: Ms, listening: Option<bool> },
    /// The worker's connection ended.
    Connected { now: Ms, core: Result<(String, String), String> },
    /// The connection dropped, or the event stream ended.
    Lost { now: Ms, why: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Connect on a worker, and answer with [`Event::Connected`].
    Connect,
    /// Look again at this time.
    Wake(Ms),
    /// A line for the log.
    Said(String),
}

impl State {
    /// The machine at the start: it has not tried yet.
    pub fn start(now: Ms) -> State {
        State::Away { why: "not connected yet".to_owned(), since: now, failures: 0, next: now }
    }

    /// Whether the driver should look for a core now (it asks only then: a probe is a socket connection).
    pub fn wants_probe(&self, now: Ms) -> bool {
        matches!(self, State::Away { next, .. } if now >= *next)
    }

    pub fn is_up(&self) -> bool {
        matches!(self, State::Up { .. })
    }

    /// The next time the machine wants to be ticked.
    pub fn wake(&self) -> Option<Ms> {
        match self {
            State::Away { next, .. } => Some(*next),
            _ => None,
        }
    }
}

fn wait(failures: u32) -> Ms {
    (WAIT_FIRST << failures.min(4)).min(WAIT_MAX)
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let taken = state.clone();
    let (next, effects) = match (taken, event) {
        (State::Away { next, failures, since, .. }, Event::Tick { now, listening }) if now >= next => match listening {
            Some(false) => {
                let at = now + wait(failures);
                (State::Away { why: "herdr-core is not running: waiting for it (the engine does not start one)".to_owned(), since, failures: failures.saturating_add(1), next: at }, vec![Effect::Wake(at)])
            }
            _ => (State::Connecting { since: now, failures }, vec![Effect::Connect]),
        },
        (State::Connecting { failures, .. }, Event::Connected { now, core }) => match core {
            Ok((id, version)) => (State::Up { id: id.clone(), version: version.clone(), since: now }, vec![Effect::Said(format!("connected to herdr-core {version} ({id})"))]),
            Err(why) => {
                let at = now + wait(failures);
                (State::Away { why: why.clone(), since: now, failures: failures.saturating_add(1), next: at }, vec![Effect::Said(format!("could not connect to herdr-core: {why}; looking again in {} s", wait(failures) / 1000)), Effect::Wake(at)])
            }
        },
        (State::Up { .. }, Event::Lost { now, why }) => {
            let at = now + WAIT_FIRST;
            (State::Away { why: why.clone(), since: now, failures: 0, next: at }, vec![Effect::Said(format!("lost herdr-core: {why}; its terminals keep running, looking again")), Effect::Wake(at)])
        }
        (State::Connecting { failures, .. }, Event::Lost { now, why }) => {
            let at = now + wait(failures);
            (State::Away { why, since: now, failures: failures.saturating_add(1), next: at }, vec![Effect::Wake(at)])
        }
        (other, _) => (other, Vec::new()),
    };
    *state = next;
    effects
}
