//! The review drawn by the kit's own diff view (`rune_kit::diff::DiffView`), behind a switch: slice 1 of the move off the vendored viewer (`vendor/opencode/crates/opencode-code-view/src/diff/`), whose
//! plan is `s24-diffview/PLAN.md`. The switch is the environment variable `RUNDR_DIFF=kit`, read once at start and honoured by every review that is made (the window, every scene and pose, the perf
//! scenes). There is no setting, no command and no row on the Settings page: it is for the owner and for the looks, and it goes with the old viewer. With it off a view holds no kit state and starts
//! no thread.
//!
//! The kit's `DiffState` is the model's own (`Change::body.diff`): the model already keeps the files, which of them are folded and which unchanged ranges are open there, so there is one copy of the files
//! and the chevron, the model's fold and the kit's `set_collapsed` are one fact. What the adapter keeps beside it ([`KitDoc`]) is only what the kit has no place for:
//! - [`map`]: the model's rows and the kit's, one for the other (pure, tested);
//! - [`gaps`]: the ranges of unchanged lines, which the kit opens by itself and the model reads back;
//! - [`view`]: the `DiffView` and rundr's own file header, cursor and seen bars on it; the switch, the colours and the syntax colour from a worker are `rundr_ui::kitdiff`'s, which the walkthrough's excerpts use too;
//! - [`find`]: the matches of the find bar in the lines the kit shows, marked by the kit's `marks`;
//! - [`follow`]: what follows the scroll (the rows in view) and what scrolls (to the cursor, to a file); [`sync`]: the model's changes told to the kit.
//!
//! - [`notes`]: the cards under lines (the kit's annotation rows), the gutter's plus, the drag on the numbers told to the model, and the marks of a line (a note's wash, the cursor's bar);
//! - [`quiet`]: what the model keeps out of its rows (whitespace-only pairs, a hunk folded to one row, hidden files), and a file's note.
//!
//! While the model hides something, the kit draws another `DiffState` than the model's ([`quiet::Rewritten`]), and its file numbers are not the model's (a hidden file is not in its list). Everything that
//! names a file or a line to the kit, or takes one from it, goes through the map of [`quiet`] (`kit_file`, `model_file`, `kit_line`, `model_meta`), and what is told to the kit's state is told to
//! [`drawn_mut`]'s, never to `Change::body.diff`, which is the model's own. The walkthrough's excerpts are drawn by the kit too with the switch on (the walkthrough feature's `excerpt_kit.rs`).

pub mod find;
mod follow;
mod gaps;
#[cfg(test)]
mod join_tests;
mod map;
mod notes;
mod quiet;
mod sync;
mod view;

pub use follow::{header_key, rows_in_view, scroll_to};
pub use gaps::texts_arrived;
pub use sync::{set_seen, sync};
pub use view::column;

use crate::prelude::*;
use rundr_ui::kitdiff::Highlights;
use rune_kit::diff::{DiffState, Side};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// A line of one side of one file, by the number it has there.
type Key = (usize, Side, u32);

