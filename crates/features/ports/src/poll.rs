//! When the window looks for ports: one explicit state machine, a look at most every [`EVERY`] seconds, only while the window is shown, one at a time.
//!
//! ```text
//! Resting{due} --Tick at or after due--> Looking [Look] --Answered--> Resting{now + EVERY}
//! Hidden: no look is started, nothing is asked for            HiddenLooking: the look that was out when the window was hidden; its answer ends it
//! ```
//!
//! Nothing here reads the clock (`now` comes in an event), starts a thread or touches the disk: the driver (`lib.rs`) runs [`Effect::Look`]. There is no timer of its own: the window's one-second
//! poll is the clock, so a hidden or idle window wakes for nothing more than it already does, and a hidden one does no work at all.

/// Seconds from an answer to the next look.
pub const EVERY: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    /// Shown; the next look is due at `due` (on the window's clock).
    Resting { due: f64 },
    /// Shown, and a look is out.
    Looking,
    /// Not shown, nothing is out.
    Hidden,
    /// Not shown, and the look that began while it was is not answered yet.
    HiddenLooking,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The window is shown (again).
    Shown,
    /// The window was hidden or minimised.
    Hid,
    /// The window's poll, at `now`.
    Tick { now: f64 },
    /// The look that was out ended at `now`.
    Answered { now: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Look at the terminals of the visible workspace, off the window's thread, and answer with [`Event::Answered`].
    Look,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let mut effects = Vec::new();
    *state = match (*state, event) {
        (State::Resting { due }, Event::Tick { now }) if now >= due => {
            effects.push(Effect::Look);
            State::Looking
        }
        (State::Resting { .. }, Event::Hid) => State::Hidden,
        (State::Looking, Event::Hid) => State::HiddenLooking,
        (State::Looking, Event::Answered { now }) => State::Resting { due: now + EVERY },
        (State::Hidden, Event::Shown) => State::Resting { due: 0.0 },
        (State::HiddenLooking, Event::Shown) => State::Looking,
        (State::HiddenLooking, Event::Answered { .. }) => State::Hidden,
        (other, _) => other,
    };
    effects
}
