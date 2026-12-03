//! Borders: OpenCode draws every rule and edge as a 0.5 pt alpha hairline (`border_muted`, `border`; `pane.rs:95` `rule(0.5, p.border)`), so it takes the ground's hue in every
//! theme and is one device pixel at 2x (rune snaps a border under one pixel to one). Nothing in a view says a width and a colour together: it says which hairline it is.
//!
//! | Width | Name | For |
//! |---|---|---|
//! | 0.5 | [`HAIR`] | a rule under a header, between sidebar sections, an edge on an inner card |
//! | 1.0 | [`LINE`] | a field's edge while it has the keyboard, a mark's outline |
//! | 1.5 | [`RING`] | the ring of a status mark, an empty checkbox |
//! | 2.0 | [`SELECTED`] | the chosen picture card |
//!
//! The colour is a [`super::Colors`] role: `border_muted` for a rule, `border` for an edge, `border_strong` for a hovered edge, `focus` for the keyboard.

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

/// A rule of its own across a column: one device pixel high (0.5 pt at 2x), `c` (a `border_muted`).
pub fn rule_h(c: Color) -> El {
    el().w_full().rule_bottom(c).border_layout().a11y_hidden()
}

/// A rule of its own down a row: one device pixel wide.
pub fn rule_v(c: Color) -> El {
    el().h_full().rule_start(c).border_layout().a11y_hidden()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_widths_grow_from_the_hairline() {
        assert_eq!([HAIR, LINE, RING, SELECTED], [0.5, 1.0, 1.5, 2.0]);
    }
}
