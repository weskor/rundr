//! The steps that ask for a close look and the rest of a walkthrough, over `fixture::walkthrough_look`: three steps (the second and the third ask for a
//! close look), and two groups of the rest (a lockfile with a deleted file, which have nothing to read, and the renamed `fold.rs`, which has).

use rundr_change::fixture::{self, Seed};
use rundr_feature_walkthrough::playback::WalkAct;
use rundr_change::rest::RailItem;
use rundr_change::rows::Row;
use crate::change::tests::{home, scene};
use rundr_change::tree::Mark;
use rundr_change::walk::Arrival;
use crate::change::*;
use rundr_feature_review::traits::*;
use rundr_feature_walkthrough::traits::*;
use crate::state::Rundr;
use rune::Tx;
use rundr_change::Mode;
use rundr_change::steps;
use rundr_explain::coverage::Tick;

fn looked(name: &str) -> ChangeView {
    ChangeView::ready(1, fixture::loaded(&home(name).join("explain"), Seed { look: true, ..Default::default() }), None)
}

fn at(v: &ChangeView, row: Row) -> usize {
    v.body.rows.iter().position(|r| *r == row).unwrap_or_else(|| panic!("no row {row:?}"))
}

fn files(s: &Rundr) -> &ChangeView {
    &s.changes["sp1"]
}

#[test]
fn a_file_of_the_rest_has_the_marks_the_file_tree_gives_it_and_a_group_is_checked_when_all_its_countable_files_are_ticked() {
    let mut v = looked("rest-marks");
    let lock = v.rest_marks(fixture::LOCK).unwrap();
    assert_eq!((lock.mark, lock.dimmed, lock.counts, lock.tick), (Mark::Modified, true, false, None), "a lock file is outside the totals");
    let gone = v.rest_marks(fixture::LEGACY).unwrap();
    assert_eq!((gone.mark, gone.removed, gone.dimmed), (Mark::Deleted, 3, true));
    let moved = v.rest_marks(fixture::FOLD).unwrap();
    assert_eq!((moved.mark, moved.added, moved.removed, moved.counts, moved.dimmed), (Mark::Renamed, 2, 1, true, false));
    assert!(v.rest_marks("src/nowhere.rs").is_none(), "a file the diff does not have has none");
    // The first group has nothing that counts, so it has no check at all; the second has one file, not viewed yet.
    assert_eq!((v.group_figures(0), v.group_figures(1)), (None, Some((0, 1))));
    // Ticking the file (its header's box, or `M` on it) checks the group.
    let f = v.body.diff.file_index(fixture::FOLD).unwrap();
    v.nav.cursor = at(&v, Row::File(f as u32));
    v.mark(1.0, &mut Tx::default()).unwrap();
    assert_eq!(v.rest_marks(fixture::FOLD).unwrap().tick, Some(Tick::Viewed));
    assert_eq!((v.group_figures(0), v.group_figures(1)), (None, Some((1, 1))));
    assert_eq!(v.group_figures(7), None);
}

#[test]
fn the_summary_lists_the_look_steps_not_done_first_with_whether_they_are_done() {
    let s = scene("rest-summary", "change-summary-look");
    let summary = files(&s).summary().unwrap();
    let looks: Vec<(usize, bool, &str)> = summary.looks.iter().map(|l| (l.step, l.done, l.place.as_str())).collect();
    assert_eq!(looks, [(2, false, "src/review/fold.rs:27-29"), (1, true, "src/review/parse.rs:13")], "the one still to do first; the second step is done: its hunk is marked");
    assert_eq!(summary.looks[0].reason, "The bar's words changed with no test over them: check the wording.");
    // Without marks there is nothing to list.
    let plain = scene("rest-summary-plain", "change-summary");
    assert!(files(&plain).summary().unwrap().looks.is_empty());
}

