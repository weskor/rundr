//! The steps that ask for a close look and the rest of a walkthrough, over `fixture::walkthrough_look`: three steps (the second and the third ask for a
//! close look), and two groups of the rest (a lockfile with a deleted file, which have nothing to read, and the renamed `fold.rs`, which has).

use super::fixture::{self, Seed};
use super::playback::WalkAct;
use super::rest::{RailItem, RailItem::*};
use super::rows::Row;
use super::tests::{home, press, scene};
use super::tree::Mark;
use super::walk::Arrival;
use super::*;
use rundr_explain::coverage::Tick;

fn looked(name: &str) -> ChangeView {
    ChangeView::ready(1, fixture::loaded(&home(name).join("explain"), Seed { look: true, ..Default::default() }), None)
}

fn at(v: &ChangeView, row: Row) -> usize {
    v.rows.iter().position(|r| *r == row).unwrap_or_else(|| panic!("no row {row:?}"))
}

fn files(s: &Rundr) -> &ChangeView {
    &s.changes["sp1"]
}

#[test]
fn the_rail_lists_the_steps_then_each_group_of_the_rest_and_the_files_of_the_open_ones() {
    let mut s = scene("rest-items", "change-rest");
    assert_eq!(files(&s).rail_items(), [Step(0), Step(1), Step(2), Group(0), File(0, 0), File(0, 1), Group(1)], "the scene opens the first group");
    s.changes.get_mut("sp1").unwrap().rail.open.clear();
    assert_eq!(files(&s).rail_items(), [Step(0), Step(1), Step(2), Group(0), Group(1)]);
    // A walkthrough with no rest has the steps and nothing else; so does no walkthrough at all.
    let plain = scene("rest-plain", "change-steps");
    assert_eq!(files(&plain).rail_items(), [Step(0), Step(1), Step(2)]);
    assert!(files(&plain).rest().is_empty());
}

#[test]
fn a_look_step_says_why_and_a_step_without_one_says_nothing() {
    let v = looked("rest-look");
    assert_eq!(v.look_of(0), None);
    assert_eq!(v.look_of(1), Some("Every caller that builds a Header by hand must now give a section."));
    assert_eq!(v.look_of(2), Some("The bar's words changed with no test over them: check the wording."));
    assert_eq!(v.look_of(9), None, "no such step");
    // The fixture without marks has none.
    let plain = ChangeView::ready(1, fixture::loaded(&home("rest-look-plain").join("explain"), Seed { walkthrough: true, ..Default::default() }), None);
    assert!((0..3).all(|n| plain.look_of(n).is_none()));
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
    let f = v.diff.file_index(fixture::FOLD).unwrap();
    v.cursor = at(&v, Row::File(f as u32));
    v.mark(true, 1.0, &mut Tx::default()).unwrap();
    assert_eq!(v.rest_marks(fixture::FOLD).unwrap().tick, Some(Tick::Viewed));
    assert_eq!((v.group_figures(0), v.group_figures(1)), (None, Some((1, 1))));
    assert_eq!(v.group_figures(7), None);
}

#[test]
fn l_h_and_enter_open_and_close_a_group_in_the_rail_and_enter_on_a_file_goes_to_its_header_in_review() {
    let mut s = scene("rest-keys", "change-rest");
    let mut tx = Tx::default();
    {
        let v = s.changes.get_mut("sp1").unwrap();
        v.rail.open.clear();
        v.rail.focus = true;
        v.rail.cursor = 3;
    }
    assert!(press(&mut s, "l", &mut tx));
    assert!(files(&s).rail.open.contains(&0) && files(&s).rail.cursor == 3, "l opens the group the cursor is on");
    assert!(press(&mut s, "l", &mut tx));
    assert_eq!(files(&s).rail_here(), Some(File(0, 0)), "l on an open group goes to its first file");
    assert!(press(&mut s, "j", &mut tx));
    assert_eq!(files(&s).rail_here(), Some(File(0, 1)));
    assert!(press(&mut s, "h", &mut tx));
    assert_eq!(files(&s).rail_here(), Some(Group(0)), "h on a file goes to its group");
    assert!(press(&mut s, "h", &mut tx));
    assert!(!files(&s).rail.open.contains(&0) && files(&s).rail_here() == Some(Group(0)), "h on an open group closes it");
    assert!(press(&mut s, "Enter", &mut tx));
    assert!(files(&s).rail.open.contains(&0), "Enter opens it again");
    // j to the second file, Enter: its header, in Review, and the keys are the diff's.
    assert!(press(&mut s, "j", &mut tx) && press(&mut s, "j", &mut tx));
    assert_eq!(files(&s).rail_here(), Some(File(0, 1)));
    assert!(press(&mut s, "Enter", &mut tx));
    let v = files(&s);
    let legacy = v.diff.file_index(fixture::LEGACY).unwrap();
    assert_eq!(v.row(v.cursor), Some(Row::File(legacy as u32)));
    assert!(!v.rail.focus && v.mode == Mode::Review);
    assert!(!v.diff.collapsed(legacy), "the file that began folded is open at its header");
    // l and h outside the rail are what they were: nothing in Review.
    let mut s = scene("rest-keys-diff", "change-rest");
    assert!(!press(&mut s, "l", &mut tx) && !press(&mut s, "h", &mut tx));
}

