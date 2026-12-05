//! The marks of the commit picker computed from what was read in All changes (`rundr_change::commits::tick_of`, `origin_tallies`), and the tooltip of a line
//! that counts as seen because its commit was read (`ChangeView::line_credit`), over the scene of three commits.

use crate::state::Rundr;
use rundr_change::commits::{Tick, origin_tallies, tick_of};
use rundr_change::fixture_commits::{A, B, C, HEAD_RS};
use crate::change::tests::scene;
use crate::change::*;
use rundr_explain::model::CoverageFile;
use rundr_feature_review::traits::*;

/// Marks every hunk of every counted file of the view as read.
fn read_everything(v: &mut ChangeView) {
    let index = v.subject.index.clone().unwrap();
    for file in &index.files {
        let hunks: Vec<usize> = (0..file.hunks.len()).collect();
        v.reading.cover.toggle_marked(&index, file, &hunks, 1.0);
    }
}

#[test]
fn the_rule_ticks_a_commit_without_removed_lines_halves_one_with_and_leaves_the_rest() {
    // Added lines seen in All changes: a commit that removed nothing is read; one that removed lines is half read.
    assert_eq!(tick_of(true, false, 0), Tick::Done);
    assert_eq!(tick_of(true, false, 3), Tick::Half);
    // Read through its own view it is read whatever it removed.
    assert_eq!(tick_of(true, true, 3), Tick::Done);
    assert_eq!(tick_of(false, true, 3), Tick::Done);
    // Some added line unseen: nothing, with or without removed lines.
    assert_eq!(tick_of(false, false, 0), Tick::None);
    assert_eq!(tick_of(false, false, 3), Tick::None);
}

#[test]
fn the_tallies_count_the_added_lines_of_the_range_each_commit_introduced_and_how_many_are_seen() {
    let mut s = scene("tallies", "change-commits");
    let v = s.changes.get_mut("sp1").unwrap();
    let index = v.subject.index.clone().unwrap();
    let (a, b, c) = (A.to_owned(), B.to_owned(), C.to_owned());
    let table = |v: &ChangeView| v.subject.commits.ticks(&index, &CoverageFile::default(), &Default::default());
    assert!(table(v).values().all(|t| *t == Tick::None), "nothing read");
    let none = origin_tallies(&index, v.subject.commits.table(), &CoverageFile::default(), &Default::default());
    assert_eq!([none[&a], none[&b], none[&c]], [(0, 13), (0, 9), (0, 5)], "27 lines: a1 wrote 13 of them, b2 9, c3 5");
    read_everything(v);
    let all = origin_tallies(&index, v.subject.commits.table(), &v.reading.cover.file(), &Default::default());
    assert_eq!([all[&a], all[&b], all[&c]], [(13, 13), (9, 9), (5, 5)]);
    // A line that does not count is not counted.
    let hunk = &index.files.iter().find(|f| f.path == HEAD_RS).unwrap().hunks[0];
    let line = hunk.lines.iter().position(|l| l.new_no == Some(9)).unwrap() as u32;
    let excluded: rundr_explain::coverage::Excluded = [(hunk.id.clone(), [line].into_iter().collect())].into();
    assert_eq!(origin_tallies(&index, v.subject.commits.table(), &CoverageFile::default(), &excluded)[&a], (0, 12));
}

#[test]
fn reading_all_of_the_range_ticks_the_commit_without_removed_lines_and_halves_the_others() {
    let mut s = scene("half", "change-commits");
    let marks = |s: &Rundr| rundr_feature_review::commitpick::entries(&s.changes["sp1"], rundr_core::model::now_ms()).into_iter().filter(|e| rundr_change::since::kind_of_id(&e.id).is_none()).map(|e| (e.short, e.done, e.half)).collect::<Vec<_>>();
    assert!(marks(&s).iter().all(|(_, done, half)| !done && !half));
    read_everything(s.changes.get_mut("sp1").unwrap());
    // c3 and b2 removed a line each; a1 removed none.
    assert_eq!(marks(&s)[1..], [("c3c3c3c".to_owned(), false, true), ("b2b2b2b".to_owned(), false, true), ("a1a1a1a".to_owned(), true, false)]);
}

