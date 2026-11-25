//! The gate in front of Review's dwell (`gate`): the keys that are movement and start it, everything that is not and ends it, the wheel, and the
//! audit's two journeys (passing through Review to a failing check, and two `]g` hops) that used to mark a screenful as read.

use super::dwell;
use super::fixture;
use super::keys::Act;
use super::tests::{home, press, reading, scene, seen};
use super::*;
use crate::state::Rundr;
use rune::Tx;

/// Presses the keys of one movement: a letter, or a sequence.
fn keys(s: &mut Rundr, tx: &mut Tx, names: &[&str]) {
    for name in names {
        assert!(press(s, name, tx), "{name} is a key of the view");
    }
}

#[test]
fn each_of_the_movement_keys_starts_the_dwell_and_not_before() {
    type Go = fn(&mut Rundr, &mut Tx);
    let dwell = dwell::line_secs();
    let moves: [(&str, Go); 10] = [
        ("j", |s, tx| keys(s, tx, &["j"])),
        ("k", |s, tx| keys(s, tx, &["k"])),
        ("ctrl-d", |s, tx| s.change_act(Act::HalfDown, tx)),
        ("ctrl-u", |s, tx| s.change_act(Act::HalfUp, tx)),
        ("gg", |s, tx| keys(s, tx, &["g", "g"])),
        ("G", |s, tx| s.change_act(Act::Bottom, tx)),
        ("]c", |s, tx| keys(s, tx, &["]", "c"])),
        ("[c", |s, tx| keys(s, tx, &["[", "c"])),
        ("]", |s, tx| keys(s, tx, &["]"])),
        ("[", |s, tx| keys(s, tx, &["["])),
    ];
    for (n, (name, go)) in moves.into_iter().enumerate() {
        let mut s = reading(&format!("move-{n}"));
        let mut tx = Tx::default();
        // Opened and looked at for a minute: nothing.
        for t in [0.0, dwell, 60.0] {
            s.poll_change_at(t, &mut tx);
        }
        assert_eq!(seen(&s), 0, "{name}: before any movement");
        go(&mut s, &mut tx);
        // `]` and `[` wait for a continuation and fire a moment later, in the poll.
        s.poll_change_at(100.0, &mut tx);
        assert!(s.changes["sp1"].moved, "{name} is a movement");
        s.poll_change_at(100.0 + dwell - 0.001, &mut tx);
        assert_eq!(seen(&s), 0, "{name}: the dwell is counted from the movement");
        s.poll_change_at(100.0 + dwell, &mut tx);
        assert_eq!(seen(&s), 2, "{name}: the changed lines in sight are seen once they stayed");
    }
}

#[test]
fn a_mode_key_a_press_an_overlay_and_a_search_are_not_movement_and_end_the_one_that_was() {
    type Go = fn(&mut Rundr, &mut Tx);
    let dwell = dwell::line_secs();
    let others: [(&str, Go); 5] = [
        ("a mode key and back", |s, tx| keys(s, tx, &["1", "2"])),
        ("a press on a line", |s, tx| s.change_press(4, tx)),
        ("a dialog", |s, _| s.overlays.push(crate::state::Overlay::Help)),
        ("the search", |s, tx| keys(s, tx, &["/"])),
        ("the notes list", |s, tx| keys(s, tx, &[" ", "n"])),
    ];
    for (n, (what, go)) in others.into_iter().enumerate() {
        let mut s = reading(&format!("not-move-{n}"));
        let mut tx = Tx::default();
        keys(&mut s, &mut tx, &["j"]);
        s.poll_change_at(10.0, &mut tx);
        assert!(s.changes["sp1"].moved);
        go(&mut s, &mut tx);
        s.poll_change_at(10.0 + dwell / 2.0, &mut tx);
        // What opened is closed again, and the view is where it was: Review, nothing floating.
        s.overlays.clear();
        {
            let v = s.changes.get_mut("sp1").unwrap();
            v.search.open = false;
            v.panel = Panel::None;
            v.mode = Mode::Review;
        }
        for t in [20.0, 20.0 + dwell + 0.1, 40.0] {
            s.poll_change_at(t, &mut tx);
        }
        assert!(!s.changes["sp1"].moved, "{what}: the person has not moved since");
        assert_eq!(seen(&s), 0, "{what}: nothing is seen until the next movement");
        keys(&mut s, &mut tx, &["j"]);
        s.poll_change_at(50.0, &mut tx);
        s.poll_change_at(50.0 + dwell, &mut tx);
        assert_eq!(seen(&s), 2, "{what}: and one more movement reads the screen again");
    }
}

