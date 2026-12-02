//! What a terminal shows right now as plain data, for a decision about typing into it: no cell styles, nothing a window needs. Taking one is read-only.

use crate::vt::{Cell, Vt};
use ghostty_sys::*;

/// One row of the screen as text: `text` is every cell, `solid` the same with the faint cells (a placeholder, a hint, a dimmed echo) blank. Both are trimmed at the end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub solid: String,
}

/// What a terminal shows right now, as plain data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub cols: u16,
    pub lines: Vec<Line>,
    /// The program is on the alternate screen (a full-screen program).
    pub alt: bool,
    /// The program asked for bracketed paste (mode 2004).
    pub paste: bool,
    /// The cursor's cell (column, row), hidden or not.
    pub cursor: Option<(u16, u16)>,
    /// The viewport was scrolled back into the history, so `lines` is not the live screen.
    pub scrolled: bool,
}

/// The snapshot of a terminal of `cols` by `rows` that was painted with `paint` from a blank state: what a core's first paint for a viewer (`terminal.attach`) gives.
pub fn snapshot_of(paint: &[u8], cols: u16, rows: u16) -> Snapshot {
    let mut vt = Vt::new(cols.max(2), rows.max(1));
    vt.write(paint);
    vt.snapshot()
}

impl Vt {
    /// Whether the viewport shows the live screen, not history the person scrolled back to.
    fn viewport_at_bottom(&self) -> bool {
        let top = |tag| {
            let r = self.grid_ref(tag, 0, 0)?;
            let mut p = GhosttyPointCoordinate::default();
            (unsafe { ghostty_terminal_point_from_grid_ref(self.term, &r, GHOSTTY_POINT_TAG_SCREEN, &mut p) } == GHOSTTY_SUCCESS).then_some(p.y)
        };
        match (top(GHOSTTY_POINT_TAG_VIEWPORT), top(GHOSTTY_POINT_TAG_ACTIVE)) {
            (Some(shown), Some(live)) => shown == live,
            _ => true,
        }
    }

    /// What the terminal shows now as plain data ([`Snapshot`]); reads, never changes it.
    pub fn snapshot(&mut self) -> Snapshot {
        let frame = self.frame();
        let line = |row: &[Cell]| {
            let (mut text, mut solid) = (String::new(), String::new());
            let mut skip = false;
            for c in row {
                // The tail of a wide character has no text of its own.
                if std::mem::take(&mut skip) {
                    continue;
                }
                skip = c.wide;
                let shown = if c.text.is_empty() { " " } else { c.text.as_str() };
                text.push_str(shown);
                solid.push_str(if c.faint { " " } else { shown });
            }
            Line { text: text.trim_end().to_owned(), solid: solid.trim_end().to_owned() }
        };
        let lines = frame.rows.iter().map(|r| line(r)).collect();
        Snapshot { cols: self.cols, lines, alt: self.alt_screen(), paste: self.bracketed_paste(), cursor: frame.cursor_cell, scrolled: !self.viewport_at_bottom() }
    }
}
