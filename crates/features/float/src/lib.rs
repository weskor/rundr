#![forbid(unsafe_code)]
//! The floating pane: one pane of a space kept in view above everything else, in every tab of its space (Rex's pop-out, for the case where the Changes panel is maximised and the agent's terminal
//! should stay in sight, or one agent should stay in view while the tabs change).
//!
//! - [`machine`]: the pane as one explicit state machine: docked, floating (a rect, and whether it has the keyboard), minimised (a capsule).
//! - [`grip`]: the gesture on the card (move by the header, size by an edge or a corner), a machine of its own.
//! - [`view`]: the card, the capsule and the layer over the main area; the window (`app/src/float`) is the driver.
//! - [`Floats`]: what `ui.json` keeps, a state for each space; and the gesture, which is not kept.

pub mod grip;
pub mod machine;
pub mod view;

pub use machine::{Effect, Event, Keys, Rect, State, step};
pub use view::{Face, FloatHost};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const DOCKED: State = State::Docked { last: None };

/// Each space's floating pane (`ui.json`'s `float`), and what the window keeps of it that is not saved: the gesture, and where the area the card floats over was laid out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Floats {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    spaces: BTreeMap<String, State>,
    #[serde(skip)]
    pub grip: grip::State,
    /// `[x, y, width, height]` of the main area in the window's points, as it was last laid out (0 before the first layout).
    #[serde(skip)]
    pub area: [f32; 4],
}

impl Floats {
    /// `space`'s state (docked where it has none).
    pub fn of(&self, space: &str) -> &State {
        self.spaces.get(space).unwrap_or(&DOCKED)
    }

    /// The machine hears `event` for `space`.
    pub fn step(&mut self, space: &str, event: Event) -> Vec<Effect> {
        let mut state = self.spaces.remove(space).unwrap_or(DOCKED);
        let effects = step(&mut state, event);
        // A docked space that remembers no place has nothing to keep.
        if state != DOCKED {
            self.spaces.insert(space.to_owned(), state);
        }
        effects
    }

    /// The area's size in points (0 by 0 before the first layout).
    pub fn size(&self) -> [f32; 2] {
        [self.area[2], self.area[3]]
    }

    /// What a start restores: every card where it was, the keyboard with the terminals.
    pub fn restored(mut self) -> Floats {
        self.spaces = std::mem::take(&mut self.spaces).into_iter().map(|(space, state)| (space, state.restored())).collect();
        self
    }

    /// The spaces that float or minimise a pane, with that pane: what the layout is checked against.
    pub fn panes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.spaces.iter().filter_map(|(space, state)| state.pane().map(|pane| (space.as_str(), pane)))
    }

    /// Forgets a space that is gone.
    pub fn forget(&mut self, space: &str) {
        self.spaces.remove(space);
    }
}
