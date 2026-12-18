//! A jump from the rail goes the road every other jump goes (the tree's click on a file, a note's `Show`): the model's cursor moves to the row, and the kit's list is scrolled by `follow::scroll_to`, which
//! holds the row at the top and tells the model when it landed. The kit is never scrolled behind the model's back: the cursor, the tree's follow and the lines seen read the model.

use super::super::follow::{rows_in_view, scroll_to};
use super::super::drawn;
use crate::prelude::*;
use rune::Tx;

/// How far from a row of the kit's that is none of the model's (a gap with nothing hidden) the nearest row of the model's is looked for.
const REACH: usize = 32;

/// The row of the model's that the kit's row `row` is, else the nearest that is one: `at(r)` is the model's row of the kit's row `r`. The row itself, then the one after, then the one before, and so on out to `REACH`.
pub(super) fn nearest(row: usize, total: usize, at: impl Fn(usize) -> Option<usize>) -> Option<usize> {
    if let Some(found) = at(row) {
        return Some(found);
    }
    (1..=REACH).find_map(|d| row.checked_add(d).filter(|&r| r < total).and_then(&at).or_else(|| row.checked_sub(d).and_then(&at)))
}

/// Jumps to the kit's row `row`: the model's cursor goes to its row and the list scrolls so that row is at the top. `instant`: no spring (a scrub follows the pointer).
pub(super) fn to_row<V: ReviewViews>(v: &mut Change<V>, row: usize, instant: bool, tx: &mut Tx) {
    let total = drawn(v).row_count();
    let at = nearest(row, total, |r| {
        let rows = rows_in_view(v, r..r + 1);
        (!rows.is_empty()).then_some(rows.start)
    });
    let Some(at) = at else { return };
    v.lesson.rail.focus = false;
    v.nav.cursor = at;
    v.prune_visit();
    if instant {
        tx.instant();
    }
    scroll_to(v, at, true, tx);
}
