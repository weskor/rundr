//! The shortcut recorder of Settings › Shortcuts as one explicit state machine (the rule in `docs/architecture.md`; the shape of OpenCode's Shortcuts page,
//! `features/settings/src/pages/shortcuts.rs`: its Idle, Saved and Recording states). [`State`] says what the page is doing about a key and what it says about the
//! last change, together, because the two were one thing all along: a refusal is "still recording, and this is why"; a clash is "stopped, and this is the question".
//! [`step`] takes an [`Event`] and returns the [`Effect`]s the page runs (take the keyboard off the controls, change the keys file); what those came to arrives as an
//! event again ([`Event::Applied`], [`Event::Clashed`], [`Event::Declined`]). Nothing here reads a key, a file or a clock.
//!
//! Before this, the page held a `capture` and a `notice` as two fields written by nine functions. That allowed a line that no row showed (the two that were about the
//! whole page carried the row id `""`), a failure to write `keys.json` overwritten by "done" a moment later, and a line left under a row after the recording had moved.

use crate::keyedit::{MAX_STROKES, Stroke};

/// What a line says it is about: a command's row, or the whole page (Reset all).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum At {
    Row(String),
    Page,
}

/// What a line under a row says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Done(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Nothing is being recorded and nothing is said.
    Idle,
    /// Nothing is being recorded; `line` is what the last change said, under `at`.
    Said { at: At, line: Line },
    /// The next keys become command `id`'s: the key whose words are `replacing` (or none: one more), the strokes typed so far.
    Recording { id: String, replacing: Option<String>, strokes: Vec<Stroke> },
    /// Still recording; the last try was refused, and `why` is said under the row.
    Refused { id: String, replacing: Option<String>, strokes: Vec<Stroke>, why: String },
    /// A key another command has: give it over? (`title` is that command, `key` the key as the person writes it.)
    Clash { id: String, title: String, key: String, strokes: Vec<Stroke>, replacing: Option<String> },
    /// "Reset all" was pressed: the page asks before every key goes back to its shipped one.
    Asking,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A key chip, the `+` or the empty row's chip of command `id` was pressed: `replacing` the key whose words these are, or one more key.
    Press { id: String, replacing: Option<String> },
    /// Escape while recording.
    Escape,
    /// A bare Backspace or Delete while recording: the last stroke goes; with none left, the key being replaced goes.
    Erase,
    /// A bare Enter with strokes typed: take them as they are.
    Commit,
    /// A key press. `leader`: the strokes with it start a longer sequence of the Changes view, so recording goes on for the next key.
    Stroke { stroke: Stroke, leader: bool },
    /// The trash button of the key being replaced.
    Unbind { id: String, words: String },
    /// A row's reset button.
    Reset { id: String },
    /// "Reset all": the page asks first ([`State::Asking`]).
    ResetAll,
    /// "Reset all shortcuts" of that question.
    ConfirmResetAll,
    /// "Reassign" of a clash.
    Reassign,
    /// The line is dismissed: the clash's Cancel, or Escape with nothing being recorded.
    Dismiss,
    /// The page was opened or closed, or went to another section: no recording survives it.
    Leave,
    /// An edit was made and written: what it said.
    Applied { at: At, said: String },
    /// The edit would take a key another command has.
    Clashed { title: String, key: String },
    /// The edit was refused, or could not be written.
    Declined { at: At, why: String },
}

/// A change to the person's keys file.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Set { id: String, replacing: Option<String>, strokes: Vec<Stroke>, reassign: bool },
    Remove { id: String, words: String },
    ResetOne { id: String },
    ResetAll,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Nothing holds the keyboard now, so every key reaches the recorder (a focused button would take Space and Enter).
    Blur,
    /// Make this edit, write it and put it to work; answer with [`Event::Applied`], [`Event::Clashed`] or [`Event::Declined`].
    Edit(Edit),
}

impl State {
    /// The keys are being taken for a command: its id, the key it replaces, what has been typed.
    pub fn recording(&self) -> Option<(&str, Option<&str>, &[Stroke])> {
        match self {
            State::Recording { id, replacing, strokes } | State::Refused { id, replacing, strokes, .. } => Some((id, replacing.as_deref(), strokes)),
            State::Idle | State::Said { .. } | State::Clash { .. } | State::Asking => None,
        }
    }

    /// What is said under the row `id`, and how.
    pub fn line_of(&self, id: &str) -> Option<Notice<'_>> {
        match self {
            State::Said { at: At::Row(row), line } if row == id => Some(Notice::Said(line)),
            State::Refused { id: row, why, .. } if row == id => Some(Notice::Why(why)),
            State::Clash { id: row, title, key, .. } if row == id => Some(Notice::Clash { title, key }),
            _ => None,
        }
    }

    /// The command the recorder is about (recording it, saying something under it, asking about its clash).
    pub fn subject(&self) -> Option<&str> {
        match self {
            State::Said { at: At::Row(id), .. } | State::Recording { id, .. } | State::Refused { id, .. } | State::Clash { id, .. } => Some(id),
            State::Said { at: At::Page, .. } | State::Idle | State::Asking => None,
        }
    }

    /// What is said about the whole page.
    pub fn page_line(&self) -> Option<&Line> {
        match self {
            State::Said { at: At::Page, line } => Some(line),
            _ => None,
        }
    }

    /// Something is said somewhere (Escape takes it away before it leaves the page).
    pub fn says(&self) -> bool {
        matches!(self, State::Said { .. } | State::Refused { .. } | State::Clash { .. })
    }
}

