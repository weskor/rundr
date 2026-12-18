//! What the kit's column reads, as one value ([`Inputs`]): the column is built again only when it differs from the last build's (a `memo` of the whole view, `view::column`). Typing in the tree's filter changes
//! none of it, and the column used to be built again at each key (the kit's list realises 61 rows a build).
//!
//! A column kept when it should not be is a diff that shows what is no longer so, so what is not named here is not kept: [`of`] says `None` (the column is built at every build, as it was) while the
//! rows carry what no revision names. What the column reads, and where it is in [`Inputs`]:
//! - the files, which of them are folded, the ranges open, the layout and wrap, the cards' places and the colours asked for: the kit's own revision of the state it draws (`rev`, `keys_rev`) and the model's
//!   (the file header reads its fold); a state made afresh starts its revisions again, so the model's are counted (`diffs`) and the kit's `files_gen` counts the files handed to the kit anew (the shadow of [`super::quiet`] made or dropped, other files);
//! - the cursor, the selection, the file pinned in the sticky header: the kit's values; what the kit writes by its own gestures (which side a copy takes, the rows in view, a drag) and no accessor shows: `writes`,
//!   counted at the one door its handlers go through (`view::state_mut`);
//! - the model's own: the rows (`rows_rev`, and `rows_seen` that what is derived from them was made at: where a line can take a note, the cards), the cursor's row (the file header's mark, the separator's),
//!   `ticks` (the viewed marks of the file headers: read from the figures, which a credit changes with no new generation of the coverage) and `seen_rev` (the dimmer bar, made from the coverage at a poll), the width the rows have (a card and the plus are placed by it);
//! - the hunk rail's scroll handle, which the view holds (`viewport`: a column made for another view is not this one's), and the width the rail takes beside the column (`beside`: the file headers end that much earlier);
//! - the colours: the palette (`pal`; the window's dark mode, scale and contrast are in every memo's version) and the kit's text scale;
//! - colour that arrives late (`landed`): a row asks again by its own line's version, which the kit's revision does not move.
//!
//! Not named: a card under a line (a note, a thread, the composer: they read their texts, which no revision here follows) and the find's marks (the matches); while either is on, `of` is `None`.

use super::drawn;
use super::model;
use crate::prelude::*;
use opencode_ui::palette::{Pal, kit};
use rundr_explain::coverage::Tick;
use rune_kit::diff::{DiffLine, DiffMode, LineRange};

#[derive(Hash, PartialEq, Eq, Debug)]
pub(super) struct Inputs {
    pal: usize,
    text_scale: u32,
    diffs: u64,
    files_gen: u64,
    writes: u64,
    landed: u64,
    drawn: (u64, u64),
    model_rev: u64,
    split: bool,
    wrap: bool,
    only: Option<usize>,
    cursor: Option<DiffLine>,
    selection: Option<LineRange>,
    sticky: Option<usize>,
    rows: (u64, u64),
    row: usize,
    ticks: u64,
    seen_rev: u64,
    width: u32,
    viewport: usize,
    beside: u32,
}

/// The files ticked as viewed (or pushed to since), as one number.
fn ticks<V: ReviewViews>(v: &Change<V>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    for (path, tick) in &v.reading.cover.summary().ticks {
        path.hash(&mut h);
        (*tick == Tick::Viewed).hash(&mut h);
    }
    h.finish()
}

