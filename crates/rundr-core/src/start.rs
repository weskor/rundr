//! Starting a terminal, one pane at a time, as an explicit machine (docs/architecture.md, "Explicit state machines"; docs/window-features.md, "A terminal that is starting").
//!
//! A new tab, a split or a new space is in the window in the frame the key was pressed: its pane is a placeholder (`Content::Starting`) while herdr-core is asked, off the UI thread, for the
//! terminal. The pane says one of three things and holds nothing else:
//!
//! - **Starting**: asked at `at`. Typed text and Enter are held for **this** pane, at most [`HOLD_MAX`] bytes, for the first [`SLOW_AFTER`] seconds, and go to its terminal in one write once it attaches.
//! - **Slow**: not answered in [`SLOW_AFTER`]: "Still starting…" with Cancel. Nothing is held (what was held is discarded and the person told: a terminal that appears seconds later is not where
//!   the keys were meant for), and keys typed now are dropped with the same words.
//! - **Failed**: the core said no, or did not answer in [`OUTER`] (its own call timeout): the reason, "Try again" and "Close". A late yes still gives the pane its terminal.
//!
//! A pane closed while its request is out is **cancelled**: the machine is over, the driver remembers the request's token, and the terminal that may come is killed ([`crate::starts::Starts::claim`]).
//!
//! `step` is pure: time and the answer are in the events.

/// How long the core has before the pane says "Still starting…" (and what was held is let go).
pub const SLOW_AFTER: f64 = 2.0;

/// The core's own bound for a call (`hc::Core::call`: 10 s): past it the start is failed with [`TIMED_OUT`].
pub const OUTER: f64 = 10.0;

/// The most bytes held for a pane that is starting.
pub const HOLD_MAX: usize = 256;

/// What the pane says when the core did not answer within [`OUTER`].
pub const TIMED_OUT: &str = "cannot start a terminal: herdr-core did not answer in 10 seconds";

/// What the person is told when what they typed while a terminal started was not sent.
pub const NOT_SENT: &str = "What you typed while it was starting was not sent";

/// What the person is told when more than [`HOLD_MAX`] bytes were typed or pasted into a pane that is starting.
pub const TOO_MUCH: &str = "That was too much to hold while the terminal starts: it was not sent";

/// What the person is told when a paste has line breaks or other control characters: the paste rule asks about those, and a pane that is not a terminal yet cannot.
pub const PASTE_NOT_HELD: &str = "A paste with line breaks is not held while the terminal starts: it was not sent";

