//! The numbers the Changes view's own drawing names (the generic ones, the spacing steps, control heights and the type scale, are the foundation's: `rundr_ui::layout`).

/// The file tree's column, and the steps' list beside the Walkthrough's pages, as wide.
pub const TREE_W: f32 = 240.0;
/// The side panels: the steps' rail, the file tree, the notes column.
pub const PANEL_W: f32 = 280.0;
/// The widest a card under a line (a saved note, a thread, the composer) is: a card starts at column C and is the room that is left, or this, if less.
pub const CARD_MEASURE: f32 = 640.0;
/// The narrowest a half of a split row is allowed to be: the kit's code column and a gutter. A diff column that cannot give both halves
/// this is drawn unified.
pub const MIN_HALF: f32 = 420.0;
/// Whether a diff column `width` wide has room for two halves; an unknown width (0: nothing has been laid out yet) is taken to have it.
pub fn split_fits(width: f32) -> bool {
    width <= 0.0 || width >= 2.0 * MIN_HALF
}
