//! The split layout over `fixture_split`: the rows it makes out of the same lines, that nothing of the model under them changes (the cursor, the
//! dwell, the search, the selection, the notes), the fall back to unified where there is no room, and the choice in `settings.json`.

use rundr_change::{Open, Want};
use rune::Tx;
use rundr_feature_review::traits::*;
use rundr_change::fixture_split::{self, PAIR};
use rundr_change::note::Target;
use rundr_change::rows::Row;
use rundr_change::split::Side;
use crate::change::tests::home;
use crate::change::*;
use rundr_feature_review::diff::DiffExt;
use rundr_change::select;
use rundr_explain::whitespace::Ws;
use rundr_settings::ChangeLayout;

const PAIR_F: u32 = 0;

/// A press on the number of `side` of the row's pair, as the code view's gutter makes it: the line on that side is the selection.
fn press_number(v: &mut ChangeView, row: usize, side: Side) {
    v.code_sync();
    let Row::Line { f, h, i } = v.body.rows[row] else { panic!("not a line row") };
    let pair = v.pair_at(f as usize, h as usize, i);
    let (at, kit_side) = match side {
        Side::Old => (pair.old.expect("an old line"), rune_kit::diff::Side::Old),
        Side::New => (pair.new.expect("a new line"), rune_kit::diff::Side::New),
    };
    let line = &v.body.diff.files()[f as usize].hunks[h as usize].lines[at as usize];
    let number = if side == Side::Old { line.old } else { line.new }.expect("a number on that side");
    v.select_lines(f as usize, opencode_code_view::notes::LineRange::line(number, Some(kit_side)));
}

// The lines of the first hunk of `pair.rs` the tests name (their text, trimmed).
const FOR_OLD: &str = "for line in hunk.lines.drain(..) {";
const FOR_NEW: &str = "for line in hunk.lines.drain(1..) {";
const JOIN_OLD: &str = "let joined = cells.join(\" | \");";
const JOIN_NEW: &str = "let joined = cells.join(&sep);";
const PUSH_OLD: &str = "out.push(joined);";
const PUSH_NEW: &str = "out.push(joined.trim().to_owned());";
const PUSH_EMPTY: &str = "out.push(String::new());";
const DEDUP: &str = "out.dedup();";
const SORT: &str = "out.sort();";

fn fresh(name: &str) -> ChangeView {
    let root = home(name).join("explain");
    let _ = std::fs::remove_dir_all(&root);
    ChangeView::ready(1, fixture_split::loaded(&root), None)
}

fn split_view(name: &str) -> ChangeView {
    let mut v = fresh(name);
    assert!(v.fit_layout(ChangeLayout::Split, 2000.0), "room for two halves");
    v
}

fn at(v: &ChangeView, row: Row) -> usize {
    v.body.rows.iter().position(|r| *r == row).unwrap_or_else(|| panic!("no row {row:?}"))
}

/// The row of line `i` of hunk `h` of `pair.rs`.
fn row_of(v: &ChangeView, h: u32, i: u32) -> usize {
    at(v, Row::Line { f: PAIR_F, h, i })
}

fn lines_of(v: &ChangeView, f: u32, h: u32) -> Vec<u32> {
    v.body.rows
        .iter()
        .filter_map(|r| match *r {
            Row::Line { f: rf, h: rh, i } if (rf, rh) == (f, h) => Some(i),
            _ => None,
        })
        .collect()
}

/// The index of the line of hunk `h` of `pair.rs` whose text (trimmed) is `t`.
fn ix(v: &ChangeView, h: usize, t: &str) -> u32 {
    v.body.diff.files()[PAIR_F as usize].hunks[h].lines.iter().position(|l| l.text.trim() == t).unwrap_or_else(|| panic!("no line {t:?}")) as u32
}

fn text(v: &ChangeView, h: usize, i: u32) -> &str {
    &v.body.diff.files()[PAIR_F as usize].hunks[h].lines[i as usize].text
}

