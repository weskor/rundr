//! The scroll the Settings page owes a row a search, the palette or a link asked for (`app.settings:walkthrough-model`), as one explicit state machine (the rule in
//! `docs/architecture.md`): **None**, or **To** a key, which waits until the page has laid that key out and then scrolls to it, once. [`step`] returns the scroll for the
//! caller to make ([`Effect`]); the page reports what it laid out ([`Event::Laid`]).
//!
//! It was an `Option<String>` that `close_settings` never cleared and `open_settings(None)` never touched: a reveal asked for and the page closed before layout scrolled to
//! that row the next time the page was opened, whatever that time was for. [`Event::Leave`] ends it, and the page sends it whenever it opens or closes.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    None,
    /// The page is to scroll to this key once it is laid out.
    To(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A row or an anchor is wanted on screen.
    To(String),
    /// The page laid out this key.
    Laid(String),
    /// The page opened or closed: a scroll asked for before is not wanted now.
    Leave,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Scroll this key to the middle of the page.
    Center(String),
}

impl State {
    /// The key the page is waiting to scroll to.
    pub fn target(&self) -> Option<&str> {
        match self {
            State::To(key) => Some(key),
            State::None => None,
        }
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (std::mem::take(state), event) {
        (_, Event::To(key)) => {
            *state = State::To(key);
            Vec::new()
        }
        (State::To(want), Event::Laid(key)) if want == key => vec![Effect::Center(key)],
        (_, Event::Leave) => Vec::new(),
        // A key laid out that is not the one waited for, or one when nothing is: nothing to do, and what was waited for is still waited for.
        (old, Event::Laid(_)) => {
            *state = old;
            Vec::new()
        }
    }
}

#[cfg(test)]
#[path = "scroll_tests.rs"]
mod tests;
