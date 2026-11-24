//! The split layout over `fixture_split`: the rows it makes out of the same lines, that nothing of the model under them changes (the cursor, the
//! dwell, the search, the selection, the notes), the fall back to unified where there is no room, and the choice in `settings.json`.

use super::fixture_split::{self, HATCH, PAIR};
use super::note::Target;
use super::rows::{self, Row};
use super::split::{Pair, Side};
use super::tests::home;
use super::*;
use crate::settings::ChangeLayout;

const PAIR_F: u32 = 0;
const HATCH_F: u32 = 1;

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
    v.rows.iter().position(|r| *r == row).unwrap_or_else(|| panic!("no row {row:?}"))
}

/// The row of line `i` of hunk `h` of `pair.rs`.
fn row_of(v: &ChangeView, h: u32, i: u32) -> usize {
    at(v, Row::Line { f: PAIR_F, h, i })
}

fn lines_of(v: &ChangeView, f: u32, h: u32) -> Vec<u32> {
    v.rows
        .iter()
        .filter_map(|r| match *r {
            Row::Line { f: rf, h: rh, i } if (rf, rh) == (f, h) => Some(i),
            _ => None,
        })
        .collect()
}

/// The index of the line of hunk `h` of `pair.rs` whose text (trimmed) is `t`.
fn ix(v: &ChangeView, h: usize, t: &str) -> u32 {
    v.diff.files()[PAIR_F as usize].hunks[h].lines.iter().position(|l| l.text.trim() == t).unwrap_or_else(|| panic!("no line {t:?}")) as u32
}

fn text(v: &ChangeView, h: usize, i: u32) -> &str {
    &v.diff.files()[PAIR_F as usize].hunks[h].lines[i as usize].text
}

/// A row of hunk `h` as its old and its new text, trimmed.
fn halves(v: &ChangeView, h: u32, anchor: u32) -> (Option<String>, Option<String>) {
    let pair = v.pair_at(PAIR_F as usize, h as usize, anchor);
    let trimmed = |x: Option<u32>| x.map(|x| text(v, h as usize, x).trim().to_owned());
    (trimmed(pair.old), trimmed(pair.new))
}

#[test]
fn the_fixture_is_what_its_doc_says() {
    let v = fresh("split-fixture");
    let index = v.index.as_ref().unwrap();
    assert_eq!(index.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), [PAIR, HATCH]);
    assert_eq!(index.files[0].hunks.iter().map(|h| h.section.as_str()).collect::<Vec<_>>(), [fixture_split::FIRST, fixture_split::SECOND]);
    assert_eq!(v.diff.hidden(0, 1), Some(fixture_split::GAP), "fifteen unchanged lines between the hunks");
    assert!(v.diff.files()[1].sole_side().is_some(), "the added file has one side");
    assert!(fixture_split::LONG_OLD.chars().count() > 150 && fixture_split::LONG_NEW.chars().count() > 150);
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
    let hunk = &v.diff.files()[0].hunks[0];
    let mut seen: Vec<u32> = split.iter().flat_map(|i| v.pair_at(0, 0, *i).lines().collect::<Vec<_>>()).collect();
    seen.sort_unstable();
    assert_eq!(seen, (0..hunk.lines.len() as u32).collect::<Vec<_>>());
    // Everything that is not a line of code is the same row in both layouts.
    let others = |v: &ChangeView| v.rows.iter().filter(|r| !matches!(r, Row::Line { .. })).copied().collect::<Vec<_>>();
    assert_eq!(others(&u), others(&v));
}