/// A row of hunk `h` as its old and its new text, trimmed.
fn halves(v: &ChangeView, h: u32, anchor: u32) -> (Option<String>, Option<String>) {
    let pair = v.pair_at(PAIR_F as usize, h as usize, anchor);
    let trimmed = |x: Option<u32>| x.map(|x| text(v, h as usize, x).trim().to_owned());
    (trimmed(pair.old), trimmed(pair.new))
}

#[test]
fn a_changed_pair_is_one_row_with_the_removed_text_left_and_the_added_right_and_nothing_is_left_out() {
    let u = fresh("split-rows-u");
    let v = split_view("split-rows");
    let (unified, split) = (lines_of(&u, PAIR_F, 0), lines_of(&v, PAIR_F, 0));
    assert_eq!(unified.len(), 18);
    assert_eq!(split.len(), 15, "the three pairs share rows: 18 lines on 15 rows");
    let owned = |t: &str| Some(t.to_owned());
    let row = |t: &str| halves(&v, 0, ix(&v, 0, t));
    assert_eq!(row("let width = column_width(rows);"), (owned("let width = column_width(rows);"), owned("let width = column_width(rows);")), "an unchanged line is on both halves");
    assert_eq!(row(FOR_NEW), (owned(FOR_OLD), owned(FOR_NEW)), "removed left, added right");
    assert_eq!(row(JOIN_NEW), (owned(JOIN_OLD), owned(JOIN_NEW)), "a run of three removed lines against two added: the first two are paired in order");
    assert_eq!(row(PUSH_NEW), (owned(PUSH_OLD), owned(PUSH_NEW)));
    assert_eq!(row(PUSH_EMPTY), (owned(PUSH_EMPTY), None), "the third removed line has nothing beside it");
    assert_eq!(row(DEDUP), (None, owned(DEDUP)), "a pure addition has an empty left half");
    assert_eq!(row(SORT), (owned(SORT), None), "a pure removal has an empty right half");
    // Every line of the hunk is on exactly one row: the unified lines, each once.
    let hunk = &v.body.diff.files()[0].hunks[0];
    let mut seen: Vec<u32> = split.iter().flat_map(|i| v.pair_at(0, 0, *i).lines().collect::<Vec<_>>()).collect();
    seen.sort_unstable();
    assert_eq!(seen, (0..hunk.lines.len() as u32).collect::<Vec<_>>());
    // Everything that is not a line of code is the same row in both layouts.
    let others = |v: &ChangeView| v.body.rows.iter().filter(|r| !matches!(r, Row::Line { .. })).copied().collect::<Vec<_>>();
    assert_eq!(others(&u), others(&v));
}

#[test]
fn opened_lines_are_the_same_rows_in_both_layouts_and_the_text_is_on_both_halves() {
    let mut u = fresh("split-open-u");
    let mut v = split_view("split-open");
    let (old, new) = fixture_split::blobs().texts(PAIR, PAIR).unwrap();
    for view in [&mut u, &mut v] {
        view.texts_arrived(Want { file: 0, gap: 1, how: Open::All }, Ok((old.clone(), new.clone()))).expect("the file's texts");
    }
    assert!(v.body.diff.hidden(0, 1).is_none_or(|n| n == 0));
    let ctx = |v: &ChangeView| v.body.rows.iter().filter(|r| matches!(r, Row::Ctx { .. })).copied().collect::<Vec<_>>();
    assert_eq!(ctx(&u).len(), fixture_split::GAP as usize);
    assert_eq!(ctx(&u), ctx(&v), "an opened unchanged line is one row in either layout");
    // Its text is what search looks through, once: the same line is on both halves.
    let Row::Ctx { f, new, .. } = ctx(&v)[0] else { unreachable!() };
    assert_eq!(v.text_of(ctx(&v)[0]), v.ctx_text(f as usize, new));
}

