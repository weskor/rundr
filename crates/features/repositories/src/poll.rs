//! When the forges are read: often while the page is in front, seldom while it is not (the sidebar's count is all that shows then), one round at a time.
//!
//! ```text
//! Away{due} --Tick at or after due--> AwayReading [Read] --Answered--> Away{now + AWAY}
//! Away --Opened--> Front{due: 0}      AwayReading --Opened--> FrontReading: the round that is out answers for the page too
//! Front and FrontReading are the same with the page in front (now + FRONT); Left goes back
//! ```
//!
//! Nothing here reads a clock or starts a thread: the driver (`lib.rs`) runs [`Effect::Read`].

/// Seconds between two rounds while the page is in front, and while it is not.
pub const FRONT: f64 = 180.0;
pub const AWAY: f64 = 900.0;
/// The first round waits for the window's own start.
pub const START: f64 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Away { due: f64 },
    AwayReading,
    Front { due: f64 },
    FrontReading,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Opened,
    Left,
    Tick { now: f64 },
    /// The person asks again, or a repository came that was never read.
    Refresh,
    /// Every repository of the round has answered; `limited`: a forge asked to be asked less often.
    Answered { now: f64, limited: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Read,
}

impl State {
    /// The page is in front.
    pub fn front(self) -> bool {
        matches!(self, State::Front { .. } | State::FrontReading)
    }

    pub fn reading(self) -> bool {
        matches!(self, State::AwayReading | State::FrontReading)
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let mut effects = Vec::new();
    *state = match (*state, event) {
        (State::Away { due }, Event::Tick { now }) if now >= due => {
            effects.push(Effect::Read);
            State::AwayReading
        }
        (State::Front { due }, Event::Tick { now }) if now >= due => {
            effects.push(Effect::Read);
            State::FrontReading
        }
        (State::Away { .. }, Event::Opened) => State::Front { due: 0.0 },
        (State::AwayReading, Event::Opened) => State::FrontReading,
        (State::Front { due }, Event::Left) => State::Away { due: due + AWAY - FRONT },
        (State::FrontReading, Event::Left) => State::AwayReading,
        (State::Away { .. }, Event::Refresh) => State::Away { due: 0.0 },
        (State::Front { .. }, Event::Refresh) => State::Front { due: 0.0 },
        (State::AwayReading, Event::Answered { now, .. }) => State::Away { due: now + AWAY },
        (State::FrontReading, Event::Answered { now, limited }) => State::Front { due: now + if limited { AWAY } else { FRONT } },
        (other, _) => other,
    };
    effects
}
