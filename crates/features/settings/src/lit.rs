//! The wash behind the row a search or the palette opened (`reveal`) as one explicit state machine (the rule in `docs/architecture.md`; after OpenCode's Settings,
//! `features/settings/src/search/mod.rs`, `reveal_of`): **Idle**, **Pending** (asked for; lit from the next turn of the poll), **On** (whole for [`LIT`]) and **Fading**
//! (over [`FADE`]) back to Idle. Nothing is kept after it, and leaving the page ends it.
//!
//! [`step`] reads no clock: the poll hands it the time and whether the page is open ([`Event::Tick`]) and does what comes back ([`Effect`]): the wake for the end of the
//! phase and the redraw. It asks for frames only while the wash changes, and none after the last.

use std::time::Duration;

/// How long a revealed row is lit before its fade starts, how long the fade takes (`REVEAL_LIT_S`, `REVEAL_S`) and how often the fade is stepped.
pub const LIT: Duration = Duration::from_millis(50);
pub const FADE: Duration = Duration::from_millis(1800);
pub const STEP: Duration = Duration::from_millis(16);

/// Which row is being revealed and how far along it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    /// Asked for; lit from the next turn of the poll, whose time starts the clock.
    Pending(String),
    /// Lit, and not yet fading.
    On { key: String, since: f64 },
    /// Fading out, at `alpha` of its wash.
    Fading { key: String, since: f64, alpha: f32 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The row `key` is to be lit once the page shows it.
    Ask(String),
    /// The poll's turn, `now` on the app's clock; `open`: the page is open.
    Tick { now: f64, open: bool },
    /// The page was closed: nothing of a reveal outlives it.
    Leave,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// The poll comes round again after this long (the end of the phase, or the next step of the fade).
    WakeAfter(Duration),
    /// What the page draws changed.
    Redraw,
}

impl State {
    /// How much of its wash the row `key` has (1 while lit, falling to 0 as it fades), or none where it is not being revealed.
    pub fn of(&self, key: &str) -> Option<f32> {
        match self {
            State::Pending(k) | State::On { key: k, .. } if k == key => Some(1.0),
            State::Fading { key: k, alpha, .. } if k == key => Some(*alpha),
            _ => None,
        }
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (lit, fade) = (LIT.as_secs_f64(), FADE.as_secs_f64());
    match (std::mem::take(state), event) {
        (_, Event::Ask(key)) => {
            *state = State::Pending(key);
            Vec::new()
        }
        (_, Event::Leave) => Vec::new(),
        (State::Idle, Event::Tick { .. }) => Vec::new(),
        (State::Pending(key), Event::Tick { now, open: true }) => {
            *state = State::On { key, since: now };
            vec![Effect::WakeAfter(LIT), Effect::Redraw]
        }
        // Asked for while the page was not open: dropped.
        (State::Pending(_), Event::Tick { open: false, .. }) => Vec::new(),
        (State::On { key, since }, Event::Tick { now, .. }) if now - since < lit => {
            *state = State::On { key, since };
            vec![Effect::WakeAfter(Duration::from_secs_f64(lit - (now - since)))]
        }
        (State::On { key, .. }, Event::Tick { now, .. }) => {
            *state = State::Fading { key, since: now, alpha: 1.0 };
            vec![Effect::WakeAfter(STEP), Effect::Redraw]
        }
        (State::Fading { key, since, .. }, Event::Tick { now, .. }) => {
            let p = ((now - since) / fade).clamp(0.0, 1.0);
            if p >= 1.0 {
                return vec![Effect::Redraw];
            }
            // `cubic-bezier(0, 0, .58, 1)`'s quick start, as an ease-out.
            *state = State::Fading { key, since, alpha: ((1.0 - p) * (1.0 - p)) as f32 };
            vec![Effect::WakeAfter(STEP), Effect::Redraw]
        }
    }
}

#[cfg(test)]
#[path = "lit_tests.rs"]
mod tests;
