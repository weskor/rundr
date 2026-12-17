//! The ranges of unchanged lines ("N unchanged lines"): one fact, two readers. The kit owns what is hidden: its own separator opens a range on a press (`bind_expand`: the buttons, the words), and the
//! model's own commands (`z o`, expand all, a jump to a line) open ranges through the same `DiffState` (`Change::expand`). The model's rows are laid out from `Reveals` (how many lines are open at the
//! top and at the bottom of each range), which the kit keeps private and tells only as `hidden`. So after the kit moved, the model reads back what the kit shows (`read_back`) and lays its rows out again.
//!
//! What cannot be done without a hook upstream: the kit tells nothing when it opens a range, so the model learns it from `rev()` and `hidden()` and finds which lines are open by asking for the row of each
//! (`row_of_line`). The hook that would say it is `DiffView::on_expand(f: impl Fn(&mut S, usize /*file*/, usize /*gap*/, Expand /*Up, Down, All*/, bool /*around*/, &mut Tx))`, called after the kit opened;
//! and `on_fetch_text` would need to say which gap and how (`Fn(&mut S, file, gap, how, &mut Tx)`), since it says the file only and the kit's pending state is private.

use super::KitDoc;
use crate::cursor::CursorActs;
use crate::prelude::*;
use rundr_change::rows::{self, Row};
use rundr_change::{Open, Want};
use rune::Tx;
use rune_kit::diff::{DiffState, EXPAND_STEP, Expand};

/// The lines the kit shows at the top and at the bottom of the range before hunk `gap` of file `f`: what `Reveals` records of what was opened.
pub fn opened(diff: &DiffState, f: usize, gap: usize) -> (u32, u32) {
    let Some(file) = diff.files().get(f) else { return (0, 0) };
    let (side, first, below) = rows::gap_range(file, gap);
    let shown = |n: u32| diff.row_of_line(f, side, n).is_some();
    let mut top = 0;
    while below.is_none_or(|b| first + top < b) && shown(first + top) {
        top += 1;
    }
    let mut bottom = 0;
    if let Some(b) = below {
        while first + top + bottom < b && shown(b - 1 - bottom) {
            bottom += 1;
        }
    }
    (top, bottom)
}

/// Whether two records of what is open say the same: equal, or, for a range open to its last line, the same number of lines (the kit counts them all from the top, the model's `Up` from the bottom).
fn same(a: (u32, u32), b: (u32, u32), hidden: Option<u32>) -> bool {
    a == b || (hidden == Some(0) && a.0 + a.1 == b.0 + b.1)
}

/// The steps that open the same lines again, for the history the model replays when a file's texts arrive and the kit's folds are made again: the whole range, or as many steps from each end.
fn steps(f: usize, gap: usize, was: (u32, u32), now: (u32, u32), all: bool) -> Vec<(usize, usize, Expand)> {
    if all {
        return vec![(f, gap, Expand::All)];
    }
    let n = |from: u32, to: u32| to.saturating_sub(from).div_ceil(EXPAND_STEP) as usize;
    let mut out = vec![(f, gap, Expand::Down); n(was.0, now.0)];
    out.extend(vec![(f, gap, Expand::Up); n(was.1, now.1)]);
    out
}

/// Brings the model's record of the open lines up to what the kit shows, when the kit's view moved. The cursor goes to the bar the lines opened from, as a press on one of its buttons puts it. True when
/// the model's rows were laid out again.
pub fn read_back<V: ReviewViews>(v: &mut Change<V>, kit: &mut KitDoc, files_changed: bool) -> bool {
    let rev = v.body.diff.rev();
    if kit.gaps_rev == rev && !files_changed {
        return false;
    }
    kit.gaps_rev = rev;
    let known = !files_changed && kit.hidden.len() == v.body.diff.files().len();
    let mut moved = Vec::new();
    let mut hidden: Vec<Vec<Option<u32>>> = Vec::with_capacity(v.body.diff.files().len());
    for (f, file) in v.body.diff.files().iter().enumerate() {
        let now: Vec<Option<u32>> = (0..=file.hunks.len()).map(|gap| v.body.diff.hidden(f, gap)).collect();
        // A folded file has no rows of its lines to ask about: what it shows is read when it opens.
        if known && !v.body.diff.collapsed(f) {
            for (gap, &h) in now.iter().enumerate() {
                if kit.hidden[f].get(gap) == Some(&h) {
                    continue;
                }
                let shown = opened(&v.body.diff, f, gap);
                let was = v.body.reveals.get(f, gap);
                if !same(shown, was, h) {
                    moved.push((f, gap, was, shown, h == Some(0)));
                }
            }
        }
        hidden.push(if known && v.body.diff.collapsed(f) { kit.hidden[f].clone() } else { now });
    }
    kit.hidden = hidden;
    let Some(&(f, gap, ..)) = moved.first() else { return false };
    for (f, gap, was, now, all) in moved {
        v.body.reveals.set(f, gap, now);
        v.body.history.extend(steps(f, gap, was, now, all));
    }
    if let Some(i) = v.body.rows.iter().position(|r| *r == (Row::Bar { f: f as u32, gap: gap as u32 })) {
        v.nav.cursor = i;
    }
    v.lesson.rail.focus = false;
    v.rebuild_rows();
    true
}

