//! The table of what every terminal shows: what the engine keeps in memory, and the snapshot it writes for a window.
//!
//! Content belongs to the terminal that showed it. The table numbers each showing (so an answer to one that was replaced is refused), holds at most [`MAX_PANELS`] terminals (one that has
//! ended makes room first; with none ended a new terminal is refused, never an old one dropped), takes a show from a terminal only [`MIN_SHOW_GAP_MS`] after its last, and is not kept across a restart of
//! its owner: an old panel would be misleading.
//!
//! **A number is never used twice, not even by two owners one after the other.** A window keeps what a person picked and typed, and the phase (sent, refused), by (terminal, number); a table that began
//! again at 1 would put an old draft or an old "sent" on new content. So the owner gives the table the number to count from ([`Panels::starting_after`]: its start time in ms), and a later owner's
//! numbers are above an earlier one's: the gap bounds what one table numbers in a second (64 terminals, one show each 100 ms: 640) below the 1000 that a second of start time adds.
//!
//! A [`Snapshot`] carries each spec as it was sent; its reader checks it again ([`Entry::checked`]) before drawing, since the file is one any process of the user can write.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Ms;
use crate::answer::Answer;
use crate::machine::{Effect, Event, Refusal, Shown, State, step};
use crate::spec::{Checked, Issue, check_value};

/// How many terminals may have content at once.
pub const MAX_PANELS: usize = 64;
/// How soon a terminal may show again, in ms: a loop of `rundr show` would write the snapshot and wake every window each time. One spec can hold what there is to show.
pub const MIN_SHOW_GAP_MS: Ms = 100;
/// How the words of the refusal of a show that came before [`MIN_SHOW_GAP_MS`] begin: the one refusal that is not final, since it is taken once the gap has passed. The command line tells it from the
/// others by this mark, which the engine's words carry across the socket, and waits the gap out ([`TOO_FAST`] is the engine's and the command line's alone to share).
pub const TOO_FAST: &str = "shown again too fast";
pub const SNAPSHOT_VERSION: u32 = 1;

/// What `rundr show --wait` is told about a terminal's content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "wait", rename_all = "snake_case")]
pub enum Wait {
    /// Nothing is shown: there is nothing to wait for.
    Nothing,
    /// Shown and not answered yet.
    Pending { seq: u64 },
    Answered { seq: u64, answer: Answer },
    /// The terminal ended before an answer came.
    Ended,
}

#[derive(Debug, Default)]
pub struct Panels {
    last_seq: u64,
    by_terminal: BTreeMap<String, State>,
    /// When each terminal showed last, for the ones that did less than [`MIN_SHOW_GAP_MS`] ago: what a clear or an end does not forget.
    recent: BTreeMap<String, Ms>,
}

impl Panels {
    /// An empty table whose first number is above `n`: the owner's start time in ms, so that no number of a table repeats one of an earlier owner's.
    pub fn starting_after(n: u64) -> Panels {
        Panels { last_seq: n, ..Panels::default() }
    }

    /// The terminal shows `spec` (in place of what it showed). `Ok` is the showing's number; `Err` when the table is full of terminals that have not ended.
    pub fn show(&mut self, terminal: &str, spec: Checked, at: Ms) -> Result<u64, String> {
        // A clock that went back lets a show through: the gap is only measured forwards.
        self.recent.retain(|_, before| at >= *before && at - *before < MIN_SHOW_GAP_MS);
        if self.recent.contains_key(terminal) {
            return Err(format!("{TOO_FAST} (within {MIN_SHOW_GAP_MS} ms): put what you have to show in one spec"));
        }
        if !self.by_terminal.contains_key(terminal) && self.by_terminal.len() >= MAX_PANELS {
            let oldest_ended = self.by_terminal.iter().filter(|(_, s)| matches!(s, State::Ended(..))).map(|(t, s)| (s.shown().map_or(0, |x| x.at), t.clone())).min();
            match oldest_ended {
                Some((_, ended)) => self.by_terminal.remove(&ended),
                None => return Err(format!("{MAX_PANELS} terminals are showing something already")),
            };
        }
        self.last_seq += 1;
        let seq = self.last_seq;
        step(self.by_terminal.entry(terminal.to_owned()).or_insert(State::Empty), Event::Show(Shown { seq, at, spec }));
        self.recent.insert(terminal.to_owned(), at);
        Ok(seq)
    }

