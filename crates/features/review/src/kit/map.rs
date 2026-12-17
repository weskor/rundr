//! The mapping between the model's rows (`rundr_change::rows::Row`) and the kit's: where a silent wrong answer lives (a note on the wrong line, a line counted as seen that was never in view). Pure: no state of
//! the window, no drawing. The model numbers a line by its place in a hunk (file, hunk, index); the kit by the side it is drawn on and the number it has there.

use rundr_change::rows::Row;
use rune_kit::diff::{DiffLine, DiffRowKind, DiffRowMeta, FileDiff, LineKind, LineRef, Side};

/// The side a line is drawn on and its number there: a removed line's old one, any other's new one.
pub fn drawn(kind: LineKind, old: Option<u32>, new: Option<u32>) -> Option<(Side, u32)> {
    match (kind, old, new) {
        (LineKind::Removed, Some(n), _) => Some((Side::Old, n)),
        (_, _, Some(n)) => Some((Side::New, n)),
        _ => None,
    }
}

/// The line of the kit the model's row `row` is on, for the kit to mark: a changed line (by the side it is drawn on) or an unchanged one that is open (by its new number). A header, a bar and
/// the rest are no line: rundr draws the cursor on them itself.
pub fn cursor_line(row: Row, files: &[FileDiff]) -> Option<DiffLine> {
    match row {
        Row::Line { f, h, i } => {
            let l = files.get(f as usize)?.hunks.get(h as usize)?.lines.get(i as usize)?;
            let (side, n) = drawn(l.kind, l.old, l.new)?;
            Some(DiffLine { file: f as usize, at: LineRef::new(side, n) })
        }
        Row::Ctx { f, new, .. } => Some(DiffLine { file: f as usize, at: LineRef::new(Side::New, new) }),
        // A hunk folded to one row is one line of the kit's (see `quiet`): the cursor on its row is on that line.
        Row::Ws { f, h } => {
            let n = placeholder(files.get(f as usize)?.hunks.get(h as usize)?)?;
            Some(DiffLine { file: f as usize, at: LineRef::new(Side::New, n) })
        }
        _ => None,
    }
}

/// The new number of the line of a hunk that stands for it while it is folded to one row: its first line that has one. A hunk with no such line (nothing but removed lines) is not folded in the kit.
pub fn placeholder(hunk: &rune_kit::diff::Hunk) -> Option<u32> {
    hunk.lines.iter().find_map(|l| l.new)
}

/// What the model knows of its rows, as the mapping asks it.
pub struct Model<'a> {
    /// The hunk and the line in it of line `n` on `side` of file `f` (`code_line_at`).
    pub hunk_line: &'a dyn Fn(usize, Side, u32) -> Option<(u32, u32)>,
    /// The index of a row in the model's list.
    pub index: &'a dyn Fn(&Row) -> Option<usize>,
    /// The index of the unchanged line with these numbers (file, old, new) that is open.
    pub ctx: &'a dyn Fn(u32, u32, u32) -> Option<usize>,
    /// How many rows of cards (a note, a thread, the composer) follow the model's row `i`: they are drawn under it, in view with it.
    pub after: &'a dyn Fn(usize) -> usize,
}

/// The index of the model's row the kit's row `meta` is. A row the model has no row for (a hidden file's, a gap that has nothing hidden) is `None`.
pub fn model_row(meta: &DiffRowMeta, m: &Model) -> Option<usize> {
    let f = meta.file;
    match meta.kind {
        DiffRowKind::FileHeader => (m.index)(&Row::File(f as u32)),
        DiffRowKind::FileNote => (m.index)(&Row::Note(f as u32)),
        DiffRowKind::Gap(gap) => (m.index)(&Row::Bar { f: f as u32, gap: gap as u32 }),
        DiffRowKind::Line => {
            // A line on both sides (an unchanged one, in either layout) is its new number's; a pair of a removed and an added line (a split row) is the added one's, else the removed one's.
            let sides = [meta.new_line.map(|n| (Side::New, n)), meta.old_line.map(|n| (Side::Old, n))];
            sides.into_iter().flatten().find_map(|(side, n)| match (m.hunk_line)(f, side, n) {
                // A hunk folded to one row has no row of its lines: the row that stands for them is its one row.
                Some((h, i)) => (m.index)(&Row::Line { f: f as u32, h, i }).or_else(|| (m.index)(&Row::Ws { f: f as u32, h })),
                None => (m.ctx)(f as u32, meta.old_line.unwrap_or(0), meta.new_line.unwrap_or(0)),
            })
        }
    }
}

