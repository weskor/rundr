//! The gesture on the floating card as one explicit state machine: a press on its header moves it, a press on an edge or a corner sizes it (the 320 by 200 floor and the area's edges hold). A
//! cancelled release puts the rect back. The machine only says what rect the pointer makes; the owner hands it to the float machine, which holds it to the area (`machine::clamp`).

use crate::machine::{MIN, Rect};

/// Which side of an axis a sizing grip holds: `Near` the top or left edge, `Far` the bottom or right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Near,
    Far,
}

/// What the press took: the header (a move) or an edge or corner (a size; the side on each axis it moves, none for an axis the grip leaves alone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    Move,
    Size { x: Option<Side>, y: Option<Side> },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    /// From the press: where the pointer was and the rect the card had.
    Active { grip: Grip, press: [f32; 2], from: Rect },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Down { grip: Grip, at: [f32; 2], rect: Rect },
    /// The pointer is at `at` (the area's points); `area` is the area's size.
    Move { at: [f32; 2], area: [f32; 2] },
    Up { cancelled: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// The card takes this rect (before the float machine holds it to the area).
    Place(Rect),
    /// The gesture ended where the card is: `ui.json` says it.
    Settled,
}

impl State {
    pub fn active(self) -> Option<Grip> {
        match self {
            State::Idle => None,
            State::Active { grip, .. } => Some(grip),
        }
    }
}

/// One axis of the rect after the pointer moved `delta` on it: moved whole, or one edge moved with the far one held.
fn axis(pos: f32, len: f32, delta: f32, side: Option<Side>, min: f32, area: f32, moving: bool) -> (f32, f32) {
    let min = min.min(area);
    match (moving, side) {
        (true, _) => ((pos + delta).clamp(0.0, (area - len).max(0.0)), len),
        (false, None) => (pos, len),
        (false, Some(Side::Near)) => {
            let end = pos + len;
            let start = (pos + delta).clamp((end - area).max(0.0), (end - min).max(0.0));
            (start, end - start)
        }
        (false, Some(Side::Far)) => {
            let end = (pos + len + delta).clamp(pos + min, area.max(pos + min));
            (pos, end - pos)
        }
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (next, effects) = match (*state, event) {
        (State::Idle, Event::Down { grip, at, rect }) => (State::Active { grip, press: at, from: rect }, Vec::new()),
        (State::Active { grip, press, from }, Event::Move { at, area }) => {
            let (dx, dy) = (at[0] - press[0], at[1] - press[1]);
            let rect = match grip {
                Grip::Move => {
                    let (x, w) = axis(from[0], from[2], dx, None, MIN[0], area[0], true);
                    let (y, h) = axis(from[1], from[3], dy, None, MIN[1], area[1], true);
                    [x, y, w, h]
                }
                Grip::Size { x, y } => {
                    let (rx, w) = axis(from[0], from[2], dx, x, MIN[0], area[0], false);
                    let (ry, h) = axis(from[1], from[3], dy, y, MIN[1], area[1], false);
                    [rx, ry, w, h]
                }
            };
            (State::Active { grip, press, from }, vec![Effect::Place(rect)])
        }
        (State::Active { from, .. }, Event::Up { cancelled: true }) => (State::Idle, vec![Effect::Place(from), Effect::Settled]),
        (State::Active { .. }, Event::Up { cancelled: false }) => (State::Idle, vec![Effect::Settled]),
        (s, _) => (s, Vec::new()),
    };
    *state = next;
    effects
}

#[cfg(test)]
#[path = "grip_tests.rs"]
mod tests;