/// A press on a separator of a file whose texts are not there yet (the kit says only the file): they are fetched as for a bar of the old viewer, and what opens when they arrive is the model's
/// own `open` with the first range that was waiting.
pub fn fetch<H: ReviewHost>(s: &mut H, space: &str, f: usize, tx: &mut Tx) {
    let Some(v) = s.view_mut(space) else { return };
    let hunks = v.body.diff.files().get(f).map_or(0, |file| file.hunks.len());
    let gap = (0..=hunks).find(|&g| v.body.diff.gap_pending(f, g)).unwrap_or(0);
    if let Some(i) = v.body.rows.iter().position(|r| *r == (Row::Bar { f: f as u32, gap: gap as u32 })) {
        v.nav.cursor = i;
    }
    // The first range only grows toward its hunk; any other from the hunk above.
    let how = if gap == 0 { Open::Up } else { Open::Down };
    s.fetch_texts(space, Want { file: f, gap, how }, tx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_change::rows::{Reveals, build_rows};
    use rune_kit::diff::FileDiff;
    use std::collections::HashSet;

    fn diff() -> DiffState {
        let old: String = (1..=100).map(|n| format!("line {n}\n")).collect();
        let new = old.replace("line 10\n", "line ten\n").replace("line 60\n", "line sixty\n");
        DiffState::new(vec![FileDiff::from_texts("big.txt", &old, &new)])
    }

    /// The kit opens ranges by itself (a press on its separator, `Around`, a shift press, `scroll_to_line`): what is read back is what the model's own opening would have recorded for the same
    /// lines, and the rows laid out from it are the lines the kit has.
    #[test]
    fn what_the_kit_opened_by_itself_is_read_back_as_what_the_model_records() {
        let mut kit = diff();
        let mut model = diff();
        let mut reveals = Reveals::new(model.files());
        let gaps = kit.files()[0].hunks.len() + 1;
        assert_eq!(gaps, 3, "the file has a range above its first hunk, one between and one after");
        for (gap, how) in [(0, Expand::Up), (1, Expand::Down), (1, Expand::Up), (2, Expand::Down)] {
            kit.expand(0, gap, how);
            assert!(reveals.expand(&mut model, 0, gap, how), "the model's opening moves too");
            assert!(same(opened(&kit, 0, gap), reveals.get(0, gap), kit.hidden(0, gap)), "gap {gap} after {how:?}: {:?} against {:?}", opened(&kit, 0, gap), reveals.get(0, gap));
        }
        // The same by the words, on a range of its own: both ends at once. The model's own opening knows no such step: two of its own make the same.
        let (mut around, mut other) = (diff(), diff());
        let mut other_reveals = Reveals::new(other.files());
        around.request_expand_around(0, 1);
        assert!(other_reveals.expand(&mut other, 0, 1, Expand::Down) && other_reveals.expand(&mut other, 0, 1, Expand::Up));
        assert_eq!(opened(&around, 0, 1), other_reveals.get(0, 1));
        assert_eq!(opened(&around, 0, 1), (20, 20));
        // A range the kit opened whole is all at the top, as the model records it.
        kit.expand(0, 2, Expand::All);
        assert!(reveals.expand(&mut model, 0, 2, Expand::All));
        assert!(same(opened(&kit, 0, 2), reveals.get(0, 2), kit.hidden(0, 2)));
        // And the model laid out from what was read back has the kit's rows: the same lines, the same bars.
        let mut read = Reveals::new(kit.files());
        (0..gaps).for_each(|g| read.set(0, g, opened(&kit, 0, g)));
        let rows = build_rows(&kit, &read, &Default::default(), None, None, &HashSet::new());
        let ctx = rows.iter().filter(|r| matches!(r, Row::Ctx { .. })).count();
        let bars = rows.iter().filter(|r| matches!(r, Row::Bar { .. })).count();
        let kit_lines = (0..kit.row_count()).filter_map(|r| kit.row_meta(r)).filter(|m| m.kind == rune_kit::diff::DiffRowKind::Line).count();
        let hunk_lines: usize = kit.files()[0].hunks.iter().map(|h| h.lines.len()).sum();
        assert_eq!(ctx + hunk_lines, kit_lines, "every line the kit draws is a row of the model's");
        let kit_gaps = (0..kit.row_count()).filter_map(|r| kit.row_meta(r)).filter(|m| matches!(m.kind, rune_kit::diff::DiffRowKind::Gap(_))).count();
        assert_eq!(bars, kit_gaps, "and a bar for each separator the kit draws");
    }

    #[test]
    fn the_steps_that_open_the_same_lines_again() {
        assert_eq!(steps(0, 1, (0, 0), (20, 20), false), vec![(0, 1, Expand::Down), (0, 1, Expand::Up)]);
        assert_eq!(steps(0, 1, (20, 0), (40, 0), false), vec![(0, 1, Expand::Down)]);
        assert_eq!(steps(2, 0, (0, 5), (0, 100), true), vec![(2, 0, Expand::All)]);
    }
}
