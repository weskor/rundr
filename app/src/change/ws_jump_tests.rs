//! Where a jump puts the cursor while "hide whitespace changes" is on: a step's first line, a note's line, a search match and `w` over `fixture_ws`'s
//! walkthrough (step 1 starts on the removed half of a whitespace-only pair, step 2 on an added half, step 3 in a hunk that is one bar, step 4 in
//! a file that is one). The rule: a jump to a line goes to the row that stands for it, a removed half being its added partner's row, and opens
//! the bar of a whitespace-only hunk first (the person asked to see that code); a jump to a hunk lands on its header or its bar; search looks at
//! the words of the rows that are drawn, so it never looks inside a bar, a collapsed file or a hunk that is folded (it finds the bar by its own
//! words, as it finds the bar of unmodified lines by "unmodified"). Nothing jumps to a row that is not there.

use super::fixture_ws::{self, Reading, RENDER};
use super::note::Target;
use super::rows::Row;
use super::tests::home;
use super::walk::Arrival;
use super::*;

const RENDER_F: usize = 0;
const LAYOUT_F: usize = 1;

/// The fixture with its walkthrough, whitespace changes hidden.
fn hidden(name: &str) -> ChangeView {
    let root = home(name).join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut v = ChangeView::ready(1, fixture_ws::loaded(&root, Reading::Steps), None);
    assert_eq!(v.steps().len(), 4, "the session's walkthrough is there");
    v.set_hide_whitespace(true);
    v
}

fn at(v: &ChangeView, row: Row) -> usize {
    v.rows.iter().position(|r| *r == row).unwrap_or_else(|| panic!("no row {row:?}"))
}

fn line(f: u32, h: u32, i: u32) -> Row {
    Row::Line { f, h, i }
}

/// The cursor is on a row that exists, and it is `row`.
fn cursor_on(v: &ChangeView, row: Row) {
    assert!(v.cursor < v.rows.len(), "the cursor {} is inside the {} rows", v.cursor, v.rows.len());
    assert_eq!(v.rows[v.cursor], row);
}

#[test]
fn a_removed_whitespace_half_is_its_added_partner_s_row_and_a_folded_hunk_has_no_row_for_its_lines() {
    let mut v = hidden("wsj-rows");
    // The reindented block: lines 2..=5 are removed, 6..=9 are their added twins, which are the rows.
    for (removed, added) in [(2u32, 6u32), (3, 7), (4, 8), (5, 9)] {
        assert!(!v.rows.contains(&line(0, 0, removed)), "line {removed} is drawn with its partner");
        assert_eq!(v.line_row(0, 0, removed), Some(at(&v, line(0, 0, added))), "line {removed} is the row of line {added}");
        assert_eq!(v.line_row(0, 0, added), Some(at(&v, line(0, 0, added))));
        assert_eq!(v.quiet_partner(0, 0, removed as usize), Some(added));
        assert_eq!(v.row_lines(0, 0, added), [added, removed], "the row stands for both");
    }
    // A real change has its own row and stands for itself.
    assert_eq!(v.line_row(0, 0, 11), Some(at(&v, line(0, 0, 11))));
    assert_eq!(v.row_lines(0, 0, 11), [11]);
    // The second hunk is one bar: none of its lines is a row, so the row lookup says so (the jump opens the bar first).
    assert!(v.rows.contains(&Row::Ws { f: 0, h: 1 }));
    assert_eq!(v.line_row(0, 1, 4), None);
    assert_eq!(v.line_row(0, 1, 2), None);
    // Shown, every line is its own row.
    v.set_hide_whitespace(false);
    assert_eq!(v.line_row(0, 0, 2), Some(at(&v, line(0, 0, 2))));
    assert_eq!(v.quiet_partner(0, 0, 2), None);
    assert_eq!(v.row_lines(0, 0, 2), [2]);
}

#[test]
fn a_step_that_starts_on_a_removed_whitespace_half_puts_the_cursor_on_the_row_that_is_drawn_for_it() {
    let mut v = hidden("wsj-removed");
    let mut tx = Tx::default();
    assert!(v.show_step(0, &mut tx));
    cursor_on(&v, line(0, 0, 6));
    assert_eq!(v.rail.cursor, 0);
    // Nothing was opened or folded by it: the bars of the whitespace-only hunks are still bars.
    assert!(v.rows.contains(&Row::Ws { f: 0, h: 1 }) && v.rows.contains(&Row::Ws { f: 1, h: 0 }));
}

#[test]
fn a_step_that_starts_on_an_added_whitespace_half_puts_the_cursor_on_that_row() {
    let mut v = hidden("wsj-added");
    assert!(v.show_step(1, &mut Tx::default()));
    cursor_on(&v, line(0, 0, 6));
}

