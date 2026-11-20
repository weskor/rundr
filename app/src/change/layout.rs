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

/// One line-number cell for numbers of `digits` digits in a font `adv` wide.
pub fn number_w(adv: f32, digits: u32) -> f32 {
    (digits as f32 * adv + 2.0 * NUMBER_PAD).ceil()
}

/// Column B: the two line-number cells, the same for every row of a buffer (`digits` is the buffer's).
pub fn gutter_w(adv: f32, digits: u32) -> f32 {
    2.0 * number_w(adv, digits)
}

/// The first column's width in a change style: the thin bar of `fill` and `bars`, the sign column of `classic`.
pub fn bar_w(style: ChangeStyle) -> f32 {
    match style {
        ChangeStyle::Fill | ChangeStyle::Bars => BAR,
        ChangeStyle::Classic => SIGN,
    }
}

/// Where the grid ends and column C's padding starts: the first column (`bar`, from [`bar_w`]), A and B.
pub fn grid_w(adv: f32, digits: u32, bar: f32) -> f32 {
    bar + SLOT + gutter_w(adv, digits)
}

/// Column C's left edge, from the row's.
pub fn text_x(adv: f32, digits: u32, bar: f32) -> f32 {
    grid_w(adv, digits, bar) + TEXT_PAD
}
