//! The column grid every row of the Review is drawn on, defined once. Left to right:
//!
//! | | |
//! |---|---|
//! | bar | [`BAR`] wide: the coloured edge of an added or removed line (a blank spacer on every other row), so nothing after it moves |
//! | A | [`SLOT`] wide: the leading icon, centred: a file's fold chevron, the bar's expand-all button, a hunk's chevron, a seen line's mark |
//! | B | the gutter: the old and the new line number (each [`number_w`] wide, right-aligned); on a file row the file-type icon sits here, at the new number's right edge |
//! | C | the text, from [`text_x`]: a file's path, "N unmodified lines" with its range and chunk buttons, a hunk's signature and the code |
//! | D | trailing, right-aligned at [`COUNTS_END`] from the right edge: `+N −M` (the text's own trailing space is [`TRAIL`]); a file's viewed box is after it, its right edge [`space::INSET`] from the edge |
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
//! The cursor's bar is drawn over the first two points of the row and takes no room.
//!
//! **The scale.** The kit has no spacing scale of its own (its tokens are colours, type, radii, elevation and motion), so this file is where
//! the Changes view's numbers are named, once: the spacing steps ([`space`]), the heights of controls ([`control`]), bands ([`band`]) and rows
//! ([`row`]), the icon sizes ([`icon`]), the radii the kit has no token for ([`radius`]), the floating surfaces' sizes ([`dialog`]) and the type
//! scale by role ([`ty`]). A padding, a gap, a height or a size in `change/` is one of these names, not a number; a number that is not on the
//! scale is a decision to make here, in one place. The kit's own metrics stay as the kit draws them (a `Dialog` pads 16, a close button is 20).
//! The grid's names below are the scale's steps in the grid's words.

use crate::settings::ChangeStyle;

/// The spacing steps. Every padding, gap and margin is one of these.
pub mod space {
    /// Rules and dividers.
    pub const HAIR: f32 = 1.0;
    /// An optical offset only (a glyph's own side bearing, a rule inside a band): never the gap between two things.
    pub const NUDGE: f32 = 2.0;
    /// An icon to its label, a tight cluster of icon buttons, `+N` to `−M`, a popover to its anchor.
    pub const XS: f32 = 4.0;
    /// Between the buttons of one group, between pieces of text in a row, a row's fill inset in a panel or list, a card's padding y.
    pub const SM: f32 = 8.0;
    /// A card's padding x, between a control group and the next, a list's text after its icon slot.
    pub const MD: f32 = 12.0;
    /// The card's side inset: the glyph line of every band (header, sub-bar, strips, footer, panels).
    pub const INSET: f32 = 14.0;
    /// What a control's or row's fill is inset from the card, `SM`, short of the glyph line, `INSET`: the room between a fill's edge and the glyph
    /// on the 14-pt line. Not a gap between two things: the picker's, the close button's and a side panel's row content are this far inside their fill.
    pub const LINE: f32 = INSET - SM;
    /// A floating surface's padding (the kit's `Dialog`), between a body and its footer.
    pub const LG: f32 = 16.0;
    /// A page's padding, the grid's trailing space, between sections inside a card.
    pub const XL: f32 = 24.0;
    /// Between the sections of a page.
    pub const XXL: f32 = 32.0;
}

/// The heights of controls, which are the kit's sizes (`ControlSize::Small`, `Regular`, `Large`); a control is the height of the group it is in.
pub mod control {
    /// Inside a card, a list row, a popover body, or a chip.
    pub const SMALL: f32 = 20.0;
    /// The sub-bar, page heads, dialog and state-card actions.
    pub const REGULAR: f32 = 24.0;
    /// The header's first row, the strips and the transport; a segmented control.
    pub const LARGE: f32 = 28.0;
    /// A checkbox is drawn 16 and pressed 24.
    pub const BOX: f32 = 16.0;
    pub const HIT: f32 = 24.0;
}