#[test]
fn both_lines_of_a_pair_are_seen_when_the_row_has_been_in_view_for_the_dwell() {
    let mut u = fresh("split-dwell-u");
    let mut v = split_view("split-dwell");
    for view in [&mut u, &mut v] {
        view.nav.visible = 0..view.body.rows.len();
        view.watch(true, 0.0, 0.6);
        view.watch(true, 0.7, 0.6);
    }
    let (su, sv) = (u.reading.cover.summary().total, v.reading.cover.summary().total);
    assert_eq!((su.lines_seen, su.lines_total), (21, 21), "all of the change's lines");
    assert_eq!((sv.lines_seen, sv.lines_total), (su.lines_seen, su.lines_total), "the same lines are seen in the split layout");
    // One row of the pair: both its removed and its added line are marked, and no other.
    let mut one = split_view("split-dwell-one");
    let (old, new) = (ix(&one, 0, FOR_OLD), ix(&one, 0, FOR_NEW));
    let row = row_of(&one, 0, new);
    one.nav.visible = row..row + 1;
    one.watch(true, 0.0, 0.6);
    one.watch(true, 0.7, 0.6);
    assert!(one.line_seen(0, 0, old as usize) && one.line_seen(0, 0, new as usize), "the removed line and the added line of the row");
    assert!(!one.line_seen(0, 0, ix(&one, 0, JOIN_OLD) as usize), "no other");
    assert_eq!(one.reading.cover.summary().total.lines_seen, 2);
}

#[test]
fn a_press_on_either_number_selects_that_line_and_c_targets_the_new_line_unless_the_selection_was_made_on_the_old_one() {
    let mut v = split_view("split-select");
    let mut tx = Tx::default();
    let (old, new) = (ix(&v, 0, FOR_OLD), ix(&v, 0, FOR_NEW));
    let row = row_of(&v, 0, new);
    // No selection: c writes on the row's new line.
    v.nav.cursor = row;
    assert_eq!(v.note_target(false).unwrap().0, Target::Lines { f: 0, h: 0, start: new, end: new });
    // The old number selects the removed line, the new number the added one.
    press_number(&mut v, row, Side::Old);
    assert_eq!(v.writing.selection, Some(select::Selection::at(0, 0, old)));
    assert_eq!(v.note_target(false).unwrap().0, Target::Lines { f: 0, h: 0, start: old, end: old }, "made on the old side: the old line");
    press_number(&mut v, row, Side::New);
    assert_eq!(v.writing.selection, Some(select::Selection::at(0, 0, new)));
    // V: the cursor's line, which is the new one; the old half's cell is not selected.
    v.writing.selection = None;
    v.select_start().unwrap();
    assert!(v.writing.selection.is_some_and(|s| s.range() == (new, new)) && v.writing.selection != Some(select::Selection::at(0, 0, old)));
    // j stretches the selection by a row, to the same half of the next row (the unchanged line under the pair).
    v.select_move(true, &mut tx);
    assert_eq!(v.writing.selection.map(|s| s.range()), Some((new, new + 1)));
    assert_eq!(v.body.rows[v.nav.cursor], Row::Line { f: PAIR_F, h: 0, i: new + 1 });
    // From the old half, j stays on the old halves: the removed `joined` line, then the next removed lines, then the unchanged line after.
    v.writing.selection = None;
    let (join_old, push_old, empty) = (ix(&v, 0, JOIN_OLD), ix(&v, 0, PUSH_OLD), ix(&v, 0, PUSH_EMPTY));
    let row = row_of(&v, 0, ix(&v, 0, JOIN_NEW));
    press_number(&mut v, row, Side::Old);
    assert_eq!(v.writing.selection, Some(select::Selection::at(0, 0, join_old)));
    v.select_move(true, &mut tx);
    assert_eq!(v.writing.selection.map(|s| s.head), Some(push_old), "the next row's old line");
    v.select_move(true, &mut tx);
    assert_eq!(v.writing.selection.map(|s| s.head), Some(empty), "the row after it has only an old line");
    v.select_move(true, &mut tx);
    assert_eq!(v.writing.selection.map(|s| s.head), Some(empty + 3), "then the unchanged `}}` after the run");
    // A selection stays in its hunk, as it does unified.
    for _ in 0..30 {
        v.select_move(true, &mut tx);
    }
    let last = v.body.diff.files()[0].hunks[0].lines.len() as u32 - 1;
    assert_eq!(v.body.rows[v.nav.cursor], Row::Line { f: PAIR_F, h: 0, i: last });
}

