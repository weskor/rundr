//! The Diff options (hide whitespace changes, wrap lines) and the file ticks over `fixture_ws`: the rows they make, what they leave alone (the hunk
//! ids and what is stored), the figures, and what a refresh carries of the files that were viewed.

use super::fixture_ws::{self, DEPTH, LAYOUT, RENDER, Reading, TABLE};
use super::rows::{self, Row};
use super::tests::home;
use super::*;
use rundr_explain::coverage::Tick;

const RENDER_F: usize = 0;
const LAYOUT_F: usize = 1;
const TABLE_F: usize = 2;

fn ws_view(name: &str, reading: Reading) -> ChangeView {
    let root = home(name).join("explain");
    let _ = std::fs::remove_dir_all(&root);
    ChangeView::ready(1, fixture_ws::loaded(&root, reading), None)
}

fn at(v: &ChangeView, row: Row) -> usize {
    v.rows.iter().position(|r| *r == row).unwrap_or_else(|| panic!("no row {row:?}"))
}

fn lines(v: &ChangeView, f: u32, h: u32) -> Vec<u32> {
    v.rows
        .iter()
        .filter_map(|r| match *r {
            Row::Line { f: rf, h: rh, i } if (rf, rh) == (f, h) => Some(i),
            _ => None,
        })
        .collect()
}

fn ids(v: &ChangeView) -> Vec<String> {
    v.index.as_ref().unwrap().files.iter().flat_map(|f| f.hunks.iter().map(|h| h.id.clone())).collect()
}

/// Lets what is in view stay for the dwell: every row of the view is on screen.
fn read_all(v: &mut ChangeView) {
    v.visible = 0..v.rows.len();
    v.watch(true, 0.0, 0.6);
    v.watch(true, 0.7, 0.6);
}

#[test]
fn the_fixture_has_the_whitespace_changes_its_doc_says() {
    let v = ws_view("ws-fixture", Reading::Nothing);
    let sum = v.cover.summary();
    assert_eq!((sum.total.lines_total, sum.total.hunks_total), (22, 5));
    let index = v.index.as_ref().unwrap();
    assert_eq!(index.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), [RENDER, LAYOUT, TABLE]);
    assert_eq!(rundr_explain::coverage::excluded_lines(index).values().map(|s| s.len()).sum::<usize>(), 17);
    assert_eq!(fixture_ws::long_line().chars().count(), 300);
}

#[test]
fn the_kit_s_lines_and_the_index_s_agree_on_which_changes_are_whitespace_only() {
    let v = ws_view("ws-agree", Reading::Nothing);
    let index = v.index.as_ref().unwrap();
    let excluded = rundr_explain::coverage::excluded_lines(index);
    for (f, file) in v.diff.files().iter().enumerate() {
        for (h, hunk) in file.hunks.iter().enumerate() {
            let id = &index.files[f].hunks[h].id;
            let mine: std::collections::BTreeSet<u32> = rows::classify_kit(hunk).iter().enumerate().filter(|(_, w)| **w != Ws::No).map(|(i, _)| i as u32).collect();
            assert_eq!(&mine, excluded.get(id).unwrap_or(&Default::default()), "{} hunk {h}", file.path());
        }
    }
}

#[test]
fn a_crlf_line_and_its_lf_twin_are_a_pair_in_the_kit_s_hunk_too() {
    let patch = "diff --git a/a.txt b/a.txt\nindex 1111111..2222222 100644\n--- a/a.txt\n+++ b/a.txt\n@@ -1,2 +1,2 @@\n keep\n-one\r\n+one\n";
    let files = rune_kit::diff::parse(patch);
    assert_eq!(rows::classify_kit(&files[0].hunks[0]), [Ws::No, Ws::Pair(2), Ws::Pair(1)]);
}