/// Bands: strips that span a column. A band never changes height between modes.
pub mod band {
    /// The header's first row.
    pub const HEADER: f32 = 44.0;
    /// The Play transport: 42 between two rules.
    pub const TRANSPORT: f32 = 44.0;
    /// What a secondary band holds: the step strip (Walkthrough and Review), the tree's head and filter, the picker's search.
    pub const SECOND: f32 = 36.0;
    /// A secondary band and its rule.
    pub const SECOND_RULE: f32 = SECOND + super::space::HAIR;
    /// The sub-bar and the footer.
    pub const SUBBAR: f32 = 28.0;
    pub const FOOTER: f32 = 28.0;
}

/// Rows. A row's pitch is its height: no gap between rows.
pub mod row {
    /// A line of code.
    pub const CODE: f32 = 20.0;
    /// A list row: tree, picker, menu, Overview check and commit, summary row, notes row, a hunk's bar.
    pub const LIST: f32 = 28.0;
    /// A two-line row: a rail step, a menu item with a description, a notes-list row.
    pub const TWO_LINE: f32 = 40.0;
    /// A file's head: Review's file row, the excerpt head in Read and Play.
    pub const FILE: f32 = 40.0;
    /// A Read row (the map's head, an also-row, a question), a note row under a line, the picker's caption row.
    pub const TALL: f32 = 32.0;
}

/// The sizes icons are drawn at.
pub mod icon {
    /// The size of an icon: a row's leading icon, an icon button's glyph.
    pub const REGULAR: f32 = 16.0;
    /// A mark inside a box or a chip, a spinner, an open arrow, a notes icon.
    pub const SMALL: f32 = 14.0;
    /// The look-closely eye.
    pub const MARK: f32 = 12.0;
}

/// The corners the kit has no token for (everything else is `k.radius.*`).
pub mod radius {
    /// The edge of a mark or a cursor bar, 2 or 3 points wide.
    pub const MARK: f32 = 1.0;
    /// A circle of `diameter`.
    pub fn circle(diameter: f32) -> f32 {
        diameter / 2.0
    }
}

/// Floating surfaces. The kit's `Dialog` pads its header 16 and puts its panel 16 from the window's edge; the Changes view's dialogs follow it.
pub mod dialog {
    use super::space;
    /// A dialog's padding, and the gap between its body and its footer.
    pub const PAD: f32 = space::LG;
    /// The widths: a confirmation, a form, a list or a preview.
    pub const S: f32 = 400.0;
    pub const M: f32 = 520.0;
    pub const L: f32 = 620.0;
    /// The window's edge is at least this far from a dialog on each side; a dialog is at most the window less twice this high.
    pub const EDGE: f32 = space::XXL;
    /// The footer row: the padding above, a regular button, the padding below.
    pub const FOOTER_H: f32 = PAD + super::control::REGULAR + PAD;
    /// The kit `Dialog`'s header with no description: its padding and a 13-pt title. What a dialog's body and footer have of its height is what is left of [`max_h`] after this.
    pub const HEADER_H: f32 = 50.0;
    /// The tallest a dialog is in a window `window_h` high (its body's list scrolls inside what is left).
    pub fn max_h(window_h: f32) -> f32 {
        (window_h - 2.0 * EDGE).max(0.0)
    }
}

/// The side panels: the steps' rail, the file tree, the notes column.
pub const PANEL_W: f32 = 280.0;
/// The mode control: three equal segments of 104. The spec's 3 x 96 (288) cannot hold "Walkthrough": the kit's `SegmentedControl` pads a segment 12 on each
/// side inside a 1-pt border, so the label's 78 needs 104 (measured: at 96 the label is cut to "Walkthro…"). 312 is the least that does not cut it.
pub const MODE_W: f32 = 3.0 * 104.0;

/// The type scale by role, in the kit's tokens (rule 1): one style per role. A role's colour is the caller's.
pub mod ty {
    use rune::TextStyle;
    use rune_kit::Kit;

    /// The code's font size, and the narration's.
    pub const CODE_SIZE: f32 = 13.0;
    pub const NARRATION_SIZE: f32 = 17.0;
    pub const NARRATION_LINE: f32 = 26.0;

