//! The marks of the commit picker computed from what was read in All changes (`commits::tick_of`, `origin_tallies`), and the tooltip of a line
//! that counts as seen because its commit was read (`ChangeView::line_credit`), over the scene of three commits.

use super::commitpick;
use super::commits::{Pick, Tick, origin_tallies, tick_of};
use super::fixture_commits::{A, B, C, HEAD_RS};
use super::tests::scene;
use super::*;
use rune::Tx;
use rundr_explain::model::CoverageFile;

/// Marks every hunk of every counted file of the view as read.
fn read_everything(v: &mut ChangeView) {
    let index = v.index.clone().unwrap();
    for file in &index.files {
        let hunks: Vec<usize> = (0..file.hunks.len()).collect();
        v.cover.toggle_marked(&index, file, &hunks, 1.0);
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
    let index = v.index.clone().unwrap();
    let (a, b, c) = (A.to_owned(), B.to_owned(), C.to_owned());
    let table = |v: &ChangeView| v.commits.ticks(&index, &CoverageFile::default(), &Default::default());
    assert!(table(v).values().all(|t| *t == Tick::None), "nothing read");
    let none = origin_tallies(&index, v.commits.table(), &CoverageFile::default(), &Default::default());
    assert_eq!([none[&a], none[&b], none[&c]], [(0, 13), (0, 9), (0, 5)], "27 lines: a1 wrote 13 of them, b2 9, c3 5");
    read_everything(v);
    let all = origin_tallies(&index, v.commits.table(), &v.cover.file(), &Default::default());
    assert_eq!([all[&a], all[&b], all[&c]], [(13, 13), (9, 9), (5, 5)]);
    // A line that does not count is not counted.
    let hunk = &index.files.iter().find(|f| f.path == HEAD_RS).unwrap().hunks[0];
    let line = hunk.lines.iter().position(|l| l.new_no == Some(9)).unwrap() as u32;
    let excluded: rundr_explain::coverage::Excluded = [(hunk.id.clone(), [line].into_iter().collect())].into();
    assert_eq!(origin_tallies(&index, v.commits.table(), &CoverageFile::default(), &excluded)[&a], (0, 12));
}

#[test]
fn reading_all_of_the_range_ticks_the_commit_without_removed_lines_and_halves_the_others() {
    let mut s = scene("half", "change-commits");
    let marks = |s: &Rundr| commitpick::entries(&s.changes["sp1"], rundr_core::model::now_ms()).into_iter().filter(|e| since::kind_of_id(&e.id).is_none()).map(|e| (e.short, e.done, e.half)).collect::<Vec<_>>();
    assert!(marks(&s).iter().all(|(_, done, half)| !done && !half));
    read_everything(s.changes.get_mut("sp1").unwrap());
    // c3 and b2 removed a line each; a1 removed none.
    assert_eq!(marks(&s)[1..], [("c3c3c3c".to_owned(), false, true), ("b2b2b2b".to_owned(), false, true), ("a1a1a1a".to_owned(), true, false)]);
}

#[test]
fn a_line_read_through_its_commit_names_the_commit_and_a_line_read_here_does_not() {
    let mut s = scene("credit-tip", "change-commits");
    s.change_pick_source("sp1", Pick::Commit(B.to_owned()), &mut Tx::default()).unwrap();
    read_everything(s.changes.get_mut("sp1").unwrap());
    for v in s.changes.values_mut() {
        v.all_mut().refresh_credits();
    }
    s.change_pick_source("sp1", Pick::All, &mut Tx::default()).unwrap();
    let v = &s.changes["sp1"];
    let index = v.index.as_ref().unwrap();
    let file = index.files.iter().find(|f| f.path == HEAD_RS).unwrap();
    let line = |n: u32| file.hunks[0].lines.iter().position(|l| l.new_no == Some(n)).unwrap();
    let (l8, l9, l16) = (line(8), line(9), line(16));
    let (f, h) = (v.diff.file_index(HEAD_RS).unwrap(), 0);
    assert_eq!(v.line_credit(f, h, l16).as_deref(), Some("b2b2b2b"));
    assert_eq!(v.line_credit(f, h, l8).as_deref(), Some("b2b2b2b"));
    assert!(v.line_seen(f, h, l16) && !v.line_seen(f, h, l9));
    assert_eq!(v.line_credit(f, h, l9), None, "a1's line was not read");
    // Read here as well, it is a line read here.
    let all = s.changes.get_mut("sp1").unwrap();
    let index = all.index.clone().unwrap();
    let file = index.files.iter().find(|f| f.path == HEAD_RS).unwrap();
    all.cover.mark_seen(&index, file, &file.hunks[0], &[l16 as u32], 2.0);
    assert_eq!(s.changes["sp1"].line_credit(f, h, l16), None);
    assert_eq!(s.changes["sp1"].line_credit(f, h, l8).as_deref(), Some("b2b2b2b"));
}
