//! What follows the scroll, and what scrolls. The kit reports the rows in view (`on_visible_rows`): they are told to the model as its own rows (what the dwell, the tree and the sticky header read, and so
//! what counts a line as seen). The model's cursor and jumps scroll the kit's list: by the key of the line's row, which the kit tells (`cursor_key`), never one built by hand.

use super::map::{Model, cursor_line, model_span};
use crate::codeview::CodeviewExt;
use crate::prelude::*;
use rundr_change::codeview::DIFF_KEY;
use rundr_change::rows::Row;
use rune::Tx;
use std::ops::Range;

/// The model's rows between the first and the last the kit has in view, and the cards under the last (they are in view with it). Empty when none of the kit's rows in view is one of the model's.
pub fn rows_in_view<V: ReviewViews>(v: &Change<V>, rows: Range<usize>) -> Range<usize> {
    let Some(kit) = v.views.review().kit.as_deref() else { return 0..0 };
    let hunk_line = |f: usize, side, n: u32| v.code_line_at(f, side, n);
    let index = |row: &Row| v.views.review().index_of(row).copied();
    let ctx = |f: u32, old: u32, new: u32| kit.ctx.get(&(f, old, new)).copied();
    let model = Model { hunk_line: &hunk_line, index: &index, ctx: &ctx };
    let Some((first, last)) = model_span(rows, |r| v.body.diff.row_meta(r), &model) else { return 0..0 };
    first..(last + 1 + v.body.rows[last + 1..].iter().take_while(|r| matches!(r, Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. })).count())
}

/// Scrolls the kit's list to the model's row `at`, as little as it takes (a file's header goes to the top: it is the one row the kit scrolls to by itself). A card is scrolled to by the line it hangs
/// under; a bar by the line next to it. `top`: hold the row at the top of the view.
pub fn scroll_to<V: ReviewViews>(v: &mut Change<V>, at: usize, top: bool, tx: &mut Tx) {
    let mut at = at;
    while at > 0 && matches!(v.body.rows.get(at), Some(Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. })) {
        at -= 1;
    }
    let Some(&row) = v.body.rows.get(at) else { return };
    let line = match row {
        Row::File(f) | Row::Note(f) => return v.body.diff.scroll_to_file(f as usize, tx),
        Row::Bar { f, gap } => {
            let files = v.body.diff.files();
            let hunks = files.get(f as usize).map_or(0, |file| file.hunks.len());
            let last = hunks.saturating_sub(1);
            let (h, i) = if (gap as usize) < hunks { (gap as usize, 0) } else { (last, files.get(f as usize).and_then(|file| file.hunks.get(last)).map_or(0, |hunk| hunk.lines.len().saturating_sub(1))) };
            cursor_line(Row::Line { f, h: h as u32, i: i as u32 }, files)
        }
        row => cursor_line(row, v.body.diff.files()),
    };
    let Some(line) = line else { return };
    if top {
        return v.body.diff.scroll_to_line(line.file, line.at, tx);
    }
    // The kit tells the key of its cursor's row: the cursor is put on the line for a moment, and back.
    let diff = &mut v.body.diff;
    let kept = diff.cursor();
    diff.set_cursor(Some(line));
    let key = diff.cursor_key();
    diff.set_cursor(kept);
    if let Some(key) = key {
        tx.scroll_into_view_in(DIFF_KEY.to_owned(), key);
    }
}
