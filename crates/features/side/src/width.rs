//! How the main area is split between the terminals and the side panel: OpenCode's rule (`features/panels/src/width.rs`: the review pane fits at 480, the session gives way to 450) with rundr's
//! measures. The terminals keep **80 columns** (their comfortable floor, [`COMFORT_COLUMNS`]) and up to their preferred 100; a panel that wants more than 480 (840 for a split diff, 1000 for
//! Play) takes only what is left after those 80 columns, never less than 480 (`WANT_UNIFIED`, the width a unified diff reads properly at). **Only to bring the panel up to 480 do the
//! terminals give up columns below 80**, down to [`FLOOR_COLUMNS`] (60), whatever the panel shows. A window that cannot give the terminals 60 columns *and* the panel 480 maximises the panel
//! (the narrow rule). A width the person dragged is theirs: held to 40 columns (the drag floor) and to 320 for the panel, never replaced by the default.
//!
//! Pure: the window's measures come in as [`Measure`], what the person dragged as `stored`.

use rundr_ui::tokens::space;

/// The panel's least width (`SIDE_PANE_WIDTH_MIN`).
pub const PANEL_MIN: f32 = 320.0;
/// What the panel wants of the row, by what it shows: a unified diff, a file, the Overview, the Walkthrough's Read (`REVIEW_PANE_WIDTH_FIT`); a split diff, which needs two halves
/// (`rundr_change::layout::MIN_HALF`, OpenCode's `_SPLIT` 800). The Walkthrough's Play wants the width at which it stops stacking its two halves (`layout::STACK_BELOW`): the window passes it.
pub const WANT_UNIFIED: f32 = 480.0;
pub const WANT_SPLIT: f32 = 2.0 * rundr_change::layout::MIN_HALF;
/// The terminals' comfortable floor: what they keep while the panel takes only what is left (a split diff, Play). 80 columns are 664 pt at the default 13 pt font (an 8 pt column and the
/// 12 pt inset on each side).
pub const COMFORT_COLUMNS: u16 = 80;
/// The least the terminals are squeezed to by default, and only to bring the panel to `WANT_UNIFIED`: 60 columns are 504 pt (OpenCode gives the chat beside a review 450).
pub const FLOOR_COLUMNS: u16 = 60;
pub const PREFERRED_COLUMNS: u16 = 100;
pub const DRAG_FLOOR_COLUMNS: u16 = 40;

/// What the window says of its size and its terminal, in layout points.
#[derive(Clone, Copy, Debug)]
pub struct Measure {
    /// The window's width.
    pub window: f32,
    /// What the sidebar takes of it.
    pub sidebar: f32,
    /// One terminal column.
    pub cell: f32,
    /// The terminal's inset on each side (Settings › Terminal › Padding).
    pub inset: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Widths {
    /// The terminals' card (every pane of the tab together).
    pub terminal: f32,
    /// The panel's card.
    pub panel: f32,
    /// The terminals keep their columns beside the panel (their 60-column floor and the panel's 480, or what the person dragged them to and the panel's 320): when not, the panel is maximised.
    pub fits: bool,
    /// What a drag may give the terminals: least and most.
    pub drag: (f32, f32),
}

impl Measure {
    /// The row the two cards share: the window less the sidebar, the 8 pt left and right of the cards and the 8 pt between them.
    pub fn row(self) -> f32 {
        (self.window - self.sidebar - 2.0 * space::INSET - space::SEAM).max(0.0)
    }

    /// The width of `columns` terminal columns and their insets.
    pub fn columns(self, columns: u16) -> f32 {
        f32::from(columns) * self.cell + 2.0 * self.inset
    }
}

/// The split of the row for the terminals' stored width (`None`: the default) and the panel's `want`.
pub fn widths(m: Measure, stored: Option<f32>, want: f32) -> Widths {
    // Before the window has been laid out nothing is known of its width: the terminals get their comfortable 80 columns, so the first frame sizes them as the usual window's does (and a terminal's grid is not
    // told one size and then another).
    if m.window <= 0.0 {
        return Widths { terminal: m.columns(COMFORT_COLUMNS), panel: 0.0, fits: true, drag: (m.columns(DRAG_FLOOR_COLUMNS), m.columns(COMFORT_COLUMNS)) };
    }
    let row = m.row();
    let comfort = m.columns(COMFORT_COLUMNS);
    let floor = m.columns(FLOOR_COLUMNS);
    let drag_min = m.columns(DRAG_FLOOR_COLUMNS);
    // What the row must give to keep the terminals beside the panel: for the default, the terminals' floor and the panel's 480 (the larger wants take what is left); for a width the
    // person dragged, that width (at least the drag floor) and the panel's least, as before.
    let fits = match stored {
        Some(w) => row >= w.max(drag_min) + PANEL_MIN,
        None => row >= floor + WANT_UNIFIED,
    };
    let most = (row - PANEL_MIN).max(drag_min);
    let terminal = match stored {
        Some(w) => w.clamp(drag_min, most),
        None => {
            // The panel takes what it wants of what is left after the terminals' 80 columns (they stop at their preferred width) ...
            let kept = m.columns(PREFERRED_COLUMNS).min((row - want).max(comfort));
            // ... and when that leaves it under 480, the terminals give up columns, down to their floor, to bring it to exactly 480.
            let kept = if row - kept < WANT_UNIFIED { (row - WANT_UNIFIED).max(floor) } else { kept };
            kept.min(most)
        }
    };
    Widths { terminal, panel: (row - terminal).max(0.0), fits, drag: (drag_min, most) }
}

#[cfg(test)]
#[path = "width_tests.rs"]
mod tests;
