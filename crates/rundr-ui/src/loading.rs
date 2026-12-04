//! When a loading indicator is on screen, as one explicit state machine: it shows only for work that is not done in [`DELAY`] (a skeleton, a spinner, a "Reading…" line is mounted invisible and fades
//! in, `motion::loading`), and once it has shown it stays [`HOLD`] from the moment it showed, so content that lands at 0.26 s does not flash a skeleton for one frame.
//!
//! ```text
//! Hidden --Work--> Waiting{since} --Idle before since+DELAY--> Hidden            (never seen)
//!                  Waiting{since} --Idle after it----------> Holding{until} --Idle at until--> Hidden
//!                                                            Holding{until} --Work----------> Waiting (the same indicator, still up)
//! ```
//!
//! Nothing here reads the clock: `now` comes in an event, and the wake that ends a hold is an effect ([`Effect::WakeAt`]). A site asks [`gate`] once per build with the question "is my work going
//! on?" and builds its indicator when the answer is yes; the window's poll tells the clock ([`tick`]) and turns the wake into one. Every site of the window that shows a skeleton or a delayed
//! spinner asks the same function, so there is one rule.
//!
//! A site that goes away while its work is going (a dialog closed) is not told: its entry is left as it was and the next ask of the same key finds the hold long over (`now >= until`), or the
//! work still "waiting" with its old start. The indicator itself always starts its delay when it is mounted, so the cost of a stale entry is only that a hold may be shorter than it should be.

use crate::tokens::motion::{LOADING_DELAY as DELAY, LOADING_HOLD as HOLD};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    /// No work, nothing on screen.
    #[default]
    Hidden,
    /// The work began at `since`: the indicator is mounted, invisible for [`DELAY`], then in.
    Waiting { since: f64 },
    /// The work is over after the indicator showed: it stays until `until` (`since + DELAY + HOLD`).
    Holding { until: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The site's work is going on at `now`.
    Work { now: f64 },
    /// The site has no work at `now` (what it shows is the content).
    Idle { now: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// Ask for a build at this time on the app's clock: the hold is over.
    WakeAt(f64),
}

impl State {
    /// Whether the site builds its indicator: from the start of the work, and through a hold.
    pub fn shows(&self) -> bool {
        !matches!(self, State::Hidden)
    }
}

/// One transition: the new state is written to `state`, the effects are what the driver does.
pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let mut effects = Vec::new();
    *state = match (*state, event) {
        (State::Hidden, Event::Work { now }) => State::Waiting { since: now },
        (State::Waiting { since }, Event::Work { .. }) => State::Waiting { since },
        // The work is over. Before the indicator showed there is nothing to hold; after, it stays for the rest of its hold.
        (State::Waiting { since }, Event::Idle { now }) if now + 1e-9 < since + DELAY => State::Hidden,
        (State::Waiting { since }, Event::Idle { now }) => {
            let until = since + DELAY + HOLD;
            if now + 1e-9 >= until {
                State::Hidden
            } else {
                effects.push(Effect::WakeAt(until));
                State::Holding { until }
            }
        }
        // More work while the hold runs: the indicator is the same one, still up, with its own start.
        (State::Holding { until }, Event::Work { now }) if now + 1e-9 < until => State::Waiting { since: until - DELAY - HOLD },
        (State::Holding { .. }, Event::Work { now }) => State::Waiting { since: now },
        (State::Holding { until }, Event::Idle { now }) if now + 1e-9 >= until => State::Hidden,
        (other, _) => other,
    };
    effects
}

#[derive(Default)]
struct Sites {
    now: f64,
    states: HashMap<String, State>,
    /// Holds that began since the view last asked the window for a wake: when each ends.
    requests: Vec<f64>,
    /// Holds that have not ended yet.
    ends: Vec<f64>,
}

thread_local! {
    static SITES: RefCell<Sites> = RefCell::new(Sites::default());
}

/// The window's poll says what time it is (the app's clock, virtual in a headless run). Whether a hold ended since the last tick: the window then builds its view once more, which lets go of it.
pub fn tick(now: f64) -> bool {
    SITES.with_borrow_mut(|s| {
        s.now = now;
        s.states.retain(|_, st| *st != State::Hidden);
        let before = s.ends.len();
        s.ends.retain(|end| *end > now + 1e-9);
        s.ends.len() != before
    })
}

/// What the view that just was built owes the window: the seconds from now to ask a wake for, when a hold began in it (the earliest, if several). A window with no hold running asks for nothing, so
/// an idle window draws no frame.
pub fn take_wake() -> Option<f64> {
    SITES.with_borrow_mut(|s| {
        let at = s.requests.drain(..).min_by(f64::total_cmp)?;
        Some((at - s.now).max(0.0))
    })
}

/// Whether the work of site `key` is over but its indicator is still held ([`HOLD`]): the site builds the indicator it built while it worked, in place of its content. `working` is the same
/// fact a site already decides its indicator on; ask every build, so the start of the work is heard.
pub fn held(key: &str, working: bool) -> bool {
    gate(key, working) && !working
}

/// Whether the site `key` builds its loading indicator now. `working`: its work is going on (what it showed as `Loading` before). The indicator stays through [`HOLD`] once it has shown.
pub fn gate(key: &str, working: bool) -> bool {
    SITES.with_borrow_mut(|s| {
        let now = s.now;
        let state = s.states.entry(key.to_owned()).or_default();
        let event = if working { Event::Work { now } } else { Event::Idle { now } };
        for effect in step(state, event) {
            match effect {
                Effect::WakeAt(at) => {
                    s.requests.push(at);
                    s.ends.push(at);
                }
            }
        }
        s.states.get(key).is_some_and(State::shows)
    })
}