/// What the adapter keeps of a view drawn by the kit.
pub struct KitDoc {
    /// The syntax colours the kit asks for, and whether the kit was given them (again after the files changed).
    hl: Rc<Highlights>,
    provided: bool,
    /// The cards that hang under a line (a note, a thread, the composer): the kit's annotations, what each id is, and the model's `rows_seen` they were made from.
    cards: notes::Cards,
    cards_seen: u64,
    /// The selection of the model the kit was last given or gave: a selection the model makes by itself (the keys) is handed to the kit when it is not this one. `None`: the kit is told it again (a new
    /// state, or a selection the model did not take).
    sel_seen: Option<Option<rundr_change::select::Selection>>,
    /// The model's open unchanged lines by (file, old, new): the row of each, for the rows in view; and the `rows_rev` that was made from.
    ctx: HashMap<(u32, u32, u32), usize>,
    ctx_seen: u64,
    /// The lines the person has seen (what the dimmer bar is drawn on).
    seen: HashSet<Key>,
    /// The kit's `rev` the ranges of unchanged lines were last read at, and how much of each was hidden then.
    gaps_rev: u64,
    hidden: Vec<Vec<Option<u32>>>,
    /// The find's matches in the lines the kit shows, while the bar is open.
    find: find::KitFind,
    /// What the model keeps out of its rows (whitespace-only changes, hidden files) and so out of the kit's: the files the kit draws then, and what they were made from ([`quiet`]).
    quiet: Option<Box<quiet::Rewritten>>,
    recipe: Option<quiet::Recipe>,
    recipe_rev: u64,
    /// The ranges (model file, gap) a person pressed that had no texts to open: they open when the texts arrive ([`gaps::texts_arrived`]).
    pressed: Vec<(usize, usize)>,
    /// How many reports of the rows in view the kit still owes of the jumps asked since the last ones: a jump scrolls the list at the end of its frame and the rows are reported when it is laid out, so what was
    /// last reported is older than the list's place until two more reports have come ([`follow::scroll_to`] does not trust it before).
    jumps_unreported: Cell<u8>,
}

impl KitDoc {
    fn new() -> KitDoc {
        KitDoc {
            hl: Rc::default(),
            provided: false,
            cards: notes::Cards::default(),
            cards_seen: u64::MAX,
            sel_seen: None,
            ctx: HashMap::new(),
            ctx_seen: u64::MAX,
            seen: HashSet::new(),
            gaps_rev: u64::MAX,
            hidden: Vec::new(),
            find: find::KitFind::default(),
            jumps_unreported: Cell::new(0),
            quiet: None,
            recipe: None,
            recipe_rev: u64::MAX,
            pressed: Vec::new(),
        }
    }
}

/// The state the kit draws for `v`: the model's own, or, while the model hides something from the files ([`quiet`]), the files rewritten without it.
pub(super) fn drawn<V: ReviewViews>(v: &Change<V>) -> &DiffState {
    match v.views.review().kit.as_deref().and_then(|k| k.quiet.as_deref()) {
        Some(q) => &q.state,
        None => model(v),
    }
}

/// The model's own `DiffState`: its files by the model's numbers, which of them are folded and which ranges of unchanged lines are open. It is what the kit draws when the model hides nothing, and not
/// what it draws while the model does ([`drawn`]); every use of it says by this name that it means the model's.
pub(super) fn model<V: ReviewViews>(v: &Change<V>) -> &DiffState {
    &v.body.diff
}

/// The state the kit draws, given the shadow of the files (if there is one) and the model's own.
pub(super) fn pick<'a>(shadow: &'a mut Option<Box<quiet::Rewritten>>, body: &'a mut DiffState) -> &'a mut DiffState {
    match shadow.as_deref_mut() {
        Some(q) => &mut q.state,
        None => body,
    }
}

pub(super) fn drawn_mut<V: ReviewViews>(v: &mut Change<V>) -> &mut DiffState {
    if v.views.review().kit.as_deref().is_some_and(|k| k.quiet.is_some()) {
        return &mut v.views.review_mut().kit.as_deref_mut().and_then(|k| k.quiet.as_deref_mut()).expect("a shadow: checked above").state;
    }
    &mut v.body.diff
}

/// The kit reported the rows in view (`DiffActs::rows_visible`): a jump asked before is told by it.
pub fn reported<V: ReviewViews>(v: &Change<V>) {
    if let Some(k) = v.views.review().kit.as_deref() {
        k.jumps_unreported.set(k.jumps_unreported.get().saturating_sub(1));
    }
}

/// Whether `v` is drawn by the kit; a view that is not yet is made one when `on` (the switch, `on()`) says so.
pub(crate) fn ensure_if<V: ReviewViews>(v: &mut Change<V>, on: bool) -> bool {
    if v.views.review().kit.is_none() && on {
        v.views.review_mut().kit = Some(Box::new(KitDoc::new()));
    }
    v.views.review().kit.is_some()
}