/// The Review tab, the panel's tab, the bar (its viewed figure and its position), the Summary and Your review all write the one count of files (`FileCount`): the files that count, never the rows of the
/// tree. A change with a lock file in it (in the tree, in no total) must read the same number everywhere, before and after a file is viewed, with "Hide test files" off and on (hiding is not reading: the
/// figures keep the hidden files), and the bar's position, stepped with `]` to the last file, is out of that same number.
#[test]
fn the_tabs_the_bar_the_summary_and_your_review_cannot_disagree_on_how_many_files_there_are() {
    for hide in [false, true] {
        let mut s = scene("one-count", "change-review");
        let mut v = s.change_fresh_view(1);
        v.kinds.hide_tests = hide;
        v.fill(rundr_change::fixture_commits::loaded_kinds(&rundr_settings::home_dir().join("explain")), None);
        s.changes.insert("sp1".into(), v);
        for viewed in [0, 1] {
            if viewed == 1 {
                let v = s.changes.get_mut("sp1").unwrap();
                let index = v.subject.index.clone().unwrap();
                let file = index.files.iter().find(|f| rundr_explain::coverage::is_countable(f)).unwrap();
                let hunks: Vec<usize> = (0..file.hunks.len()).collect();
                v.reading.cover.toggle_marked(&index, file, &hunks, 1.0);
            }
            let v = &s.changes["sp1"];
            let count = v.file_count();
            assert!(v.body.diff.files().len() as u32 > count.counted, "the scene has files that are in the tree and not in the count");
            assert_eq!((count.viewed, v.hidden_files().len()), (viewed, if hide { 2 } else { 0 }), "hide {hide}");
            assert_eq!(rundr_feature_review::review::Bits::of(v).viewed_words(), count.viewed_words(), "hide {hide}: the bar");
            assert_eq!(rundr_feature_review::summary::rows(v)[0].figure, count.figure(), "hide {hide}: the Summary");
            let review_tab = crate::change::header::items(Some(v), rundr_change::Mode::Review).remove(0).count;
            assert_eq!(review_tab, count.tab(), "hide {hide}: the Review tab");
            let panel_tab = crate::side::view::describe(&s, rundr_ui::window::Panel::Changes, "sp1").count;
            assert_eq!(panel_tab, count.tab(), "hide {hide}: the panel's tab");
            assert_eq!(v.total().files_total, count.counted, "hide {hide}: Your review reads the same tally");
        }
        // The bar's position, from the first file to the last with the key: always out of the count, rising, and every file the cursor stands on is one that is listed.
        let (mut tx, mut seen) = (rune::Tx::default(), Vec::new());
        for _ in 0..12 {
            let v = &s.changes["sp1"];
            let at = v.nav.cursor;
            s.change_visible("sp1", at..at + 1);
            let v = &s.changes["sp1"];
            let counted = v.file_count().counted;
            if let Some(position) = rundr_feature_review::review::Bits::of(v).position() {
                let (n, of) = position.split_once('/').expect("a position is n/of");
                assert_eq!(of.parse::<u32>().unwrap(), counted, "hide {hide}: {position} is out of the count the figure uses");
                seen.push(n.parse::<u32>().unwrap());
                let file = v.followed_path().expect("a file");
                assert!(!v.hidden_files().iter().any(|f| v.body.diff.files()[*f as usize].path() == file), "hide {hide}: the cursor stands on a listed file");
            }
            crate::change::tests::press(&mut s, "]", &mut tx);
        }
        seen.dedup();
        assert!(seen.windows(2).all(|w| w[0] < w[1]) && seen.len() >= 5, "hide {hide}: {seen:?}");
        assert_eq!(*seen.last().unwrap(), 8, "hide {hide}: the last file is the 8th of the 8 that count, listed or not: {seen:?}");
        // Hidden test files are skipped by the key, and the position skips with them: a gap in the numbers is where they are.
        if hide {
            assert!(seen.windows(2).any(|w| w[1] > w[0] + 1), "hide {hide}: {seen:?}");
        }
    }
}