#[test]
fn a_scroll_nobody_asked_for_is_the_wheel_and_the_views_own_scrolls_are_not() {
    let dwell = dwell::line_secs();
    let mut s = reading("wheel");
    let mut tx = Tx::default();
    s.poll_change_at(1.0, &mut tx);
    assert!(!s.changes["sp1"].moved && seen(&s) == 0);
    // The view following its own cursor (a key was handled just now) moves the scroll: not the wheel.
    {
        let v = s.changes.get_mut("sp1").unwrap();
        v.own_scroll(1.0);
        v.scroll_y.set(40.0);
    }
    s.poll_change_at(1.2, &mut tx);
    assert!(!s.changes["sp1"].moved, "a scroll that a key caused");
    // Neither is a scroll that comes with other rows (a file collapsed above, a refresh).
    {
        let v = s.changes.get_mut("sp1").unwrap();
        v.rows_rev += 1;
        v.scroll_y.set(80.0);
    }
    s.poll_change_at(5.0, &mut tx);
    assert!(!s.changes["sp1"].moved, "a scroll that the rows changing caused");
    // A scroll with nothing else going on is the wheel, a trackpad or the scroll bar.
    s.changes.get_mut("sp1").unwrap().scroll_y.set(200.0);
    s.poll_change_at(6.0, &mut tx);
    assert!(s.changes["sp1"].moved, "the wheel is a movement");
    s.poll_change_at(6.0 + dwell, &mut tx);
    assert_eq!(seen(&s), 2);
}

/// The audit's journey 4: from the Overview to Review and, at once, a press on the header's failing checks that goes back. Review was in front for a moment and
/// the sidebar went from 0/27 to 23/27 lines, with every file ticked. Now nothing is seen without a movement, no file is ever viewed by looking, and a
/// movement in between sees at most what was in sight.
#[test]
fn passing_through_review_to_a_failing_check_leaves_no_file_viewed_and_at_most_the_lines_moved_over() {
    let dwell = dwell::line_secs();
    let mut s = scene("journey-checks", "change-overview");
    let mut tx = Tx::default();
    assert_eq!(s.changes["sp1"].mode, Mode::Overview);
    keys(&mut s, &mut tx, &["2"]);
    assert_eq!(s.changes["sp1"].mode, Mode::Review);
    assert!(s.change_visible("sp1", 0..9));
    for t in [1.0, 1.0 + dwell, 3.0] {
        s.poll_change_at(t, &mut tx);
    }
    s.run("change.overview", serde_json::json!({ "section": "checks" }), &mut tx);
    assert_eq!(s.changes["sp1"].mode, Mode::Overview);
    for t in [4.0, 8.0, 20.0] {
        s.poll_change_at(t, &mut tx);
    }
    let t = s.changes["sp1"].total();
    assert_eq!((t.lines_seen, t.files_viewed, t.hunks_viewed), (0, 0, 0), "not one line: Review was in front and nothing moved in it");
    // With one movement on the way the lines in sight are seen, and still no file is viewed.
    keys(&mut s, &mut tx, &["2"]);
    s.change_visible("sp1", 0..9);
    keys(&mut s, &mut tx, &["j"]);
    for t in [30.0, 30.0 + dwell] {
        s.poll_change_at(t, &mut tx);
    }
    s.run("change.overview", serde_json::json!({ "section": "checks" }), &mut tx);
    for t in [40.0, 60.0] {
        s.poll_change_at(t, &mut tx);
    }
    let t = s.changes["sp1"].total();
    assert_eq!((t.files_viewed, t.hunks_viewed), (0, 0), "no file and no hunk is viewed by looking");
    assert!(t.lines_seen > 0 && t.lines_seen < t.lines_total, "only the changed lines that were in sight while the person moved: {} of {}", t.lines_seen, t.lines_total);
}