#[test]
fn hiding_whitespace_makes_a_pair_one_row_and_folds_a_hunk_of_nothing_else_to_one_bar() {
    let mut v = ws_view("ws-rows", Reading::Nothing);
    assert_eq!(lines(&v, 0, 0), (0..16).collect::<Vec<_>>(), "shown: every line is a row");
    assert!(v.rows.contains(&Row::Hunk { f: 0, h: 1 }));
    assert!(v.set_hide_whitespace(true));
    // The four removed lines of the reindented block are drawn with their added twins: those twins are the rows.
    assert_eq!(lines(&v, 0, 0), [0, 1, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
    assert_eq!(v.quiet_class(0, 0, 6), Ws::Pair(2));
    assert_eq!(v.quiet_class(0, 0, 14), Ws::Blank, "an added blank line is quiet too");
    assert_eq!(v.quiet_class(0, 0, 12), Ws::No, "a real change is not");
    assert!(v.line_hidden(0, 0, 3) && !v.line_hidden(0, 0, 7));
    // The second hunk is whitespace only from end to end: one bar, no header, no lines.
    assert!(v.rows.contains(&Row::Ws { f: 0, h: 1 }));
    assert!(!v.rows.contains(&Row::Hunk { f: 0, h: 1 }) && lines(&v, 0, 1).is_empty());
    assert_eq!(v.ws_text(0, 1), "whitespace only \u{b7} 4 lines");
    assert!(v.rows.contains(&Row::Ws { f: 1, h: 0 }), "layout.rs is one such hunk");
    assert!(v.rows.contains(&Row::Hunk { f: 2, h: 0 }), "table.rs has a real change: nothing folds");
    // It opens like the bar of unmodified lines: Enter, and the hunk is there as it is, its pairs still single rows.
    v.cursor = at(&v, Row::Ws { f: 0, h: 1 });
    v.open_at_cursor(&mut Tx::default()).unwrap();
    assert!(!v.rows.contains(&Row::Ws { f: 0, h: 1 }));
    assert_eq!(v.rows[v.cursor], Row::Hunk { f: 0, h: 1 }, "the cursor is on the header that took its place");
    assert_eq!(lines(&v, 0, 1), [0, 1, 4, 5, 6]);
    // Shown again: all of it is back, and what was opened is forgotten.
    assert!(v.set_hide_whitespace(false));
    assert_eq!(lines(&v, 0, 1), (0..7).collect::<Vec<_>>());
    assert!(!v.set_hide_whitespace(false), "no change: nothing to do");
}

#[test]
fn a_hunk_with_a_note_or_the_selection_is_not_folded() {
    let mut v = ws_view("ws-note", Reading::Nothing);
    v.set_hide_whitespace(true);
    assert!(v.rows.contains(&Row::Ws { f: 0, h: 1 }));
    v.selection = Some(select::Selection::at(0, 1, 4));
    v.rebuild_rows();
    assert!(v.rows.contains(&Row::Hunk { f: 0, h: 1 }) && !v.rows.contains(&Row::Ws { f: 0, h: 1 }), "what the person has selected stays in sight");
    v.selection = None;
    v.rebuild_rows();
    assert!(v.rows.contains(&Row::Ws { f: 0, h: 1 }));
}

#[test]
fn toggling_changes_neither_the_hunk_ids_nor_the_stored_coverage_and_only_the_figures_move() {
    let mut v = ws_view("ws-ids", Reading::Nothing);
    let (before_ids, before_cov, before_sum) = (ids(&v), v.cover.file().clone(), v.cover.summary().clone());
    assert_eq!((before_sum.total.lines_total, before_sum.excluded), (22, 0));
    v.set_hide_whitespace(true);
    assert_eq!(ids(&v), before_ids);
    assert_eq!(*v.cover.file(), before_cov);
    assert!(!v.cover.unsaved(), "nothing is due to be written");
    let hidden = v.cover.summary().clone();
    assert_eq!((hidden.total.lines_total, hidden.total.hunks_total, hidden.excluded), (5, 3, 17), "the 17 are in no total");
    assert_eq!(hidden.files_total, 2, "layout.rs has nothing left to read: it is not one of the files");
    v.set_hide_whitespace(false);
    assert_eq!(*v.cover.summary(), before_sum, "off again: the same figures, from the same coverage");
}

#[test]
fn whitespace_only_lines_are_not_marked_seen_by_dwell_while_hidden_and_come_back_unseen() {
    let mut v = ws_view("ws-dwell", Reading::Nothing);
    v.set_hide_whitespace(true);
    read_all(&mut v);
    let cov = v.cover.file().clone();
    assert_eq!(cov.hunks.values().map(|h| h.seen.clone()).collect::<Vec<_>>().concat().len(), 5, "the five real changed lines, and nothing for the 17");
    let render = &v.index.as_ref().unwrap().files[RENDER_F];
    assert_eq!(cov.hunks[&render.hunks[0].id].seen, [11, 12, 13], "the removed truncate and the two lines that replace it");
    assert!(!cov.hunks.contains_key(&render.hunks[1].id), "the whitespace-only hunk has no entry at all");
    assert_eq!((v.total().lines_seen, v.total().lines_total), (5, 5));
    // Every line that counts is seen, and the file is not viewed by that (nor folded: dwell never does either).
    assert_eq!(v.tick(RENDER_F), None);
    assert!(!v.diff.collapsed(RENDER_F));
    // Shown again, the 17 are in the totals and nobody has seen them.
    v.set_hide_whitespace(false);
    assert_eq!((v.total().lines_seen, v.total().lines_total), (5, 22));
    assert_eq!(v.tick(RENDER_F), None, "and it was never viewed");
    assert!(!v.line_seen(0, 0, 6));
}

#[test]
fn m_on_a_whitespace_only_hunk_marks_nothing_while_it_is_hidden_and_the_whole_hunk_when_shown() {
    let mut v = ws_view("ws-mark", Reading::Nothing);
    v.set_hide_whitespace(true);
    v.cursor = at(&v, Row::Ws { f: 0, h: 1 });
    let before = v.cover.file().clone();
    v.mark(false, 1.0, &mut Tx::default()).unwrap();
    assert_eq!(*v.cover.file(), before);
    assert!(!v.cover.unsaved());
    v.set_hide_whitespace(false);
    v.cursor = at(&v, Row::Hunk { f: 0, h: 1 });
    v.mark(false, 2.0, &mut Tx::default()).unwrap();
    assert_eq!(v.hunk_figures(0, 1).map(|t| (t.viewed, t.tally.lines_seen)), Some((true, 4)));
}

#[test]
fn a_file_of_whitespace_changes_only_says_so_where_it_would_say_not_counted() {
    let mut v = ws_view("ws-file", Reading::Nothing);
    assert!(!v.file_quiet(LAYOUT_F));
    v.set_hide_whitespace(true);
    assert!(v.file_quiet(LAYOUT_F) && !v.file_quiet(RENDER_F) && !v.file_quiet(TABLE_F));
    assert_eq!(v.file_figures(LAYOUT_F), None);
}

#[test]
fn a_wrapped_line_is_one_row_for_the_cursor_the_selection_a_note_and_a_search() {
    let mut v = ws_view("ws-wrap", Reading::Nothing);
    let off = v.rows.clone();
    v.wrap = true;
    v.rows_rev += 1;
    assert_eq!(v.rows, off, "wrapping lays the text out, it adds no rows");
    let long = Row::Line { f: 0, h: 2, i: 1 };
    let i = at(&v, long);
    assert_eq!(v.text_of(long).chars().count(), 300, "the row's text is the whole line, not a visual line of it");
    // The search sees the whole line: a match late in it is on this row, at its byte offset.
    v.search.query = "of their rows".to_owned();
    let (hits, _) = v.hits(i);
    assert_eq!(hits.len(), 1);
    assert!(hits[0].col > 100, "past where a 100-column line would have wrapped");
    assert_eq!(v.matches().iter().filter(|m| m.row == i).count(), 1, "one match, on one row");
    // A selection of it is that one row, and a note under it follows that one row.
    v.selection = Some(select::Selection::at(0, 2, 1));
    assert!(v.selected(0, 2, 1) && !v.selected(0, 2, 0));
    let hunk = v.index.as_ref().unwrap().files[0].hunks[2].clone();
    v.notes.commit(&v.index.as_ref().unwrap().files[0], &hunk, notes::Scope::Lines { start: 1, end: 1 }, None, "wide", 1.0);
    v.rebuild_rows();
    let i = at(&v, long);
    assert!(matches!(v.rows[i + 1], Row::Saved { .. }), "the note sits under the logical line, once");
    assert_eq!(v.rows.len(), off.len() + 1);
    // The cursor moves a row at a time over it.
    v.cursor = i;
    assert_eq!(rows::line_down(v.rows.len(), v.cursor), i + 1);
}

#[test]
fn a_wrapped_line_is_estimated_as_tall_as_its_lines_in_the_text_column_and_the_margin_gives_way_to_the_cursor() {
    let mut v = ws_view("ws-tall", Reading::Nothing);
    v.wrap = true;
    v.scroll_box.set([900.0, 420.0]);
    let i = at(&v, Row::Line { f: 0, h: 2, i: 1 });
    let cols = ((900.0 - layout::text_x(view::ADV, v.gutter_digits(), layout::BAR, layout::CELLS_UNIFIED) - layout::TRAIL) / view::ADV).floor() as usize;
    let want = rows::wrapped_lines(&v.text_of(v.rows[i]), cols);
    assert!(want >= 3, "{want} lines of {cols} columns");
    assert_eq!(v.row_height(i), want as f32 * view::LINE_H);
    assert_eq!(v.row_height(at(&v, Row::Line { f: 0, h: 2, i: 0 })), view::LINE_H, "a short line is one");
    assert_eq!(v.row_height(0), view::FILE_H);
}

#[test]
fn ticking_a_file_marks_every_hunk_collapses_it_and_unticking_expands_it_and_takes_the_marks_back() {
    let mut v = ws_view("ws-tick", Reading::Nothing);
    let mut tx = Tx::default();
    assert_eq!(v.tick(RENDER_F), None);
    v.tick_file(RENDER_F, 1.0, &mut tx).unwrap();
    assert_eq!(v.tick(RENDER_F), Some(Tick::Viewed));
    assert!(v.diff.collapsed(RENDER_F));
    assert_eq!(v.rows.iter().filter(|r| r.file() == RENDER_F).collect::<Vec<_>>(), [&Row::File(0)], "its header and nothing else");
    assert_eq!(v.rows[v.cursor], Row::File(0));
    let render = v.index.as_ref().unwrap().files[RENDER_F].clone();
    assert!(render.hunks.iter().all(|h| v.cover.file().hunks[&h.id].marked));
    assert_eq!(v.cover.file().files[RENDER].digest, rundr_explain::coverage::file_digest(&render));
    assert_eq!((v.cover.summary().files_viewed, v.cover.summary().files_total), (1, 3));
    // Enter unfolds it without unticking.
    v.open_at_cursor(&mut tx).unwrap();
    assert!(!v.diff.collapsed(RENDER_F));
    assert_eq!(v.tick(RENDER_F), Some(Tick::Viewed));
    // The box again: unticked, and the marks are taken back (collapsed or not).
    v.tick_file(RENDER_F, 2.0, &mut tx).unwrap();
    assert_eq!(v.tick(RENDER_F), None);
    assert!(!v.diff.collapsed(RENDER_F));
    assert!(v.cover.file().hunks.is_empty() && v.cover.file().files.is_empty());
}

#[test]
fn a_file_read_through_by_dwell_alone_is_not_viewed_and_not_collapsed_until_m_or_the_box_ticks_it() {
    let mut v = ws_view("ws-dwell-tick", Reading::Nothing);
    let mut tx = Tx::default();
    let index = v.index.clone().unwrap();
    let table = &index.files[TABLE_F];
    assert!(v.cover.mark_seen(&index, table, &table.hunks[0], &[2], 1.0));
    assert_eq!(v.cover.summary().files["src/table.rs"].lines_seen, 1, "the line is seen");
    assert_eq!(v.tick(TABLE_F), None, "and the file is not viewed by it, whatever is seen");
    assert!(!v.diff.collapsed(TABLE_F), "no surprise jump while reading");
    assert!(!rundr_explain::coverage::all_viewed(table, &v.cover.file(), &v.cover.excluded()), "seen, not marked");
    assert!(!v.cover.file().files.contains_key(TABLE), "no entry is recorded for it");
    // The box: marks the hunks, collapses it, and it stays ticked.
    v.tick_file(TABLE_F, 2.0, &mut tx).unwrap();
    assert!(v.diff.collapsed(TABLE_F) && v.tick(TABLE_F) == Some(Tick::Viewed) && rundr_explain::coverage::all_viewed(table, &v.cover.file(), &v.cover.excluded()));
    assert!(v.cover.file().files.contains_key(TABLE));
}

#[test]
fn a_file_that_is_not_counted_has_no_box_to_press() {
    let mut v = ChangeView::ready(1, super::tests::loaded(), None);
    let lock = v.diff.file_index(fixture::LOCK).unwrap();
    assert_eq!(v.tick(lock), None);
    assert_eq!(v.file_figures(lock), None, "the header draws the box only for a file that has figures");
    assert!(v.tick_file(lock, 1.0, &mut Tx::default()).unwrap_err().contains("not counted"));
    assert!(v.cover.file().files.is_empty());
}

#[test]
fn a_refresh_keeps_a_file_whose_hunks_are_the_same_ticked_and_folded_and_opens_the_one_that_changed_with_the_old_reading_kept() {
    let root = home("ws-carry").join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut tx = Tx::default();
    let mut v = ChangeView::ready(1, fixture_ws::loaded(&root, Reading::Nothing), None);
    v.tick_file(RENDER_F, 1.0, &mut tx).unwrap();
    v.tick_file(TABLE_F, 1.0, &mut tx).unwrap();
    // layout.rs: ticked too (its one hunk), and a note on it.
    let index = v.index.clone().unwrap();
    let layout = &index.files[LAYOUT_F];
    v.tick_file(LAYOUT_F, 1.0, &mut tx).unwrap();
    assert_eq!(v.tick(LAYOUT_F), Some(Tick::Viewed));
    v.cover.flush().unwrap();
    let old_digest = rundr_explain::coverage::file_digest(layout);
    let (cover, notes) = (v.cover.clone(), v.notes.clone());
    // The next range: a commit edited layout.rs (a second hunk) and added a file.
    let carried = Left { cover: &cover, notes: &notes, draft: "", now: 5.0 };
    v.fill_carrying(fixture_ws::pushed(&root), None, Some(carried));
    let files = v.index.as_ref().unwrap().files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>();
    assert_eq!(files, [RENDER, LAYOUT, TABLE, DEPTH]);
    let f = |path: &str| v.diff.file_index(path).unwrap();
    // The same hunks: still ticked, and folded.
    for path in [RENDER, TABLE] {
        assert_eq!(v.tick(f(path)), Some(Tick::Viewed), "{path}");
        assert!(v.diff.collapsed(f(path)), "{path}");
    }
    // The one with another hunk: "Changed", open, its box empty; the hunk that is the same keeps what was read, the new one has not been.
    let l = f(LAYOUT);
    assert_eq!(v.tick(l), Some(Tick::Changed));
    assert!(!v.diff.collapsed(l));
    assert_eq!(v.hunk_figures(l, 0).map(|t| (t.viewed, t.tally.lines_seen)), Some((true, 4)), "the hunk whose id did not change is as it was");
    assert_eq!(v.hunk_figures(l, 1).map(|t| (t.viewed, t.tally.lines_seen)), Some((false, 0)), "the new hunk is unseen");
    assert_eq!(v.cover.file().files[LAYOUT].digest, old_digest, "what was seen is what the digest says, so it differs from the file now");
    // A file that is new in the range has no badge and no entry.
    assert_eq!(v.tick(f(DEPTH)), None);
    assert!(!v.cover.file().files.contains_key(DEPTH));
    // The header's count: viewed of the files that count, and the changed.
    let s = v.cover.summary().clone();
    assert_eq!((s.files_viewed, s.files_total, s.files_changed), (2, 4, 1));
    // Written to the new session, whose folder is not the old one's.
    v.cover.flush().unwrap();
    let dir = paths::session_dir_in(&root, v.change.as_ref().unwrap()).unwrap();
    let stored = store::load_coverage(&dir).unwrap();
    assert_eq!(stored.files.keys().map(String::as_str).collect::<Vec<_>>(), [LAYOUT, RENDER, TABLE]);
    // Reading what is new in it and ticking again clears the badge.
    v.tick_file(l, 6.0, &mut Tx::default()).unwrap();
    assert_eq!(v.tick(l), Some(Tick::Viewed));
    assert_eq!(v.cover.summary().files_changed, 0);
    assert_eq!(v.cover.file().files[LAYOUT].digest, rundr_explain::coverage::file_digest(&v.index.as_ref().unwrap().files[LAYOUT_F]));
}

#[test]
fn a_changed_file_stays_changed_while_its_new_hunks_are_only_seen_and_is_viewed_again_when_they_are_marked() {
    let root = home("ws-carry-dwell").join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut v = ChangeView::ready(1, fixture_ws::loaded(&root, Reading::Nothing), None);
    let index = v.index.clone().unwrap();
    let layout = &index.files[LAYOUT_F];
    v.cover.toggle_marked(&index, layout, &[0], 1.0);
    assert_eq!(v.tick(LAYOUT_F), Some(Tick::Viewed), "its one hunk is marked");
    let (cover, notes) = (v.cover.clone(), v.notes.clone());
    v.fill_carrying(fixture_ws::pushed(&root), None, Some(Left { cover: &cover, notes: &notes, draft: "", now: 2.0 }));
    let l = v.diff.file_index(LAYOUT).unwrap();
    assert_eq!(v.tick(l), Some(Tick::Changed));
    let index = v.index.clone().unwrap();
    let layout = &index.files[l];
    v.cover.mark_seen(&index, layout, &layout.hunks[1], &[1], 3.0);
    assert_eq!(v.tick(l), Some(Tick::Changed), "seeing every line of the new hunk does not make the file viewed again");
    v.cover.toggle_marked(&index, layout, &[1], 4.0);
    assert_eq!(v.tick(l), Some(Tick::Viewed), "marking it does");
    assert!(!v.diff.collapsed(l), "marking a hunk does not collapse the file");
}

#[test]
fn files_carry_across_a_different_session_folder_and_a_view_that_is_not_the_same_coverage() {
    // The two ranges have different bases and heads, so each has its own folder; the carry is from the live coverage, not from a file.
    let root = home("ws-folders").join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut v = ChangeView::ready(1, fixture_ws::loaded(&root, Reading::Nothing), None);
    v.tick_file(TABLE_F, 1.0, &mut Tx::default()).unwrap();
    let old_dir = paths::session_dir_in(&root, v.change.as_ref().unwrap()).unwrap();
    let (cover, notes) = (v.cover.clone(), v.notes.clone());
    v.fill_carrying(fixture_ws::pushed(&root), None, Some(Left { cover: &cover, notes: &notes, draft: "", now: 2.0 }));
    let new_dir = paths::session_dir_in(&root, v.change.as_ref().unwrap()).unwrap();
    assert_ne!(old_dir, new_dir);
    assert!(!v.cover.is_same(&cover));
    assert_eq!(v.tick(v.diff.file_index(TABLE).unwrap()), Some(Tick::Viewed));
}

/// What `settings.json` of the test's home says.
pub(super) fn written() -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(crate::settings::file("settings.json")).expect("settings.json is written")).unwrap()
}

