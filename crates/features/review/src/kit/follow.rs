//! What follows the scroll, and what scrolls. The kit reports the rows in view (`on_visible_rows`): they are told to the model as its own rows (what the dwell, the tree and the sticky header read, and so
//! what counts a line as seen). The model's cursor and jumps scroll the kit's list: by the key of the line's row, which the kit tells (`cursor_key`), never one built by hand; a file's header row has no
//! such key told, so its key is the front of its first line's ([`header_key`]).

use super::map::{Model, cursor_line, model_span};
use crate::codeview::CodeviewExt;
use crate::prelude::*;
use rundr_change::codeview::DIFF_KEY;
use rundr_change::rows::Row;
use rune::Tx;
use rune_kit::diff::{DiffLine, DiffState};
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
    // What the kit reported of the rows in view is the last frames': a jump asked since then has not moved the list yet (it does at the end of its frame), so the report is not where the list is. The jump
    // that follows one before the report catches up takes the kit's own way, which does not read it.
    let moving = v.views.review().kit.as_deref().is_some_and(|k| k.jumps_unreported.replace(2) > 0);
    let line = match row {
        Row::File(f) | Row::Note(f) => {
            let Some(k) = v.views.review().kit.as_deref().and_then(|kit| super::quiet::kit_file(kit, f as usize)) else { return };
            // A header above the rows in view goes to the top by one reveal of its row: that is where a reveal from above puts a row. The kit's `scroll_to_file` does it from anywhere, by revealing the last
            // row of the list first (so the reveal comes from above) and the header after: a list of ten thousand rows builds its window at the end and then the one at the file, and a jump up the
            // page costs twice what it needs. A header at or below the first row in view still takes the kit's way (a reveal from below would put it at the bottom), and so does one asked while the list is
            // yet to move (`moving`: the rows in view are older than the list's place, and a header the list is about to leave below its view would be revealed from below).
            // The one reveal leaves the kit's `visible` and `nav` (what `scroll_to_file` also sets) as they were: `visible` is the first row in view's file, which the next report sets again, and `nav` is
            // read by the kit's own keys only (`position`: next hunk or file, paging), which rundr does not give the diff.
            if matches!(row, Row::File(_))
                && !moving
                && at < v.nav.visible.start
                && let Some(key) = header_key(v, f as usize)
            {
                return tx.scroll_into_view_in(DIFF_KEY.to_owned(), key);
            }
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
    if let Some(key) = line_key(super::drawn_mut(v), line) {
        tx.scroll_into_view_in(DIFF_KEY.to_owned(), key);
    }
}

/// The key of the row of `line`, as the kit tells it of its cursor's row: the cursor is put on the line for a moment, and back. `None` where the line has no row (its file is folded).
/// `set_cursor` sets the cursor's side too, so a cursor that was there takes its own side back with it (the kit keeps the two in step); with none there is no side to give back: the kit has no reader of
/// its cursor's side but the keys that move a cursor it has, and rundr moves the cursor itself.
fn line_key(diff: &mut DiffState, line: DiffLine) -> Option<String> {
    let kept = diff.cursor();
    diff.set_cursor(Some(line));
    let key = diff.cursor_key();
    diff.set_cursor(kept);
    key
}

/// The key of the row of the header of the model's file `f`. The kit tells the key of a line's row and none of a header's; the rows of one file are keyed by what comes first in the header's key and then
/// what the row is (`df3` for the header, `df3.n14` for a line), so the header's is the front of the key of the file's first line. `None` where that line has no row: the file is folded, hidden or
/// has no hunk.
pub fn header_key<V: ReviewViews>(v: &mut Change<V>, f: usize) -> Option<String> {
    let first = cursor_line(Row::Line { f: f as u32, h: 0, i: 0 }, super::model(v).files())?;
    let line = v.views.review().kit.as_deref().and_then(|kit| super::quiet::kit_line(kit, first))?;
    let key = line_key(super::drawn_mut(v), line)?;
    key.split_once('.').map(|(front, _)| front.to_owned())
}
