//! The hunk rail: a strip along the right edge of Review's diff that shows the whole change at once (a band where lines were added or removed, a tick where a note or a thread sits, a tick where find
//! matched, and a thumb for the part in view). A click jumps there, a drag scrubs, a hover says where it is.
//!
//! This is adapted from OpenCode (Rune)'s Review overview rail (`crates/opencode-code-view/src/diff/overview/{mod,index,view}.rs` and its wiring in `diff/view.rs`, at revision `015fd9139798e77a7f8a1de9cf5e7d4be256acb8`,
//! MIT: see `THIRD_PARTY_NOTICES.md`). Taken: the bucketed summary of the change (`index.rs`), its snapping of a click to a nearby marker, the pointer's machine (here [`step`]), the viewport thumb driven
//! by the scroll offset with no view built, and the strip's look. Replaced: OpenCode's `DiffDocState` is the kit's `DiffState` the adapter draws (`super::drawn`), its `LineNotes` are the cards of
//! `super::notes::Cards`, its find is `super::find`, and a jump goes through the model's cursor and `super::follow::scroll_to` (`view.rs`), never to the kit behind the model's back.
//!
//! What it reads is the kit's rows as the kit draws them: so a file folded, the layout, one file shown alone, a range opened and what the model keeps out of its rows (`super::quiet`) all move it as they
//! moved the rows. The summary is made again only when its [`index::Key`] moves; the thumb follows the scroll through a [`thumb::Viewport`] the kit's `on_scroll_offset` writes, so a scroll builds no view.
//! The state of the pointer is [`State`]: one phase, one [`step`], a table in `table_tests.rs`.

mod index;
mod jump;
mod thumb;
mod view;

#[cfg(test)]
mod table_tests;
#[cfg(test)]
mod tests;

pub(super) use view::{HOST_KEY, build};

pub(super) use index::Hit;
use index::{Index, Key};
use rune_kit::diff::DiffState;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use thumb::Viewport;

/// The strip's width.
pub const WIDTH: f32 = 14.0;
/// How many rows the rail needs to be worth showing: a diff shorter than this fits without it.
pub(super) const MIN_ROWS: usize = 24;
/// Narrower than this the diff column keeps all of its width (the side panel's).
pub(super) const MIN_COLUMN_W: f32 = 240.0;

/// What the pointer is doing on the rail. Nothing is kept beside it: what a drag needs (where in the thumb it took hold, how tall the track was) is the drag's own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    /// The pointer is over the track, at `frac` of its height, which is the diff's row `row`.
    Hovering { frac: f32, row: usize },
    /// A button is down: the view is scrubbed to row `row`. `grab` is how far below the thumb's top the pointer took hold (points); `track` the track's height when it did.
    Scrubbing { frac: f32, row: usize, grab: f32, track: f32 },
}

/// What the pointer did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The pointer moved over the track with no button down.
    Move { frac: f32, row: usize },
    /// The pointer left the track.
    Leave,
    /// A button went down: the view jumps to `row` when `jump` (a press on the thumb itself takes hold and does not move it).
    Press { frac: f32, row: usize, grab: f32, track: f32, jump: bool },
    /// The pointer moved with the button down, to `frac` of the track, which is the row `row` to scrub to.
    Drag { frac: f32, row: usize },
    /// The button went up or the gesture was cancelled.
    Release,
    /// The diff was replaced under the pointer: nothing is held.
    Reset,
}

/// What a step asks of the rail's owner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Effects {
    /// Scroll the diff to this row (the kit's).
    pub jump: Option<usize>,
    /// Draw the rail again: the crosshair, the tooltip or the scrub's look changed.
    pub redraw: bool,
}

/// A move smaller than this (as a fraction of the track) is not drawn again.
const REDRAW_FRAC: f32 = 0.008;