#[test]
fn a_cell_maps_back_to_its_hunk_and_line_and_the_removed_line_finds_the_row_of_its_partner() {
    let v = split_view("split-cells");
    let (old, new) = (ix(&v, 0, FOR_OLD), ix(&v, 0, FOR_NEW));
    let pair = v.pair_at(0, 0, new);
    assert_eq!((pair.old, pair.new), (Some(old), Some(new)));
    assert_eq!(pair.anchor(), new, "a row is named by its new line");
    assert_eq!((v.mate(0, 0, old as usize), v.mate(0, 0, new as usize)), (Some(new), Some(old)));
    assert_eq!(v.pair_at(0, 0, old), pair, "from either of its two lines");
    assert_eq!(v.line_row(PAIR_F, 0, old), v.line_row(PAIR_F, 0, new), "the removed line is on its partner's row");
    assert_eq!(v.line_row(PAIR_F, 0, new), Some(row_of(&v, 0, new)));
    // A pure removal is its own row.
    let sort = ix(&v, 0, SORT);
    assert_eq!(v.mate(0, 0, sort as usize), None);
    assert_eq!(v.line_row(PAIR_F, 0, sort), Some(row_of(&v, 0, sort)));
    // In the unified layout the lines are all rows and no line has a partner.
    let u = fresh("split-cells-u");
    assert_eq!(u.mate(0, 0, old as usize), None);
    assert_eq!(u.line_row(PAIR_F, 0, old), Some(row_of(&u, 0, old)));
}

#[test]
fn opened_lines_are_the_same_rows_in_both_layouts_and_the_text_is_on_both_halves() {
    let mut u = fresh("split-open-u");
    let mut v = split_view("split-open");
    let (old, new) = fixture_split::blobs().texts(PAIR, PAIR).unwrap();
    for view in [&mut u, &mut v] {
        view.texts_arrived(Want { file: 0, gap: 1, how: Open::All }, Ok((old.clone(), new.clone()))).expect("the file's texts");
    }
    assert!(v.diff.hidden(0, 1).is_none_or(|n| n == 0));
    let ctx = |v: &ChangeView| v.rows.iter().filter(|r| matches!(r, Row::Ctx { .. })).copied().collect::<Vec<_>>();
    assert_eq!(ctx(&u).len(), fixture_split::GAP as usize);
    assert_eq!(ctx(&u), ctx(&v), "an opened unchanged line is one row in either layout");
    // Its text is what search looks through, once: the same line is on both halves.
    let Row::Ctx { f, new, .. } = ctx(&v)[0] else { unreachable!() };
    assert_eq!(v.text_of(ctx(&v)[0]), v.ctx_text(f as usize, new));
}

#[test]
fn a_file_with_one_side_is_drawn_unified_in_the_split_layout() {
    let v = split_view("split-sole");
    assert!(v.split_file(PAIR_F as usize) && !v.split_file(HATCH_F as usize));
    assert_eq!(lines_of(&v, HATCH_F, 0), (0..6).collect::<Vec<_>>(), "every line of the added file is a row of its own");
    assert_eq!(v.mate(1, 0, 3), None);
    let u = fresh("split-sole-u");
    assert_eq!(lines_of(&u, HATCH_F, 0), lines_of(&v, HATCH_F, 0));
}

#[test]
fn j_and_k_move_by_visual_row_and_the_hunk_and_file_motions_land_on_the_same_headers() {
    let mut v = split_view("split-motions");
    let hunk = at(&v, Row::Hunk { f: PAIR_F, h: 0 });
    v.cursor = hunk;
    let mut visited = Vec::new();
    for _ in 0..lines_of(&v, PAIR_F, 0).len() {
        let to = v.motion(Act::Down).unwrap();
        v.cursor = to;
        visited.push(v.rows[to]);
    }
    let want: Vec<Row> = lines_of(&v, PAIR_F, 0).into_iter().map(|i| Row::Line { f: PAIR_F, h: 0, i }).collect();
    assert_eq!(visited, want, "each j is one row: a pair is one step, not two");
    // ] c and [ c stop at the hunk headers, ] and [ at the files'.
    v.cursor = hunk;
    let next = v.motion(Act::NextHunk).unwrap();
    assert_eq!(v.rows[next], Row::Hunk { f: PAIR_F, h: 1 });
    v.cursor = next;
    assert_eq!(v.motion(Act::PrevHunk).map(|i| v.rows[i]), Some(Row::Hunk { f: PAIR_F, h: 0 }));
    v.cursor = row_of(&v, 1, 5);
    assert_eq!(v.motion(Act::PrevFile).map(|i| v.rows[i]), Some(Row::File(0)));
    v.cursor = hunk;
    assert_eq!(v.motion(Act::NextFile).map(|i| v.rows[i]), Some(Row::File(1)));
}

