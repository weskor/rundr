//! What follows the scroll, and what scrolls. The kit reports the rows in view (`on_visible_rows`): they are told to the model as its own rows (what the dwell, the tree and the sticky header read, and so
//! what counts a line as seen). The model's cursor and jumps scroll the kit's list: by the key of the line's row, which the kit tells (`cursor_key`), never one built by hand; only a file's header row has no
//! such key told ([`header_key`]).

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
    let kit = &v.views.review().kit;
    let hunk_line = |f: usize, side, n: u32| v.code_line_at(f, side, n);
    let index = |row: &Row| v.views.review().index_of(row).copied();
    let ctx = |f: u32, old: u32, new: u32| kit.ctx.get(&(f, old, new)).copied();
    let after = |i: usize| v.body.rows.get(i + 1..).map_or(0, |rest| rest.iter().take_while(|r| matches!(r, Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. })).count());
    let model = Model { hunk_line: &hunk_line, index: &index, ctx: &ctx, after: &after };
    model_span(rows, |r| super::drawn(v).row_meta(r).map(|meta| super::quiet::model_meta(kit, meta)), &model).unwrap_or(0..0)
}

/// What the kit owes of the last jump it was asked for. A jump scrolls the list at the end of the kit's frame and the rows in view are reported when it is laid out, so until the report that shows where the
/// jump was to land, the last report is older than the list's place ([`scroll_to`] does not trust it then). The rows the kit reports come from the list: `rows_visible` is called when the range of rows
/// in view changes, so a jump that moves nothing makes no report; and a wheel's report is a report too, which does not tell the jump landed unless it shows its row where the jump puts it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Jump {
    /// No jump is out: the last report is where the list is.
    #[default]
    Reported,
    /// A jump to the model's row `at` was asked and no report has shown it landed: a header's lands when it is the first row in view, any other row when it is among them.
    Asked { at: usize, header: bool },
}

impl Jump {
    /// A jump to row `at` is asked while the last report put `seen` in view (with an earlier jump out, `seen` is older than the list's place). A jump that is certain to move nothing (a header
    /// already the first row in view; a line already inside the rows, not at their edges where a row is partly cut, and not held at the top) leaves nothing owed: no report would come to clear it.
    fn ask(&mut self, at: usize, header: bool, top: bool, seen: &Range<usize>) {
        let moves_nothing = *self == Jump::Reported && if header { seen.start == at } else { !top && seen.start < at && at + 1 < seen.end };
        *self = if moves_nothing { Jump::Reported } else { Jump::Asked { at, header } };
    }

    /// The rows in view (the model's) were reported.
    pub(super) fn report(&mut self, rows: &Range<usize>) {
        if let Jump::Asked { at, header } = *self
            && (if header { rows.start == at } else { rows.contains(&at) })
        {
            *self = Jump::Reported;
        }
    }
}

/// Scrolls the kit's list to the model's row `at`, as little as it takes. A card is scrolled to by the line it hangs under; a bar by the line next to it. `top`: hold the row at the top of the view (a jump
/// to a file). Without it a file's header moves as little as a line does: it is often only the row that makes the cursor's margin (`ModExt::show`), and the kit's own way to a header takes it to the top,
/// by way of the end of the list, from wherever it is: the header in view left its place, and the cursor above it went out of view.
pub fn scroll_to<V: ReviewViews>(v: &mut Change<V>, at: usize, top: bool, tx: &mut Tx) {
    let mut at = at;
    while at > 0 && matches!(v.body.rows.get(at), Some(Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. })) {
        at -= 1;
    }
    let Some(&row) = v.body.rows.get(at) else { return };
    // The row the jump is to bring in view: a file's header for a header or a note (`scroll_to_file`), else the row itself.
    let (target, header) = match row {
        Row::File(_) => (at, true),
        Row::Note(f) => (v.body.rows[..at].iter().rposition(|r| *r == Row::File(f)).unwrap_or(at), true),
        _ => (at, false),
    };
    let moving = v.views.review().kit.jump != Jump::Reported;
    if !top && let Row::File(f) = row {
        let Some(key) = header_key(v, f as usize) else { return };
        tx.scroll_into_view_in(DIFF_KEY.to_owned(), key);
        let seen = v.nav.visible.clone();
        v.views.review_mut().kit.jump.ask(at, false, false, &seen);
        return;
    }
    if !jump(v, at, row, top, moving, tx) {
        return;
    }
    let seen = v.nav.visible.clone();
    v.views.review_mut().kit.jump.ask(target, header, top, &seen);
}