#[test]
fn a_step_in_a_hunk_folded_to_one_bar_opens_the_bar_and_the_cursor_is_on_the_line_it_names() {
    let mut v = hidden("wsj-bar");
    let before = v.rows.len();
    assert!(v.rows.contains(&Row::Ws { f: 0, h: 1 }));
    assert!(v.show_step(2, &mut Tx::default()));
    // The bar became the hunk's header and its lines; the step's first line (the removed `.max()  `) is drawn with its twin, line 4.
    assert!(!v.rows.contains(&Row::Ws { f: 0, h: 1 }) && v.rows.contains(&Row::Hunk { f: 0, h: 1 }));
    cursor_on(&v, line(0, 1, 4));
    assert!(v.rows.len() > before, "the lines of the hunk are rows now");
    // The whole excerpt is on screen: its four lines are the two rows that stand for them.
    assert_eq!(v.row_lines(0, 1, 4), [4, 2]);
    assert!(v.rows.contains(&line(0, 1, 5)));
    // The other whitespace-only hunk is still a bar.
    assert!(v.rows.contains(&Row::Ws { f: 1, h: 0 }));
}

#[test]
fn a_step_in_a_file_that_is_one_whitespace_only_hunk_opens_its_bar_too() {
    let mut v = hidden("wsj-file");
    assert!(v.show_step(3, &mut Tx::default()));
    assert!(!v.rows.contains(&Row::Ws { f: 1, h: 0 }));
    cursor_on(&v, line(1, 0, 4));
}

#[test]
fn a_step_in_a_collapsed_file_unfolds_it_and_a_step_whose_hunk_is_gone_changes_nothing() {
    let mut v = hidden("wsj-collapsed");
    v.diff.set_collapsed(LAYOUT_F, true);
    v.rebuild_rows();
    assert!(!v.rows.contains(&Row::Ws { f: 1, h: 0 }), "a collapsed file has only its header");
    assert!(v.show_step(3, &mut Tx::default()));
    assert!(!v.diff.collapsed(LAYOUT_F));
    cursor_on(&v, line(1, 0, 4));
    // A step that names nothing in this diff.
    let mut w = fixture_ws::walkthrough();
    w.steps[0].hunk_id = "000000000000".to_owned();
    v.install_walkthrough(Some(w));
    let (cursor, rows) = (v.cursor, v.rows.clone());
    assert!(!v.show_step(0, &mut Tx::default()));
    assert_eq!((v.cursor, &v.rows), (cursor, &rows));
}

#[test]
fn open_in_review_goes_to_the_same_row_opens_the_bar_and_washes_the_rows_that_stand_for_the_excerpt() {
    // Step 1: the removed halves 2..=5. The rows that are drawn for them are their twins, 6..=9, and those are washed.
    let mut v = hidden("wsj-emphasis-removed");
    let mut tx = Tx::default();
    v.open_in_review(1.0, &mut tx).unwrap();
    assert_eq!(v.mode, Mode::Review);
    cursor_on(&v, line(0, 0, 6));
    for i in 6..=9 {
        assert!(v.emphasised_row(0, 0, i), "row {i} stands for a line of the excerpt");
    }
    for i in [0, 1, 10, 11, 12, 13, 14, 15] {
        assert!(!v.emphasised_row(0, 0, i), "row {i} is not in the excerpt");
    }
    // The line itself is not what is washed for a removed half (it has no row); nothing else of the hunk is.
    assert!(v.emphasised(0, 0, 2) && !v.emphasised(0, 0, 6));
    assert!(!v.emphasised_row(0, 1, 4), "another hunk is untouched");

    // Step 2: 6..=13, the twins and the real changes after them.
    let mut v = hidden("wsj-emphasis-added");
    v.walk.goto(1, Arrival::Manual, 0.0);
    v.open_in_review(1.0, &mut tx).unwrap();
    cursor_on(&v, line(0, 0, 6));
    for i in 6..=13 {
        assert!(v.emphasised_row(0, 0, i), "row {i}");
    }
    assert!(!v.emphasised_row(0, 0, 14) && !v.emphasised_row(0, 0, 1) && !v.emphasised_row(0, 0, 0));

    // Step 3: the whole hunk was a bar. It is open, the cursor is on the first row for the excerpt and both rows are washed.
    let mut v = hidden("wsj-emphasis-bar");
    v.walk.goto(2, Arrival::Manual, 0.0);
    v.open_in_review(1.0, &mut tx).unwrap();
    assert_eq!(v.mode, Mode::Review);
    assert!(!v.rows.contains(&Row::Ws { f: 0, h: 1 }));
    cursor_on(&v, line(0, 1, 4));
    assert!(v.emphasised_row(0, 1, 4) && v.emphasised_row(0, 1, 5), "the rows of 4 and 5 stand for 2 and 3 as well");
    assert!(!v.emphasised_row(0, 1, 0) && !v.emphasised_row(0, 1, 6));
}