#[test]
fn both_lines_of_a_pair_are_seen_when_the_row_has_been_in_view_for_the_dwell() {
    let mut u = fresh("split-dwell-u");
    let mut v = split_view("split-dwell");
    for view in [&mut u, &mut v] {
        view.visible = 0..view.rows.len();
        view.watch(true, 0.0, 0.6);
        view.watch(true, 0.7, 0.6);
    }
    let (su, sv) = (u.cover.summary().total, v.cover.summary().total);
    assert_eq!((su.lines_seen, su.lines_total), (21, 21), "all of the change's lines");
    assert_eq!((sv.lines_seen, sv.lines_total), (su.lines_seen, su.lines_total), "the same lines are seen in the split layout");
    // One row of the pair: both its removed and its added line are marked, and no other.
    let mut one = split_view("split-dwell-one");
    let (old, new) = (ix(&one, 0, FOR_OLD), ix(&one, 0, FOR_NEW));
    let row = row_of(&one, 0, new);
    one.visible = row..row + 1;
    one.watch(true, 0.0, 0.6);
    one.watch(true, 0.7, 0.6);
    assert!(one.line_seen(0, 0, old as usize) && one.line_seen(0, 0, new as usize), "the removed line and the added line of the row");
    assert!(!one.line_seen(0, 0, ix(&one, 0, JOIN_OLD) as usize), "no other");
    assert_eq!(one.cover.summary().total.lines_seen, 2);
}

#[test]
fn search_finds_a_match_on_either_half_and_says_which() {
    let mut v = split_view("split-search");
    let mut tx = Tx::default();
    let (old, new) = (ix(&v, 0, FOR_OLD), ix(&v, 0, FOR_NEW));
    let row = row_of(&v, 0, new);
    let side = |v: &ChangeView| v.match_side(0, 0, new, v.search.at.unwrap().1);
    // `drain(..)` is on the old half only of its row, `drain(1..)` on the new: the query hits one of them each time.
    v.search_preview("drain(..)", &mut tx);
    assert_eq!(v.cursor, row, "the pair's row");
    assert_eq!(side(&v), Some(Side::Old));
    assert!(v.position().contains("match on the old side"), "{}", v.position());
    v.search_preview("drain(1", &mut tx);
    assert_eq!(v.cursor, row);
    assert_eq!(side(&v), Some(Side::New));
    assert!(v.position().contains("match on the new side"), "{}", v.position());
    // A word on both halves has two matches in one row: n goes from the old half's to the new half's, then on.
    v.search_commit("let joined", &mut tx);
    v.cursor = at(&v, Row::Hunk { f: PAIR_F, h: 0 });
    v.search.at = None;
    let mut seen = Vec::new();
    for _ in 0..2 {
        v.search_step(true, &mut tx);
        let Some(Row::Line { f, h, i }) = v.row(v.cursor) else { panic!("on a line") };
        seen.push((i, v.match_side(f as usize, h as usize, i, v.search.at.unwrap().1)));
    }
    let joined = ix(&v, 0, JOIN_NEW);
    assert_eq!(seen, [(joined, Some(Side::Old)), (joined, Some(Side::New))], "the old half's match first, then the new half's, in the same row");
    // The text of a pair is the old half's, a line break and the new half's, so no query spans them.
    assert_eq!(v.text_of(v.rows[row]), format!("{}\n{}", text(&v, 0, old), text(&v, 0, new)));
    // A line that is on one half only has no side to say.
    v.search_preview("out.sort", &mut tx);
    let sort = ix(&v, 0, SORT);
    assert_eq!(v.cursor, row_of(&v, 0, sort));
    assert_eq!(v.match_side(0, 0, sort, v.search.at.unwrap().1), None);
    assert!(!v.position().contains("match on"));
}