/// The inputs of the column of `v` drawn in `p` with `beside` of its width taken by the hunk rail (the file headers end that much earlier); `None` while it reads what they cannot name.
pub(super) fn of<V: ReviewViews>(v: &Change<V>, p: &'static Pal, beside: f32) -> Option<Inputs> {
    let doc = &v.views.review().kit;
    if !v.views.review().under.is_empty() || super::find::marked(v) {
        return None;
    }
    let st = drawn(v);
    Some(Inputs {
        pal: p as *const Pal as usize,
        text_scale: kit(p).text_scale().to_bits(),
        diffs: v.body.diffs,
        files_gen: doc.files_gen,
        writes: doc.writes,
        landed: doc.hl.as_ref().map_or(0, |h| h.landed()),
        drawn: (st.rev(), st.keys_rev()),
        model_rev: model(v).rev(),
        split: st.mode() == DiffMode::Split,
        wrap: st.wrap(),
        only: st.only(),
        cursor: st.cursor(),
        selection: st.selection(),
        sticky: st.sticky_file(),
        rows: (v.body.rows_rev, v.views.review().rows_seen),
        row: v.nav.cursor,
        ticks: ticks(v),
        seen_rev: doc.seen_rev,
        width: v.nav.scroll_box.get()[0].to_bits(),
        viewport: doc.rail.viewport_id(),
        beside: beside.to_bits(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_views::{ChangeView, home};
    use crate::traits::*;
    use rundr_change::fixture_split;
    use rune_kit::diff::{LineRef, Side};

    fn view(name: &str) -> ChangeView {
        let root = home(name).join("explain");
        let _ = std::fs::remove_dir_all(&root);
        let mut v = ChangeView::ready(1, fixture_split::loaded(&root), None);
        v.code_sync();
        v
    }

    fn dark() -> &'static Pal {
        rundr_ui::theme::pal(true)
    }

    /// The harm: a column kept over an input it reads shows a diff that is no longer so. Each thing the column reads moves the inputs (so the column is built again), and what the filter of the tree
    /// changes, which it does not read, leaves them as they were (so the column is kept).
    #[test]
    fn what_the_column_reads_moves_its_inputs_and_the_trees_filter_does_not() {
        type Change = Box<dyn Fn(&mut ChangeView)>;
        type Field = fn(&Inputs) -> String;
        let range = |a, b| LineRange { file: 0, start: LineRef::new(Side::New, a), end: LineRef::new(Side::New, b) };
        // What changes, and the input that must move with it (not just any: the others move too, and would hide one that was left out).
        let changes: Vec<(&str, Field, Change)> = vec![
            ("a file folded", |i| format!("{:?}", i.drawn), Box::new(|v| v.body.diff.set_collapsed(0, true))),
            ("the split layout", |i| format!("{:?}", i.split), Box::new(|v| v.body.split = true)),
            ("wrapping", |i| format!("{:?}", i.wrap), Box::new(|v| v.body.wrap = true)),
            ("one file shown alone", |i| format!("{:?}", i.only), Box::new(|v| v.body.diff.show_only(Some(0)))),
            ("the model's cursor", |i| format!("{:?}", i.row), Box::new(|v| v.nav.cursor = v.body.rows.len() - 1)),
            ("the selection", |i| format!("{:?}", i.selection), Box::new(move |v| v.body.diff.set_selection(Some(range(1, 2))))),
            ("the rows made again", |i| format!("{:?}", i.rows), Box::new(|v| v.rebuild_rows())),
            ("a file ticked as viewed", |i| format!("{:?}", i.ticks), Box::new(|v| {
                let (index, file) = (v.subject.index.as_ref().expect("the index"), &v.body.diff.files()[0]);
                let file = index.files.iter().find(|f| f.path == file.path()).expect("the file");
                assert!(v.reading.cover.set_file_viewed(index, file, true, 1.0));
            })),
            ("the lines seen", |i| format!("{:?}", i.seen_rev), Box::new(|v| {
                assert!(crate::kit::set_seen(v, [(0, Side::New, 1)].into_iter().collect()));
            })),
            ("the width of the rows", |i| format!("{:?}", i.width), Box::new(|v| v.nav.scroll_box.set([777.0, 500.0]))),
            // The state made afresh starts its revisions again: the same numbers as the one it replaces.
            ("a new state of the files", |i| format!("{:?}", i.diffs), Box::new(|v| {
                let root = home("kit-stamp-new").join("explain");
                let _ = std::fs::remove_dir_all(&root);
                v.fill(fixture_split::loaded(&root), None);
            })),
        ];
        for (what, field, change) in &changes {
            let mut v = view("kit-stamp");
            let before = of(&v, dark(), 0.0).expect("a column with no card and no find");
            change(&mut v);
            v.code_sync();
            let after = of(&v, dark(), 0.0).expect("still no card and no find");
            assert_ne!(field(&before), field(&after), "{what} moves its input");
            assert_ne!(before, after, "{what} moves the inputs");
        }
        let v = view("kit-stamp-palette");
        assert_ne!(of(&v, dark(), 0.0), of(&v, dark(), 14.0), "the rail beside the column");
        assert_ne!(of(&v, dark(), 0.0), of(&v, rundr_ui::theme::pal(false), 0.0), "the palette");
        // What the filter of the tree does: the query, the rows it keeps and where the tree follows.
        let mut v = view("kit-stamp-filter");
        let before = of(&v, dark(), 0.0);
        v.browse.tree.query = "no-such-file".to_owned();
        v.tree_filter();
        v.browse.tree.followed = None;
        v.code_sync();
        assert!(before.is_some() && before == of(&v, dark(), 0.0), "the tree's filter is not an input");
    }

    /// What no revision here names is not kept: with a card under a line (a note, a thread, the composer reads its text) or the find's marks on, there are no inputs.
    #[test]
    fn a_column_with_cards_or_find_marks_has_no_inputs() {
        let mut v = view("kit-stamp-cards");
        v.views.review_mut().under.insert((0, 0, 0), vec![rundr_change::rows::Row::Compose { f: 0, h: 0 }]);
        assert!(of(&v, dark(), 0.0).is_none(), "a card");
        let mut v = view("kit-stamp-find");
        assert!(of(&v, dark(), 0.0).is_some());
        crate::kit::find::open(&mut v, "a");
        assert!(of(&v, dark(), 0.0).is_none(), "the find's marks");
    }
}
