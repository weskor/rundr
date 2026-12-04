//! How the Overview uses the room it has: a pure function of the panel's width, as `rundr_change::bar` is of the bar's.
//!
//! - **Narrow** (under [`WIDE_FROM`], the side panel and a window's half): one column, its sides [`PAD_NARROW`] points in (16 under [`ROOMY_FROM`], 24 from it) and at most [`COLUMN_MAX`] wide, centred.
//! - **Wide** (from [`WIDE_FROM`]): a main column (the title, the discussion, the description, the commits) beside a right rail (what needs the person, the request's facts, the checks, the review's
//!   progress, the change by kind, what was sent to agents) that holds its place while the main column scrolls. The rail is 30 % of the page's room between [`RAIL_MIN`] and [`RAIL_MAX`], the main
//!   column the rest up to [`MAIN_MAX`] (the prose's comfortable measure), and the whole is centred with at most [`PAGE_MAX`] between the sides, so no line runs long on a big screen.
//!
//! Why 880: the rail's least width (280) and the gap (32) leave the main column 520 there, which is still some 65 characters of prose; below that the rail would eat the text, and one column
//! of at most 720 reads better (760 and under: one column; the side panel is 480). A width not known yet (the first frame) is narrow: the panel is the common case.

/// The panel width from which the right rail is beside the main column.
pub const WIDE_FROM: f32 = 880.0;
/// The one column's widest, and the main column's.
pub const COLUMN_MAX: f32 = 720.0;
pub const MAIN_MAX: f32 = 760.0;
pub const RAIL_MIN: f32 = 280.0;
pub const RAIL_MAX: f32 = 340.0;
/// The room between the main column and the rail.
pub const GAP: f32 = 32.0;
/// The page's sides, in a narrow panel and from [`ROOMY_FROM`] points.
pub const PAD_NARROW: f32 = 16.0;
pub const PAD: f32 = 24.0;
pub const ROOMY_FROM: f32 = 560.0;
/// The widest the two columns and their gap are together.
pub const PAGE_MAX: f32 = MAIN_MAX + GAP + RAIL_MAX;
/// The width taken for a panel that has not been laid out yet: the old column of 696 and its padding.
const UNKNOWN_W: f32 = 744.0;
/// What a card of the page keeps on each side of what it holds (a description's code and diagrams get what is left).
pub const CARD_PAD: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// One column.
    Narrow,
    /// The main column and the right rail.
    Wide,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub form: Form,
    /// The page's distance from each side of the panel.
    pub pad: f32,
    /// The main column's width (the one column's, where narrow).
    pub main: f32,
    /// The rail's width; none where narrow.
    pub rail: f32,
}

impl Layout {
    /// What the page takes between its two paddings.
    pub fn page(&self) -> f32 {
        match self.form {
            Form::Narrow => self.main,
            Form::Wide => self.main + GAP + self.rail,
        }
    }

    /// The room for a description's code block or diagram: its column less its card's padding.
    pub fn body(&self) -> f32 {
        self.main - 2.0 * CARD_PAD
    }

    pub fn wide(&self) -> bool {
        self.form == Form::Wide
    }
}

/// The layout for a panel `panel_w` points wide (0 or less: not laid out yet).
pub fn of(panel_w: f32) -> Layout {
    if panel_w < WIDE_FROM {
        let w = if panel_w > 0.0 { panel_w } else { UNKNOWN_W };
        let pad = if w < ROOMY_FROM { PAD_NARROW } else { PAD };
        return Layout { form: Form::Narrow, pad, main: (w - 2.0 * pad).clamp(0.0, COLUMN_MAX), rail: 0.0 };
    }
    let room = panel_w.min(PAGE_MAX + 2.0 * PAD) - 2.0 * PAD;
    let rail = (room * 0.3).clamp(RAIL_MIN, RAIL_MAX);
    Layout { form: Form::Wide, pad: PAD, main: (room - GAP - rail).min(MAIN_MAX), rail }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layout at each width the Overview is seen at: the side panel, a half window, the breakpoint, a window, a maximised one and a very wide one.
    #[test]
    fn every_width_has_its_layout() {
        // (panel width, form, pad, main, rail)
        let table = [
            (0.0, Form::Narrow, 24.0, 696.0, 0.0),
            (320.0, Form::Narrow, 16.0, 288.0, 0.0),
            (480.0, Form::Narrow, 16.0, 448.0, 0.0),
            (560.0, Form::Narrow, 24.0, 512.0, 0.0),
            (760.0, Form::Narrow, 24.0, 712.0, 0.0),
            (879.0, Form::Narrow, 24.0, 720.0, 0.0),
            (880.0, Form::Wide, 24.0, 520.0, 280.0),
            (1000.0, Form::Wide, 24.0, 634.4, 285.6),
            (1212.0, Form::Wide, 24.0, 760.0, 339.6),
            (1920.0, Form::Wide, 24.0, 760.0, 339.6),
        ];
        for (w, form, pad, main, rail) in table {
            let l = of(w);
            assert_eq!(l.form, form, "form at {w}");
            assert_eq!(l.pad, pad, "pad at {w}");
            assert!((l.main - main).abs() < 0.1, "main at {w}: {}", l.main);
            assert!((l.rail - rail).abs() < 0.1, "rail at {w}: {}", l.rail);
        }
    }

    /// The page never takes more than the panel gives it, and never more than the widest it may be.
    #[test]
    fn the_page_fits_and_is_capped() {
        for w in (1..=2400).step_by(7) {
            let (w, l) = (w as f32, of(w as f32));
            assert!(l.page() + 2.0 * l.pad <= w.max(2.0 * l.pad) + 0.01, "{w}: {l:?} does not fit");
            assert!(l.page() <= PAGE_MAX + 0.01, "{w}: {l:?} is too wide");
            assert!(l.main <= MAIN_MAX + 0.01, "{w}: the main column is too wide");
        }
    }
}
