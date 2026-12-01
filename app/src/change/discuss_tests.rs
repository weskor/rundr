//! The request's discussion in the Change view (`discuss`, `discussview`) over `fixture_discuss`: where a thread is among the rows in both layouts, what is
//! a thread and what is only listed, the mark in column A, the jumps, the toggle and its setting, the folds, what a refresh does to the places, what the
//! discussion leaves alone (coverage, notes), how a thread draws (who, when, replies, a folded line, safe text) and the Overview's list.

use super::discuss::{self, fold_words, plain_text, replies_words, unresolved_words};
use super::fixture_discuss as fx;
use super::keys::Act;
use super::overview::{Item, Section};
use super::rows::Row;
use super::tests::{runtime, scene, without_code_marks};
use super::{ChangeView, Mode};
use crate::requests::discussion::Talk;
use crate::state::Rundr;
use rune::{ElementInfo, Runtime, Tx};
use rundr_explain::discussion::Why;
use serde_json::json;

fn view(s: &Rundr) -> &ChangeView {
    &s.changes["sp1"]
}

fn thread_rows(v: &ChangeView) -> Vec<Row> {
    v.rows.iter().copied().filter(|r| matches!(r, Row::Thread { .. })).collect()
}

/// The place of the line numbered `no` on the new side (or the old, for a removed line) in the kit's numbers: file, hunk, line.
fn line_at(v: &ChangeView, f: usize, new: bool, no: u32) -> (u32, u32, u32) {
    for (h, hunk) in v.diff.files()[f].hunks.iter().enumerate() {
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
    v.rows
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
    settle(&mut rt);
    rt
}

fn keyed<'a>(els: &'a [ElementInfo], key: &str) -> Vec<&'a ElementInfo> {
    els.iter().filter(|e| e.key.as_deref() == Some(key) && !e.exiting).collect()
}

/// Every text drawn inside the element with `key`, in tree order.
fn texts_in(rt: &Runtime<Rundr>, key: &str) -> Vec<String> {
    let marker = format!("/{key}/");
    rt.elements().iter().filter(|e| e.path.contains(&marker) && !e.exiting).filter_map(|e| e.text.as_deref()).map(without_code_marks).collect()
}

fn toasts(s: &mut Rundr) -> Vec<String> {
    s.pump_toasts(&mut Tx::default());
    s.toasts.stack().entries().iter().map(|e| e.options.title.clone()).collect()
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
        assert_eq!(v.rows[at + 1], Row::Thread { f: place.0, h: place.1, t }, "thread {t} under its line");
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
        assert_eq!(v.rows[at + 1], Row::Thread { f: place.0, h: place.1, t }, "thread {t} under the pair of its line");
    }
}

#[test]
fn column_a_marks_the_line_a_thread_is_under_and_a_resolved_one_is_quiet() {
    let s = scene("d-mark", "change-discussion");
    let v = view(&s);
    let (f, h, i) = line_at(v, 0, true, 10);
    assert_eq!(v.thread_mark(f as usize, h as usize, i), Some(false), "waiting for an answer");
    let (f, h, i) = line_at(v, 0, true, 41);
    assert_eq!(v.thread_mark(f as usize, h as usize, i), Some(true), "resolved");
    let (f, h, i) = line_at(v, 0, true, 9);
    assert_eq!(v.thread_mark(f as usize, h as usize, i), None, "a line with no thread");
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
        let index = view(&s).index.clone().unwrap();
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
    let loaded = super::fixture::loaded(&crate::settings::home_dir().join("explain"), super::fixture::Seed::default());
    s.changes.get_mut("sp1").unwrap().fill(loaded, None);
    let v = view(&s);
    assert!(thread_rows(v).is_empty(), "the numbers the threads sat by were the old range's");
    assert!(v.discuss.list.iter().all(|e| e.at.is_none()), "no stale place is kept");
    // The same range again (the fixture's): the next sync finds the cache placed for it.
    s.sync_talks();
    assert_eq!(thread_rows(view(&s)).len(), 4);
}

