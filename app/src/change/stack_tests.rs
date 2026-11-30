//! The Walkthrough's richer steps in the app's model over `fixture::walkthrough_rich`: its fourth step has two excerpts (the tilde arm of `read_line` in
//! `parse.rs`, lines 3 to 4 of its second hunk, and the two pushes of `label` in `fold.rs`, lines 3 to 5 of its only hunk), a note on the first and two on the
//! second, a look of kind `contract`, an `also` file and two questions. What the player draws of it is read back from `--tree` in `app/tests/change.rs`.

use super::fixture::{self, Seed};
use super::rows::Row;
use super::steps::{self, Check};
use super::tests::home;
use super::*;

fn rich(name: &str) -> ChangeView {
    ChangeView::ready(1, fixture::loaded(&home(name).join("explain"), Seed { rich: true, ..Default::default() }), None)
}

/// The id of hunk `h` of `path` in the fixture's diff.
fn hunk_id(path: &str, h: usize) -> String {
    fixture::index().files.iter().find(|f| f.path == path).expect("a file of the fixture").hunks[h].id.clone()
}

#[test]
fn the_owner_of_a_line_considers_every_excerpt_of_every_step() {
    let w = fixture::walkthrough_rich();
    let (parse_second, fold) = (hunk_id(fixture::PARSE, 1), hunk_id(fixture::FOLD, 0));
    // Step 3 (the third) is on `fold.rs`'s hunk at lines 0 to 2 and step 4's second excerpt at 3 to 5: the line decides between them.
    assert_eq!(steps::owner(&w.steps, &fold, Some(1)), Some(2));
    assert_eq!(steps::owner(&w.steps, &fold, Some(4)), Some(3), "a line only the second excerpt of the fourth step holds");
    assert_eq!(steps::owner(&w.steps, &fold, None), Some(2), "a hunk's header: the first step on it");
    assert_eq!(steps::owner(&w.steps, &fold, Some(8)), Some(2), "a line no step holds: the first step on its hunk");
    // The first excerpt of the fourth step is the only thing on the second hunk of `parse.rs`.
    assert_eq!(steps::owner(&w.steps, &parse_second, Some(3)), Some(3));
    assert_eq!(steps::owner(&w.steps, &parse_second, None), Some(3));
    assert!(steps::holds(&w.steps[3], &fold, 5) && !steps::holds(&w.steps[3], &fold, 6) && !steps::holds(&w.steps[3], &parse_second, 5));
}

#[test]
fn the_step_under_the_cursor_is_found_through_the_second_excerpt_too() {
    let mut v = rich("rich-owner");
    let at = |v: &ChangeView, row: Row| v.rows.iter().position(|r| *r == row).unwrap_or_else(|| panic!("no row {row:?}"));
    v.cursor = at(&v, Row::Line { f: 1, h: 0, i: 4 });
    assert_eq!(v.step_at_cursor(), Some(3), "fold.rs line 4 is in the fourth step's second excerpt");
    v.cursor = at(&v, Row::Line { f: 1, h: 0, i: 1 });
    assert_eq!(v.step_at_cursor(), Some(2));
    v.cursor = at(&v, Row::Line { f: 0, h: 1, i: 4 });
    assert_eq!(v.step_at_cursor(), Some(3), "parse.rs line 4 of the second hunk: the first excerpt");
    // The step the player is on wins when its excerpt holds the line.
    v.walk.step = 3;
    v.cursor = at(&v, Row::Line { f: 1, h: 0, i: 3 });
    assert_eq!(v.step_at_cursor(), Some(3));
}

#[test]
fn a_step_is_checked_when_both_excerpts_are_read_and_not_before_and_counts_the_lines_of_both() {
    let v = rich("rich-check");
    assert_eq!(v.check_of(3), Check::Open);
    assert_eq!(v.unread_of(3), Some(5), "two changed lines in the first excerpt and three in the second");
    let index = v.index.clone().unwrap();
    let parse = index.files.iter().find(|f| f.path == fixture::PARSE).unwrap();
    let fold = index.files.iter().find(|f| f.path == fixture::FOLD).unwrap();
    // The first excerpt read alone: the step is still open.
    assert!(v.cover.mark_walkthrough(&index, parse, &parse.hunks[1], &[3, 4], 1.0));
    assert_eq!((v.check_of(3), v.unread_of(3)), (Check::Open, Some(3)));
    // The second excerpt too: checked, nothing left.
    assert!(v.cover.mark_walkthrough(&index, fold, &fold.hunks[0], &[3, 4, 5], 2.0));
    assert_eq!((v.check_of(3), v.unread_of(3)), (Check::Done, Some(0)));
    // The third step shares fold.rs's hunk and reads only context: it is not made read by this.
    assert_eq!(v.check_of(2), Check::Context);
}

