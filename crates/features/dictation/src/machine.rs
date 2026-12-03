//! The dictation machine: explicit phases, one transition function, no thread, no clock of its own. Adapted from OpenCode's (`features/dictation/src/machine.rs`, MIT, `THIRD_PARTY_NOTICES.md`), with
//! the phases the app names: **idle → listening → transcribing → inserting → idle**, or **failed**.
//!
//! - A press starts listening (Hex is asked for the microphone: `ready` says it has answered). **Listening is the one phase in which the microphone is on** ([`Phase::is_recording`]): the
//!   mic and the pane header say "recording" in it and in no other. The phase carries what its end needs: when it began, the key that started it while that key is still down (`held`: its
//!   release ends the recording, nothing else's does), and the place the keyboard was in (`place`).
//! - Holding the key past [`HOLD`] is push-to-talk: the release ends it; a shorter press leaves it listening until the next press. A key repeating while held is not a press.
//! - Everything else that ends a recording is an event too: a second press, Escape, the window losing focus, Dictation being turned off or the app quitting ([`Event::Halt`]), the keyboard
//!   leaving the place the recording began in (the pane closed, another pane or view in front: [`Event::Moved`]), Hex failing, and the clock: a recording is bounded by the person's
//!   maximum (`Event::Tick { max }`), whatever else happens.
//! - Stopped, the words are awaited (**transcribing**) for at most [`FINISH_LIMIT`]; when they come the host puts them in (**inserting**) and says how that went.
//! - What went wrong is **failed** until the next press or Escape.

use super::Problem;
use rune::Key;

/// Holding the key longer than this is push-to-talk: the recording ends when it comes up.
pub const HOLD: f64 = 0.3;
/// How long the words may take after the stop: Hex transcribes on this computer, a long dictation in seconds.
pub const FINISH_LIMIT: f64 = 30.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    /// The microphone is on (or Hex is being asked for it). Began at `since` (the machine's seconds); `held`: the key that started it, while it is still down; `place`: where the
    /// keyboard was (the focused terminal's slot, none in a view that has no pane).
    Listening { attempt: u64, ready: bool, since: f64, held: Option<Key>, place: Option<String> },
    /// Stopped at `stopped` (the machine's seconds); the words are coming.
    Transcribing { attempt: u64, stopped: f64 },
    /// The words are being put in.
    Inserting { attempt: u64 },
    Failed(Problem),
}

impl Phase {
    /// The microphone is on: exactly the listening phase. What says "recording" reads this and nothing else.
    pub fn is_recording(&self) -> bool {
        matches!(self, Phase::Listening { .. })
    }
}