#[test]
fn each_option_is_a_command_that_writes_settings_json_and_every_view_takes_it() {
    let mut s = super::tests::scene("options-persist", "change-review");
    let root = home("options-persist").join("explain");
    // A second space with a view of its own: the options are the window's, not a view's.
    s.changes.insert("sp2".into(), ChangeView::ready(2, fixture_ws::loaded(&root, Reading::Nothing), None));
    s.change_chips.insert("sp2".into(), Chip { look: 3, session: Some(true), figure: None });
    let mut tx = Tx::default();
    let run = |s: &mut Rundr, args: serde_json::Value, tx: &mut Tx| s.run_as("change.option", args, false, tx);
    let both = |s: &Rundr| (s.changes["sp1"].hide_ws, s.changes["sp2"].hide_ws, s.changes["sp1"].wrap, s.changes["sp2"].wrap);
    assert_eq!(both(&s), (false, false, false, false));
    // Whitespace: a toggle by default, "on" and "off" by value.
    assert!(run(&mut s, serde_json::json!({ "name": "whitespace" }), &mut tx).get("error").is_none());
    assert_eq!(written()["change_hide_whitespace"], true);
    assert_eq!(both(&s), (true, true, false, false));
    assert_eq!(s.change_chips["sp2"].look, u64::MAX, "the chips of the spaces are read again: they were counted the other way");
    assert!(s.changes["sp2"].rows.contains(&Row::Ws { f: 0, h: 1 }), "the rows of a view that is not in front are made again too");
    run(&mut s, serde_json::json!({ "name": "whitespace", "value": "on" }), &mut tx);
    assert!(both(&s).0, "on is on, not a toggle");
    run(&mut s, serde_json::json!({ "name": "whitespace", "value": "off" }), &mut tx);
    assert_eq!((written()["change_hide_whitespace"].clone(), both(&s).0, both(&s).1), (serde_json::json!(false), false, false));
    // Wrap.
    run(&mut s, serde_json::json!({ "name": "wrap" }), &mut tx);
    assert_eq!((written()["change_wrap"].clone(), both(&s).2, both(&s).3), (serde_json::json!(true), true, true));
    run(&mut s, serde_json::json!({ "name": "wrap", "value": "toggle" }), &mut tx);
    assert_eq!(written()["change_wrap"], false);
    // The style: next, and by name; the Settings window's own key.
    run(&mut s, serde_json::json!({ "name": "style" }), &mut tx);
    assert_eq!(written()["change_style"], "bars");
    run(&mut s, serde_json::json!({ "name": "style", "value": "next" }), &mut tx);
    assert_eq!(written()["change_style"], "classic");
    run(&mut s, serde_json::json!({ "name": "style", "value": "next" }), &mut tx);
    assert_eq!(written()["change_style"], "fill");
    run(&mut s, serde_json::json!({ "name": "style", "value": "classic" }), &mut tx);
    assert_eq!((written()["change_style"].clone(), s.settings.change_style), (serde_json::json!("classic"), crate::settings::ChangeStyle::Classic));
    // What a person could get wrong is said, and nothing changes.
    for args in [serde_json::json!({ "name": "indent" }), serde_json::json!({ "name": "wrap", "value": "sometimes" }), serde_json::json!({ "name": "style", "value": "stripes" })] {
        assert!(run(&mut s, args.clone(), &mut tx)["error"].is_string(), "{args}");
    }
    assert_eq!((written()["change_style"].clone(), written()["change_wrap"].clone()), (serde_json::json!("classic"), serde_json::json!(false)));
    // What the file says is what the next window reads.
    let back = crate::settings::Settings::load(&crate::settings::file("settings.json")).unwrap();
    assert_eq!((back.change_hide_whitespace, back.change_wrap, back.change_style), (false, false, crate::settings::ChangeStyle::Classic));
}

