//! A space's floating pane as one explicit state machine (the rule in `docs/architecture.md`): the pane is **docked** (in its split tree, where the layout document has it), **floating**
//! (a card above the main area, in every tab of its space) or **minimised** (a capsule). A space has at most one: floating another pane docks the first back (the driver says it as a
//! `Dock` and a `Float`; `Float` of a pane while another floats is refused here, so the first is never lost silently).
//!
//! The pane never leaves the layout document: floating only stops the tab drawing it in its tree, so docking is putting it back where it was, and the terminal is the same one, attached
//! once. The state is rundr's own (`ui.json`, [`crate::Floats`]), never the shared layout.
//!
//! Who has the keyboard while it floats is part of the state (`Keys`), and the window's one answer to "who has the keyboard" reads it first (`app/src/float`): a floating pane that is minimised
//! holds nothing, and every way it stops floating gives the keyboard back to the terminals.
//!
//! Geometry is in points of the main area (its top left is 0, 0); [`clamp`] holds a rect inside the area that is there now, so a rect stored for a bigger window comes back whole.

use serde::{Deserialize, Serialize};

/// `[x, y, width, height]` in the main area's points.
pub type Rect = [f32; 4];
/// The smallest a floating pane is made by the person (it gives way only when the area itself is smaller).
pub const MIN: [f32; 2] = [320.0, 200.0];
/// Its size when it first floats.
pub const DEFAULT: [f32; 2] = [480.0, 320.0];
/// The distance of the default place from the area's right and bottom edges.
pub const MARGIN: f32 = 16.0;

/// Where a pane first floats: the bottom right of the area.
pub fn default_rect(area: [f32; 2]) -> Rect {
    clamp([area[0] - DEFAULT[0] - MARGIN, area[1] - DEFAULT[1] - MARGIN, DEFAULT[0], DEFAULT[1]], area)
}

/// `rect` inside `area`: at least [`MIN`] (or the whole area where that is smaller), at most the area, and wholly in it.
pub fn clamp(rect: Rect, area: [f32; 2]) -> Rect {
    let w = rect[2].max(MIN[0].min(area[0])).min(area[0].max(0.0));
    let h = rect[3].max(MIN[1].min(area[1])).min(area[1].max(0.0));
    [rect[0].min(area[0] - w).max(0.0), rect[1].min(area[1] - h).max(0.0), w, h]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Keys {
    /// The terminals (or the panel) have the keyboard.
    #[default]
    Away,
    /// The floating pane has it: a press in it, or the focus command.
    Held,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum State {
    /// In its tree. `last` is where the card was when it docked, for the next time a pane floats.
    Docked { last: Option<Rect> },
    Floating { pane: String, rect: Rect, keys: Keys },
    /// The capsule; `rect` is where the card comes back to.
    Minimised { pane: String, rect: Rect },
}

impl Default for State {
    fn default() -> State {
        State::Docked { last: None }
    }
}

impl State {
    /// The pane that is floating or minimised.
    pub fn pane(&self) -> Option<&str> {
        match self {
            State::Docked { .. } => None,
            State::Floating { pane, .. } | State::Minimised { pane, .. } => Some(pane),
        }
    }

    /// The card is on screen.
    pub fn floating(&self) -> Option<(&str, Rect)> {
        match self {
            State::Floating { pane, rect, .. } => Some((pane, *rect)),
            _ => None,
        }
    }

    pub fn has_keys(&self) -> bool {
        matches!(self, State::Floating { keys: Keys::Held, .. })
    }

    /// What a start restores: where it was, the keyboard with the terminals (nothing held it while the window was shut).
    pub fn restored(self) -> State {
        match self {
            State::Floating { pane, rect, .. } => State::Floating { pane, rect, keys: Keys::Away },
            other => other,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// "Float this pane": the pane's card appears where the last one was (the bottom right of `area` the first time) and has the keyboard. Where another pane floats, it is refused: dock it first.
    Float { pane: String, area: [f32; 2] },
    /// The dock button, `float.dock`, or the same command again.
    Dock,
    /// The minimise button: the capsule.
    Minimise,
    /// The capsule was pressed.
    Restore,
    /// A press inside the card.
    Pressed,
    /// "Focus" asks for the card: the keyboard goes there.
    Take,
    /// The keyboard went to the terminals or the panel.
    Yield,
    /// The card was moved or sized (the gesture's); held to `area`.
    Place { rect: Rect, area: [f32; 2] },
    /// What the view measured of the area, every frame: a rect that no longer fits is brought in. Only a change does anything.
    Fit { area: [f32; 2] },
    /// The pane is not in the layout any more (closed, its tab closed).
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// `ui.json` says it.
    Save,
    /// The keyboard goes to the floating pane's terminal.
    FocusFloat,
    /// The keyboard goes back to the terminals.
    FocusTerminal,
}

/// What a pane that stops floating does about the keyboard: it goes back to the terminals if the card had it.
fn leaving(keys: Keys) -> Vec<Effect> {
    let mut effects = vec![Effect::Save];
    if keys == Keys::Held {
        effects.push(Effect::FocusTerminal);
    }
    effects
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    use Effect::*;
    let (next, effects) = match (std::mem::take(state), event) {
        (State::Docked { last }, Event::Float { pane, area }) => (State::Floating { pane, rect: last.map_or_else(|| default_rect(area), |r| clamp(r, area)), keys: Keys::Held }, vec![Save, FocusFloat]),
        (State::Minimised { pane, rect }, Event::Float { pane: again, .. }) if pane == again => (State::Floating { pane, rect, keys: Keys::Held }, vec![Save, FocusFloat]),
        (State::Floating { rect, keys, .. }, Event::Dock | Event::Gone) => (State::Docked { last: Some(rect) }, leaving(keys)),
        (State::Minimised { rect, .. }, Event::Dock | Event::Gone) => (State::Docked { last: Some(rect) }, leaving(Keys::Away)),
        (State::Floating { pane, rect, keys }, Event::Minimise) => (State::Minimised { pane, rect }, leaving(keys)),
        (State::Minimised { pane, rect }, Event::Restore) => (State::Floating { pane, rect, keys: Keys::Held }, vec![Save, FocusFloat]),
        (State::Floating { pane, rect, keys: Keys::Away }, Event::Pressed) => (State::Floating { pane, rect, keys: Keys::Held }, Vec::new()),
        (State::Floating { pane, rect, keys: Keys::Away }, Event::Take) => (State::Floating { pane, rect, keys: Keys::Held }, vec![FocusFloat]),
        (State::Floating { pane, rect, keys: Keys::Held }, Event::Yield) => (State::Floating { pane, rect, keys: Keys::Away }, Vec::new()),
        (State::Floating { pane, keys, .. }, Event::Place { rect, area }) => (State::Floating { pane, rect: clamp(rect, area), keys }, Vec::new()),
        (State::Floating { pane, rect, keys }, Event::Fit { area }) if clamp(rect, area) != rect => (State::Floating { pane, rect: clamp(rect, area), keys }, vec![Save]),
        (State::Minimised { pane, rect }, Event::Fit { area }) if clamp(rect, area) != rect => (State::Minimised { pane, rect: clamp(rect, area) }, vec![Save]),
        // Every pair that is left changes nothing: a pane asked to float while one floats, a press where the keyboard already is, a capsule that is asked to minimise, anything asked of a pane that is docked.
        (s, _) => (s, Vec::new()),
    };
    *state = next;
    effects
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