/// A line to draw under a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice<'a> {
    Said(&'a Line),
    Why(&'a str),
    Clash { title: &'a str, key: &'a str },
}

impl Notice<'_> {
    /// The words of the line and whether they are a refusal (the danger ink) or a report (muted): the one text the Settings page and the command palette both show.
    pub fn words(&self) -> (String, bool) {
        match self {
            Notice::Said(Line::Done(words)) => (words.clone(), false),
            Notice::Said(Line::Failed(words)) => (words.clone(), true),
            Notice::Why(words) => ((*words).to_owned(), true),
            Notice::Clash { title, key } => (format!("{key} is already {title}. Give it to this command instead?"), true),
        }
    }
}

/// What a key's place says while it records: the keys typed so far (`Press keys…` before the first).
pub fn record_words(strokes: &[Stroke]) -> String {
    if strokes.is_empty() { "Press keys\u{2026}".to_owned() } else { format!("{} \u{2026}", strokes.iter().map(|s| s.token.clone().unwrap_or_else(|| s.chord.label())).collect::<Vec<_>>().join(" ")) }
}

/// The strokes after a refusal: the last one is what was refused, so it goes; a single stroke leaves nothing.
fn trimmed(mut strokes: Vec<Stroke>) -> Vec<Stroke> {
    strokes.pop();
    strokes
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let old = std::mem::replace(state, State::Idle);
    let set = |id: String, replacing: Option<String>, strokes: Vec<Stroke>, reassign: bool| Effect::Edit(Edit::Set { id, replacing, strokes, reassign });
    match (old, event) {
        // A chip: the one being recorded stops, any other starts.
        (State::Recording { id: now, replacing: was, .. } | State::Refused { id: now, replacing: was, .. }, Event::Press { id, replacing }) if now == id && was == replacing => Vec::new(),
        (_, Event::Press { id, replacing }) => {
            *state = State::Recording { id, replacing, strokes: Vec::new() };
            vec![Effect::Blur]
        }
        (State::Recording { .. } | State::Refused { .. }, Event::Escape) => Vec::new(),
        (State::Recording { id, replacing, mut strokes }, Event::Erase) => match (strokes.pop(), replacing) {
            (Some(_), replacing) => {
                *state = State::Recording { id, replacing, strokes };
                Vec::new()
            }
            (None, Some(words)) => vec![Effect::Edit(Edit::Remove { id, words })],
            (None, None) => {
                *state = State::Recording { id, replacing: None, strokes };
                Vec::new()
            }
        },
        (State::Refused { id, replacing, mut strokes, why }, Event::Erase) => match (strokes.pop(), replacing) {
            (Some(_), replacing) => {
                *state = State::Refused { id, replacing, strokes, why };
                Vec::new()
            }
            (None, Some(words)) => vec![Effect::Edit(Edit::Remove { id, words })],
            (None, None) => {
                *state = State::Refused { id, replacing: None, strokes, why };
                Vec::new()
            }
        },
        (State::Recording { id, replacing, strokes } | State::Refused { id, replacing, strokes, .. }, Event::Commit) if !strokes.is_empty() => {
            *state = State::Recording { id: id.clone(), replacing: replacing.clone(), strokes: strokes.clone() };
            vec![set(id, replacing, strokes, false)]
        }
        (State::Recording { id, replacing, mut strokes } | State::Refused { id, replacing, mut strokes, .. }, Event::Stroke { stroke, leader }) => {
            strokes.push(stroke);
            // A sequence that is not finished (and has room for another stroke) goes on; anything else is taken as typed.
            let more = leader && strokes.len() < MAX_STROKES;
            *state = State::Recording { id: id.clone(), replacing: replacing.clone(), strokes: strokes.clone() };
            if more { Vec::new() } else { vec![set(id, replacing, strokes, false)] }
        }
        (_, Event::Unbind { id, words }) => vec![Effect::Edit(Edit::Remove { id, words })],
        (_, Event::Reset { id }) => vec![Effect::Edit(Edit::ResetOne { id })],
        (_, Event::ResetAll) => {
            *state = State::Asking;
            Vec::new()
        }
        (State::Asking, Event::ConfirmResetAll) => vec![Effect::Edit(Edit::ResetAll)],
        (State::Clash { id, strokes, replacing, .. }, Event::Reassign) => {
            *state = State::Recording { id: id.clone(), replacing: replacing.clone(), strokes: strokes.clone() };
            vec![set(id, replacing, strokes, true)]
        }
        (State::Said { .. } | State::Clash { .. } | State::Asking, Event::Dismiss) => Vec::new(),
        (State::Refused { id, replacing, strokes, .. }, Event::Dismiss) => {
            *state = State::Recording { id, replacing, strokes };
            Vec::new()
        }
        (_, Event::Leave) => Vec::new(),
        (_, Event::Applied { at, said }) => {
            *state = State::Said { at, line: Line::Done(said) };
            Vec::new()
        }
        (State::Recording { id, replacing, strokes } | State::Refused { id, replacing, strokes, .. }, Event::Clashed { title, key }) => {
            *state = State::Clash { id, title, key, strokes, replacing };
            Vec::new()
        }
        (State::Recording { id, replacing, strokes } | State::Refused { id, replacing, strokes, .. }, Event::Declined { at: At::Row(_), why }) => {
            // Still recording: the next key tries again.
            *state = State::Refused { id, replacing, strokes: trimmed(strokes), why };
            Vec::new()
        }
        (_, Event::Declined { at, why }) => {
            *state = State::Said { at, line: Line::Failed(why) };
            Vec::new()
        }
        // Every pair that is left changes nothing: a key with nothing to record, a Reassign with no clash, a Dismiss with nothing said, a Clashed with no try behind it.
        (old, _) => {
            *state = old;
            Vec::new()
        }
    }
}

#[cfg(test)]
#[path = "recorder_tests.rs"]
mod tests;