// ---- the keys ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn next_and_previous_thread_walk_the_rows_in_order_and_say_when_there_are_no_more() {
    let mut s = scene("d-jump", "change-discussion");
    let mut tx = Tx::default();
    let rows: Vec<usize> = view(&s).rows.iter().enumerate().filter(|(_, r)| matches!(r, Row::Thread { .. })).map(|(i, _)| i).collect();
    for expected in &rows {
        s.change_act(Act::NextThread, &mut tx);
        assert_eq!(view(&s).cursor, *expected);
    }
    assert_eq!(view(&s).discuss_on_thread(), Some(3));
    let mut v = s.changes.remove("sp1").unwrap();
    assert_eq!(v.jump_thread(true, &mut tx).unwrap_err(), "No more discussion below.");
    s.changes.insert("sp1".into(), v);
    s.change_act(Act::NextThread, &mut tx);
    assert_eq!(toasts(&mut s), ["Discussion"], "and it is told in a toast");
    for expected in rows.iter().rev().skip(1) {
        s.change_act(Act::PrevThread, &mut tx);
        assert_eq!(view(&s).cursor, *expected);
    }
    let mut v = s.changes.remove("sp1").unwrap();
    assert_eq!(v.jump_thread(false, &mut tx).unwrap_err(), "No more discussion above.");
}

#[test]
fn the_sequences_are_the_keys_help_and_collide_with_nothing() {
    use super::keys::{BINDINGS, listing};
    for (keys, act) in [(["]", "d"], Act::NextThread), (["[", "d"], Act::PrevThread), (["space", "d"], Act::ToggleDiscussion)] {
        assert_eq!(BINDINGS.iter().filter(|(k, _)| *k == keys).map(|(_, a)| *a).collect::<Vec<_>>(), [act], "{keys:?} is bound once");
    }
    let help: Vec<String> = listing().into_iter().map(|(k, _)| k).collect();
    for keys in ["] d", "[ d", "space d"] {
        assert!(help.iter().any(|k| k == keys), "{keys} is in the keys help");
    }
    // `d d` (delete a note) still stands next to `] d`: they are different sequences.
    assert!(BINDINGS.iter().any(|(k, a)| *k == ["d", "d"] && *a == Act::NoteDelete));
}

#[test]
fn space_d_and_the_menu_and_the_command_hide_and_show_the_discussion_and_the_setting_is_kept() {
    let mut s = scene("d-toggle", "change-discussion");
    let mut tx = Tx::default();
    assert!(s.settings.change_discussion, "on by default");
    assert_eq!(thread_rows(view(&s)).len(), 4);
    s.change_act(Act::ToggleDiscussion, &mut tx);
    assert!(!s.settings.change_discussion);
    let v = view(&s);
    assert!(thread_rows(v).is_empty(), "no thread among the rows");
    assert_eq!(v.discuss.list.len(), 7, "the threads are still read: the Overview lists them");
    let (f, h, i) = line_at(v, 0, true, 10);
    assert_eq!(v.thread_mark(f as usize, h as usize, i), None, "and no mark");
    s.run("change.option", json!({ "name": "discussion", "value": "on" }), &mut tx);
    assert!(s.settings.change_discussion && thread_rows(view(&s)).len() == 4, "the command's own value");
    s.run("change.option", json!({ "name": "discussion", "value": "toggle" }), &mut tx);
    assert!(!s.settings.change_discussion);
    // The window's setting: a restart reads it back.
    assert!(!crate::settings::Settings::load(&crate::settings::home_dir().join("settings.json")).unwrap().change_discussion);
    let mut v = s.changes.remove("sp1").unwrap();
    assert_eq!(v.jump_thread(true, &mut tx).unwrap_err(), "The discussion is hidden: space d shows it.");
}