#[test]
fn a_press_on_a_group_opens_it_and_a_press_on_a_file_goes_to_review_from_either_mode() {
    let mut s = scene("rest-press", "change-walk-look");
    let mut tx = Tx::default();
    assert_eq!(files(&s).mode, Mode::Walkthrough);
    s.change_rest_toggle(1, &mut tx);
    assert_eq!(files(&s).rail_items().last(), Some(&File(1, 0)), "the group is open in the player's rail too");
    s.walk_act("sp1", WalkAct::Toggle, 1.0, &mut tx);
    assert!(files(&s).walk.playing);
    s.change_rest_file(1, 0, &mut tx);
    let v = files(&s);
    assert_eq!(v.mode, Mode::Review);
    assert!(!v.walk.playing, "going to Review pauses the player");
    assert_eq!(v.row(v.cursor), Some(Row::File(v.diff.file_index(fixture::FOLD).unwrap() as u32)));
    // And from Review itself.
    let mut s = scene("rest-press-review", "change-rest");
    s.change_rest_file(0, 0, &mut tx);
    let v = files(&s);
    assert_eq!(v.row(v.cursor), Some(Row::File(v.diff.file_index(fixture::LOCK).unwrap() as u32)));
}

#[test]
fn next_after_the_last_step_is_the_closing_card_with_no_dwell_and_previous_goes_back_to_the_step() {
    let mut s = scene("rest-closing", "change-walk-look");
    let mut tx = Tx::default();
    assert_eq!(files(&s).walk.step, 1);
    s.walk_act("sp1", WalkAct::Next, 1.0, &mut tx);
    assert!(!files(&s).walk.closing && files(&s).walk.step == 2, "the last step first");
    s.walk_act("sp1", WalkAct::Next, 2.0, &mut tx);
    let v = files(&s);
    assert!(v.walk.closing && v.walk.step == 2 && !v.walk.playing);
    assert_eq!(v.walk.word(), -1, "no narration is lit on the card");
    // Next on the card does nothing more; nothing it shows is counted as seen however long it stays.
    s.walk_act("sp1", WalkAct::Next, 3.0, &mut tx);
    assert!(files(&s).walk.closing);
    let mut s2 = scene("rest-closing-dwell", "change-walk-look");
    s2.walk_act("sp1", WalkAct::Next, 1.0, &mut tx);
    s2.walk_act("sp1", WalkAct::Next, 2.0, &mut tx);
    for t in [3.0, 10.0, 60.0] {
        s2.poll_change_at(t, &mut tx);
    }
    assert_eq!(s2.changes["sp1"].total().lines_seen, 0, "the card is not a step: nothing is marked while it is shown");
    // Previous: the last step again, by hand.
    s.walk_act("sp1", WalkAct::Previous, 4.0, &mut tx);
    let v = files(&s);
    assert!(!v.walk.closing && (v.walk.step, v.walk.arrival) == (2, Arrival::Manual));
    // Open in Review from the card: the first file of the rest.
    s.walk_act("sp1", WalkAct::Next, 5.0, &mut tx);
    s.walk_act("sp1", WalkAct::Open, 6.0, &mut tx);
    let v = files(&s);
    assert_eq!(v.mode, Mode::Review);
    assert_eq!(v.row(v.cursor), Some(Row::File(v.diff.file_index(fixture::LOCK).unwrap() as u32)));
}

#[test]
fn a_walkthrough_with_no_rest_has_no_closing_card() {
    let mut s = scene("rest-no-card", "change-walk");
    let mut tx = Tx::default();
    for t in 1..6 {
        s.walk_act("sp1", WalkAct::Next, f64::from(t), &mut tx);
    }
    assert!(!files(&s).walk.closing && files(&s).walk.step == 2, "the last step is the end");
}

#[test]
fn bracket_l_and_bracket_l_go_to_the_next_and_previous_look_step_in_the_diff_s_order_and_say_when_there_is_none() {
    let mut v = looked("rest-jump");
    let mut tx = Tx::default();
    v.cursor = 0;
    v.jump_look(true, &mut tx).unwrap();
    assert_eq!(v.rows[v.cursor], Row::Line { f: 0, h: 0, i: 7 }, "the second step's first line (the first step has no look)");
    assert_eq!(v.rail.cursor, 1);
    v.jump_look(true, &mut tx).unwrap();
    assert_eq!(v.rows[v.cursor], Row::Line { f: 1, h: 0, i: 0 }, "the third step, in the next file");
    assert!(v.jump_look(true, &mut tx).unwrap_err().contains("further down"), "none after the last");
    assert_eq!(v.rows[v.cursor], Row::Line { f: 1, h: 0, i: 0 }, "and the cursor stays");
    v.jump_look(false, &mut tx).unwrap();
    assert_eq!(v.rows[v.cursor], Row::Line { f: 0, h: 0, i: 7 });
    assert!(v.jump_look(false, &mut tx).unwrap_err().contains("further up"));
    // From between two look steps: the next one is the one below, the previous the one above.
    v.cursor = at(&v, Row::Line { f: 0, h: 1, i: 3 });
    v.jump_look(false, &mut tx).unwrap();
    assert_eq!(v.rows[v.cursor], Row::Line { f: 0, h: 0, i: 7 });
    // A folded file is unfolded by the jump to its step.
    v.diff.set_collapsed(1, true);
    v.rebuild_rows();
    v.jump_look(true, &mut tx).unwrap();
    assert!(!v.diff.collapsed(1));
    // No look steps: it says so.
    let mut plain = ChangeView::ready(1, fixture::loaded(&home("rest-jump-plain").join("explain"), Seed { walkthrough: true, ..Default::default() }), None);
    assert!(plain.jump_look(true, &mut tx).unwrap_err().contains("no steps that ask"));
}