#[test]
fn a_note_from_either_half_sits_under_the_row_of_the_pair_and_the_composer_with_it() {
    let mut v = split_view("split-notes");
    let _tx = Tx::default();
    let (for_old, for_new) = (ix(&v, 0, FOR_OLD), ix(&v, 0, FOR_NEW));
    let row = row_of(&v, 0, for_new);
    v.nav.cursor = row;
    // On the new line.
    let (target, existing) = v.note_target(false).unwrap();
    v.compose_open(target, existing);
    assert_eq!(v.body.rows[row + 1], Row::Compose { f: PAIR_F, h: 0 }, "the composer is under the pair's row");
    v.compose_save("The range now starts at the second line.", 1.0).unwrap();
    assert!(matches!(v.body.rows[row + 1], Row::Saved { f: PAIR_F, h: 0, .. }));
    assert!(v.has_note(0, 0, for_new) && !v.has_note(0, 0, for_old));
    // On the old line of another pair: the note is anchored to the removed line, and sits under the same row (not under the removed lines
    // that come between the two in the unified layout).
    let (join_old, join_new) = (ix(&v, 0, JOIN_OLD), ix(&v, 0, JOIN_NEW));
    let second = row_of(&v, 0, join_new);
    press_number(&mut v, second, Side::Old);
    let (target, existing) = v.note_target(false).unwrap();
    assert_eq!(target, Target::Lines { f: 0, h: 0, start: join_old, end: join_old });
    v.compose_open(target, existing);
    let second = row_of(&v, 0, join_new);
    assert_eq!(v.body.rows[second + 1], Row::Compose { f: PAIR_F, h: 0 });
    v.compose_save("Why the separator?", 2.0).unwrap();
    assert!(v.has_note(0, 0, join_old));
    let second = row_of(&v, 0, join_new);
    assert!(matches!(v.body.rows[second + 1], Row::Saved { .. }));
    // The model under it is the unified one's: the same two notes are under their own lines there.
    assert_eq!(v.writing.notes.all().len(), 2);
    let mut u = fresh("split-notes-u");
    u.writing.notes = v.writing.notes.clone();
    u.rebuild_rows();
    assert!(u.has_note(0, 0, join_old) && u.has_note(0, 0, for_new));
    assert!(matches!(u.body.rows[row_of(&u, 0, join_old) + 1], Row::Saved { .. }), "under the removed line there");
}

#[test]
fn hiding_whitespace_makes_a_whitespace_only_pair_one_untinted_row_in_the_split_layout_too() {
    let mut v = split_view("split-ws");
    let shown = lines_of(&v, PAIR_F, 1);
    // The second hunk: three unchanged lines, two removed beside two added (whitespace only), an unchanged one, a long pair and three unchanged:
    // 13 lines, 10 rows.
    assert_eq!(shown.len(), 10, "{shown:?}");
    assert!(v.set_hide_whitespace(true));
    assert_eq!(lines_of(&v, PAIR_F, 1).len(), 10, "the pairs stay rows: whitespace pairs are paired by the whitespace rule");
    for i in [5, 6] {
        let row = v.pair_at(0, 1, i);
        assert!(row.old.is_some() && row.new.is_some(), "the reindented line is still a pair of its old and its new line");
        assert!(v.quiet_class(0, 1, row.old.unwrap() as usize) != Ws::No, "and it is quiet: no tint, no marked words");
    }
    // The coverage leaves those lines out, as it does unified.
    assert_eq!(v.reading.cover.summary().total.lines_total, 16, "the two reindented pairs and the added file's blank line are in no total");
    // Unified and split agree on what the figures are.
    let mut u = fresh("split-ws-u");
    u.set_hide_whitespace(true);
    assert_eq!(u.reading.cover.summary().total, v.reading.cover.summary().total);
}