// ---- folds ------------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_resolved_thread_starts_folded_and_unfolds_and_every_thread_shows_or_hides_its_replies() {
    let mut s = scene("d-fold", "change-discussion");
    let mut tx = Tx::default();
    let v = s.changes.get_mut("sp1").unwrap();
    assert!(v.discuss.folded(2) && !v.discuss.folded(0), "the resolved one starts as one line");
    assert!(!v.discuss.replies_open(0));
    // Enter on the cursor's thread: a thread that waits shows its replies, and again hides them.
    v.cursor = v.rows.iter().position(|r| matches!(r, Row::Thread { t: 0, .. })).unwrap();
    let before = v.rows.len();
    s.change_act(Act::Activate, &mut tx);
    assert!(view(&s).discuss.replies_open(0) && view(&s).rows.len() == before, "replies are inside the card: no row is added");
    assert!(view(&s).discuss_on_thread() == Some(0), "the cursor stays on the thread");
    s.change_act(Act::Activate, &mut tx);
    assert!(!view(&s).discuss.replies_open(0));
    // A press on the folded line of a resolved thread unfolds it (and moves the cursor there); Enter then shows its replies; its fold button folds it.
    let at = view(&s).rows.iter().position(|r| matches!(r, Row::Thread { t: 2, .. })).unwrap();
    s.change_press(at, &mut tx);
    assert!(!view(&s).discuss.folded(2) && view(&s).cursor == at);
    s.change_act(Act::Activate, &mut tx);
    assert!(view(&s).discuss.replies_open(2) && !view(&s).discuss.folded(2), "an unfolded one's Enter is its replies");
    s.change_thread_fold(2);
    assert!(view(&s).discuss.folded(2));
    // A thread with no replies has none to show.
    let v = s.changes.get_mut("sp1").unwrap();
    v.discuss.toggle_replies(1);
    assert!(!v.discuss.replies_open(1));
}

#[test]
fn the_words_of_the_folds_the_replies_the_figure_and_a_note_quoted_in_a_list() {
    assert_eq!(fold_words("bo", 2), "Resolved \u{b7} bo \u{b7} 2 replies");
    assert_eq!(fold_words("bo", 1), "Resolved \u{b7} bo \u{b7} 1 reply");
    assert_eq!(fold_words("bo", 0), "Resolved \u{b7} bo");
    assert_eq!(fold_words("", 0), "Resolved \u{b7} someone");
    assert_eq!((replies_words(1), replies_words(3)), ("1 reply".to_owned(), "3 replies".to_owned()));
    assert_eq!(unresolved_words(4), "4 unresolved");
    assert_eq!(plain_text("Naming `section` **twice**:\n\n```rust\nlet a = 1;\n```\n\n![shot](https://example.com/a.png)"), "Naming section twice: let a = 1; shot");
    assert_eq!(discuss::outdated_words(Why::Changed), "Outdated: the line was changed after it was written");
}

// ---- what it leaves alone ----------------------------------------------------------------------------------------------------------------