#[test]
fn a_press_on_either_number_selects_that_line_and_c_targets_the_new_line_unless_the_selection_was_made_on_the_old_one() {
    let mut v = split_view("split-select");
    let mut tx = Tx::default();
    let (old, new) = (ix(&v, 0, FOR_OLD), ix(&v, 0, FOR_NEW));
    let row = row_of(&v, 0, new);
    // No selection: c writes on the row's new line.
    v.cursor = row;
    assert_eq!(v.note_target(false).unwrap().0, Target::Lines { f: 0, h: 0, start: new, end: new });
    // The old number selects the removed line, the new number the added one.
    v.select_press(row, Side::Old, false, &mut tx);
    assert_eq!(v.selection, Some(select::Selection::at(0, 0, old)));
    assert_eq!(v.note_target(false).unwrap().0, Target::Lines { f: 0, h: 0, start: old, end: old }, "made on the old side: the old line");
    v.select_press(row, Side::New, false, &mut tx);
    assert_eq!(v.selection, Some(select::Selection::at(0, 0, new)));
    // V: the cursor's line, which is the new one; the old half's cell is not selected.
    v.selection = None;
    v.select_start().unwrap();
    assert!(v.selected(0, 0, new) && !v.selected(0, 0, old));
    // j stretches the selection by a row, to the same half of the next row (the unchanged line under the pair).
    v.select_move(true, &mut tx);
    assert_eq!(v.selection.map(|s| s.range()), Some((new, new + 1)));
    assert_eq!(v.rows[v.cursor], Row::Line { f: PAIR_F, h: 0, i: new + 1 });
    // From the old half, j stays on the old halves: the removed `joined` line, then the next removed lines, then the unchanged line after.
    v.selection = None;
    let (join_old, push_old, empty) = (ix(&v, 0, JOIN_OLD), ix(&v, 0, PUSH_OLD), ix(&v, 0, PUSH_EMPTY));
    let row = row_of(&v, 0, ix(&v, 0, JOIN_NEW));
    v.select_press(row, Side::Old, false, &mut tx);
    assert_eq!(v.selection, Some(select::Selection::at(0, 0, join_old)));
    v.select_move(true, &mut tx);
    assert_eq!(v.selection.map(|s| s.head), Some(push_old), "the next row's old line");
    v.select_move(true, &mut tx);
    assert_eq!(v.selection.map(|s| s.head), Some(empty), "the row after it has only an old line");
    v.select_move(true, &mut tx);
    assert_eq!(v.selection.map(|s| s.head), Some(empty + 3), "then the unchanged `}}` after the run");
    // A selection stays in its hunk, as it does unified.
    for _ in 0..30 {
        v.select_move(true, &mut tx);
    }
    let last = v.diff.files()[0].hunks[0].lines.len() as u32 - 1;
    assert_eq!(v.rows[v.cursor], Row::Line { f: PAIR_F, h: 0, i: last });
}

#[test]
fn a_note_from_either_half_sits_under_the_row_of_the_pair_and_the_composer_with_it() {
    let mut v = split_view("split-notes");
    let mut tx = Tx::default();
    let (for_old, for_new) = (ix(&v, 0, FOR_OLD), ix(&v, 0, FOR_NEW));
    let row = row_of(&v, 0, for_new);
    v.cursor = row;
    // On the new line.
    let (target, existing) = v.note_target(false).unwrap();
    v.compose_open(target, existing);
    assert_eq!(v.rows[row + 1], Row::Compose { f: PAIR_F, h: 0 }, "the composer is under the pair's row");
    v.compose_save("The range now starts at the second line.", 1.0).unwrap();
    assert!(matches!(v.rows[row + 1], Row::Saved { f: PAIR_F, h: 0, .. }));
    assert!(v.has_note(0, 0, for_new) && !v.has_note(0, 0, for_old));
    // On the old line of another pair: the note is anchored to the removed line, and sits under the same row (not under the removed lines
    // that come between the two in the unified layout).
    let (join_old, join_new) = (ix(&v, 0, JOIN_OLD), ix(&v, 0, JOIN_NEW));
    let second = row_of(&v, 0, join_new);
    v.select_press(second, Side::Old, false, &mut tx);
    let (target, existing) = v.note_target(false).unwrap();
    assert_eq!(target, Target::Lines { f: 0, h: 0, start: join_old, end: join_old });
    v.compose_open(target, existing);
    let second = row_of(&v, 0, join_new);
    assert_eq!(v.rows[second + 1], Row::Compose { f: PAIR_F, h: 0 });
    v.compose_save("Why the separator?", 2.0).unwrap();
    assert!(v.has_note(0, 0, join_old));
    let second = row_of(&v, 0, join_new);
    assert!(matches!(v.rows[second + 1], Row::Saved { .. }));
    // The model under it is the unified one's: the same two notes are under their own lines there.
    assert_eq!(v.notes.all().len(), 2);
    let mut u = fresh("split-notes-u");
    u.notes = v.notes.clone();
    u.rebuild_rows();
    assert!(u.has_note(0, 0, join_old) && u.has_note(0, 0, for_new));
    assert!(matches!(u.rows[row_of(&u, 0, join_old) + 1], Row::Saved { .. }), "under the removed line there");
}

