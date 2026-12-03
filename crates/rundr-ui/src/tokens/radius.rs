//! Corner radii by the role each is for (OpenCode writes them as literals, 223 times a `6.0`; its consistency is convention, and here a name is what keeps it).
//! Retired: 3, 3.5 (but for dots), 5, 7, 9 and 14.

/// A keycap, a badge, a group square, the resize pill, the scroll thumb.
pub const MARK: f32 = 2.0;
/// A menu row, the 20 pt close, a 24 pt small action, a 16 pt avatar tile, a skeleton bar.
pub const SMALL: f32 = 4.0;
/// A button, a tab, a row, a field, a menu's surface, a wash.
pub const CONTROL: f32 = 6.0;
/// A toast, a launcher card, a settings group, an inner card.
pub const CARD_INNER: f32 = 8.0;
/// A pane, the Changes, Files, Settings and empty-window cards, the peek.
pub const CARD: f32 = 10.0;
/// The palette, a list popover, a large dialog.
pub const POPOVER: f32 = 12.0;
/// A sheet's top corners.
pub const SHEET: f32 = 16.0;

/// A dot, a ring, a pill: half of its `size`.
pub const fn round(size: f32) -> f32 {
    size / 2.0
}

