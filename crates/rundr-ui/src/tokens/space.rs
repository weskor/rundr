//! The spacing scale and the sizes chrome is built on (`SPEC.md` 1.4). A gap or a padding is one of `S1` to `S8`; a card sits `INSET` from the window and `SEAM` from
//! the next card; a control is `H_CONTROL` high.

pub const S1: f32 = 2.0;
pub const S2: f32 = 4.0;
pub const S3: f32 = 6.0;
pub const S4: f32 = 8.0;
pub const S5: f32 = 12.0;
pub const S6: f32 = 16.0;
pub const S7: f32 = 24.0;
pub const S8: f32 = 32.0;

/// A card's distance from the window's edge, the sidebar and the tab strip.
pub const INSET: f32 = 8.0;
/// The gap between two cards: space, not a line; it is also the resize hit area.
pub const SEAM: f32 = 8.0;
/// A 20 pt slot: a close button, the end-of-row status.
pub const H_SLOT: f32 = 20.0;
/// A small action, a toast button, a terminal pane's header.
pub const H_SMALL: f32 = 24.0;
/// Every button, tab, row and field.
pub const H_CONTROL: f32 = 28.0;
/// A palette or list row.
pub const H_LIST: f32 = 32.0;
/// The search row of a list popover.
pub const H_SEARCH: f32 = 36.0;
/// A card header that holds controls: Settings, Changes, Files. Not a terminal pane's.
pub const H_BAR: f32 = 48.0;
/// The sidebar's default width, and the bounds it is resized within.
pub const W_SIDEBAR: f32 = 240.0;
pub const W_SIDEBAR_MIN: f32 = 136.0;
pub const W_SIDEBAR_MAX: f32 = 640.0;
/// Prose, an empty state and a settings column.
pub const W_COLUMN: f32 = 696.0;
/// A glyph in a 28 pt slot (inset 6); 14 for the lead of a row.
pub const ICON: f32 = 16.0;
pub const ICON_ROW: f32 = 14.0;
/// A worktree row's indent per depth in the sidebar (`sidebar/rows.rs`).
pub const INDENT: f32 = 14.0;
/// A launcher card (`features/panels/src/menus.rs:106-114`): its height, and the column it sits in.
pub const H_LAUNCHER: f32 = 41.0;
pub const W_EMPTY: f32 = 560.0;
/// A launcher's horizontal padding.
pub const PX_LAUNCHER: f32 = 14.0;
/// The empty pane: its mark's size, its sentence's widest, and how far under the middle it sits (`features/panels/src/view/pane.rs:226-233`: pb 192, so it sits high).
pub const MARK: f32 = 56.0;
pub const W_NOTE: f32 = 224.0;
pub const PB_NOTE: f32 = 192.0;
/// Where the empty card's column starts under the card's top (`home.rs:690`).
pub const TOP_EMPTY: f32 = 96.0;
/// The tab preview card's widest, and how far under its tab it hangs.
pub const W_PREVIEW: f32 = 320.0;
pub const GAP_PREVIEW: f32 = 8.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_is_opencodes_and_the_seam_is_the_inset() {
        assert_eq!([S1, S2, S3, S4, S5, S6, S7, S8], [2.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0]);
        assert_eq!(SEAM, INSET, "a card is as far from the window as from the next card");
        let steps = [H_SLOT, H_SMALL, H_CONTROL, H_LIST, H_SEARCH, H_BAR];
        assert!(steps.windows(2).all(|w| w[0] < w[1]), "the heights grow: {steps:?}");
    }
}