#[test]
fn the_words_that_changed_are_marked_on_both_halves_of_a_pair_and_a_whitespace_pair_has_none_when_whitespace_is_hidden() {
    let mut v = split_view("split-words");
    let join_new = ix(&v, 0, JOIN_NEW);
    let (left, right) = super::splitrow::words_of(&v, 0, 0, join_new);
    let (old, new) = (ix(&v, 0, JOIN_OLD), join_new);
    let word = |i: u32, r: &std::ops::Range<usize>| text(&v, 0, i)[r.clone()].to_owned();
    assert_eq!((left.len(), right.len()), (1, 1), "one change on each half");
    assert_eq!((word(old, &left[0]).as_str(), word(new, &right[0]).as_str()), ("\" | \"", "&sep"), "what was taken out on the old half, what was put in on the new");
    // A pure addition and an unchanged line have none.
    assert_eq!(super::splitrow::words_of(&v, 0, 0, ix(&v, 0, DEDUP)), (vec![], vec![]));
    assert_eq!(super::splitrow::words_of(&v, 0, 0, ix(&v, 0, "let tail = out.len();")), (vec![], vec![]));
    // The reindented pair: its whitespace is marked while it is shown, and not once it is hidden (an untinted row).
    let (a, b) = super::splitrow::words_of(&v, 0, 1, 5);
    assert!(!a.is_empty() && !b.is_empty(), "the tab and the spaces");
    v.set_hide_whitespace(true);
    assert_eq!(super::splitrow::words_of(&v, 0, 1, 5), (vec![], vec![]));
    // The long pair differs at its end: only the new half has words to mark.
    let (long_old, long_new) = super::splitrow::words_of(&v, 0, 1, 9);
    assert!(long_old.is_empty() && !long_new.is_empty(), "{long_old:?} {long_new:?}");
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
        assert!(row.is_change(), "the reindented line is still a pair of its old and its new line");
        assert!(v.quiet_class(0, 1, row.old.unwrap() as usize) != Ws::No, "and it is quiet: no tint, no marked words");
    }
    // The coverage leaves those lines out, as it does unified.
    assert_eq!(v.cover.summary().total.lines_total, 16, "the two reindented pairs and the added file's blank line are in no total");
    // Unified and split agree on what the figures are.
    let mut u = fresh("split-ws-u");
    u.set_hide_whitespace(true);
    assert_eq!(u.cover.summary().total, v.cover.summary().total);
}