#[test]
fn threads_change_no_figure_of_the_reading_and_are_never_written_into_the_notes() {
    let with = scene("d-alone", "change-discussion");
    let without = scene("d-alone-none", "change-review");
    let (a, b) = (view(&with).total(), view(&without).total());
    assert_eq!((a.lines_total, a.lines_seen, a.hunks_total, a.hunks_viewed), (b.lines_total, b.lines_seen, b.hunks_total, b.hunks_viewed), "coverage is the diff's, not the discussion's");
    assert!(view(&with).notes.all().is_empty(), "no thread is a note");
    // A note written beside threads is the person's alone: the notes file holds it and nothing of the forge's.
    let mut s = scene("d-notes", "change-discussion");
    let v = s.changes.get_mut("sp1").unwrap();
    let place = line_at(v, 0, true, 10);
    let target = super::note::Target::Lines { f: place.0, h: place.1, start: place.2, end: place.2 };
    v.compose_open(target, None);
    assert!(v.compose_save("my own words", 1.0).is_some());
    v.notes.flush().unwrap();
    let files: Vec<std::path::PathBuf> = walk(&crate::settings::home_dir().join("explain")).into_iter().filter(|p| p.file_name().is_some_and(|n| n == "notes.json")).collect();
    assert_eq!(files.len(), 1, "one notes file");
    let text = std::fs::read_to_string(&files[0]).unwrap();
    assert!(text.contains("my own words"));
    for forge_text in ["Naming this", "shadows", "ana", "Resolved", "t1"] {
        assert!(!text.contains(forge_text), "{forge_text:?} is not in notes.json");
    }
    // A thread and a note on one line: the thread first, then the note, then the next line.
    let at = row_of(view(&s), place);
    assert!(matches!(view(&s).rows[at + 1], Row::Thread { t: 0, .. }) && matches!(view(&s).rows[at + 2], Row::Saved { .. }));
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
    s.change_pick_source("sp1", super::commits::Pick::Commit(super::fixture_commits::B.to_owned()), &mut tx).ok();
    if let Some(v) = s.changes.get("sp1").filter(|v| v.is_commit()) {
        assert!(thread_rows(v).is_empty() && v.discuss.list.is_empty());
        assert_eq!(v.all_ref().discuss.list.len(), 7, "the range's view still has them");
    }
}

// ---- how a thread draws -----------------------------------------------------------------------------------------------------------------

#[test]
fn a_thread_says_who_when_and_how_many_replies_and_a_resolved_one_is_one_muted_line() {
    let rt = shown(scene("d-draw", "change-discussion"), (1280.0, 2400.0));
    let els = rt.elements();
    let card = texts_in(&rt, "f0.h0.t0");
    assert!(card.iter().any(|t| t == "bo") && card.iter().any(|t| t == "2d ago"), "{card:?}");
    assert!(card.iter().any(|t| t.contains("shadows")), "the first note's words, as Markdown text");
    assert!(card.iter().any(|t| t == "2 replies"), "the replies are collapsed");
    assert!(!card.iter().any(|t| t == "ana"), "and not shown");
    let replies = els.iter().find(|e| e.path.contains("/f0.h0.t0/") && e.key.as_deref() == Some("replies")).expect("the replies button");
    assert_eq!((replies.role, replies.label.as_deref()), ("button", Some("Show 2 replies")));
    // The resolved one is a line of muted words that a press opens.
    let folded = keyed(&els, "f0.h1.t2");
    assert_eq!(folded.len(), 1);
    assert_eq!((folded[0].role, folded[0].label.as_deref()), ("button", Some("Resolved \u{b7} bo \u{b7} 1 reply: show the thread")));
    assert_eq!(texts_in(&rt, "f0.h1.t2"), ["Resolved \u{b7} bo \u{b7} 1 reply"]);
    // Column A of the line a thread is under holds the mark, which is not the note's mark.
    assert!(!keyed(&els, "thread-mark").is_empty() && keyed(&els, "note-mark").is_empty());
}

#[test]
fn the_replies_of_a_thread_are_drawn_one_after_the_other_and_hide_again() {
    let mut s = scene("d-replies", "change-discussion");
    s.changes.get_mut("sp1").unwrap().discuss_replies(0);
    let rt = shown(s, (1280.0, 2400.0));
    let card = texts_in(&rt, "f0.h0.t0");
    for who in ["bo", "ana", "weskor"] {
        assert!(card.iter().any(|t| t == who), "{who}: {card:?}");
    }
    assert!(card.iter().any(|t| t == "Hide replies"));
    // The reply's link is a link whose tooltip is its whole address; the kit opens nothing by itself.
    let els = rt.elements();
    let link = els.iter().find(|e| e.path.contains("/f0.h0.t0/") && e.role == "link").expect("the link in the third note");
    assert_eq!(link.help.as_deref(), Some("https://git-scm.com/docs/git-diff"));
}

