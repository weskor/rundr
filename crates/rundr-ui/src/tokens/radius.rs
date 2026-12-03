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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_radii_are_the_scale_opencode_draws_in_and_grow_with_the_surface() {
        let scale = [MARK, SMALL, CONTROL, CARD_INNER, CARD, POPOVER, SHEET];
        assert_eq!(scale, [2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 16.0]);
        assert!(scale.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(round(7.0), 3.5);
    }

    /// The kit's own radii (`k.radius.*`) are the same scale: a view that reaches for the kit's names draws what the tokens say.
    #[test]
    fn the_kits_radii_are_these_roles() {
        let k = crate::theme::kit(true);
        assert_eq!([k.radius.xs, k.radius.sm, k.radius.md, k.radius.lg, k.radius.xl], [MARK, SMALL, CONTROL, CARD_INNER, CARD]);
    }
}