/// The audit's journey 5: two `] g` hops (a commit, and back to All changes) with the screen in front for seconds. Every file was ticked and the sidebar
/// said 27/27. Now they mark nothing.
#[test]
fn two_hops_between_the_commits_mark_nothing() {
    let dwell = dwell::line_secs();
    let mut s = scene("journey-hops", "change-commits");
    let mut tx = Tx::default();
    s.change_visible("sp1", 0..9);
    let mut t = 1.0;
    for hop in ["to a commit", "to the next"] {
        keys(&mut s, &mut tx, &["]", "g"]);
        // The rows of the new source are drawn and sit in sight for a long while.
        s.change_visible("sp1", 0..9);
        for _ in 0..3 {
            t += dwell * 3.0;
            s.poll_change_at(t, &mut tx);
        }
        let v = &s.changes["sp1"];
        assert!(!v.moved, "{hop}: a source change is not movement");
        assert_eq!((v.total().lines_seen, v.total().files_viewed), (0, 0), "{hop}");
    }
    let all = s.changes["sp1"].all_ref().total();
    assert_eq!((all.lines_seen, all.files_viewed), (0, 0), "nothing in All changes either");
}

#[test]
fn a_session_with_a_file_read_through_by_dwell_alone_says_once_that_files_count_as_viewed_only_when_ticked() {
    let mut s = scene("legacy", "change-review");
    let root = home("legacy").join("explain");
    let _ = std::fs::remove_dir_all(&root);
    // The old rule's file: every line of parse.rs seen, no mark, and the file's entry the old rule wrote for it.
    let first = fixture::loaded(&root, fixture::Seed::default());
    let dir = first.session.as_ref().unwrap().dir.clone();
    let mut legacy = rundr_explain::model::CoverageFile::default();
    let index = fixture::index();
    let parse = index.files.iter().find(|f| f.path == fixture::PARSE).unwrap();
    for hunk in &parse.hunks {
        let lines = hunk.lines.iter().enumerate().filter(|(_, l)| l.is_changed()).map(|(i, _)| i as u32).collect();
        legacy.hunks.insert(hunk.id.clone(), rundr_explain::model::HunkCoverage { seen: lines, marked: false, via: rundr_explain::model::Via { review: true, ..Default::default() } });
    }
    legacy.files.insert(fixture::PARSE.to_owned(), rundr_explain::model::FileView { viewed: true, digest: rundr_explain::coverage::file_digest(parse) });
    rundr_explain::store::save_coverage(&dir, &legacy).unwrap();
    let load = |s: &mut Rundr, id: u64| {
        s.changes.insert("sp1".into(), ChangeView::new(id));
        s.change_loaded("sp1", id, Ok(fixture::loaded(&root, fixture::Seed::default())));
    };
    load(&mut s, 7);
    let v = &s.changes["sp1"];
    assert_eq!(v.unticked_reads(), 1);
    assert_eq!((v.tick(0), v.total().files_viewed, v.total().files_total), (None, 0, 2), "it is not viewed under the new rule");
    assert_eq!(v.total().lines_seen, v.file_figures(0).unwrap().lines_total, "and every line of it is still seen");
    let titles = |s: &mut Rundr| {
        s.pump_toasts(&mut Tx::default());
        s.toasts.stack().entries().iter().map(|e| e.options.title.clone()).collect::<Vec<_>>()
    };
    assert_eq!(titles(&mut s), ["Files now count as viewed only when you tick them"]);
    // Opened again (a refresh, a restart of the view): said once per space and run.
    load(&mut s, 8);
    s.pump_toasts(&mut Tx::default());
    let again = s.toasts.stack().entries().iter().filter(|e| e.options.title.starts_with("Files now count")).count();
    assert_eq!(again, 1, "not a second time");
    // Ticking the file puts it right: nothing left to say about it.
    let mut tx = Tx::default();
    s.changes.get_mut("sp1").unwrap().tick_file(0, 1.0, &mut tx).unwrap();
    assert_eq!(s.changes["sp1"].unticked_reads(), 0);
    assert_eq!(s.changes["sp1"].tick(0), Some(rundr_explain::coverage::Tick::Viewed));
}
