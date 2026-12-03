//! The quick-open list's geometry and what it lists (the file jump of the Changes view and of the Files pane, Search in files, the command palette): OpenCode's palette of
//! `search-list`, 560 wide, a search row of 36 over its hairline, rows of 32, centred under the window's top.

use crate::fuzzy::score;
use opencode_ui::popover::LIST;
use rune_kit::ComboboxOption;

/// The palette's width, the rows it lists at most (a repository has thousands: typing narrows them) and the room it keeps from the window's edges.
pub const WIDTH: f32 = 560.0;
const MAX_ROWS: usize = 200;
pub const EDGE: f32 = 32.0;
/// The search row's height: the field's 28 and the inset on each side.
pub const SEARCH_ROW: f32 = 36.0;
/// The most height the rows take before they scroll.
pub const LIST_MAX: f32 = 440.0;

/// The key of a row, by the file's path.
pub fn row_key(path: &str) -> String {
    format!("next-files-option-{path}")
}

/// The rows the filter keeps, best match first (the list's own order for an empty filter), at most [`MAX_ROWS`].
pub fn filtered(options: &[ComboboxOption], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return (0..options.len().min(MAX_ROWS)).collect();
    }
    let mut hits: Vec<(usize, i32)> = options.iter().enumerate().filter_map(|(i, o)| score(&query, &o.label).map(|s| (i, s))).collect();
    hits.sort_by_key(|(i, s)| (std::cmp::Reverse(*s), *i));
    hits.into_iter().take(MAX_ROWS).map(|(i, _)| i).collect()
}

/// Where a palette sits in a window `win` big: its top, a little under a seventh of the window from it as OpenCode's does (never lower than leaves 32 pt under it,
/// and never higher than the window less 64), and the most height it has.
pub fn place(win: [f32; 2]) -> (f32, f32) {
    let top = (win[1] * 0.14).clamp(EDGE, 120.0).min((win[1] - 2.0 * EDGE - SEARCH_ROW - LIST.row_h).max(EDGE));
    (top, (win[1] - 2.0 * EDGE).min(win[1] - top - EDGE).max(0.0))
}

