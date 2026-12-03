//! The Walkthrough's richer steps in the app's model over `fixture::walkthrough_rich`: its fourth step has two excerpts (the tilde arm of `read_line` in
//! `parse.rs`, lines 3 to 4 of its second hunk, and the two pushes of `label` in `fold.rs`, lines 3 to 5 of its only hunk), a note on the first and two on the
//! second, a look of kind `contract`, an `also` file and two questions. What the player draws of it is read back from `--tree` in `app/tests/change.rs`.

use super::fixture::{self, Seed};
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
fn the_export_of_a_walkthrough_with_two_excerpts_is_the_golden_text() {
    let mut s = super::tests::scene("rich-export", "change-summary-rich");
    let mut tx = Tx::default();
    let dir = s.changes["sp1"].notes.dir().expect("a session folder").to_path_buf();
    s.change_export(&mut tx);
    assert_eq!(std::fs::read_to_string(dir.join("notes.md")).unwrap(), include_str!("../../tests/fixtures/notes-export-rich.md"));
}