#[test]
fn a_hand_edit_of_settings_json_is_taken_by_the_views_too() {
    let mut s = super::tests::scene("options-reload", "change-review");
    let mut tx = Tx::default();
    s.run_as("change.option", serde_json::json!({ "name": "wrap" }), false, &mut tx);
    assert!(s.changes["sp1"].wrap);
    // The file changes under the window (an editor, or the Settings window): the next look at it puts the settings into the views.
    std::thread::sleep(std::time::Duration::from_millis(20));
    let text = serde_json::to_string(&serde_json::json!({ "change_wrap": false, "change_hide_whitespace": true })).unwrap();
    std::fs::write(crate::settings::file("settings.json"), text).unwrap();
    s.reload_settings();
    assert!(!s.changes["sp1"].wrap && s.changes["sp1"].hide_ws);
}

#[test]
fn the_options_do_nothing_without_a_view_in_front_and_the_palette_and_the_keys_help_list_them() {
    let mut s = super::tests::scene("options-none", "change-review");
    let mut tx = Tx::default();
    s.close_change(&mut tx);
    let answer = s.run_as("change.option", serde_json::json!({ "name": "wrap" }), false, &mut tx);
    assert!(answer["error"].as_str().is_some_and(|e| e.contains("no Change view")), "{answer}");
    assert!(!s.settings.change_wrap);
    let palette: Vec<(String, String)> = crate::commands::palette_entries();
    for action in ["change.option:whitespace", "change.option:wrap", "change.option:style"] {
        assert!(palette.iter().any(|(_, a)| a == action), "{action} is in the palette");
        let (command, args) = crate::commands::parse_action(action).unwrap();
        assert_eq!(command.name, "change.option");
        assert!(args.get("name").is_some());
    }
    let listed: Vec<String> = keys::listing().into_iter().map(|(k, _)| k).collect();
    for key in ["space w", "space l", "space y"] {
        assert!(listed.contains(&key.to_owned()), "{key} is in the keys help");
    }
}
