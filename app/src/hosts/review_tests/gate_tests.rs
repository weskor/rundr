//! The gate in front of Review's dwell (`gate`): the keys that are movement and start it, everything that is not and ends it, the wheel, and the
//! audit's two journeys (passing through Review to a failing check, and two `]g` hops) that used to mark a screenful as read.

use rundr_change::Mode;
use rune::Tx;
use crate::state::Rundr;
use rundr_feature_review::traits::*;
use rundr_change::fixture;
use rundr_settings::seq::Act;
use crate::change::tests::{home, press, reading, scene, seen};
use crate::change::*;

/// Presses the keys of one movement: a letter, or a sequence.
fn keys(s: &mut Rundr, tx: &mut Tx, names: &[&str]) {
    for name in names {
        assert!(press(s, name, tx), "{name} is a key of the view");
    }
}

#[test]
fn each_of_the_movement_keys_starts_the_dwell_and_not_before() {
    type Go = fn(&mut Rundr, &mut Tx);
    let dwell = crate::change::seams::line_secs();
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
        assert!(s.changes["sp1"].reading.moved, "{name} is a movement");
        s.poll_change_at(100.0 + dwell - 0.001, &mut tx);
        assert_eq!(seen(&s), 0, "{name}: the dwell is counted from the movement");
        s.poll_change_at(100.0 + dwell, &mut tx);
        assert_eq!(seen(&s), 2, "{name}: the changed lines in sight are seen once they stayed");
    }
}

/// A scroll inside one file does not ask the view to run again (`tree::follow_moves`), so the dwell has only the poll and the wake it asks for. The
/// lines that were being watched and left the view are never seen, though their time comes while nothing has drawn since; the lines scrolled to are
/// seen once they have stayed, counted from the first poll that finds them in view.
#[test]
fn lines_scrolled_away_are_not_seen_and_the_lines_scrolled_to_are_with_nothing_running_the_view_again() {
    use rundr_change::rows::Row;
    let dwell = crate::change::seams::line_secs();
    let mut s = reading("scroll-dwell");
    let mut tx = Tx::default();
    let (here, there) = (0..9usize, 9..15usize);
    let changed = |s: &Rundr, rows: std::ops::Range<usize>| {
        let v = &s.changes["sp1"];
        v.body.rows[rows].iter().filter(|row| matches!(**row, Row::Line { f, h, i } if v.unseen(f, h, i))).count() as u32
    };
    let (first, second) = (changed(&s, here), changed(&s, there.clone()));
    assert!(first > 0 && second > 0, "both screenfuls hold changed lines: {first} and {second}");
    keys(&mut s, &mut tx, &["j"]);
    s.poll_change_at(1.0, &mut tx);
    assert_eq!(s.changes["sp1"].next_due(dwell), Some(1.0 + dwell), "the first screenful is being watched");
    // Half the dwell later the wheel takes it away. No frame follows: the next poll is the wake the last one asked for.
    assert!(!s.change_visible("sp1", there), "the same file is followed, so the view is not asked to run again");
    s.poll_change_at(1.0 + dwell, &mut tx);
    assert_eq!(seen(&s), 0, "the lines whose time came had left the view");
    assert_eq!(s.changes["sp1"].next_due(dwell), Some(1.0 + 2.0 * dwell), "the lines scrolled to are watched from this poll, and it has their time to wake at");
    s.poll_change_at(1.0 + 2.0 * dwell - 0.001, &mut tx);
    assert_eq!(seen(&s), 0, "not before they stayed");
    s.poll_change_at(1.0 + 2.0 * dwell, &mut tx);
    assert_eq!(seen(&s), second, "only the lines scrolled to");
}

/// The audit's journey 4: from the Overview to Review and, at once, a press on the header's failing checks that goes back. Review was in front for a moment and
/// the sidebar went from 0/27 to 23/27 lines, with every file ticked. Now nothing is seen without a movement, no file is ever viewed by looking, and a
/// movement in between sees at most what was in sight.
#[test]
fn passing_through_review_to_a_failing_check_leaves_no_file_viewed_and_at_most_the_lines_moved_over() {
    let dwell = crate::change::seams::line_secs();
    let mut s = scene("journey-checks", "change-overview");
    let mut tx = Tx::default();
    assert_eq!(s.changes["sp1"].mode, Mode::Overview);
    keys(&mut s, &mut tx, &["2"]);
    assert_eq!(s.changes["sp1"].mode, Mode::Review);
    s.change_visible("sp1", 0..9);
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
    let dwell = crate::change::seams::line_secs();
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
        assert!(!v.reading.moved, "{hop}: a source change is not movement");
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
        s.toast_titles()
    };
    assert_eq!(titles(&mut s), ["Files now count as viewed only when you tick them"]);
    // Opened again (a refresh, a restart of the view): said once per space and run.
    load(&mut s, 8);
    s.pump_toasts(&mut Tx::default());
    let again = s.toast_titles().iter().filter(|t| t.starts_with("Files now count")).count();
    assert_eq!(again, 1, "not a second time");
    // Ticking the file puts it right: nothing left to say about it.
    let mut tx = Tx::default();
    s.changes.get_mut("sp1").unwrap().tick_file(0, 1.0, &mut tx).unwrap();
    assert_eq!(s.changes["sp1"].unticked_reads(), 0);
    assert_eq!(s.changes["sp1"].tick(0), Some(rundr_explain::coverage::Tick::Viewed));
}