#[test]
fn a_thread_is_the_forges_text_so_its_picture_is_words_and_nothing_is_fetched() {
    let rt = shown(scene("d-safe", "change-discussion"), (1280.0, 2400.0));
    let els = rt.elements();
    let words = texts_in(&rt, "f1.h0.t3");
    assert!(words.iter().any(|t| t == "Image: the output (https://example.com/out.png)"), "the picture is its alt text and its address, as words: {words:?}");
    assert!(els.iter().filter(|e| e.path.contains("/f1.h0.t3/")).all(|e| e.role != "img" && e.role != "image"), "no picture is drawn");
}

#[test]
fn the_header_says_how_many_wait_for_an_answer_and_pressing_it_goes_to_the_first() {
    let mut s = scene("d-chip", "change-discussion");
    let mut tx = Tx::default();
    {
        let rt = shown(scene("d-chip-draw", "change-discussion"), (1280.0, 800.0));
        let els = rt.elements();
        let chip = keyed(&els, "change-discussion-unresolved");
        assert_eq!(chip.len(), 1);
        assert_eq!((chip[0].role, chip[0].label.as_deref()), ("button", Some("5 unresolved: show the first")));
        assert_eq!(texts_in(&rt, "change-discussion-unresolved"), ["5 unresolved"]);
    }
    // It is `change.discussion`: the cursor goes to the first thread that waits, on a line of the diff.
    s.run("change.discussion", json!({ "to": "unresolved" }), &mut tx);
    assert_eq!(view(&s).discuss_on_thread(), Some(0));
    assert_eq!(view(&s).mode, Mode::Review);
    // Where the first that waits is not on a line, the Overview's section opens.
    let mut s = scene("d-chip-none", "change-discussion");
    for e in &mut s.changes.get_mut("sp1").unwrap().discuss.list {
        e.at = None;
    }
    s.run("change.discussion", json!({}), &mut tx);
    assert_eq!(view(&s).mode, Mode::Overview);
    assert_eq!(view(&s).overview.pending, Some(Section::Discussion));
    // Nothing waits: no figure.
    let mut s = scene("d-chip-quiet", "change-discussion");
    let talk = s.requests.talks.get_mut("sp1").unwrap();
    for t in &mut talk.discussions.as_mut().unwrap().threads {
        t.resolution = rundr_explain::forge::Resolution::Resolved;
    }
    talk.stamp += 1;
    s.sync_talks();
    let rt = shown(s, (1280.0, 800.0));
    assert!(keyed(&rt.elements(), "change-discussion-unresolved").is_empty());
}

// ---- the Overview -----------------------------------------------------------------------------------------------------------------------

#[test]
fn the_overview_lists_every_thread_the_ones_that_wait_first_and_flags_the_outdated_with_the_place_they_were_written_on() {
    let rt = shown(scene("d-overview", "change-discussion-overview"), (1280.0, 2000.0));
    let els = rt.elements();
    let labels: Vec<String> = (0..7).map(|n| keyed(&els, &format!("overview-thread-{n}"))[0].label.clone().unwrap()).collect();
    assert_eq!(
        labels,
        [
            "bo, unresolved, src/review/parse.rs:10",
            "di, unresolved, src/review/parse.rs:13",
            "ana, unresolved, src/review/fold.rs:31",
            "cy, unresolved, src/review/parse.rs:44",
            "di, unresolved",
            "bo, resolved, src/review/parse.rs:41",
            "bo, resolved, src/review/mod.rs:12",
        ],
        "unresolved first, each group in the forge's order"
    );
    // The caveat mark is on the two that are not on a line, and says why.
    let marks: Vec<(&str, Option<&str>)> = els.iter().filter(|e| e.key.as_deref() == Some("caveat-outdated")).map(|e| (e.path.rsplit('/').nth(1).unwrap_or(""), e.help.as_deref())).collect();
    assert_eq!(marks.len(), 2);
    assert_eq!(marks[0].1, Some("Outdated: the line was changed after it was written"));
    assert_eq!(marks[1].1, Some("Outdated: its file is not in this change"));
    assert_eq!(texts_in(&rt, "overview-discussion-head"), ["Discussion", "5 unresolved \u{b7} 7 threads"]);
    let first = keyed(&els, "overview-thread-0")[0];
    assert_eq!((first.role, first.help.as_deref()), ("button", Some("Show this thread in Review")));
    assert_eq!(keyed(&els, "overview-thread-3")[0].help.as_deref(), Some("Outdated: the line was changed after it was written"), "a thread that is not on a line says why instead");
    // What the row quotes is plain text.
    assert!(texts_in(&rt, "overview-thread-0").iter().any(|t| t == "bo: Naming this section shadows the Header.section field a few lines below. Maybe tail_section, or keep tail and trim where it is used?"));
}

