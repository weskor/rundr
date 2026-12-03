//! Where a jump puts the cursor while "hide whitespace changes" is on: a step's first line, a note's line, a search match and `w` over `fixture_ws`'s
//! walkthrough (step 1 starts on the removed half of a whitespace-only pair, step 2 on an added half, step 3 in a hunk that is one bar, step 4 in
//! a file that is one). The rule: a jump to a line goes to the row that stands for it, a removed half being its added partner's row, and opens
//! the bar of a whitespace-only hunk first (the person asked to see that code); a jump to a hunk lands on its header or its bar; search looks at
//! the words of the rows that are drawn, so it never looks inside a bar, a collapsed file or a hunk that is folded (it finds the bar by its own
//! words, as it finds the bar of unmodified lines by "unmodified"). Nothing jumps to a row that is not there.

use rundr_change::fixture_ws::{self, Reading};
use rundr_change::rows::Row;
use crate::change::tests::home;
use crate::change::*;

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
    v.body.rows.iter().position(|r| *r == row).unwrap_or_else(|| panic!("no row {row:?}"))
}

fn line(f: u32, h: u32, i: u32) -> Row {
    Row::Line { f, h, i }
}

#[test]
fn a_removed_whitespace_half_is_its_added_partner_s_row_and_a_folded_hunk_has_no_row_for_its_lines() {
    let mut v = hidden("wsj-rows");
    // The reindented block: lines 2..=5 are removed, 6..=9 are their added twins, which are the rows.
    for (removed, added) in [(2u32, 6u32), (3, 7), (4, 8), (5, 9)] {
        assert!(!v.body.rows.contains(&line(0, 0, removed)), "line {removed} is drawn with its partner");
        assert_eq!(v.line_row(0, 0, removed), Some(at(&v, line(0, 0, added))), "line {removed} is the row of line {added}");
        assert_eq!(v.line_row(0, 0, added), Some(at(&v, line(0, 0, added))));
        assert_eq!(v.quiet_partner(0, 0, removed as usize), Some(added));
        assert_eq!(v.row_lines(0, 0, added), [added, removed], "the row stands for both");
    }
    // A real change has its own row and stands for itself.
    assert_eq!(v.line_row(0, 0, 11), Some(at(&v, line(0, 0, 11))));
    assert_eq!(v.row_lines(0, 0, 11), [11]);
    // The second hunk is one bar: none of its lines is a row, so the row lookup says so (the jump opens the bar first).
    assert!(v.body.rows.contains(&Row::Ws { f: 0, h: 1 }));
    assert_eq!(v.line_row(0, 1, 4), None);
    assert_eq!(v.line_row(0, 1, 2), None);
    // Shown, every line is its own row.
    v.set_hide_whitespace(false);
    assert_eq!(v.line_row(0, 0, 2), Some(at(&v, line(0, 0, 2))));
    assert_eq!(v.quiet_partner(0, 0, 2), None);
    assert_eq!(v.row_lines(0, 0, 2), [2]);
}