#[test]
fn the_layout_follows_the_choice_and_the_room_the_diff_has_and_keeps_the_cursor_on_its_line() {
    let mut v = fresh("split-fit");
    assert!(!v.split, "unified by default");
    let (old, new) = (ix(&v, 0, FOR_OLD), ix(&v, 0, FOR_NEW));
    v.cursor = row_of(&v, 0, old);
    assert!(v.fit_layout(ChangeLayout::Split, 1000.0));
    assert!(v.split);
    assert_eq!(v.rows[v.cursor], Row::Line { f: PAIR_F, h: 0, i: new }, "the cursor was on the removed line: its row is its partner's");
    assert!(!v.fit_layout(ChangeLayout::Split, 1000.0), "nothing changes");
    // Too narrow: unified again, the choice (the argument) untouched.
    assert!(v.fit_layout(ChangeLayout::Split, 839.0));
    assert!(!v.split && v.split_wanted_but_cramped(ChangeLayout::Split));
    assert_eq!(v.rows.len(), fresh("split-fit-u").rows.len(), "the unified rows");
    assert_eq!(v.rows[v.cursor], Row::Line { f: PAIR_F, h: 0, i: new }, "the cursor stays on its line");
    // Room again: it comes back. Two halves of 420 are the least.
    assert!(v.fit_layout(ChangeLayout::Split, 840.0) && v.split);
    assert!(!v.split_wanted_but_cramped(ChangeLayout::Split));
    // An unknown width (before the first layout) counts as room.
    assert!(v.fit_layout(ChangeLayout::Unified, 0.0) && !v.split);
    assert!(v.fit_layout(ChangeLayout::Split, 0.0) && v.split);
}

#[test]
fn the_card_less_the_rail_and_the_tree_is_the_width_split_has_and_it_falls_back_and_returns_with_the_tree() {
    let mut s = super::tests::scene("split-width", "change-split");
    let mut tx = Tx::default();
    // A card 1000 wide with the tree open (264 of it) leaves less than two halves.
    s.changes.get_mut("sp1").unwrap().tree.card_w = 1000.0;
    s.ui.change.get_mut("sp1").unwrap().tree = tree::Pref::Shown;
    assert!(s.change_fit_layouts(), "split to unified");
    assert!(!s.changes["sp1"].split && s.settings.change_layout == ChangeLayout::Split, "the choice is kept");
    assert!(s.change_diff_width("sp1") < 840.0, "{}", s.change_diff_width("sp1"));
    // The tree away: room for two halves again.
    s.ui.change.get_mut("sp1").unwrap().tree = tree::Pref::Hidden;
    assert!(s.change_fit_layouts() && s.changes["sp1"].split);
    assert!(s.change_diff_width("sp1") >= 840.0);
    // The poll does the same every frame.
    s.ui.change.get_mut("sp1").unwrap().tree = tree::Pref::Shown;
    s.poll_change(&mut tx);
    assert!(!s.changes["sp1"].split);
}

