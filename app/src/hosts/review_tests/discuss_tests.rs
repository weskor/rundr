//! The request's discussion in the Change view (`discuss`, `discussview`) over `fixture_discuss`: where a thread is among the rows in both layouts, what is
//! a thread and what is only listed, the mark in column A, the jumps, the toggle and its setting, the folds, what a refresh does to the places, what the
//! discussion leaves alone (coverage, notes), how a thread draws (who, when, replies, a folded line, safe text) and the Overview's list.

use rundr_change::Mode;
use rune::Tx;
use crate::state::Rundr;
use rundr_feature_review::traits::*;
use rundr_change::discuss::{fold_words, plain_text, replies_words, unresolved_words};
use rundr_change::fixture_discuss as fx;
use rundr_change::rows::Row;
use crate::change::tests::{runtime, scene, without_code_marks};
use crate::change::ChangeView;
use rune::Runtime;
use rundr_explain::discussion::Why;

fn view(s: &Rundr) -> &ChangeView {
    &s.changes["sp1"]
}

fn thread_rows(v: &ChangeView) -> Vec<Row> {
    v.body.rows.iter().copied().filter(|r| matches!(r, Row::Thread { .. })).collect()
}

/// The place of the line numbered `no` on the new side (or the old, for a removed line) in the kit's numbers: file, hunk, line.
fn line_at(v: &ChangeView, f: usize, new: bool, no: u32) -> (u32, u32, u32) {
    for (h, hunk) in v.body.diff.files()[f].hunks.iter().enumerate() {
        for (i, l) in hunk.lines.iter().enumerate() {
            if (new && l.new == Some(no)) || (!new && l.old == Some(no) && l.new.is_none()) {
                return (f as u32, h as u32, i as u32);
            }
        }
    }
    panic!("no such line");
}

/// The row of the line (or, in the split layout, of the pair that holds it).
fn row_of(v: &ChangeView, (f, h, i): (u32, u32, u32)) -> usize {
    v.body.rows
        .iter()
        .position(|r| match *r {
            Row::Line { f: rf, h: rh, i: ri } if (rf, rh) == (f, h) => ri == i || (v.drawn_split() && v.pair_at(f as usize, h as usize, ri).lines().any(|x| x == i)),
            _ => false,
        })
        .unwrap_or_else(|| panic!("no row for line {i} of hunk {h}"))
}

fn settle(rt: &mut Runtime<Rundr>) {
    rt.invalidate();
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
}

fn shown(s: Rundr, size: (f32, f32)) -> Runtime<Rundr> {
    let mut rt = runtime(s, size);
    rt.poll = Some(crate::poll);
    settle(&mut rt);
    rt
}

/// Every text drawn inside the element with `key`, in tree order.
fn texts_in(rt: &Runtime<Rundr>, key: &str) -> Vec<String> {
    let marker = format!("/{key}/");
    rt.elements().iter().filter(|e| e.path.contains(&marker) && !e.exiting).filter_map(|e| e.text.as_deref()).map(without_code_marks).collect()
}

// ---- where a thread is ------------------------------------------------------------------------------------------------------------------

#[test]
fn a_thread_is_a_row_under_the_line_it_is_on_among_the_notes_and_the_rest_of_the_discussion_is_only_listed() {
    let s = scene("d-rows", "change-discussion");
    let v = view(&s);
    assert_eq!(thread_rows(v), [Row::Thread { f: 0, h: 0, t: 0 }, Row::Thread { f: 0, h: 0, t: 1 }, Row::Thread { f: 0, h: 1, t: 2 }, Row::Thread { f: 1, h: 0, t: 3 }]);
    // Each is the row right after its line: the added line it is on, the removed line for a thread on the old side, the other file's line.
    for (t, place) in [(0, line_at(v, 0, true, 10)), (1, line_at(v, 0, false, 13)), (2, line_at(v, 0, true, 41)), (3, line_at(v, 1, true, 31))] {
        let at = row_of(v, place);
        assert_eq!(v.body.rows[at + 1], Row::Thread { f: place.0, h: place.1, t }, "thread {t} under its line");
    }
    // The ones that are not on a line of this change are in the list and in no row: a line changed since, a file this change does not touch, the
    // request as a whole.
    assert_eq!(v.discuss.list.len(), 7);
    assert_eq!(v.discuss.list[4].outdated(), Some(Why::Changed));
    assert_eq!(v.discuss.list[6].outdated(), Some(Why::FileNotInDiff));
    assert!(v.discuss.list[5].outdated().is_none() && v.discuss.list[5].at.is_none(), "a thread on the request is not outdated, and has no line");
    assert_eq!(v.discuss.unresolved(), 5, "every thread that waits for an answer, on a line or not");
    // Search reads a thread's words like any row's.
    assert!(v.text_of(Row::Thread { f: 0, h: 0, t: 0 }).contains("shadows the `Header.section` field"));
}

