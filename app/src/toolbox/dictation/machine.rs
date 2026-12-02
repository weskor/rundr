//! The dictation machine: explicit phases, one transition function, no thread, no clock of its own. Adapted from OpenCode's (`features/dictation/src/machine.rs`, MIT, `THIRD_PARTY_NOTICES.md`), with
//! the phases the app names: **idle → listening → transcribing → inserting → idle**, or **failed**.
//!
//! - A press starts listening (Hex is asked for the microphone: `ready` says it has answered). Holding the key past [`HOLD`] is push-to-talk: the release ends it; a shorter press leaves it
//!   listening until the next press. Escape throws the recording away.
//! - Stopped, the words are awaited (**transcribing**) for at most [`FINISH_LIMIT`]; when they come the host puts them in (**inserting**) and says how that went.
//! - What went wrong is **failed** until the next press or Escape.

use super::Problem;

/// Holding the key longer than this is push-to-talk: the recording ends when it comes up.
pub const HOLD: f64 = 0.3;
/// How long the words may take after the stop: Hex transcribes on this computer, a long dictation in seconds.
pub const FINISH_LIMIT: f64 = 30.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    /// Hex is starting or recording. `hold`: when the key that started it went down, while it is still held.
    Listening { attempt: u64, ready: bool, hold: Option<f64> },
    /// Stopped at `stopped` (the machine's seconds); the words are coming.
    Transcribing { attempt: u64, stopped: f64 },
    /// The words are being put in.
    Inserting { attempt: u64 },
    Failed(Problem),
}

/// What Hex's thread said.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// Hex is recording.
    Ready,
    /// The finished transcript.
    Words(String),
    Failed(Problem),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The key (or the mic button) went down; `held`: it is a key, which may be held.
    Press { now: f64, held: bool },
    Release { now: f64 },
    Escape,
    Tick { now: f64 },
    Heard { attempt: u64, heard: Heard },
    /// The host put the words in (`None`) or could not (the problem).
    Inserted(Option<Problem>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Start Hex's thread for this attempt.
    Start(u64),
    /// Tell it to stop and hand over the words.
    Stop,
    /// Tell it to throw the recording away.
    Cancel,
    /// Put these words where the person is.
    Insert(String),
}

/// The next attempt's number is the machine's own count.
pub struct Machine {
    pub phase: Phase,
    attempts: u64,
}

impl Default for Machine {
    fn default() -> Self {
        Machine { phase: Phase::Idle, attempts: 0 }
    }
}

impl Machine {
    pub fn attempt(&self) -> Option<u64> {
        match &self.phase {
            Phase::Listening { attempt, .. } | Phase::Transcribing { attempt, .. } | Phase::Inserting { attempt } => Some(*attempt),
            Phase::Idle | Phase::Failed(_) => None,
        }
    }

    /// The microphone is open (or opening).
    #[cfg(test)]
    pub fn listening(&self) -> bool {
        matches!(self.phase, Phase::Listening { .. })
    }

    /// A recording is on, or its words are coming or going in.
    pub fn busy(&self) -> bool {
        self.attempt().is_some()
    }

    /// The key that started a recording is still down (a release ends it).
    pub fn holding(&self) -> bool {
        matches!(self.phase, Phase::Listening { hold: Some(_), .. })
    }

    /// Whether [`Event::Tick`] at `now` would change anything (so the poll leaves the state alone otherwise).
    pub fn tick_due(&self, now: f64) -> bool {
        matches!(self.phase, Phase::Transcribing { stopped, .. } if now >= stopped + FINISH_LIMIT)
    }

    /// One step: the new phase is `self.phase`; what to do about it is returned.
    pub fn step(&mut self, event: Event) -> Vec<Effect> {
        let phase = std::mem::replace(&mut self.phase, Phase::Idle);
        match (phase, event) {
            (Phase::Idle | Phase::Failed(_), Event::Press { now, held }) => {
                self.attempts += 1;
                self.phase = Phase::Listening { attempt: self.attempts, ready: false, hold: held.then_some(now) };
                vec![Effect::Start(self.attempts)]
            }
            (Phase::Listening { attempt, .. }, Event::Press { now, .. }) => {
                self.phase = Phase::Transcribing { attempt, stopped: now };
                vec![Effect::Stop]
            }
            // A hold past `HOLD` was push-to-talk; a shorter one leaves it listening, to be ended by the next press.
            (Phase::Listening { attempt, hold: Some(at), .. }, Event::Release { now }) if now - at >= HOLD => {
                self.phase = Phase::Transcribing { attempt, stopped: now };
                vec![Effect::Stop]
            }
            (Phase::Listening { attempt, ready, hold: Some(_) }, Event::Release { .. }) => {
                self.phase = Phase::Listening { attempt, ready, hold: None };
                Vec::new()
            }
            (Phase::Listening { .. } | Phase::Transcribing { .. }, Event::Escape) => vec![Effect::Cancel],
            (Phase::Failed(_), Event::Escape) => Vec::new(),
            (phase @ Phase::Transcribing { .. }, Event::Press { .. }) => {
                // While the words come, a press waits for them.
                self.phase = phase;
                Vec::new()
            }
            (Phase::Transcribing { stopped, .. }, Event::Tick { now }) if now >= stopped + FINISH_LIMIT => {
                self.phase = Phase::Failed(Problem::says("Hex took too long to answer"));
                vec![Effect::Cancel]
            }
            (Phase::Inserting { .. }, Event::Inserted(None)) => Vec::new(),
            (Phase::Inserting { .. }, Event::Inserted(Some(why))) => {
                self.phase = Phase::Failed(why);
                Vec::new()
            }
            (phase, Event::Heard { attempt, heard }) => {
                if phase_attempt(&phase) != Some(attempt) {
                    // A late answer of a recording that was ended.
                    self.phase = phase;
                    return Vec::new();
                }
                match (phase, heard) {
                    (Phase::Listening { attempt, hold, .. }, Heard::Ready) => {
                        self.phase = Phase::Listening { attempt, ready: true, hold };
                        Vec::new()
                    }
                    (phase, Heard::Ready) => {
                        self.phase = phase;
                        Vec::new()
                    }
                    (Phase::Listening { attempt, .. } | Phase::Transcribing { attempt, .. }, Heard::Words(words)) => {
                        self.phase = Phase::Inserting { attempt };
                        vec![Effect::Insert(words)]
                    }
                    (phase, Heard::Words(_)) => {
                        self.phase = phase;
                        Vec::new()
                    }
                    (_, Heard::Failed(why)) => {
                        self.phase = Phase::Failed(why);
                        Vec::new()
                    }
                }
            }
            (phase, _) => {
                self.phase = phase;
                Vec::new()
            }
        }
    }
}

fn phase_attempt(phase: &Phase) -> Option<u64> {
    match phase {
        Phase::Listening { attempt, .. } | Phase::Transcribing { attempt, .. } | Phase::Inserting { attempt } => Some(*attempt),
        Phase::Idle | Phase::Failed(_) => None,
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod table_tests;