/// What the person is told for a key that is not text (an arrow, a chord of the program's): it is not held.
pub const KEY_NOT_HELD: &str = "The terminal is still starting: that key was not sent";

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Asked for at `at` (seconds on the window's clock); `held`: typed text, in order, for the terminal that comes.
    Starting { at: f64, held: Vec<u8> },
    /// Not answered in [`SLOW_AFTER`], asked for at `at`.
    Slow { at: f64 },
    /// Refused, or not answered in [`OUTER`]: why.
    Failed { why: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The clock.
    Tick { now: f64 },
    /// Text or Enter typed into this pane (or a single-line paste that the paste rule lets straight in).
    Typed { bytes: Vec<u8> },
    /// The person's paste into this pane: held only as one plain line (the paste rule's question cannot be asked of a pane that is not a terminal yet), and within the bound as typed text is.
    Paste { text: String },
    /// A key that is not text, pressed in this pane.
    Key,
    /// The worker's answer at `now`: the terminal's address, or why not.
    Answered { now: f64, result: Result<String, String> },
    /// "Try again" on a failed pane.
    Retry { now: f64 },
    /// "Close", "Cancel", or the pane went away with its tab or space.
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Send the request to the core off the UI thread (the same request, token and labels again after a "Try again").
    Send,
    /// Ask for a turn at this time (seconds on the window's clock).
    WakeAt(f64),
    /// The pane becomes the terminal at `address`; `typed` is written to it once it is attached.
    Attach { address: String, typed: Vec<u8> },
    /// The pane is gone: forget it, and kill the terminal the request may still bring.
    Cancel,
    /// Said to the person.
    Say(&'static str),
}

/// A pane that was asked for at `now`: its first state and what to do.
pub fn begin(now: f64) -> (State, Vec<Effect>) {
    (State::Starting { at: now, held: Vec::new() }, vec![Effect::Send, Effect::WakeAt(now + SLOW_AFTER)])
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (next, effects) = match (state.clone(), event) {
        (State::Starting { at, held }, Event::Tick { now }) if now + 1e-9 >= at + OUTER => (State::Failed { why: TIMED_OUT.to_owned() }, if held.is_empty() { Vec::new() } else { vec![Effect::Say(NOT_SENT)] }),
        (State::Starting { at, held }, Event::Tick { now }) if now + 1e-9 >= at + SLOW_AFTER => {
            (State::Slow { at }, if held.is_empty() { vec![Effect::WakeAt(at + OUTER)] } else { vec![Effect::Say(NOT_SENT), Effect::WakeAt(at + OUTER)] })
        }
        (State::Slow { at }, Event::Tick { now }) if now + 1e-9 >= at + OUTER => (State::Failed { why: TIMED_OUT.to_owned() }, Vec::new()),
        (State::Starting { at, mut held }, Event::Typed { bytes }) => {
            if held.len() + bytes.len() > HOLD_MAX {
                (State::Starting { at, held }, vec![Effect::Say(TOO_MUCH)])
            } else {
                held.extend(bytes);
                (State::Starting { at, held }, Vec::new())
            }
        }
        (State::Starting { at, held }, Event::Paste { text }) if text.chars().any(char::is_control) => (State::Starting { at, held }, vec![Effect::Say(PASTE_NOT_HELD)]),
        (State::Starting { at, held }, Event::Paste { text }) => {
            let mut state = State::Starting { at, held };
            let effects = step(&mut state, Event::Typed { bytes: text.into_bytes() });
            (state, effects)
        }
        (state @ (State::Slow { .. } | State::Failed { .. }), Event::Typed { .. } | Event::Paste { .. }) => (state, vec![Effect::Say(NOT_SENT)]),
        (state, Event::Key) => (state, vec![Effect::Say(KEY_NOT_HELD)]),
        // What was held goes to the terminal only if it was typed within SLOW_AFTER of the ask and the answer is the first within it: after that it was let go (and said so) at the tick, or here.
        (State::Starting { at, held }, Event::Answered { now, result: Ok(address) }) => {
            let fresh = now < at + SLOW_AFTER;
            let typed = if fresh { held.clone() } else { Vec::new() };
            let effects = if !fresh && !held.is_empty() { vec![Effect::Say(NOT_SENT), Effect::Attach { address, typed }] } else { vec![Effect::Attach { address, typed }] };
            (State::Starting { at, held }, effects)
        }
        (state @ (State::Slow { .. } | State::Failed { .. }), Event::Answered { result: Ok(address), .. }) => (state, vec![Effect::Attach { address, typed: Vec::new() }]),
        (State::Starting { held, .. }, Event::Answered { result: Err(why), .. }) => (State::Failed { why }, if held.is_empty() { Vec::new() } else { vec![Effect::Say(NOT_SENT)] }),
        (State::Slow { .. }, Event::Answered { result: Err(why), .. }) => (State::Failed { why }, Vec::new()),
        (State::Failed { .. }, Event::Retry { now }) => begin(now),
        // Over: the driver forgets the pane (and a terminal that comes for it is killed). What was held for it is said to be lost.
        (state, Event::Close) => {
            let lost = matches!(&state, State::Starting { held, .. } if !held.is_empty());
            (state, if lost { vec![Effect::Say(NOT_SENT), Effect::Cancel] } else { vec![Effect::Cancel] })
        }
        (other, _) => (other, Vec::new()),
    };
    *state = next;
    effects
}

impl State {
    /// Whether the request is out (the pane may still get its terminal without being asked again).
    pub fn is_asking(&self) -> bool {
        matches!(self, State::Starting { .. } | State::Slow { .. })
    }

    /// The reason of a failed pane.
    pub fn failure(&self) -> Option<&str> {
        match self {
            State::Failed { why } => Some(why),
            _ => None,
        }
    }

    /// When the machine next wants a turn, if it does: the first of its deadlines.
    pub fn wake(&self) -> Option<f64> {
        match self {
            State::Starting { at, .. } => Some(at + SLOW_AFTER),
            State::Slow { at } => Some(at + OUTER),
            State::Failed { .. } => None,
        }
    }
}