/// The scene's entry (`perf-review-unified-kit`): the view of `space` is drawn by the kit whatever the switch says.
pub fn enter<H: ReviewHost>(s: &mut H, space: &str) {
    if let Some(v) = s.view_mut(space) {
        v.views.review_mut().kit.get_or_insert_with(|| Box::new(KitDoc::new()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_change::rows::Row;
    use crate::test_views::{ChangeView, home};
    use crate::traits::*;
    use rundr_change::fixture_split::{self, PAIR};
    use rundr_change::{Open, Want};
    use rundr_ui::kitdiff::wanted;
    use rune_kit::diff::Expand;
    use rune_kit::diff::Side;
    use std::collections::{HashMap, HashSet};

    fn view(name: &str) -> ChangeView {
        let root = home(name).join("explain");
        let _ = std::fs::remove_dir_all(&root);
        ChangeView::ready(1, fixture_split::loaded(&root), None)
    }

    fn kit_view(name: &str) -> ChangeView {
        let mut v = view(name);
        assert!(ensure_if(&mut v, true));
        v.code_sync();
        v
    }

    fn ctx(v: &ChangeView) -> usize {
        v.body.rows.iter().filter(|r| matches!(r, Row::Ctx { .. })).count()
    }

    fn with_texts(v: &mut ChangeView) {
        let (old, new) = fixture_split::blobs().texts(PAIR, PAIR).unwrap();
        v.texts_arrived(Want { file: 0, gap: 1, how: Open::Down }, Ok((old, new))).expect("the file's texts");
        v.code_sync();
    }

    /// With the switch off a view holds no kit state at all: nothing to start a thread with, and the vendored viewer's document is the one that is kept up to date. The switch is a parameter of the
    /// poll, so what this says does not depend on the environment the tests run in.
    #[test]
    fn a_view_made_with_the_switch_off_holds_no_kit_state() {
        let mut v = view("kit-off");
        assert!(!ensure_if(&mut v, wanted(Some("old"))));
        crate::codeview::sync_with(&mut v, false);
        assert!(v.views.review().kit.is_none(), "no kit state");
        assert!(!v.views.review().doc.files().is_empty(), "the vendored document holds the files");
        crate::codeview::sync_with(&mut v, false);
        assert!(v.views.review().kit.is_none(), "and still none after another poll");
    }

    /// The model's cursor line is the line the kit marks, after a poll, whichever row of the model the cursor is on; on a header, a bar or a note the kit marks no line.
    #[test]
    fn a_poll_puts_the_kits_cursor_on_the_models_line() {
        let mut v = kit_view("kit-cursor");
        assert!(v.body.rows.iter().any(|r| matches!(r, Row::Line { .. })));
        for at in 0..v.body.rows.len() {
            v.nav.cursor = at;
            v.code_sync();
            let marked = v.body.diff.cursor();
            match v.body.rows[at] {
                Row::Line { f, h, i } => {
                    let l = &v.body.diff.files()[f as usize].hunks[h as usize].lines[i as usize];
                    let marked = marked.unwrap_or_else(|| panic!("the kit marks the line of row {at}"));
                    // The side too: a removed line is marked by its old number, any other by its new one; the same number on the other side is another line.
                    let (side, line) = map::drawn(l.kind, l.old, l.new).expect("a line has a number");
                    assert_eq!((marked.file, marked.at.side, marked.at.line), (f as usize, side, line), "row {at}");
                }
                Row::Ctx { f, new, .. } => assert_eq!(marked.map(|m| (m.file, m.at.side, m.at.line)), Some((f as usize, Side::New, new))),
                row => assert_eq!(marked, None, "the kit marks no line on {row:?}"),
            }
        }
    }

    /// Opening lines by the kit's own separator and by the model's commands leave both with the same lines: what the kit opened is a row of the model's after a poll, and what the model opened is not read
    /// back as if the kit had (it would be in the history twice).
    #[test]
    fn opening_a_gap_in_the_kit_and_in_the_model_leaves_both_with_the_same_lines() {
        let mut v = kit_view("kit-gap");
        with_texts(&mut v);
        assert!(v.fold_every());
        v.code_sync();
        let (model_gap, kit_gap) = (0, 1);
        let before = ctx(&v);
        let hidden = |v: &ChangeView, gap: usize| v.body.diff.hidden(0, gap).expect("the file has its texts");
        assert!(hidden(&v, model_gap) > 0 && hidden(&v, kit_gap) > 0, "both ranges are folded");
        // The model's own command: the kit moves, the model's rows move with it, and a poll finds nothing to read back.
        let was = hidden(&v, model_gap);
        assert!(v.expand(0, model_gap, Expand::Up));
        v.rebuild_rows();
        let (history, after_model) = (v.body.history.len(), ctx(&v));
        assert_eq!(after_model, before + (was - hidden(&v, model_gap)) as usize);
        v.code_sync();
        assert_eq!(v.body.history.len(), history, "what the model opened is not read back");
        assert_eq!(ctx(&v), after_model);
        // The kit's own separator: the model reads it back.
        let was = hidden(&v, kit_gap);
        v.body.diff.expand(0, kit_gap, Expand::Down);
        let moved = was - hidden(&v, kit_gap);
        assert!(moved > 0, "the kit opened lines");
        assert!(v.code_sync());
        assert_eq!(ctx(&v), after_model + moved as usize, "the kit's lines are rows of the model's");
        assert_eq!(hidden(&v, kit_gap) > 0, v.body.rows.contains(&Row::Bar { f: 0, gap: kit_gap as u32 }), "a bar where the kit has lines still hidden, and none where it has not");
    }

    /// The note the model would write after a plus or a drag of the kit: where it hangs, as (hunk, first line, last line) of the file.
    fn note_lines(v: &ChangeView) -> (u32, u32, u32) {
        match v.note_target(false).expect("a note can be written").0 {
            rundr_change::note::Target::Lines { f: 0, h, start, end } => (h, start, end),
            other => panic!("not lines of file 0: {other:?}"),
        }
    }

    /// A note made through the plus lands on the line the plus was on, by the side it was on: a removed line, an added one and an unchanged line of a hunk, in the unified layout and in the split one, and
    /// below an opened range of unchanged lines (what opened above it moves its row and no line).
    #[test]
    fn a_note_made_through_the_plus_lands_on_its_line_and_side() {
        for split in [false, true] {
            for opened in [false, true] {
                let mut v = kit_view(&format!("kit-plus-{split}-{opened}"));
                v.body.split = split;
                if opened {
                    with_texts(&mut v);
                    assert!(v.fold_every());
                    v.code_sync();
                    assert!(v.expand(0, 0, Expand::Up));
                    v.rebuild_rows();
                }
                v.code_sync();
                let mut checked = (0, 0, 0);
                for (h, hunk) in v.body.diff.files()[0].hunks.clone().iter().enumerate() {
                    for (i, l) in hunk.lines.iter().enumerate() {
                        // The line, by the side it is drawn on and the number it has there; an unchanged line is also reachable by its old number.
                        let mut ats = vec![map::drawn(l.kind, l.old, l.new).expect("a line has a number")];
                        if let (rune_kit::diff::LineKind::Context, Some(old)) = (l.kind, l.old) {
                            ats.push((Side::Old, old));
                        }
                        for (side, n) in ats {
                            v.writing.selection = None;
                            notes::pick(&mut v, 0, side, n);
                            assert_eq!(note_lines(&v), (h as u32, i as u32, i as u32), "split {split}, opened {opened}: line {n} of {side:?}");
                        }
                        match l.kind {
                            rune_kit::diff::LineKind::Removed => checked.0 += 1,
                            rune_kit::diff::LineKind::Added => checked.1 += 1,
                            rune_kit::diff::LineKind::Context => checked.2 += 1,
                        }
                    }
                }
                assert!(checked.0 > 0 && checked.1 > 0 && checked.2 > 0, "removed, added and unchanged lines were all met: {checked:?}");
            }
        }
    }

    /// A drag of the kit over a range lands on the same lines in the model, from a removed line (its old number) to an added one (its new number): the lines of the hunk between, whichever side each end is on.
    #[test]
    fn a_range_the_kit_selects_is_the_model_s_selection() {
        use rune_kit::diff::{LineRange as KitRange, LineRef};
        let mut v = kit_view("kit-range");
        let hunk = v.body.diff.files()[0].hunks[0].clone();
        let at = |kind: rune_kit::diff::LineKind| hunk.lines.iter().position(|l| l.kind == kind).expect("a line of the kind");
        let (removed, added) = (at(rune_kit::diff::LineKind::Removed), hunk.lines.iter().rposition(|l| l.kind == rune_kit::diff::LineKind::Added).expect("an added line"));
        assert!(removed < added);
        let (a, b) = (&hunk.lines[removed], &hunk.lines[added]);
        let range = KitRange { file: 0, start: LineRef::new(Side::Old, a.old.unwrap()), end: LineRef::new(Side::New, b.new.unwrap()) };
        notes::take(&mut v, Some(range));
        let sel = v.writing.selection.expect("the kit's range is selected");
        assert_eq!((sel.f, sel.h, sel.range()), (0, 0, (removed as u32, added as u32)));
        // A press on the one selected line that lets go clears it.
        notes::take(&mut v, None);
        assert!(v.writing.selection.is_none());
        // And the model's own selection (the keys) is what the kit shows after a poll.
        v.writing.selection = Some(rundr_change::select::Selection { f: 0, h: 0, anchor: removed as u32, head: added as u32 });
        v.code_sync();
        let shown = v.body.diff.selection().expect("the kit shows the model's selection");
        assert_eq!((shown.start.line, shown.end.line), (a.old.unwrap(), b.new.unwrap()));
    }

    /// An annotation's id is the card it hangs: the same id maps back to the same note, thread or composer after cards come and go around it, and a card is under the line it was made for (a removed
    /// line by its old number, any other by its new one).
    #[test]
    fn an_annotation_s_id_maps_back_to_its_card_after_the_cards_change() {
        let v = kit_view("kit-ids");
        let files = v.body.diff.files().to_vec();
        let hunk = &files[0].hunks[0];
        let removed = hunk.lines.iter().position(|l| l.kind == rune_kit::diff::LineKind::Removed).unwrap() as u32;
        let added = hunk.lines.iter().position(|l| l.kind == rune_kit::diff::LineKind::Added).unwrap() as u32;
        let (note, thread, compose) = (Row::Saved { f: 0, h: 0, n: 3 }, Row::Thread { f: 0, h: 0, t: 1 }, Row::Compose { f: 0, h: 0 });
        let mut under = HashMap::new();
        under.insert((0, 0, added), vec![thread, note]);
        let before = notes::cards_of(&files, &under, &Some);
        let id = |c: &notes::Cards, row: Row| c.annotations.iter().find(|a| a.id == notes::card_id(row)).map(|a| (a.file, a.at, c.by_id[&a.id]));
        // A card is added under an earlier line (a removed one): everything after it moves by one place in the list.
        under.insert((0, 0, removed), vec![compose]);
        let after = notes::cards_of(&files, &under, &Some);
        assert_eq!(after.annotations.len(), before.annotations.len() + 1);
        assert_eq!(id(&before, note), id(&after, note), "the note is the same card");
        assert_eq!(id(&before, thread), id(&after, thread), "the thread is the same card");
        let (file, at, (f, row)) = id(&after, compose).expect("the composer has an annotation");
        let l = &hunk.lines[removed as usize];
        assert_eq!((file, at.side, at.line, f, row), (0, Side::Old, l.old.unwrap(), 0, compose), "under a removed line by its old number");
        let (_, at, _) = id(&after, note).unwrap();
        assert_eq!((at.side, at.line), (Side::New, hunk.lines[added as usize].new.unwrap()), "under an added line by its new number");
        let ids: HashSet<&str> = after.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids.len(), after.annotations.len(), "an id is one card");
    }
}