#[test]
fn the_rail_and_enter_on_it_go_where_open_in_review_goes() {
    let mut v = hidden("wsj-rail");
    let mut tx = Tx::default();
    for (n, row) in [(0, line(0, 0, 6)), (1, line(0, 0, 6)), (2, line(0, 1, 4)), (3, line(1, 0, 4))] {
        assert!(v.show_step(n, &mut tx), "step {n}");
        cursor_on(&v, row);
        assert!(!v.rail.focus && v.rail.cursor == n);
    }
}

#[test]
fn the_tree_s_jump_to_a_file_of_whitespace_changes_lands_on_its_header_whether_or_not_it_was_folded() {
    let mut v = hidden("wsj-tree");
    let mut tx = Tx::default();
    assert!(v.goto_file(LAYOUT_F, &mut tx));
    cursor_on(&v, Row::File(LAYOUT_F as u32));
    assert!(v.rows.contains(&Row::Ws { f: 1, h: 0 }), "the bar under it is still a bar: a jump to a file is not a jump to a line");
    v.diff.set_collapsed(LAYOUT_F, true);
    v.rebuild_rows();
    assert!(v.goto_file(LAYOUT_F, &mut tx));
    assert!(!v.diff.collapsed(LAYOUT_F));
    cursor_on(&v, Row::File(LAYOUT_F as u32));
    assert!(v.goto_file(RENDER_F, &mut tx));
    cursor_on(&v, Row::File(RENDER_F as u32));
}

#[test]
fn a_jump_to_a_hunk_lands_on_its_header_or_on_its_bar_and_a_jump_to_a_line_of_a_bar_opens_it() {
    let mut v = hidden("wsj-goto");
    let mut tx = Tx::default();
    // The summary's jump names a hunk: its bar (the hunk's row while it is folded) is where the cursor goes, and nothing opens.
    assert!(v.goto(0, 1, None, &mut tx));
    cursor_on(&v, Row::Ws { f: 0, h: 1 });
    assert!(v.goto(0, 0, None, &mut tx));
    cursor_on(&v, Row::Hunk { f: 0, h: 0 });
    // A line of the folded hunk: the bar opens, the cursor is on the line's row. A removed half is its twin's row.
    assert!(v.goto(0, 1, Some(3), &mut tx));
    assert!(!v.rows.contains(&Row::Ws { f: 0, h: 1 }));
    cursor_on(&v, line(0, 1, 5));
    // A line that is nowhere, or a hunk that is not there: false, and the cursor stays.
    let cursor = v.cursor;
    assert!(!v.goto(0, 9, Some(0), &mut tx) && !v.goto(9, 0, None, &mut tx));
    assert_eq!(v.cursor, cursor);
    // A line past the hunk's end falls back to the hunk's header.
    assert!(v.goto(0, 1, Some(99), &mut tx));
    cursor_on(&v, Row::Hunk { f: 0, h: 1 });
}

/// A note on `start` of hunk `h` of file `f`, written while the whitespace changes are shown (so the line may be a removed half).
fn noted(name: &str, f: u32, h: u32, start: u32) -> ChangeView {
    let root = home(name).join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut v = ChangeView::ready(1, fixture_ws::loaded(&root, Reading::Steps), None);
    v.compose_open(Target::Lines { f, h, start, end: start }, None);
    assert!(v.compose_save("Why here?", 1.0).is_some());
    assert_eq!(v.notes.count(), 1);
    v.set_hide_whitespace(true);
    v
}

#[test]
fn a_jump_to_a_note_on_a_removed_whitespace_half_lands_on_its_twin_and_on_a_line_of_a_hunk_that_stays_open() {
    // A note on line 3 of the reindented block, a removed half: drawn with line 7.
    let mut v = noted("wsj-note-removed", 0, 0, 3);
    let target = v.note_target_of(0).unwrap();
    let Target::Lines { start, .. } = target else { panic!("a note on a line") };
    let (f, h) = target.hunk();
    assert!(v.goto(f as usize, h as usize, Some(start), &mut Tx::default()));
    cursor_on(&v, line(0, 0, 7));

    // A note on a line of the whitespace-only hunk keeps that hunk open (the person's own is never folded): the jump lands on the line's row.
    let mut v = noted("wsj-note-open", 0, 1, 3);
    assert!(v.rows.contains(&Row::Hunk { f: 0, h: 1 }) && !v.rows.contains(&Row::Ws { f: 0, h: 1 }), "a hunk with a note is not folded");
    assert!(v.goto(0, 1, Some(3), &mut Tx::default()));
    cursor_on(&v, line(0, 1, 5));
    // And a note on its header (a hunk note) lands on the header.
    v.compose_open(Target::Hunk { f: 1, h: 0 }, None);
    assert!(v.compose_save("The whole file.", 2.0).is_some());
    assert!(v.rows.contains(&Row::Hunk { f: 1, h: 0 }));
    assert!(v.goto(1, 0, None, &mut Tx::default()));
    cursor_on(&v, Row::Hunk { f: 1, h: 0 });
}

