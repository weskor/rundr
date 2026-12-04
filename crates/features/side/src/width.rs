//! How the main area is split between the terminals and the side panel: OpenCode's rule (`features/panels/src/width.rs`) with rundr's measures. The terminals keep a width and the panel takes the
//! rest of the row; the terminals are never squeezed below 80 columns unless the person drags them (then to 40 at least), the panel is never narrower than 320, and what the panel wants
//! (480 for a unified diff or a file, 840 for a split diff, 1000 for the Walkthrough's Play) takes from the terminals' preferred width (100 columns), never from their floor.
//!
//! Pure: the window's measures come in as [`Measure`], what the person dragged as `stored`.

use rundr_ui::tokens::space;

/// The panel's least width (`SIDE_PANE_WIDTH_MIN`).
pub const PANEL_MIN: f32 = 320.0;
/// What the panel wants of the row, by what it shows: a unified diff, a file, the Overview, the Walkthrough's Read (`REVIEW_PANE_WIDTH_FIT`); a split diff, which needs two halves
/// (`rundr_change::layout::MIN_HALF`, OpenCode's `_SPLIT` 800). The Walkthrough's Play wants the width at which it stops stacking its two halves (`play::STACK_BELOW`): the window passes it.
pub const WANT_UNIFIED: f32 = 480.0;
pub const WANT_SPLIT: f32 = 2.0 * rundr_change::layout::MIN_HALF;
/// The terminals' floor, their default and the least a drag takes them to, in columns.
pub const FLOOR_COLUMNS: u16 = 80;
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
    /// The terminals keep their columns beside the panel: when not, the panel is maximised.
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
    // Before the window has been laid out nothing is known of its width: the terminals get their floor, so the first frame sizes them as the usual window's does (and a terminal's grid is not
    // told one size and then another).
    if m.window <= 0.0 {
        return Widths { terminal: m.columns(FLOOR_COLUMNS), panel: 0.0, fits: true, drag: (m.columns(DRAG_FLOOR_COLUMNS), m.columns(FLOOR_COLUMNS)) };
    }
    let row = m.row();
    let floor = m.columns(FLOOR_COLUMNS);
    let drag_min = m.columns(DRAG_FLOOR_COLUMNS);
    // What the terminals need to stay beside the panel: what the person dragged them to, else their floor.
    let need = stored.map_or(floor, |w| w.max(drag_min));
    let fits = row >= need + PANEL_MIN;
    let most = (row - PANEL_MIN).max(drag_min);
    let terminal = match stored {
        Some(w) => w.clamp(drag_min, most),
        // The preferred width gives way to what the panel wants, down to the floor.
        None => m.columns(PREFERRED_COLUMNS).min((row - want).max(floor)).min(most),
    };
    Widths { terminal, panel: (row - terminal).max(0.0), fits, drag: (drag_min, most) }
}

#[cfg(test)]
#[path = "width_tests.rs"]
mod tests;
