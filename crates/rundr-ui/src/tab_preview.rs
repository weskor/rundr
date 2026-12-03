//! A tab's hover preview as one explicit state machine (OpenCode's `tab_preview.rs`, `tab-popover-machine.ts`, folded into one): resting on a tab for [`DELAY`] shows a card;
//! while the pointer hops across tabs within [`SKIP`] of a card closing, the next tab's shows at once. A key, a press on a tab, a menu or a drag keeps it away, and so does
//! the pointer leaving; after any of those the same tab asks again only when the pointer has been off it and come back.
//!
//! Nothing here reads the window or the clock: `now` comes in an event, and a wake-up is an effect ([`Effect::WakeAt`]) the driver turns into `Tx::wake_at`. A machine whose
//! tick finds nothing due says nothing, so an idle window draws no frames.

use crate::tokens::motion::{TAB_PREVIEW_DELAY as DELAY, TAB_PREVIEW_SKIP as SKIP};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    /// The pointer is on no tab, and no card closed lately.
    #[default]
    Away,
    /// The pointer rests on `tab`: its card opens at `due`, unless the pointer leaves first.
    Waiting { tab: String, due: f64 },
    /// `tab`'s card shows.
    Shown { tab: String },
    /// A card closed a moment ago: the next tab's shows at once, until `until`.
    Warm { until: f64 },
    /// The pointer is on `tab` and its card was kept away: it asks again only after the pointer has left and come back.
    Resting { tab: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The pointer came onto `tab`.
    Enter { tab: String, now: f64 },
    /// The pointer left `tab`.
    Leave { tab: String, now: f64 },
    /// The clock moved on: a card may be due, a warm streak over.
    Tick { now: f64 },
    /// A key, a press on a tab, a menu, a drag or the window losing the pointer.
    Dismiss,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// What the window draws changed (a card came, went or moved to another tab): draw at once, without a transition.
    Draw,
    /// Ask for a tick at this time on the app's clock.
    WakeAt(f64),
}

impl State {
    /// The tab whose card shows.
    pub fn shown(&self) -> Option<&str> {
        match self {
            State::Shown { tab } => Some(tab),
            _ => None,
        }
    }

    /// Nothing is counting: the machine needs no tick.
    pub fn is_quiet(&self) -> bool {
        !matches!(self, State::Waiting { .. } | State::Warm { .. })
    }
}

/// One transition: the new state is written to `state`, the effects are what the driver does.
pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let before = state.shown().map(str::to_owned);
    *state = match (std::mem::take(state), event) {
        // The pointer comes onto a tab: its card is due after the delay, or at once in a streak (a card showing, or one that closed a moment ago).
        (State::Warm { .. } | State::Shown { .. }, Event::Enter { tab, .. }) => State::Shown { tab },
        (State::Waiting { tab, due }, Event::Enter { tab: on, .. }) if tab == on => State::Waiting { tab, due },
        (State::Resting { tab }, Event::Enter { tab: on, .. }) if tab == on => State::Resting { tab },
        (State::Away | State::Waiting { .. } | State::Resting { .. }, Event::Enter { tab, now }) => State::Waiting { tab, due: now + DELAY },
        // It leaves: a card in view closes and starts the streak.
        (State::Waiting { tab, .. } | State::Resting { tab }, Event::Leave { tab: gone, .. }) if tab == gone => State::Away,
        (State::Shown { tab }, Event::Leave { tab: gone, now }) if tab == gone => State::Warm { until: now + SKIP },
        // Time passes.
        (State::Waiting { tab, due }, Event::Tick { now }) if now + 1e-9 >= due => State::Shown { tab },
        (State::Warm { until }, Event::Tick { now }) if now + 1e-9 >= until => State::Away,
        // A key, a press, a menu, a drag: no card, and none again for this tab until the pointer has gone and come back.
        (State::Waiting { tab, .. } | State::Shown { tab } | State::Resting { tab }, Event::Dismiss) => State::Resting { tab },
        (State::Warm { .. }, Event::Dismiss) => State::Away,
        (other, _) => other,
    };
    let mut effects = Vec::new();
    if state.shown().map(str::to_owned) != before {
        effects.push(Effect::Draw);
    }
    match state {
        State::Waiting { due: at, .. } | State::Warm { until: at } => effects.push(Effect::WakeAt(*at)),
        _ => {}
    }
    effects
}

/// The machine and what it owes the window: a change made where no frame follows (a key nothing took) is drawn by the next poll.
#[derive(Debug, Default)]
pub struct Machine {
    pub state: State,
    owed: bool,
}

impl Machine {
    /// [`step`]; a card that came or went is owed to the window until [`Machine::take_owed`].
    pub fn step(&mut self, event: Event) -> Vec<Effect> {
        let effects = step(&mut self.state, event);
        self.owed |= effects.contains(&Effect::Draw);
        effects
    }

    /// Whether a card came or went since the last call.
    pub fn take_owed(&mut self) -> bool {
        std::mem::take(&mut self.owed)
    }
}