#[test]
fn w_finds_the_step_of_a_bar_of_a_pair_and_of_a_row_whose_removed_half_is_the_step_s() {
    let mut v = hidden("wsj-w");
    // On the bar of the whitespace-only hunk: the step on that hunk.
    v.cursor = at(&v, Row::Ws { f: 0, h: 1 });
    assert_eq!(v.step_at_cursor(), Some(2));
    v.cursor = at(&v, Row::Ws { f: 1, h: 0 });
    assert_eq!(v.step_at_cursor(), Some(3));
    // On the row drawn for a line the step holds: the second step holds the removed line 3 only, and the row drawn for it is line 7's. The
    // first step on the hunk holds the real changes far below: it is not the owner of that row.
    let mut w = fixture_ws::walkthrough();
    let (mut far, removed) = (w.steps[1].clone(), w.steps[0].clone());
    (far.line_start, far.line_end) = (11, 13);
    w.steps = vec![far, removed];
    v.install_walkthrough(Some(w));
    assert_eq!((v.steps()[0].line_start, v.steps()[1].line_start), (11, 2));
    v.cursor = at(&v, line(0, 0, 7));
    assert_eq!(v.step_at_cursor(), Some(1), "line 7 is drawn for line 3, which the second step holds");
}

#[test]
fn search_looks_at_the_words_of_the_rows_that_are_drawn_never_inside_a_bar_a_folded_hunk_or_a_collapsed_file() {
    let mut v = hidden("wsj-search");
    let mut tx = Tx::default();
    // `unwrap_or` is only in the whitespace-only hunk's lines, and that hunk is one bar: there is nothing to find.
    v.search.query = "unwrap_or".to_owned();
    let said = v.search_step(true, &mut tx);
    assert!(said.is_some_and(|m| m.contains("No match")), "the folded hunk's lines are not searched");
    assert_eq!(v.cursor, 0);
    // The bar is found by its own words, as the bar of unmodified lines is by "unmodified".
    v.search.query = "whitespace only".to_owned();
    assert_eq!(v.search_step(true, &mut tx), None);
    assert!(matches!(v.rows[v.cursor], Row::Ws { .. }), "the cursor is on a bar: {:?}", v.rows[v.cursor]);
    v.search.query = "unmodified".to_owned();
    assert_eq!(v.search_step(true, &mut tx), None);
    assert!(matches!(v.rows[v.cursor], Row::Bar { .. }));
    // Opened, the hunk's lines are rows and are found.
    v.cursor = at(&v, Row::Ws { f: 0, h: 1 });
    v.open_at_cursor(&mut tx).unwrap();
    v.search.query = "unwrap_or".to_owned();
    v.search.at = None;
    assert_eq!(v.search_step(true, &mut tx), None);
    cursor_on(&v, line(0, 1, 5));
    // A collapsed file is searched by its path only, the same way.
    v.diff.set_collapsed(RENDER_F, true);
    v.rebuild_rows();
    v.cursor = 0;
    v.search.at = None;
    assert!(v.search_step(true, &mut tx).is_some_and(|m| m.contains("No match")), "the lines of a collapsed file are not searched");
    v.search.query = RENDER.to_owned();
    assert_eq!(v.search_step(true, &mut tx), None);
    cursor_on(&v, Row::File(RENDER_F as u32));
}

#[test]
fn in_the_split_layout_a_step_goes_to_the_row_that_holds_its_line_and_each_half_is_washed_by_its_own_line() {
    let mut v = hidden("wsj-split");
    assert!(v.fit_layout(crate::settings::ChangeLayout::Split, 2000.0));
    let mut tx = Tx::default();
    // The pair of removed line 2 and added line 6 is one row, named by the added line.
    assert!(v.show_step(0, &mut tx));
    cursor_on(&v, line(0, 0, 6));
    assert_eq!(v.row_lines(0, 0, 6), [6, 2]);
    v.open_in_review(1.0, &mut tx).unwrap();
    assert!(v.emphasised(0, 0, 2) && !v.emphasised(0, 0, 6), "the old half is in the excerpt, the new half is not: the halves are washed apart");
    // The bar opens the same way.
    assert!(v.rows.contains(&Row::Ws { f: 0, h: 1 }));
    assert!(v.show_step(2, &mut tx));
    assert!(!v.rows.contains(&Row::Ws { f: 0, h: 1 }));
    cursor_on(&v, line(0, 1, 4));
}