/// The jump itself, asked of the kit; whether it asked one. `moving`: an earlier jump is out (what the kit reported of the rows in view is the last frames': a jump asked since then has not moved the list
/// yet), so the one that follows it before the report catches up takes the kit's own way, which does not read the report.
fn jump<V: ReviewViews>(v: &mut Change<V>, at: usize, row: Row, top: bool, moving: bool, tx: &mut Tx) -> bool {
    let line = match row {
        Row::File(f) | Row::Note(f) => {
            let Some(k) = super::quiet::kit_file(&v.views.review().kit, f as usize) else { return false };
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
                tx.scroll_into_view_in(DIFF_KEY.to_owned(), key);
                return true;
            }
            super::drawn_mut(v).scroll_to_file(k, tx);
            return true;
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
    let Some(line) = line.and_then(|line| super::quiet::kit_line(&v.views.review().kit, line)) else { return false };
    if top {
        super::drawn_mut(v).scroll_to_line(line.file, line.at, tx);
        return true;
    }
    let Some(key) = line_key(super::drawn_mut(v), line) else { return false };
    tx.scroll_into_view_in(DIFF_KEY.to_owned(), key);
    true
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

/// The key of the row of the header of the model's file `f`: `df` and the kit's number of the file, which is what comes first in the key of each of its lines (`df3` for the header, `df3.n14` for a line). The
/// kit tells the key of a line's row and none of a header's, and a folded file has no line, so it is written here; `the_key_a_jump_to_a_file_s_header_reveals_names_the_row_the_kit_builds_for_it` holds it
/// to the rows the kit builds, open and folded. `None` for a file the kit does not draw (a hidden one).
pub fn header_key<V: ReviewViews>(v: &Change<V>, f: usize) -> Option<String> {
    super::quiet::kit_file(&v.views.review().kit, f).map(|k| format!("df{k}"))
}

#[cfg(test)]
mod tests {
    use super::Jump;

    #[test]
    fn a_header_already_first_in_view_is_no_jump_to_wait_for() {
        let mut j = Jump::default();
        j.ask(40, true, false, &(40..60));
        assert_eq!(j, Jump::Reported, "nothing moves, so no report will come to clear it");
        j.ask(70, true, false, &(40..60));
        assert_eq!(j, Jump::Asked { at: 70, header: true }, "the next jump asks the kit as it would have");
    }

    #[test]
    fn a_report_that_does_not_show_the_jump_landed_does_not_end_it() {
        let mut j = Jump::default();
        j.ask(100, true, false, &(0..20));
        // The wheel moved the list: its report puts rows in view that are not the header at the top.
        j.report(&(30..50));
        assert_eq!(j, Jump::Asked { at: 100, header: true }, "a wheel's report between two jumps is not the first jump's");
        // The kit's first step (the end of the list): the header is in view but not first.
        j.report(&(95..115));
        assert_eq!(j, Jump::Asked { at: 100, header: true });
        j.ask(10, true, false, &(95..115));
        assert_eq!(j, Jump::Asked { at: 10, header: true }, "the second jump is asked while the first is out");
        j.report(&(10..30));
        assert_eq!(j, Jump::Reported, "the header is first in view");
    }

    #[test]
    fn a_line_already_inside_the_rows_is_no_jump_unless_held_at_the_top_or_at_an_edge() {
        let mut j = Jump::default();
        j.ask(50, false, false, &(40..60));
        assert_eq!(j, Jump::Reported);
        j.ask(59, false, false, &(40..60));
        assert_eq!(j, Jump::Asked { at: 59, header: false }, "the last row in view may be cut");
        j.report(&(50..70));
        assert_eq!(j, Jump::Reported);
        j.ask(50, false, true, &(40..60));
        assert_eq!(j, Jump::Asked { at: 50, header: false }, "held at the top: it moves");
    }
}
