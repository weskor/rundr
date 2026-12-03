//! The numbers the Changes view's drawing names, once. The kit has no spacing scale of its own (its tokens are colours, type, radii, elevation and
//! motion), so this file is where they live: the spacing steps ([`space`]), the heights of controls ([`control`]), bands ([`band`]) and rows
//! ([`row`]), the icon sizes ([`icon`]), the radii the kit has no token for ([`radius`]), the floating surfaces' sizes ([`dialog`]) and the type
//! scale by role ([`ty`]). A padding, a gap, a height or a size in `change/` is one of these names, not a number; a number that is not on the
//! scale is a decision to make here, in one place. The kit's own metrics stay as the kit draws them (a `Dialog` pads 16, a close button is 20).

/// The spacing steps. Every padding, gap and margin is one of these.
pub mod space {
    /// Rules and dividers.
    pub const HAIR: f32 = 1.0;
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
}

/// Bands: strips that span a column. A band never changes height between modes.
pub mod band {
}

/// Rows. A row's pitch is its height: no gap between rows.
pub mod row {
    /// A list row: tree, picker, menu, Overview check and commit, summary row, notes row, a hunk's bar.
    pub const LIST: f32 = crate::dialog::LIST_ROW;
}

/// The sizes icons are drawn at.
pub mod icon {
    /// The size of an icon: a row's leading icon, an icon button's glyph.
    pub const REGULAR: f32 = 16.0;
    /// A mark inside a box or a chip, a spinner, an open arrow, a notes icon.
    pub const SMALL: f32 = 14.0;
}

/// The corners the kit has no token for (everything else is `k.radius.*`).
pub mod radius {
}

/// Floating surfaces. The dialogs are OpenCode's presets (`dialog`: their widths, paddings and corners are the preset's); what is a scale name here is how far the
/// window's edge is from one, and so how tall it gets (the popovers under the header are held to it too).
/// The bars of a Changes view's card: the header, the toolbar, the tree's head and the steps' head are `BAR_H` tall on `BAR_PAD`; a row of a list and a control are `ROW_H`.
pub mod bar {
    /// A bar (the header, the toolbar, the tree's head), a row of a list, and a control.
    pub const BAR_H: f32 = opencode_ui::panel_chrome::BAR_H;
    pub const ROW_H: f32 = opencode_ui::panel_chrome::ROW_H;
    /// A bar's inset.
    pub const BAR_PAD: f32 = 12.0;
}

pub mod dialog {
    use super::space;
    /// The window's edge is at least this far from a dialog on each side; a dialog is at most the window less twice this high.
    pub const EDGE: f32 = space::XXL;
    /// The tallest a dialog is in a window `window_h` high (its body's list scrolls inside what is left).
    pub fn max_h(window_h: f32) -> f32 {
        (window_h - 2.0 * EDGE).max(0.0)
    }
}

/// The type scale by role, in the kit's tokens (rule 1): one style per role. A role's colour is the caller's.
pub mod ty {
    use rune::TextStyle;
    use rune_kit::Kit;

    /// The title of a card or a popover (a state card, a notice, the commit's card): 14 / 500 / 21.
    pub fn card_title(k: &Kit) -> TextStyle {
        k.ty.body_medium
    }
    /// A row's title: 13 / 20, medium for the current row.
    pub fn row_title(k: &Kit, current: bool) -> TextStyle {
        if current { k.ty.ui_medium } else { k.ty.ui }
    }
    /// A caption, a hint, a status word, a detail: 11 / 12.
    pub fn caption(k: &Kit) -> TextStyle {
        k.ty.small
    }
}