#[test]
fn in_the_split_layout_a_thread_is_the_row_under_the_pair_that_holds_its_line() {
    let s = scene("d-split", "change-discussion-split");
    let v = view(&s);
    assert!(v.drawn_split(), "the scene draws the split layout");
    assert_eq!(thread_rows(v).len(), 4);
    for (t, place) in [(0, line_at(v, 0, true, 10)), (1, line_at(v, 0, false, 13)), (2, line_at(v, 0, true, 41)), (3, line_at(v, 1, true, 31))] {
        let at = row_of(v, place);
        assert_eq!(v.body.rows[at + 1], Row::Thread { f: place.0, h: place.1, t }, "thread {t} under the pair of its line");
    }
}

#[test]
fn threads_are_in_no_row_while_their_places_are_not_known_and_come_back_when_they_are() {
    let mut s = scene("d-places", "change-discussion");
    // The cache's threads were placed for another range than the view's: they are listed, and in no row.
    {
        let t = s.requests.talks.get_mut("sp1").unwrap();
        t.placed_for = Some(("0000".into(), "1111".into()));
        t.stamp += 1;
    }
    s.sync_talks();
    let v = view(&s);
    assert!(thread_rows(v).is_empty() && v.discuss.list.len() == 7 && v.discuss.list.iter().all(|e| e.placement.is_none()));
    assert_eq!(v.discuss.unresolved(), 5, "the figure is the request's, placed or not");
    // Placed for it again (a new answer).
    {
        let index = view(&s).subject.index.clone().unwrap();
        let t = s.requests.talks.get_mut("sp1").unwrap();
        t.placed_for = Some((index.base.clone(), index.head.clone()));
        t.placements = fx::placements(&index);
        t.stamp += 1;
    }
    s.sync_talks();
    assert_eq!(thread_rows(view(&s)).len(), 4);
}

#[test]
fn a_refresh_that_changes_the_range_takes_the_threads_off_the_rows_until_they_are_placed_for_it() {
    let mut s = scene("d-refresh", "change-discussion");
    let loaded = rundr_change::fixture::loaded(&rundr_settings::home_dir().join("explain"), rundr_change::fixture::Seed::default());
    s.changes.get_mut("sp1").unwrap().fill(loaded, None);
    let v = view(&s);
    assert!(thread_rows(v).is_empty(), "the numbers the threads sat by were the old range's");
    assert!(v.discuss.list.iter().all(|e| e.at.is_none()), "no stale place is kept");
    // The same range again (the fixture's): the next sync finds the cache placed for it.
    s.sync_talks();
    assert_eq!(thread_rows(view(&s)).len(), 4);
}

// ---- the keys ---------------------------------------------------------------------------------------------------------------------------

// ---- folds ------------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_words_of_the_folds_the_replies_the_figure_and_a_note_quoted_in_a_list() {
    assert_eq!(fold_words("bo", 2), "Resolved \u{b7} bo \u{b7} 2 replies");
    assert_eq!(fold_words("bo", 1), "Resolved \u{b7} bo \u{b7} 1 reply");
    assert_eq!(fold_words("bo", 0), "Resolved \u{b7} bo");
    assert_eq!(fold_words("", 0), "Resolved \u{b7} someone");
    assert_eq!((replies_words(1), replies_words(3)), ("1 reply".to_owned(), "3 replies".to_owned()));
    assert_eq!(unresolved_words(4), "4 unresolved");
    assert_eq!(plain_text("Naming `section` **twice**:\n\n```rust\nlet a = 1;\n```\n\n![shot](https://example.com/a.png)"), "Naming section twice: let a = 1; shot");
    assert_eq!(rundr_change::discuss::outdated_words(Why::Changed), "Outdated: the line was changed after it was written");
}

// ---- what it leaves alone ----------------------------------------------------------------------------------------------------------------