#[test]
fn a_manual_arrival_counts_the_lines_of_every_excerpt_of_the_step_as_seen() {
    let mut v = rich("rich-mark");
    assert!(v.mark_step(3, 1.0));
    assert_eq!(v.check_of(3), Check::Done);
    assert_eq!(v.cover.summary().total.lines_seen, 5);
    assert!(!v.mark_step(3, 1.5), "the same lines again change nothing");
    assert!(v.looks().iter().find(|l| l.step == 3).is_some_and(|l| l.done), "a manual arrival that has stayed finishes a look step with two excerpts");
}

#[test]
fn the_first_excerpt_is_the_place_of_a_step_and_open_in_review_goes_to_it() {
    let mut v = rich("rich-open");
    assert_eq!(v.step_place(3), Some((0, 1)), "the second hunk of parse.rs");
    let second = v.steps()[3].excerpt_at(1).unwrap();
    assert_eq!(v.excerpt_place(&second), Some((1, 0)), "fold.rs's hunk");
    let mut tx = Tx::default();
    v.walk.step = 3;
    v.open_in_review(2.0, &mut tx).expect("the first excerpt is in the diff");
    assert_eq!(v.mode, Mode::Review);
    assert_eq!(v.row(v.cursor), Some(Row::Line { f: 0, h: 1, i: 3 }), "the first line of the first excerpt");
    let e = v.emphasis.expect("the wash");
    assert_eq!((e.f, e.h, e.from, e.to), (0, 1, 3, 4));
}

#[test]
fn the_rows_of_a_step_count_the_headers_captions_lines_and_notes_of_its_excerpts() {
    let v = rich("rich-rows");
    // The first step: two lines and nothing else, as before.
    assert_eq!(v.step_rows(0), 2);
    // The fourth: excerpt 1: caption 1, lines 2, one note (a title and one line of words) 2; excerpt 2: header 3 (the head is 40 and its rule), caption 1, lines 3, two notes 4.
    assert_eq!(v.step_rows(3), 5 + 11);
    assert_eq!(v.step_rows(9), 0, "no such step");
}

#[test]
fn the_panel_of_a_step_is_as_tall_as_its_rows_need_and_the_spare_goes_to_the_stage_not_to_an_empty_panel() {
    use super::diagram::Need;
    use super::sizing::{Ask, CODE_MIN, HEAD_H, STAGE_SPARE_MAX, sizes};
    let v = rich("rich-panel");
    let ask = |rows: usize, share| Ask { column: 847.0, caption_lines: 2, need: Need { full: 160.0 }, rows, share };
    // The first step is two lines: its panel is the head and two rows (81, so the panel's least, 96), and no empty region under them is taller than 96.
    let two = sizes(ask(v.step_rows(0), None));
    assert_eq!(two.code, CODE_MIN);
    assert!(two.code - HEAD_H - 2.0 * super::view::LINE_H <= 96.0);
    assert_eq!(two.stage, (847.0f32 * STAGE_SPARE_MAX).floor(), "the stage took the spare, to its cap");
    // The fourth is sixteen rows: the panel is exactly its head and those rows, the stage has what that leaves, up to its cap.
    let four = sizes(ask(v.step_rows(3), None));
    assert_eq!(four.code, HEAD_H + 16.0 * super::view::LINE_H);
    assert!(four.stage > 160.0 && four.stage <= two.stage);
    // A dragged share is the person's, whatever the rows are.
    let dragged = sizes(ask(v.step_rows(0), Some(0.5)));
    assert!(dragged.manual && dragged.code == (0.5f32 * 847.0).round() && dragged.lead == 0.0 && dragged.trail == 0.0);
}

#[test]
fn a_look_states_its_kind_only_when_the_walkthrough_does() {
    let v = rich("rich-kind");
    assert_eq!(v.look_kind_of(3), Some(rundr_explain::model::LookKind::Contract));
    assert_eq!(v.look_kind_of(1), None, "a look with no kind reads as a risk and the player says only Look closely");
    assert!(v.look_of(1).is_some());
    assert_eq!(v.looks().iter().find(|l| l.step == 3).map(|l| (l.places.len(), l.notes.len())), Some((2, 3)));
}

#[test]
fn the_export_of_a_walkthrough_with_two_excerpts_is_the_golden_text() {
    let mut s = super::tests::scene("rich-export", "change-summary-rich");
    let mut tx = Tx::default();
    let dir = s.changes["sp1"].notes.dir().expect("a session folder").to_path_buf();
    s.change_export(&mut tx);
    assert_eq!(std::fs::read_to_string(dir.join("notes.md")).unwrap(), include_str!("../../tests/golden/notes-export-rich.md"));
}
