//! What follows the scroll, and what scrolls. The kit reports the rows in view (`on_visible_rows`): they are told to the model as its own rows (what the dwell, the tree and the sticky header read, and so
//! what counts a line as seen). The model's cursor and jumps scroll the kit's list: by the key of the line's row, which the kit tells (`cursor_key`), never one built by hand.

use super::map::{Model, cursor_line, model_span};
use crate::codeview::CodeviewExt;
use crate::prelude::*;
use rundr_change::codeview::DIFF_KEY;
use rundr_change::rows::Row;
use rune::Tx;
use std::ops::Range;

/// The model's rows the kit has in view, and the cards under the last (they are in view with it): the rows the kit drew, as one run (`map::model_span`). Empty when none of the kit's rows in view is one of
/// the model's.
pub fn rows_in_view<V: ReviewViews>(v: &Change<V>, rows: Range<usize>) -> Range<usize> {
    let Some(kit) = v.views.review().kit.as_deref() else { return 0..0 };
    let hunk_line = |f: usize, side, n: u32| v.code_line_at(f, side, n);
    let index = |row: &Row| v.views.review().index_of(row).copied();
    let ctx = |f: u32, old: u32, new: u32| kit.ctx.get(&(f, old, new)).copied();
    let after = |i: usize| v.body.rows.get(i + 1..).map_or(0, |rest| rest.iter().take_while(|r| matches!(r, Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. })).count());
    let model = Model { hunk_line: &hunk_line, index: &index, ctx: &ctx, after: &after };
    model_span(rows, |r| super::drawn(v).row_meta(r).map(|meta| super::quiet::model_meta(kit, meta)), &model).unwrap_or(0..0)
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
        Row::File(f) | Row::Note(f) => {
            let Some(k) = v.views.review().kit.as_deref().and_then(|kit| super::quiet::kit_file(kit, f as usize)) else { return };
            return super::drawn_mut(v).scroll_to_file(k, tx);
        }
        Row::Bar { f, gap } => {
            let files = super::model(v).files();
            let hunks = files.get(f as usize).map_or(0, |file| file.hunks.len());
            let last = hunks.saturating_sub(1);
            let (h, i) = if (gap as usize) < hunks { (gap as usize, 0) } else { (last, files.get(f as usize).and_then(|file| file.hunks.get(last)).map_or(0, |hunk| hunk.lines.len().saturating_sub(1))) };
            cursor_line(Row::Line { f, h: h as u32, i: i as u32 }, files)
        }
        row => cursor_line(row, super::model(v).files()),
    };
    let Some(line) = line.and_then(|line| v.views.review().kit.as_deref().and_then(|kit| super::quiet::kit_line(kit, line))) else { return };
    if top {
        return super::drawn_mut(v).scroll_to_line(line.file, line.at, tx);
    }
    // The kit tells the key of its cursor's row: the cursor is put on the line for a moment, and back.
    let diff = super::drawn_mut(v);
    let kept = diff.cursor();
    diff.set_cursor(Some(line));
    let key = diff.cursor_key();
    diff.set_cursor(kept);
    if let Some(key) = key {
        tx.scroll_into_view_in(DIFF_KEY.to_owned(), key);
    }
}