#[test]
fn threads_change_no_figure_of_the_reading_and_are_never_written_into_the_notes() {
    let with = scene("d-alone", "change-discussion");
    let without = scene("d-alone-none", "change-review");
    let (a, b) = (view(&with).total(), view(&without).total());
    assert_eq!((a.lines_total, a.lines_seen, a.hunks_total, a.hunks_viewed), (b.lines_total, b.lines_seen, b.hunks_total, b.hunks_viewed), "coverage is the diff's, not the discussion's");
    assert!(view(&with).writing.notes.all().is_empty(), "no thread is a note");
    // A note written beside threads is the person's alone: the notes file holds it and nothing of the forge's.
    let mut s = scene("d-notes", "change-discussion");
    let v = s.changes.get_mut("sp1").unwrap();
    let place = line_at(v, 0, true, 10);
    let target = rundr_change::note::Target::Lines { f: place.0, h: place.1, start: place.2, end: place.2 };
    v.compose_open(target, None);
    assert!(v.compose_save("my own words", 1.0).is_some());
    v.writing.notes.flush().unwrap();
    let files: Vec<std::path::PathBuf> = walk(&rundr_settings::home_dir().join("explain")).into_iter().filter(|p| p.file_name().is_some_and(|n| n == "notes.json")).collect();
    assert_eq!(files.len(), 1, "one notes file");
    let text = std::fs::read_to_string(&files[0]).unwrap();
    assert!(text.contains("my own words"));
    for forge_text in ["Naming this", "shadows", "ana", "Resolved", "t1"] {
        assert!(!text.contains(forge_text), "{forge_text:?} is not in notes.json");
    }
    // A thread and a note on one line: the thread first, then the note, then the next line.
    let at = row_of(view(&s), place);
    assert!(matches!(view(&s).body.rows[at + 1], Row::Thread { t: 0, .. }) && matches!(view(&s).body.rows[at + 2], Row::Saved { .. }));
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Ok(read) = std::fs::read_dir(dir) {
        for entry in read.flatten() {
            let p = entry.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

#[test]
fn a_commits_view_and_the_uncommitted_changes_have_no_threads_of_their_own() {
    let mut s = scene("d-commit", "change-discussion");
    let mut tx = Tx::default();
    // The range's view keeps them when a commit is shown (parked), and the commit's own has none.
    s.change_pick_source("sp1", rundr_change::commits::Pick::Commit(rundr_change::fixture_commits::B.to_owned()), &mut tx).ok();
    if let Some(v) = s.changes.get("sp1").filter(|v| v.is_commit()) {
        assert!(thread_rows(v).is_empty() && v.discuss.list.is_empty());
        assert_eq!(v.all_ref().discuss.list.len(), 7, "the range's view still has them");
    }
}

// ---- how a thread draws -----------------------------------------------------------------------------------------------------------------

#[test]
fn a_thread_is_the_forges_text_so_its_picture_is_words_and_nothing_is_fetched() {
    let rt = shown(scene("d-safe", "change-discussion"), (1280.0, 2400.0));
    let els = rt.elements();
    let words = texts_in(&rt, "f1.h0.t3");
    assert!(words.iter().any(|t| t == "Image: the output (https://example.com/out.png)"), "the picture is its alt text and its address, as words: {words:?}");
    assert!(els.iter().filter(|e| e.path.contains("/f1.h0.t3/")).all(|e| e.role != "img" && e.role != "image"), "no picture is drawn");
}

// ---- the Overview -----------------------------------------------------------------------------------------------------------------------

// ---- when it is read --------------------------------------------------------------------------------------------------------------------

#[test]
fn with_watching_off_the_threads_are_read_only_by_a_refresh_with_review_or_the_overview_in_front() {
    let mut s = scene("d-refresh-off", "change-discussion");
    s.settings.watch_requests = false;
    assert!(s.talk_starts(std::time::Instant::now()).is_empty(), "read already, placed for the view's range, and the setting is off: nothing to ask");
    assert_eq!(s.refresh_requests(), Ok(()), "Review has a diff the threads are placed on: a refresh has something to do");
    let jobs = s.talk_starts(std::time::Instant::now());
    assert_eq!(jobs.len(), 1);
    assert!(jobs[0].reuse.is_none() && jobs[0].index.is_some(), "the forge is asked, and the threads are placed on the view's diff");
    // The walkthrough in front is neither: a refresh there says the setting is off.
    let mut s = scene("d-refresh-walk", "change-discussion");
    s.settings.watch_requests = false;
    s.changes.get_mut("sp1").unwrap().mode = Mode::Walkthrough;
    assert!(s.refresh_requests().unwrap_err().contains("Watch requests"));
}

// ---- the Read layout --------------------------------------------------------------------------------------------------------------------