    /// The person's answer to the showing `seq` of `terminal`.
    pub fn answer(&mut self, terminal: &str, seq: u64, answer: Answer) -> Result<(), Refusal> {
        let Some(state) = self.by_terminal.get_mut(terminal) else { return Err(Refusal::Nothing) };
        match step(state, Event::Answer { seq, answer }).into_iter().next() {
            Some(Effect::Refused(why)) => Err(why),
            Some(Effect::Changed) | None => Ok(()),
        }
    }

    /// Takes the terminal's content away. Whether there was any.
    pub fn clear(&mut self, terminal: &str) -> bool {
        self.by_terminal.remove(terminal).is_some_and(|state| state != State::Empty)
    }

    /// Marks every terminal `live` does not know as ended. Whether anything changed.
    pub fn keep_live(&mut self, live: impl Fn(&str) -> bool) -> bool {
        let mut changed = false;
        for (terminal, state) in &mut self.by_terminal {
            if !live(terminal) {
                changed |= !step(state, Event::Gone).is_empty();
            }
        }
        changed
    }

    pub fn wait(&self, terminal: &str) -> Wait {
        match self.by_terminal.get(terminal) {
            None | Some(State::Empty) => Wait::Nothing,
            Some(State::Shown(shown)) => Wait::Pending { seq: shown.seq },
            Some(State::Answered(shown, answer)) => Wait::Answered { seq: shown.seq, answer: answer.clone() },
            Some(State::Ended(shown, Some(answer))) => Wait::Answered { seq: shown.seq, answer: answer.clone() },
            Some(State::Ended(_, None)) => Wait::Ended,
        }
    }

    pub fn state(&self, terminal: &str) -> Option<&State> {
        self.by_terminal.get(terminal)
    }

    /// Every terminal that has a state, by id.
    pub fn terminals(&self) -> impl Iterator<Item = (&str, &State)> {
        self.by_terminal.iter().map(|(t, s)| (t.as_str(), s))
    }

    pub fn is_empty(&self) -> bool {
        self.by_terminal.is_empty()
    }

    /// What a window draws from: every terminal that shows something, by terminal id.
    pub fn snapshot(&self) -> Snapshot {
        let panels = self
            .by_terminal
            .iter()
            .filter_map(|(terminal, state)| {
                let shown = state.shown()?;
                Some(Entry { terminal: terminal.clone(), seq: shown.seq, at: shown.at, spec: shown.spec.json().clone(), answer: state.answer().cloned(), ended: matches!(state, State::Ended(..)) })
            })
            .collect();
        Snapshot { version: SNAPSHOT_VERSION, panels }
    }
}

/// The table, as written for a window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u32,
    #[serde(default)]
    pub panels: Vec<Entry>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Snapshot { version: SNAPSHOT_VERSION, panels: Vec::new() }
    }
}

/// One terminal's content in a snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The herdr-core terminal that showed it.
    pub terminal: String,
    pub seq: u64,
    pub at: Ms,
    /// The spec as it was sent: never drawn as it is, see [`Entry::checked`].
    pub spec: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
    #[serde(default)]
    pub ended: bool,
}

impl Entry {
    /// The entry's spec, checked again, and its answer if that is one the spec can have: what a view draws. A file that was edited by hand draws nothing it should not.
    pub fn checked(&self) -> Result<(Checked, Option<&Answer>), Vec<Issue>> {
        let spec = check_value(self.spec.clone())?;
        let answer = self.answer.as_ref().filter(|a| a.check(&spec).is_ok());
        Ok((spec, answer))
    }
}