/// The pure transition: what a pointer event does to the state, and what it asks.
pub fn step(state: &mut State, event: Event) -> Effects {
    let drawn = |redraw: bool| Effects { jump: None, redraw };
    match (*state, event) {
        (_, Event::Press { frac, row, grab, track, jump }) => {
            *state = State::Scrubbing { frac, row, grab, track };
            Effects { jump: jump.then_some(row), redraw: true }
        }
        (State::Scrubbing { frac: was, row: last, grab, track }, Event::Drag { frac, row }) => {
            let jump = (row != last).then_some(row);
            let redraw = jump.is_some() || (frac - was).abs() >= REDRAW_FRAC;
            if redraw {
                *state = State::Scrubbing { frac, row, grab, track };
            }
            Effects { jump, redraw }
        }
        // A drag with no press before it (the diff was replaced and the rail reset while the button was down) holds nothing.
        (_, Event::Drag { .. }) => drawn(false),
        (State::Scrubbing { .. }, Event::Move { .. }) => drawn(false),
        (State::Hovering { frac: was, row: at }, Event::Move { frac, row }) if row == at && (frac - was).abs() < REDRAW_FRAC => drawn(false),
        (_, Event::Move { frac, row }) => {
            *state = State::Hovering { frac, row };
            drawn(true)
        }
        (State::Hovering { .. }, Event::Leave) => {
            *state = State::Idle;
            drawn(true)
        }
        (_, Event::Leave) => drawn(false),
        (State::Idle, Event::Release | Event::Reset) => drawn(false),
        (_, Event::Release | Event::Reset) => {
            *state = State::Idle;
            drawn(true)
        }
    }
}

/// The lines that carry a note or a thread, by the kit's file numbers: the cards hung under lines. The composer is no note yet, and is not ticked.
pub(super) fn notes(doc: &super::KitDoc) -> Vec<(usize, rune_kit::diff::LineRef)> {
    let saved = |id: &str| doc.cards.by_id.get(id).is_some_and(|(_, row)| !matches!(row, rundr_change::rows::Row::Compose { .. }));
    doc.cards.annotations.iter().filter(|a| saved(&a.id)).map(|a| (a.file, a.at)).collect()
}

/// What a view keeps of its rail: the summary of the change (made when its key moves), the pointer's state and the viewport's live values.
pub struct Rail {
    cache: RefCell<Option<Index>>,
    state: State,
    viewport: Rc<Viewport>,
    /// Whether the rows in view were last known not to be all of them: the rail shows only when the diff is longer than the view, and a build is asked for only when that flips.
    overflowing: Cell<Option<bool>>,
}

impl Default for Rail {
    fn default() -> Rail {
        Rail { cache: RefCell::new(None), state: State::Idle, viewport: Rc::new(Viewport::default()), overflowing: Cell::new(None) }
    }
}

impl Rail {
    /// The scroll's live value, handed to the kit's `on_scroll_offset`.
    pub(in crate::kit) fn viewport(&self) -> Rc<Viewport> {
        self.viewport.clone()
    }

    /// Where the viewport's live value is, as a number to tell two views apart (a memoised column holds the handle of the view it was made for).
    pub(in crate::kit) fn viewport_id(&self) -> usize {
        Rc::as_ptr(&self.viewport) as usize
    }

    pub(super) fn state(&self) -> State {
        self.state
    }

    /// The row a click at `frac` of the track lands on, by the summary last made (the first row before there is one).
    pub(super) fn click_row(&self, frac: f32) -> usize {
        self.cache.borrow().as_ref().map_or(0, |i| i.click_row(frac))
    }

    /// The row of the marker near `frac` of the track, if there is one.
    pub(super) fn marker_row(&self, frac: f32) -> Option<usize> {
        self.cache.borrow().as_ref().and_then(|i| i.marker_row(frac))
    }

    /// The pointer did `event`; what it asks.
    pub(super) fn step(&mut self, event: Event) -> Effects {
        step(&mut self.state, event)
    }

    /// The diff was replaced: nothing of the old one is held.
    pub(super) fn clear(&mut self) {
        self.cache.borrow_mut().take();
        self.step(Event::Reset);
        self.overflowing.set(None);
        self.viewport.clear();
    }

    /// The kit reported the rows in view (`total` of them in the diff). True when whether the diff is longer than the view flipped: the one change of the rows in view that changes what is drawn.
    pub(super) fn rows_in_view(&self, rows: &Range<usize>, total: usize) -> bool {
        if rows.is_empty() || total < MIN_ROWS {
            return false;
        }
        let now = rows.start > 0 || rows.end < total;
        self.overflowing.replace(Some(now)) != Some(now)
    }

    /// The summary of the change for `key`, made again only when the key moved. `made` reads the diff and what is marked on it.
    pub(super) fn ensure(&self, key: Key, st: &DiffState, made: impl FnOnce() -> (Vec<(usize, rune_kit::diff::LineRef)>, Vec<Hit>)) {
        if self.cache.borrow().as_ref().is_some_and(|c| c.key == key) {
            return;
        }
        let (notes, finds) = made();
        *self.cache.borrow_mut() = Some(Index::build(st, &notes, &finds, key));
    }
}