/// The model's rows the kit's rows `rows` are, as one range: the longest run of rows with no row between them that the kit did not draw (the cards under a row are drawn with it). The model counts
/// every row between the first and the last as seen, so a row the kit never drew (the kit and the model disagree for a poll after a range opened) must not be bridged: a shorter run is
/// the smaller harm than a line counted as read that was never on screen.
pub fn model_span(rows: std::ops::Range<usize>, meta: impl Fn(usize) -> Option<DiffRowMeta>, m: &Model) -> Option<std::ops::Range<usize>> {
    let mut at: Vec<usize> = rows.filter_map(|r| meta(r).and_then(|meta| model_row(&meta, m))).collect();
    at.sort_unstable();
    at.dedup();
    let (mut best, mut run): (Option<std::ops::Range<usize>>, Option<std::ops::Range<usize>>) = (None, None);
    for i in at {
        let end = i + 1 + (m.after)(i);
        match run.as_mut() {
            Some(r) if i <= r.end => r.end = r.end.max(end),
            _ => {
                run = Some(i..end);
            }
        }
        if let Some(r) = run.clone().filter(|r| best.as_ref().is_none_or(|b| r.len() > b.len())) {
            best = Some(r);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_change::rows::{Reveals, build_rows};
    use rune_kit::diff::{DiffMode, DiffState, Expand};
    use std::collections::{HashMap, HashSet};

    /// Two files diffed from their texts (so their unchanged lines can be opened): a change at line 10 and one at line 60 of a 100 line file, and a file of 40 lines with one change.
    fn files() -> Vec<FileDiff> {
        let old: String = (1..=100).map(|n| format!("line {n}\n")).collect();
        let new = old.replace("line 10\n", "line ten\n").replace("line 60\n", "line sixty\n");
        let small: String = (1..=40).map(|n| format!("row {n}\n")).collect();
        vec![FileDiff::from_texts("big.txt", &old, &new), FileDiff::from_texts("small.txt", &small, &small.replace("row 20\n", "row twenty\n"))]
    }

    struct World {
        diff: DiffState,
        reveals: Reveals,
        rows: Vec<Row>,
        by_new: HashMap<(usize, u32), (u32, u32)>,
        by_old: HashMap<(usize, u32), (u32, u32)>,
    }

    impl World {
        fn new() -> World {
            let diff = DiffState::new(files());
            let reveals = Reveals::new(diff.files());
            let mut w = World { diff, reveals, rows: Vec::new(), by_new: HashMap::new(), by_old: HashMap::new() };
            for (f, file) in w.diff.files().iter().enumerate() {
                for (h, hunk) in file.hunks.iter().enumerate() {
                    for (i, l) in hunk.lines.iter().enumerate() {
                        if let Some(n) = l.new {
                            w.by_new.insert((f, n), (h as u32, i as u32));
                        }
                        if let Some(n) = l.old {
                            w.by_old.insert((f, n), (h as u32, i as u32));
                        }
                    }
                }
            }
            w.relayout();
            w
        }

        fn relayout(&mut self) {
            self.rows = build_rows(&self.diff, &self.reveals, &Default::default(), None, None, &HashSet::new());
        }

        /// The kit's row `r` as the model's row index.
        fn model_of(&self, r: usize) -> Option<usize> {
            let ctx: HashMap<(u32, u32, u32), usize> = self.rows.iter().enumerate().filter_map(|(i, row)| if let Row::Ctx { f, old, new, .. } = *row { Some(((f, old, new), i)) } else { None }).collect();
            let hunk_line = |f: usize, side: Side, n: u32| if side == Side::New { self.by_new.get(&(f, n)).copied() } else { self.by_old.get(&(f, n)).copied() };
            let index = |row: &Row| self.rows.iter().position(|r| r == row);
            let ctx = |f: u32, old: u32, new: u32| ctx.get(&(f, old, new)).copied();
            let m = Model { hunk_line: &hunk_line, index: &index, ctx: &ctx, after: &|_| 0 };
            self.diff.row_meta(r).and_then(|meta| model_row(&meta, &m))
        }
    }

    /// Every row of the model that is a line or an open unchanged line is the line the kit marks when the cursor is on it, and the kit's row of that line is that row of the model.
    #[test]
    fn the_cursor_line_is_the_line_the_kit_marks_and_comes_back_as_the_same_row() {
        let mut w = World::new();
        // Open lines at both ends of the first range of the big file, and the whole range of the small one's last.
        assert!(w.reveals.expand(&mut w.diff, 0, 0, Expand::Up));
        assert!(w.reveals.expand(&mut w.diff, 0, 1, Expand::Down));
        assert!(w.reveals.expand(&mut w.diff, 1, 1, Expand::All));
        w.relayout();
        let mut checked = 0;
        for (at, row) in w.rows.clone().into_iter().enumerate() {
            let Some(line) = cursor_line(row, w.diff.files()) else { continue };
            w.diff.set_cursor(Some(line));
            assert_eq!(w.diff.cursor(), Some(line), "the kit accepts the model's cursor line {row:?}");
            let kit_row = w.diff.row_of_line(line.file, line.at.side, line.at.line).unwrap_or_else(|| panic!("the kit has a row for {row:?}"));
            assert_eq!(w.model_of(kit_row), Some(at), "the kit's row of {row:?} is the model's row {at}");
            checked += 1;
        }
        assert!(checked >= 20, "changed lines, context lines of the hunks and opened ones were all met: {checked}");
    }

    /// The rows in view map to the model's rows across a folded file and an opened range: a folded file's rows are its header's only, an opened range's lines are the model's unchanged lines.
    #[test]
    fn rows_in_view_map_across_a_folded_file_and_an_opened_range() {
        let mut w = World::new();
        assert!(w.reveals.expand(&mut w.diff, 0, 1, Expand::Up));
        w.diff.set_collapsed(1, true);
        w.relayout();
        let kit_rows = 0..w.diff.row_count();
        let mapped: Vec<Option<usize>> = kit_rows.clone().map(|r| w.model_of(r)).collect();
        // The small file is folded: its header is the last row of both, and nothing follows.
        assert_eq!(mapped.last().copied().flatten(), Some(w.rows.len() - 1));
        assert_eq!(w.rows.last(), Some(&Row::File(1)));
        // Every model row has a kit row that maps back to it, in order.
        let back: Vec<usize> = mapped.iter().flatten().copied().collect();
        assert!(back.windows(2).all(|p| p[0] < p[1]), "in order: {back:?}");
        assert_eq!(back.len(), w.rows.len(), "a row each, no more and no fewer: {back:?} against {:?}", w.rows);
        let m = |r: usize| w.diff.row_meta(r);
        let hunk_line = |f: usize, side: Side, n: u32| if side == Side::New { w.by_new.get(&(f, n)).copied() } else { w.by_old.get(&(f, n)).copied() };
        let index = |row: &Row| w.rows.iter().position(|r| r == row);
        let ctx = |_: u32, _: u32, _: u32| None;
        let model = Model { hunk_line: &hunk_line, index: &index, ctx: &ctx, after: &|_| 0 };
        let span = model_span(3..9, m, &model).expect("rows 3..9 of the kit hold some of the model's");
        assert!(!span.is_empty() && span.end <= w.rows.len());
        assert_eq!(model_span(0..0, m, &model), None, "nothing in view, no rows");
    }

    /// The rows in view are the rows the kit drew and no others: a row of the model that none of the kit's rows in view is (the kit and the model disagree for a poll after a range was opened) is not
    /// bridged, so a line that was never on screen is never counted as read; the cards under a row are drawn with it and do not break a run.
    #[test]
    fn a_row_the_kit_did_not_draw_is_not_counted_in_view() {
        let rows: Vec<Row> = (0..8).map(Row::File).collect();
        let metas = |files: &'static [usize]| move |r: usize| files.get(r).map(|&file| DiffRowMeta { index: r, file, kind: DiffRowKind::FileHeader, old_line: None, new_line: None });
        let index = |row: &Row| rows.iter().position(|r| r == row);
        let (hunk_line, ctx) = (|_: usize, _: Side, _: u32| None, |_: u32, _: u32, _: u32| None);
        let plain = Model { hunk_line: &hunk_line, index: &index, ctx: &ctx, after: &|_| 0 };
        // Rows 0, 1, 2 and 5 were drawn: 3 and 4 were not, so the view is 0..3 (the longer run), not 0..6.
        assert_eq!(model_span(0..4, metas(&[0, 1, 2, 5]), &plain), Some(0..3));
        assert_eq!(model_span(0..4, metas(&[0, 4, 5, 6]), &plain), Some(4..7));
        // One card follows row 2 (it is drawn with it): row 3 is that card, so row 4 is next to it and one run; with no card, row 3 is a hole.
        let carded = Model { hunk_line: &hunk_line, index: &index, ctx: &ctx, after: &|i| usize::from(i == 2) };
        assert_eq!(model_span(0..4, metas(&[0, 1, 2, 4]), &carded), Some(0..5));
        assert_eq!(model_span(0..4, metas(&[0, 1, 2, 4]), &plain), Some(0..3));
    }

    /// In the split layout a removed and an added line share a row of the kit's: it is the model's row of one of them (the model keeps one row for a pair, on whichever line anchors it), never none and never two.
    #[test]
    fn in_split_every_kit_row_of_a_pair_is_a_row_of_the_model() {
        let mut w = World::new();
        w.diff.set_mode(DiffMode::Split);
        let mates = rundr_change::split::Mates::build(w.diff.files(), None);
        w.rows = build_rows(&w.diff, &w.reveals, &Default::default(), None, Some(&mates), &HashSet::new());
        let mut seen = HashSet::new();
        for r in 0..w.diff.row_count() {
            let meta = w.diff.row_meta(r).expect("a row");
            if meta.kind != DiffRowKind::Line {
                continue;
            }
            let at = w.model_of(r).unwrap_or_else(|| panic!("the kit's row {r} ({meta:?}) is a row of the model's"));
            assert!(seen.insert(at), "row {at} of the model is the kit's row {r} and no other");
        }
        assert_eq!(seen.len(), w.rows.iter().filter(|r| matches!(r, Row::Line { .. })).count(), "every line row of the model is some kit row");
    }
}