#[test]
fn a_look_step_is_not_done_by_scrolling_past_or_by_auto_play_and_is_by_a_manual_arrival_that_stays() {
    let mut s = scene("rest-read", "change-walk-look");
    let mut tx = Tx::default();
    let dwell = crate::change::seams::dwell_secs();
    // Auto-play: play on the first step is a manual arrival (the one the person asked for), and the step after it is reached by the player itself; its lines
    // are not seen however long it plays, so the second step (the first look step) is not done even though its hunk was reached by hand.
    s.changes.get_mut("sp1").unwrap().lesson.walk.step = 0;
    s.walk_act("sp1", WalkAct::Toggle, 10.0, &mut tx);
    for step in 0..400 {
        s.poll_change_at(10.0 + f64::from(step) * 0.5, &mut tx);
    }
    assert!(files(&s).lesson.walk.arrival == Arrival::Auto && files(&s).lesson.walk.step >= 1, "the player moved on by itself");
    assert!(files(&s).looks().iter().all(|l| !l.done), "auto-play finishes nothing: {:?}", files(&s).looks());
    // A manual arrival at the second step that stays for the dwell.
    let mut s = scene("rest-read-manual", "change-walk-look");
    s.walk_act("sp1", WalkAct::Previous, 1.0, &mut tx);
    s.walk_act("sp1", WalkAct::Next, 2.0, &mut tx);
    s.poll_change_at(2.0, &mut tx);
    assert!(!files(&s).looks()[0].done, "not yet");
    s.poll_change_at(2.0 + dwell, &mut tx);
    let looks = files(&s).looks();
    assert_eq!((looks[0].step, looks[0].done), (1, true), "a manual arrival that has stayed for the dwell finishes it");
    assert!(!looks[1].done, "the third step has no changed line to see: only marking its hunk finishes it");
    // Scrolling past in Review sees the lines (`via.review`) and does not finish it: not the rail's box, not the look entry.
    let mut v = looked("rest-read-review");
    let index = v.subject.index.clone().unwrap();
    let file = index.files.iter().find(|f| f.path == fixture::PARSE).unwrap();
    v.reading.cover.mark_seen(&index, file, &file.hunks[0], &[7, 8], 1.0);
    assert!(v.check_of(1) != steps::Check::Done && !v.looks()[0].done, "seen by scrolling past: the step is not done");
    // Marking the hunk does finish it.
    let (f, h) = (0u32, 0u32);
    v.nav.cursor = at(&v, Row::Line { f, h, i: 0 });
    crate::change::tests::mark_hunk(&mut v, 2.0).unwrap();
    assert!(v.looks()[0].done);
}

#[test]
fn the_export_lists_the_look_steps_first_and_is_the_golden_text() {
    let mut s = scene("rest-export", "change-summary-look");
    let mut tx = Tx::default();
    let dir = s.changes["sp1"].writing.notes.dir().expect("a session folder").to_path_buf();
    s.change_export(&mut tx);
    let written = std::fs::read_to_string(dir.join("notes.md")).unwrap();
    assert_eq!(written, include_str!("../../../tests/fixtures/notes-export-look.md"));
    // The plain scene's export is the plain golden: no section where there are no marks.
    let mut plain = scene("rest-export-plain", "change-summary");
    let plain_dir = plain.changes["sp1"].writing.notes.dir().expect("a session folder").to_path_buf();
    plain.change_export(&mut tx);
    assert_eq!(std::fs::read_to_string(plain_dir.join("notes.md")).unwrap(), include_str!("../../../tests/fixtures/notes-export.md"));
}

#[test]
fn a_rest_group_whose_files_the_diff_does_not_have_still_draws_and_a_press_on_such_a_file_says_so() {
    let mut s = scene("rest-gone", "change-rest");
    let mut tx = Tx::default();
    if let Some(w) = s.changes.get_mut("sp1").unwrap().lesson.walkthrough.as_mut() {
        w.rest[0].files.push("src/gone.rs".to_owned());
    }
    let v = files(&s);
    assert!(v.rest_marks("src/gone.rs").is_none());
    assert_eq!(v.rail_items().iter().filter(|i| matches!(i, RailItem::File(0, _))).count(), 3);
    s.change_rest_file(0, 2, &mut tx);
    assert_eq!(files(&s).mode, Mode::Review, "nothing moved");
    s.pump_toasts(&mut tx);
    let said: Vec<String> = s.shown_toasts().iter().map(|t| format!("{}: {}", t.title, t.body)).collect();
    assert!(said.iter().any(|t| t.contains("src/gone.rs")), "and a toast says why: {said:?}");
}
