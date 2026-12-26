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
/// A file tree's rows stand `INSET` from the column's start and `INSET + TREE_GUTTER` from its end: OpenCode's Pierre tree (`apps/desktop/src/plugin_host/native/tree.rs:327` `px(8)`, the
/// scroller's `TREE_GUTTER` 6 kept at the end whether or not the rows overflow, `crates/opencode-ui/src/scroller.rs:51,177`) measures 8 and 14.
pub const TREE_GUTTER: f32 = 6.0;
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
/// The header of a page: Settings, Automations, Repositories. Not a terminal pane's.
pub const H_BAR: f32 = 48.0;
/// The side panel's two bars, its tabs and under them the controls of the tab in front: slimmer than a page's header, because what is read starts under both.
pub const H_STRIP: f32 = 40.0;
pub const H_TOOLS: f32 = 36.0;
/// The sidebar's default width, and the bounds it is resized within.
pub const W_SIDEBAR: f32 = 240.0;
pub const W_SIDEBAR_MIN: f32 = 136.0;
pub const W_SIDEBAR_MAX: f32 = 640.0;
/// The sidebar as a rail.
pub const W_RAIL: f32 = 52.0;
/// Clear room between the traffic lights and a rail's edge.
const LIGHTS_GAP: f32 = 4.0;

/// The collapsed sidebar's width when the window's controls take `lights` points at the leading edge.
pub fn rail_width(lights: f32) -> f32 {
    if lights > 0.0 { W_RAIL.max(lights + LIGHTS_GAP) } else { W_RAIL }
}

/// Prose, an empty state and a settings column.
pub const W_COLUMN: f32 = 696.0;
/// A glyph in a 28 pt slot (inset 6); 14 for the lead of a row.
pub const ICON: f32 = 16.0;
pub const ICON_ROW: f32 = 14.0;
/// A row's indent per depth in the sidebar (`rows.rs`): the lead and its gap, so a nested row's icon stands under its parent's name.
pub const INDENT: f32 = ICON + S4;
/// A launcher card (`features/panels/src/menus.rs:106-114`): its height, and the column it sits in.
pub const H_LAUNCHER: f32 = 41.0;
pub const W_EMPTY: f32 = 560.0;
/// A launcher's horizontal padding.
pub const PX_LAUNCHER: f32 = 14.0;
/// The dot of a live microphone, before "Recording…" in a pane's header.
pub const REC_DOT: f32 = 7.0;
/// The column a launcher's title has, so the details after the titles start at one place ("Add the shipped ones" is the widest); a longer title fades at its end and is never drawn over the detail.
pub const W_LAUNCHER_TITLE: f32 = 144.0;
/// The empty pane: its mark's size, its sentence's widest, and how far under the middle it sits (`features/panels/src/view/pane.rs:226-233`: pb 192, so it sits high).
pub const MARK: f32 = 56.0;
/// The mark of a failed or waiting state (`problem`): a 24 pt ring or busy ring over its title.
pub const MARK_SMALL: f32 = 24.0;
/// What a person must be able to hit: a pressable thing is at least this far across each way (`widgets::hit_box`).
pub const HIT: f32 = 24.0;
pub const W_NOTE: f32 = 224.0;
pub const PB_NOTE: f32 = 192.0;
/// Where the empty card's column starts under the card's top (`home.rs:690`).
pub const TOP_EMPTY: f32 = 96.0;
/// The tab preview card's widest, and how far under its tab it hangs.
pub const W_PREVIEW: f32 = 320.0;
pub const GAP_PREVIEW: f32 = 8.0;