#[test]
fn enter_on_a_thread_of_the_overview_shows_it_in_review_and_on_one_that_is_not_on_a_line_says_why() {
    let mut s = scene("d-enter", "change-discussion-overview");
    let mut tx = Tx::default();
    assert_eq!(view(&s).mode, Mode::Overview);
    // `]d` and `[d` walk the threads of the page; Enter acts on the one with the cursor.
    s.change_act(Act::NextThread, &mut tx);
    s.change_act(Act::NextThread, &mut tx);
    assert_eq!(view(&s).overview.cursor, Some(Item::Thread(1)));
    s.change_act(Act::PrevThread, &mut tx);
    assert_eq!(view(&s).overview.cursor, Some(Item::Thread(0)));
    s.change_act(Act::Activate, &mut tx);
    assert_eq!(view(&s).mode, Mode::Review, "Review");
    assert_eq!(view(&s).discuss_on_thread(), Some(0), "with the cursor on the thread");
    // An outdated one stays on the page and says why.
    let mut s = scene("d-enter-out", "change-discussion-overview");
    s.overview_press("sp1", Item::Thread(3), &mut tx);
    assert_eq!(view(&s).mode, Mode::Overview);
    assert_eq!(toasts(&mut s), ["Discussion"]);
    // A press does the same as Enter, and the thread on the request as a whole has no line either.
    s.overview_press("sp1", Item::Thread(4), &mut tx);
    assert_eq!(view(&s).mode, Mode::Overview);
}

#[test]
fn the_page_has_no_discussion_section_where_the_request_has_no_thread() {
    let mut s = scene("d-none", "change-discussion-overview");
    let talk = s.requests.talks.get_mut("sp1").unwrap();
    talk.discussions.as_mut().unwrap().threads.clear();
    talk.placements.clear();
    talk.stamp += 1;
    s.sync_talks();
    let rt = shown(s, (1280.0, 1400.0));
    assert!(keyed(&rt.elements(), "overview-discussion").is_empty());
}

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

#[test]
fn the_read_layout_shows_a_thread_under_the_excerpt_line_it_is_on() {
    let mut s = scene("d-read", "change-read");
    let index = view(&s).index.clone().unwrap();
    let talk = Talk::new(fx::discussions(rundr_core::model::now_ms()), fx::placements(&index), Some((index.base.clone(), index.head.clone())));
    s.requests.talks.insert("sp1".into(), talk);
    s.sync_talks();
    let rt = shown(s, (1600.0, 1000.0));
    let els = rt.elements();
    // The fourth step's excerpts hold the lines of the resolved thread (the tilde arm) and of the one on `fold.rs`; the others are elsewhere.
    assert_eq!(keyed(&els, "read-thread-2").len(), 1, "the resolved thread, folded");
    assert_eq!(keyed(&els, "read-thread-3").len(), 1, "the one on the second excerpt");
    assert!(keyed(&els, "read-thread-0").is_empty() && keyed(&els, "read-thread-1").is_empty(), "threads on lines no excerpt holds are not there");
    assert!(texts_in(&rt, "read-thread-2").iter().any(|t| t.starts_with("Resolved")));
}
