//! The mark an automation leaves on an agent's terminal, as one explicit state machine (the rule in `docs/architecture.md`): **Clear**, **Waiting** (an automation typed a message and did not
//! press Enter: the line waits in the terminal for the person, and the pane's header says so until it is submitted or cleared), **Sent** (an automation typed a message and pressed Enter: the
//! agent acts on it; the mark stays until the person types there or [`SENT_FOR`] has passed). One instance per terminal, keyed by the terminal's address.
//!
//! What the person typed is read from the bytes of the keystroke ([`Keys::of`]): Enter submits the line; Ctrl-C and Ctrl-U clear it; anything else edits it and leaves the mark. A line the
//! person emptied by backspacing is not noticed (the terminal's input line is the agent's own, rundr does not read it): the mark then stays until Enter or Ctrl-C/Ctrl-U, and says so.
//!
//! [`step`] reads no clock: the poll hands it the time ([`Event::Tick`]).

use std::time::Duration;

/// How long a message that was typed with Enter stays marked.
pub const SENT_FOR: Duration = Duration::from_secs(30 * 60);

/// What the person typed in the terminal, as far as the mark cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys {
    /// Enter: the line is submitted.
    Submit,
    /// Ctrl-C or Ctrl-U: the line is cleared.
    Clear,
    /// Anything else.
    Other,
}

impl Keys {
    /// The bytes of a keystroke or a paste, as the terminal sends them.
    pub fn of(bytes: &[u8]) -> Keys {
        if bytes.contains(&b'\r') || bytes.contains(&b'\n') {
            Keys::Submit
        } else if bytes.contains(&0x03) || bytes.contains(&0x15) {
            Keys::Clear
        } else {
            Keys::Other
        }
    }
}

/// What a terminal carries.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Clear,
    /// A message waits on the input line. `by`: the automation's name; `at`: when it was typed (ms).
    Waiting { by: String, at: i64 },
    /// A message was typed and sent.
    Sent { by: String, at: i64 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// An automation typed a message (`enter`: and pressed Enter).
    Typed { by: String, at: i64, enter: bool },
    /// The person typed in the terminal.
    Person(Keys),
    /// The terminal is gone.
    Gone,
    /// The poll's turn: `now` in ms.
    Tick { now: i64 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// What the page, the sidebar and the pane's header draw changed.
    Redraw,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let before = state.clone();
    let taken = std::mem::take(state);
    let next = match (taken, event) {
        (_, Event::Typed { by, at, enter: false }) => State::Waiting { by, at },
        (_, Event::Typed { by, at, enter: true }) => State::Sent { by, at },
        (State::Waiting { .. }, Event::Person(Keys::Submit | Keys::Clear)) => State::Clear,
        (State::Sent { .. }, Event::Person(_)) => State::Clear,
        (State::Sent { at, .. }, Event::Tick { now }) if now - at >= SENT_FOR.as_millis() as i64 => State::Clear,
        (_, Event::Gone) => State::Clear,
        (other, _) => other,
    };
    let changed = before != next;
    *state = next;
    if changed { vec![Effect::Redraw] } else { Vec::new() }
}

impl State {
    /// The pane header's words, while a typed line waits for the person.
    pub fn header(&self) -> Option<&'static str> {
        matches!(self, State::Waiting { .. }).then_some("Automation typed a message \u{b7} press Enter to send or clear it")
    }

    /// The automation that left the mark and when, for a tooltip.
    pub fn by(&self) -> Option<(&str, i64, bool)> {
        match self {
            State::Clear => None,
            State::Waiting { by, at } => Some((by, *at, false)),
            State::Sent { by, at } => Some((by, *at, true)),
        }
    }
}
