//! Whether the uncommitted changes a view shows are what the disk has, as one explicit state machine (the rule in `docs/architecture.md`).
//!
//! **Fresh** (the changes shown were read at a fingerprint, `shown`, which is none until a look first says what the tree is), **Behind** (a look found the tree at another
//! fingerprint: a reload is wanted, and waits while a composer, a selection or a panel is open) and **Reloading** (a reload is out). It was `shown`, `behind` and `reloading`,
//! of which "reloading without being behind" and "a fingerprint that is shown while the view is behind" were two ways to say the same thing twice.
//!
//! A look that comes back while a reload is out says nothing: the reload takes the fingerprint before it reads, so a change made while it reads is another look's.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Fresh { shown: Option<u64> },
    Behind,
    Reloading,
}

impl Default for State {
    fn default() -> State {
        State::Fresh { shown: None }
    }
}

impl State {
    /// The disk is no longer what is shown and a reload is wanted.
    pub fn behind(&self) -> bool {
        matches!(self, State::Behind)
    }

    /// Hears `event`; what it asks for.
    pub fn send(&mut self, event: Event) -> Vec<Effect> {
        step(self, event)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A look found the tree at fingerprint `print`.
    Saw { print: u64 },
    /// A press asks to read the disk again whatever the looks said.
    Disagree,
    /// The poll asks whether a reload may go ahead; `blocked`: a composer, a selection or a panel is open (the chip's press is never blocked).
    Wanted { blocked: bool },
    /// The view shows changes read at `print` (a pick read them, a reload came back, or one failed and what the last look saw stands).
    Shown { print: Option<u64> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Read the changes again on a worker.
    Reload,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (*state, event) {
        (State::Fresh { shown: None }, Event::Saw { print }) => {
            *state = State::Fresh { shown: Some(print) };
            Vec::new()
        }
        (State::Fresh { shown: Some(shown) }, Event::Saw { print }) if shown != print => {
            *state = State::Behind;
            Vec::new()
        }
        (State::Fresh { .. }, Event::Disagree) => {
            *state = State::Behind;
            Vec::new()
        }
        (State::Behind, Event::Wanted { blocked: false }) => {
            *state = State::Reloading;
            vec![Effect::Reload]
        }
        (_, Event::Shown { print }) => {
            *state = State::Fresh { shown: print };
            Vec::new()
        }
        // Every pair that is left changes nothing: a look of the same fingerprint, a look while behind or reloading, a press while behind or reloading, a reload that
        // is blocked or not wanted.
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[path = "fresh_tests.rs"]
mod tests;
