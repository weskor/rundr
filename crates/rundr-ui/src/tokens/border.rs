//! Borders: OpenCode draws a rule as a border of rune's (`rune::rule`, `border_sides` + `border_layout`: the width is snapped to whole device pixels as Chromium snaps a CSS border, so a
//! 0.5 pt rule is one crisp pixel at 1x, 1.25x, 1.5x and 2x and a 1 pt rule one pixel up to 1.5x and two at 2x) in an alpha token of the theme (`border`, `border_muted`), so it takes the
//! ground's hue in every theme. A ring (`ring_in`, `ring_out`: a 0.5 pt box-shadow, [`super::elevation`]) is the outline of a card, not a rule. Nothing in a view says a width and a
//! colour together: it says which rule it is. A rule is never a fill 0.5 or 1 pt thick (`el().h(0.5).fill(c)`): a fill snaps its two edges to the pixel grid separately and one that
//! lands on a half pixel at 1x is not drawn; the `tokens` guardrail lists them.
//!
//! | Width | Name | For |
//! |---|---|---|
//! | 0.5 | [`HAIR`] | a rule under a pane's header or a tab strip (`border`), between rows of an inner card (`border`), a list's divider (`border_muted`), an edge on an inner card |
//! | 1.0 | [`LINE`] | a rule under a toolbar, under a file's header, down the inner edge of a sidebar column (`border`); a field's edge while it has the keyboard, a mark's outline |
//! | 1.5 | [`RING`] | the ring of a status mark, an empty checkbox |
//! | 2.0 | [`SELECTED`] | the chosen picture card |
//!
//! The colour is a [`super::Colors`] role: `border` for a structure (a header's rule, a seam, an edge), `border_muted` for a divider inside one (a list's, a card's ring), `border_strong`
//! for a hovered edge, `focus` for the keyboard.

use rune::{Color, El, el};

/// A rule or an edge.
pub const HAIR: f32 = 0.5;
/// A field's edge under the keyboard, a mark's outline.
pub const LINE: f32 = 1.0;
/// A status mark's ring.
pub const RING: f32 = 1.5;
/// The chosen picture card's ring.
pub const SELECTED: f32 = 2.0;

/// The borders an element can take, by what they are for. A side's rule draws in the box (rune's border takes no room); an element that must grow by it
/// says `border_layout()` itself.
pub trait Borders {
    /// A 0.5 pt edge all round.
    fn edge(self, c: Color) -> El;
    /// A 1 pt edge all round.
    fn line(self, c: Color) -> El;
    /// A 1.5 pt ring all round.
    fn ring(self, c: Color) -> El;
    /// A 2 pt ring all round.
    fn selected(self, c: Color) -> El;
    /// A 0.5 pt rule on the top side only.
    fn rule_top(self, c: Color) -> El;
    /// A 0.5 pt rule on the bottom side only.
    fn rule_bottom(self, c: Color) -> El;
    /// A 0.5 pt rule on the leading side only.
    fn rule_start(self, c: Color) -> El;
    /// A 0.5 pt rule on the trailing side only.
    fn rule_end(self, c: Color) -> El;
}

impl Borders for El {
    fn edge(self, c: Color) -> El {
        self.border(HAIR, c)
    }

    fn line(self, c: Color) -> El {
        self.border(LINE, c)
    }

    fn ring(self, c: Color) -> El {
        self.border(RING, c)
    }

    fn selected(self, c: Color) -> El {
        self.border(SELECTED, c)
    }

    fn rule_top(self, c: Color) -> El {
        self.border_sides([HAIR, 0.0, 0.0, 0.0], c)
    }

    fn rule_bottom(self, c: Color) -> El {
        self.border_sides([0.0, 0.0, HAIR, 0.0], c)
    }

    fn rule_start(self, c: Color) -> El {
        self.border_sides([0.0, 0.0, 0.0, HAIR], c)
    }

    fn rule_end(self, c: Color) -> El {
        self.border_sides([0.0, HAIR, 0.0, 0.0], c)
    }

}

/// A table cell's grid lines: a 0.5 pt rule on its trailing and its bottom sides.
pub fn rule_cell(cell: El, c: Color) -> El {
    cell.border_sides([0.0, HAIR, HAIR, 0.0], c)
}

/// A rule of its own across a column: one device pixel high (0.5 pt at 2x), `c`.
pub fn rule_h(c: Color) -> El {
    el().w_full().rule_bottom(c).border_layout().a11y_hidden()
}

/// A rule of its own down a row: one device pixel wide.
pub fn rule_v(c: Color) -> El {
    el().h_full().rule_start(c).border_layout().a11y_hidden()
}

/// A 1 pt rule on `e`'s top side that takes its room from the contents, as a CSS border does (`border_sides([1, 0, 0, 0], c)` and `border_layout()`).
pub fn line_top(e: El, c: Color) -> El {
    e.border_sides([LINE, 0.0, 0.0, 0.0], c).border_layout()
}

/// A 1 pt rule on `e`'s bottom side, inside its box: a toolbar's, a file header's.
pub fn line_bottom(e: El, c: Color) -> El {
    e.border_sides([0.0, 0.0, LINE, 0.0], c).border_layout()
}

/// A 1 pt rule on `e`'s leading side.
pub fn line_start(e: El, c: Color) -> El {
    e.border_sides([0.0, 0.0, 0.0, LINE], c).border_layout()
}

/// A 1 pt rule on `e`'s trailing side: the inner edge of a sidebar column, which takes its room from the column's contents.
pub fn line_end(e: El, c: Color) -> El {
    e.border_sides([0.0, LINE, 0.0, 0.0], c).border_layout()
}

/// A 1 pt rule of its own across a column (`rune::rule(1.0, c)`, OpenCode's `ui.divider`: a toolbar's).
pub fn line_h(c: Color) -> El {
    line_bottom(el().w_full(), c).a11y_hidden()
}

/// A 1 pt rule of its own down a row.
pub fn line_v(c: Color) -> El {
    line_start(el().h_full(), c).a11y_hidden()
}