#[test]
fn bracket_l_is_a_sequence_of_its_own_beside_bracket_c_and_a_bare_bracket() {
    let mut s = scene("rest-keys-seq", "change-rest");
    let mut tx = Tx::default();
    assert!(press(&mut s, "]", &mut tx) && press(&mut s, "l", &mut tx));
    let v = files(&s);
    assert_eq!(v.row(v.cursor), Some(Row::Line { f: 0, h: 0, i: 7 }));
    assert!(press(&mut s, "]", &mut tx) && press(&mut s, "l", &mut tx));
    assert_eq!(files(&s).row(files(&s).cursor), Some(Row::Line { f: 1, h: 0, i: 0 }));
    assert!(press(&mut s, "[", &mut tx) && press(&mut s, "l", &mut tx));
    assert_eq!(files(&s).row(files(&s).cursor), Some(Row::Line { f: 0, h: 0, i: 7 }));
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
    let dwell = super::walk::dwell_secs();
    // Auto-play: play on the first step is a manual arrival (the one the person asked for), and the step after it is reached by the player itself; its lines
    // are not seen however long it plays, so the second step (the first look step) is not done even though its hunk was reached by hand.
    s.changes.get_mut("sp1").unwrap().walk.step = 0;
    s.walk_act("sp1", WalkAct::Toggle, 10.0, &mut tx);
    for step in 0..400 {
        s.poll_change_at(10.0 + f64::from(step) * 0.5, &mut tx);
    }
    assert!(files(&s).walk.arrival == Arrival::Auto && files(&s).walk.step >= 1, "the player moved on by itself");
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
    let index = v.index.clone().unwrap();
    let file = index.files.iter().find(|f| f.path == fixture::PARSE).unwrap();
    v.cover.mark_seen(&index, file, &file.hunks[0], &[7, 8], 1.0);
    assert!(v.check_of(1) != steps::Check::Done && !v.looks()[0].done, "seen by scrolling past: the step is not done");
    // Marking the hunk does finish it.
    let (f, h) = (0u32, 0u32);
    v.cursor = at(&v, Row::Hunk { f, h });
    v.mark(false, 2.0, &mut tx).unwrap();
    assert!(v.looks()[0].done);
}

#[test]
fn the_export_lists_the_look_steps_first_and_is_the_golden_text() {
    let mut s = scene("rest-export", "change-summary-look");
    let mut tx = Tx::default();
    let dir = s.changes["sp1"].notes.dir().expect("a session folder").to_path_buf();
    s.change_export(&mut tx);
    let written = std::fs::read_to_string(dir.join("notes.md")).unwrap();
    assert_eq!(written, include_str!("../../tests/golden/notes-export-look.md"));
    // The plain scene's export is the plain golden: no section where there are no marks.
    let mut plain = scene("rest-export-plain", "change-summary");
    let plain_dir = plain.changes["sp1"].notes.dir().expect("a session folder").to_path_buf();
    plain.change_export(&mut tx);
    assert_eq!(std::fs::read_to_string(plain_dir.join("notes.md")).unwrap(), include_str!("../../tests/golden/notes-export.md"));
}

#[test]
fn a_rest_group_whose_files_the_diff_does_not_have_still_draws_and_a_press_on_such_a_file_says_so() {
    let mut s = scene("rest-gone", "change-rest");
    let mut tx = Tx::default();
    if let Some(w) = s.changes.get_mut("sp1").unwrap().walkthrough.as_mut() {
        w.rest[0].files.push("src/gone.rs".to_owned());
    }
    let v = files(&s);
    assert!(v.rest_marks("src/gone.rs").is_none());
    assert_eq!(v.rail_items().iter().filter(|i| matches!(i, RailItem::File(0, _))).count(), 3);
    s.change_rest_file(0, 2, &mut tx);
    assert_eq!(files(&s).mode, Mode::Review, "nothing moved");
    s.pump_toasts(&mut tx);
    let said: Vec<String> = s.toasts.stack().entries().iter().map(|e| format!("{}: {}", e.options.title, e.options.body)).collect();
    assert!(said.iter().any(|t| t.contains("src/gone.rs")), "and a toast says why: {said:?}");
}