#[test]
fn the_layout_is_an_option_a_command_a_key_and_a_menu_item_and_is_remembered() {
    let mut s = super::tests::scene("split-option", "change-review");
    let mut tx = Tx::default();
    assert_eq!(s.settings.change_layout, ChangeLayout::Unified);
    s.changes.get_mut("sp1").unwrap().tree.card_w = 2000.0;
    let run = |s: &mut Rundr, args: serde_json::Value, tx: &mut Tx| s.run_as("change.option", args, false, tx);
    assert!(run(&mut s, serde_json::json!({ "name": "layout" }), &mut tx).get("error").is_none());
    assert_eq!(super::options_tests::written()["change_layout"], "split");
    assert!(s.changes["sp1"].split, "the view took it at once");
    run(&mut s, serde_json::json!({ "name": "layout", "value": "unified" }), &mut tx);
    assert_eq!(super::options_tests::written()["change_layout"], "unified");
    assert!(!s.changes["sp1"].split);
    run(&mut s, serde_json::json!({ "name": "layout", "value": "toggle" }), &mut tx);
    assert!(s.changes["sp1"].split);
    assert!(run(&mut s, serde_json::json!({ "name": "layout", "value": "columns" }), &mut tx)["error"].is_string());
    // The sequence and the palette are the same path.
    s.change_act(Act::ToggleLayout, &mut tx);
    assert_eq!((s.settings.change_layout, s.changes["sp1"].split), (ChangeLayout::Unified, false));
    let palette = crate::commands::palette_entries();
    assert!(palette.iter().any(|(_, a)| a == "change.option:layout"));
    assert!(keys::listing().iter().any(|(k, _)| k == "space v"));
    // What the file says is what the next window reads, and a hand edit is taken by the views.
    s.change_act(Act::ToggleLayout, &mut tx);
    let back = crate::settings::Settings::load(&crate::settings::file("settings.json")).unwrap();
    assert_eq!(back.change_layout, ChangeLayout::Split);
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(crate::settings::file("settings.json"), r#"{"change_layout": "unified"}"#).unwrap();
    s.reload_settings();
    assert!(!s.changes["sp1"].split);
}

#[test]
fn a_sideways_scroll_moves_both_halves_by_one_offset_and_stops_at_the_widest_line() {
    let mut s = super::tests::scene("split-scroll", "change-split");
    let mut tx = Tx::default();
    s.changes.get_mut("sp1").unwrap().scroll_box.set([1000.0, 600.0]);
    s.change_act(Act::ScrollRight, &mut tx);
    let first = s.changes["sp1"].xscroll;
    assert_eq!(first, 8.0 * view::ADV, "eight columns");
    s.change_act(Act::ScrollRight, &mut tx);
    assert_eq!(s.changes["sp1"].xscroll, 2.0 * first);
    for _ in 0..40 {
        s.change_act(Act::ScrollRight, &mut tx);
    }
    let reach = layout::split_reach(view::ADV, s.changes["sp1"].gutter_digits(), layout::BAR, s.changes["sp1"].content_columns(), 1000.0);
    assert_eq!(s.changes["sp1"].xscroll, reach, "no further than the widest line");
    for _ in 0..80 {
        s.change_act(Act::ScrollLeft, &mut tx);
    }
    assert_eq!(s.changes["sp1"].xscroll, 0.0);
    // Wrapped, nothing is wider than the view: the keys do nothing.
    s.changes.get_mut("sp1").unwrap().wrap = true;
    s.change_act(Act::ScrollRight, &mut tx);
    assert_eq!(s.changes["sp1"].xscroll, 0.0);
}

#[test]
fn a_wrapped_pair_is_as_tall_as_its_taller_half_each_wrapped_in_its_own_column() {
    let mut v = split_view("split-wrap");
    v.wrap = true;
    v.scroll_box.set([1000.0, 600.0]);
    let cols = (layout::split_text_w(view::ADV, v.gutter_digits(), layout::BAR, 1000.0) / view::ADV).floor() as usize;
    let long = row_of(&v, 1, 9);
    let pair: Pair = v.pair_at(0, 1, 9);
    let (old, new) = (text(&v, 1, pair.old.unwrap()), text(&v, 1, pair.new.unwrap()));
    let want = rows::wrapped_lines(old, cols).max(rows::wrapped_lines(new, cols));
    assert!(want >= 3, "{want} lines of {cols} columns");
    assert_eq!(v.row_height(long), want as f32 * view::LINE_H);
    assert_eq!(v.row_height(row_of(&v, 1, 0)), view::LINE_H, "a short line is one");
}

#[test]
fn a_jump_and_a_saved_cursor_find_the_row_of_a_line_that_is_on_the_old_half() {
    let mut v = split_view("split-jump");
    let mut tx = Tx::default();
    let (old, new) = (ix(&v, 0, FOR_OLD), ix(&v, 0, FOR_NEW));
    // goto a removed line: its pair's row.
    assert!(v.goto(0, 0, Some(old), &mut tx));
    assert_eq!(v.rows[v.cursor], Row::Line { f: PAIR_F, h: 0, i: new });
    // The cursor is remembered by what it is on and found again, in either layout.
    let anchor = v.anchor().unwrap();
    let mut u = fresh("split-jump-u");
    assert_eq!(u.locate(&anchor).map(|r| u.rows[r]), Some(Row::Line { f: PAIR_F, h: 0, i: new }));
    u.cursor = row_of(&u, 0, old);
    let removed = u.anchor().unwrap();
    assert_eq!(v.locate(&removed).map(|r| v.rows[r]), Some(Row::Line { f: PAIR_F, h: 0, i: new }));
}