    /// What a page is about (a step in Read, "The rest", the Overview's request): 17 / 600 / 24, the kit's largest content heading.
    pub fn page_title(k: &Kit) -> TextStyle {
        TextStyle { size: 17.0, line_height: 24.0, weight: 600.0, ..k.ty.body }
    }
    /// The title of a card or a popover (a state card, a notice, the commit's card): 14 / 500 / 21.
    pub fn card_title(k: &Kit) -> TextStyle {
        k.ty.body_medium
    }
    /// A section of a page (Overview, Read): 14 / 500 / 21.
    pub fn section_heading(k: &Kit) -> TextStyle {
        k.ty.body_medium
    }
    /// A group inside a panel, a list or a dialog ("Notes", "By kind", "Not sent", a check group), in `text_faint`: 11 / 530 / 12.
    pub fn group_label(k: &Kit) -> TextStyle {
        k.ty.small_medium
    }
    /// The view's title in the header: 13 / 530 / 20.
    pub fn view_title(k: &Kit) -> TextStyle {
        k.ty.ui_medium
    }
    /// A row's title: 13 / 20, medium for the current row.
    pub fn row_title(k: &Kit, current: bool) -> TextStyle {
        if current { k.ty.ui_medium } else { k.ty.ui }
    }
    /// A figure in the sub-bar: 12 / 18.
    pub fn figure(k: &Kit) -> TextStyle {
        k.ty.text_xsmall
    }
    /// A caption, a hint, a status word, a detail: 11 / 12.
    pub fn caption(k: &Kit) -> TextStyle {
        k.ty.small
    }
    /// Code in a diff or an excerpt: the kit's mono at 13 on a 20 line.
    pub fn code(k: &Kit) -> TextStyle {
        TextStyle { size: CODE_SIZE, line_height: super::row::CODE, ..k.ty.mono }
    }
    /// Code-like words in a list (a sha, a grep hit's path) and the counts `+N −M` there: the kit's mono, 12 / 18.
    pub fn list_code(k: &Kit) -> TextStyle {
        k.ty.mono
    }
    /// The narration of a step: 17 / 26.
    pub fn narration(k: &Kit) -> TextStyle {
        TextStyle { size: NARRATION_SIZE, line_height: NARRATION_LINE, ..k.ty.body }
    }
}

/// The coloured bar of an added or removed line (the kit's diff view draws the same 3 points).
pub const BAR: f32 = 3.0;
/// The size icons are drawn at.
pub const ICON: f32 = icon::REGULAR;
/// Column A: an icon with 4 points around it, which is also what a fold chevron's press target is.
pub const SLOT: f32 = ICON + 2.0 * space::XS;
/// Space inside a line-number cell on each side (the sidebar's inset).
pub const NUMBER_PAD: f32 = space::SM;
/// Space between the grid and column C's text, as the kit's diff view puts before its code.
pub const TEXT_PAD: f32 = space::MD;
/// Space between column D and the right edge, as the kit's diff view leaves after its code.
pub const TRAIL: f32 = space::XL;
/// Where column D, `+N −M`, ends, from the right edge of the pane: a file's header, a hunk's bar and an excerpt's head are one column. A file's viewed box (16 pt) is the
/// header's last item and its right edge is on the card's `INSET` line, so the figures end `XS` before the box: 14 + 16 + 4. (The text's own trailing space is [`TRAIL`].)
pub const COUNTS_END: f32 = space::INSET + control::BOX + space::XS;
/// What follows the viewed box's 24-pt hit area: the box is drawn 4 pt inside it, so the hit area ends `INSET − 4` short of the edge and the box ends on the `INSET` line.
pub const TICK_MARGIN: f32 = COUNTS_END - control::HIT;
/// The widest a card under a line (a saved note, a thread, the composer) is: a card starts at column C and is the room that is left, or this, if less.
pub const CARD_MEASURE: f32 = 640.0;
/// Space between the pieces of text in a row.
pub const GAP: f32 = space::SM;
/// The block every state card is: a loading, empty, failed, "nothing ahead" and walkthrough-state screen is one column this wide, centred in the body, its
/// text left-aligned on one edge and its buttons under the text from that edge.
pub const STATE_W: f32 = 460.0;
/// The widest a paragraph of prose is on a page that is wider than a text column wants (the Overview's description inside its 780-pt column): the same
/// measure as a card under a line.
pub const PROSE_MEASURE: f32 = CARD_MEASURE;
/// Space between the added and the removed count.
pub const COUNT_GAP: f32 = space::XS;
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