/// Why the window ends what it is doing without being asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Halt {
    /// The window lost the keyboard focus: a key's release would go to another program.
    Focus,
    /// Dictation was turned off in Settings.
    Off,
    /// The app is closing.
    Quit,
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
    /// The key (`Some`: it may be held) or the mic button (`None`) went down, with the keyboard at `place`.
    Press { now: f64, key: Option<Key>, place: Option<String> },
    /// The key went down again without coming up: the system's auto-repeat, which presses nothing.
    Repeat,
    /// A key came up.
    Release { key: Key, now: f64 },
    Escape,
    /// The poll's turn; `max` is the longest a recording may be on, in seconds.
    Tick { now: f64, max: f64 },
    /// The keyboard is at `place` now: a recording began somewhere else.
    Moved { place: Option<String> },
    /// The window ends what it is doing: the microphone goes off.
    Halt(Halt),
    Heard { attempt: u64, heard: Heard },
    /// The host put the words in (`None`) or could not (the problem).
    Inserted(Option<Problem>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Start Hex's thread for this attempt.
    Start(u64),
    /// Tell it to stop and hand over the words.
    Stop,
    /// Tell it to throw the recording away.
    Cancel,
    /// Put these words where the person is.
    Insert(String),
    /// The recording was ended for being on this many seconds: say so.
    Limit(f64),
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

/// A key is the same key coming up as it went down: letters by their letter (Shift changes the case), any other by equality.
pub(crate) fn same_key(a: &Key, b: &Key) -> bool {
    let letter = |k: &Key| match k {
        Key::Command(c) => Some(c.to_ascii_lowercase()),
        Key::Text(t) if t.chars().count() == 1 => t.chars().next().map(|c| c.to_ascii_lowercase()),
        _ => None,
    };
    match (letter(a), letter(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

impl Machine {
    pub fn attempt(&self) -> Option<u64> {
        phase_attempt(&self.phase)
    }

    /// A recording is on, or its words are coming or going in.
    pub fn busy(&self) -> bool {
        self.attempt().is_some()
    }

    /// The microphone is on.
    pub fn is_recording(&self) -> bool {
        self.phase.is_recording()
    }

    /// The key that started a recording is still down (a release ends it).
    pub fn holding(&self) -> bool {
        matches!(self.phase, Phase::Listening { held: Some(_), .. })
    }

    /// `key` coming up would be the release of the key that started the recording.
    pub fn holds(&self, key: &Key) -> bool {
        matches!(&self.phase, Phase::Listening { held: Some(held), .. } if same_key(held, key))
    }

    /// Whether [`Event::Tick`] at `now` would change anything (so the poll leaves the state alone otherwise).
    pub fn tick_due(&self, now: f64, max: f64) -> bool {
        match self.phase {
            Phase::Listening { since, .. } => now >= since + max,
            Phase::Transcribing { stopped, .. } => now >= stopped + FINISH_LIMIT,
            _ => false,
        }
    }

    /// One step: the new phase is `self.phase`; what to do about it is returned.
    pub fn step(&mut self, event: Event) -> Vec<Effect> {
        let phase = std::mem::replace(&mut self.phase, Phase::Idle);
        match (phase, event) {
            (Phase::Idle | Phase::Failed(_), Event::Press { now, key, place }) => {
                self.attempts += 1;
                self.phase = Phase::Listening { attempt: self.attempts, ready: false, since: now, held: key, place };
                vec![Effect::Start(self.attempts)]
            }
            (Phase::Listening { attempt, .. }, Event::Press { now, .. }) => {
                self.phase = Phase::Transcribing { attempt, stopped: now };
                vec![Effect::Stop]
            }
            // The key that started it came up: a hold past `HOLD` was push-to-talk; a shorter one leaves it listening, to be ended by the next press. Any other key's release is not ours.
            (Phase::Listening { attempt, ready, since, held: Some(held), place }, Event::Release { key, now }) if same_key(&held, &key) => {
                if now - since >= HOLD {
                    self.phase = Phase::Transcribing { attempt, stopped: now };
                    vec![Effect::Stop]
                } else {
                    self.phase = Phase::Listening { attempt, ready, since, held: None, place };
                    Vec::new()
                }
            }
            (Phase::Listening { .. } | Phase::Transcribing { .. }, Event::Escape) => vec![Effect::Cancel],
            (Phase::Failed(_), Event::Escape) => Vec::new(),
            // The keyboard is not where the recording began (its pane closed, another has the keyboard, a view with no pane is in front): nothing shows the recording any more, so it ends.
            (Phase::Listening { place, .. }, Event::Moved { place: now }) if place != now => vec![Effect::Cancel],
            (Phase::Listening { .. } | Phase::Transcribing { .. }, Event::Halt(_)) => vec![Effect::Cancel],
            // The person's longest recording: it ends as a release would (what was said is put in) and the person is told.
            (Phase::Listening { attempt, since, .. }, Event::Tick { now, max }) if now >= since + max => {
                self.phase = Phase::Transcribing { attempt, stopped: now };
                vec![Effect::Stop, Effect::Limit(max)]
            }
            (Phase::Transcribing { stopped, .. }, Event::Tick { now, .. }) if now >= stopped + FINISH_LIMIT => {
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
                    (Phase::Listening { attempt, since, held, place, .. }, Heard::Ready) => {
                        self.phase = Phase::Listening { attempt, ready: true, since, held, place };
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
