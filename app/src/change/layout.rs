//! The column grid every row of the Review is drawn on, defined once. Left to right:
//!
//! | | |
//! |---|---|
//! | bar | [`BAR`] wide: the coloured edge of an added or removed line (a blank spacer on every other row), so nothing after it moves |
//! | A | [`SLOT`] wide: the leading icon, centred: a file's fold chevron, the bar's expand-all button, a hunk's chevron, a seen line's mark |
//! | B | the gutter: the old and the new line number (each [`number_w`] wide, right-aligned); on a file row the file-type icon sits here, at the new number's right edge |
//! | C | the text, from [`text_x`]: a file's path, "N unmodified lines" with its range and chunk buttons, a hunk's signature and the code |
//! | D | trailing, right-aligned at [`TRAIL`] from the right edge: `+N −M` |
//!
//! Under the `classic` change style the first column is [`SIGN`] wide and holds the `+` or `-` instead of a bar (`bar_w`); the
//! other columns move with it, on every row alike.
//!
//! **Split layout.** A line of code is two halves side by side: bar, A, the old gutter (one [`number_w`] cell: B is [`CELLS_SPLIT`]
//! cell wide instead of [`CELLS_UNIFIED`]) and the old text, then a [`DIVIDER`] hairline, then the new half: its own bar, its gutter (one
//! cell) and the new text, with [`TRAIL`] after each text. The two text cells share the width that is left equally (`grow`
//! from a zero basis), so the old and the new column are always as wide as each other, and the row is as wide as the view: nothing
//! scrolls sideways natively. Rows that span both sides (a file, a hunk, the bar of unmodified lines, a note, the composer) keep bar, A
//! and B, with B one cell wide, and start their text at the old text's x: column C is the same x on every kind of row. With lines not
//! wrapped a half clips its text and both halves show it shifted by the same offset (`z l` and `z h`; [`split_reach`] is how far), the
//! gutters held where they are. [`split_text_w`] is what a half's text can be as wide as at a given width, and [`MIN_HALF`] the narrowest
//! half a split is worth (a diff column under two of them is drawn unified).
//!
//! The cursor's bar is drawn over the first two points of the row and takes no room. The kit has no spacing scale of
//! its own (its tokens are colours, type, radii, elevation and motion), so the metrics here are the ones its diff view and
//! sidebar use: the diff view's 3 point bar and its 12 and 24 point code padding, the sidebar's 8 point inset, the 16 point
//! icon of its rows and the 4 point step the sizes are multiples of. Row heights are in `view`.

use crate::settings::ChangeStyle;

/// The coloured bar of an added or removed line (the kit's diff view draws the same 3 points).
pub const BAR: f32 = 3.0;
/// The size icons are drawn at.
pub const ICON: f32 = 16.0;
/// Column A: an icon with 4 points around it, which is also what a fold chevron's press target is.
pub const SLOT: f32 = ICON + 8.0;
/// Space inside a line-number cell on each side (the sidebar's inset).
pub const NUMBER_PAD: f32 = 8.0;
/// Space between the grid and column C's text, as the kit's diff view puts before its code.
pub const TEXT_PAD: f32 = 12.0;
/// Space between column D and the right edge, as the kit's diff view leaves after its code.
pub const TRAIL: f32 = 24.0;
/// Space between the pieces of text in a row.
pub const GAP: f32 = 8.0;
/// Space between the added and the removed count.
pub const COUNT_GAP: f32 = 4.0;
/// The first column under the `classic` style: room for a `+` or `-` in the code's font, centred (in the other two styles it is
/// [`BAR`] wide, so the grid is the same for every row of a buffer in whichever style it is drawn).
pub const SIGN: f32 = 12.0;
/// The hairline between the old and the new half of a split row (the file's rule colour, one point so it is one pixel at scale 1).
pub const DIVIDER: f32 = 1.0;
/// The narrowest a half of a split row is allowed to be: the kit's code column and a gutter. A diff column that cannot give both halves
/// this is drawn unified.
pub const MIN_HALF: f32 = 420.0;
/// How many line-number cells column B holds: the old and the new in the unified layout, the old only in the split one (the new has its
/// own gutter in the new half).
pub const CELLS_UNIFIED: u32 = 2;
pub const CELLS_SPLIT: u32 = 1;

/// One line-number cell for numbers of `digits` digits in a font `adv` wide.
pub fn number_w(adv: f32, digits: u32) -> f32 {
    (digits as f32 * adv + 2.0 * NUMBER_PAD).ceil()
}

/// Column B: `cells` line-number cells, the same for every row of a buffer (`digits` is the buffer's).
pub fn gutter_w(adv: f32, digits: u32, cells: u32) -> f32 {
    cells as f32 * number_w(adv, digits)
}

/// The first column's width in a change style: the thin bar of `fill` and `bars`, the sign column of `classic`.
pub fn bar_w(style: ChangeStyle) -> f32 {
    match style {
        ChangeStyle::Fill | ChangeStyle::Bars => BAR,
        ChangeStyle::Classic => SIGN,
    }
}

/// Where the grid ends and column C's padding starts: the first column (`bar`, from [`bar_w`]), A and B.
pub fn grid_w(adv: f32, digits: u32, bar: f32, cells: u32) -> f32 {
    bar + SLOT + gutter_w(adv, digits, cells)
}

/// Column C's left edge, from the row's.
pub fn text_x(adv: f32, digits: u32, bar: f32, cells: u32) -> f32 {
    grid_w(adv, digits, bar, cells) + TEXT_PAD
}

/// What a split row's new half holds before its text: its own bar and its one gutter cell.
pub fn new_gutter_w(adv: f32, digits: u32, bar: f32) -> f32 {
    bar + number_w(adv, digits)
}

/// How wide the text of one half can be when the row is `width` wide (the two cells share what the grids and the divider leave), without
/// its padding on either side.
pub fn split_text_w(adv: f32, digits: u32, bar: f32, width: f32) -> f32 {
    let fixed = grid_w(adv, digits, bar, CELLS_SPLIT) + DIVIDER + new_gutter_w(adv, digits, bar) + 2.0 * (TEXT_PAD + TRAIL);
    ((width - fixed) / 2.0).max(0.0)
}

/// How far the code of a split row can be scrolled sideways: what the widest line of `columns` characters has beyond the text a half shows
/// in a row `width` wide. Both halves move by the same amount, so the offset is the widest line's.
pub fn split_reach(adv: f32, digits: u32, bar: f32, columns: u32, width: f32) -> f32 {
    (columns as f32 * adv - split_text_w(adv, digits, bar, width)).max(0.0)
}

/// Whether a diff column `width` wide has room for two halves; an unknown width (0: nothing has been laid out yet) is taken to have it.
pub fn split_fits(width: f32) -> bool {
    width <= 0.0 || width >= 2.0 * MIN_HALF
}
