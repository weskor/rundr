//! The `next` view, in process: what its model side does (rows with no hunk headers, the cursor, the code view told what the model holds, the rules of
//! reading) and what it draws, read back from the elements of a frame in a window of a given size. The scenes are `next-*` (`scenes.rs`); what is
//! unchanged from the classic view (every rule of reading, the key grammar) is tested here through `next` as well, since a different drawing is where
//! those rules could silently stop holding.

use super::super::grammar::{Place, honours};
use super::super::keys::{Act, BINDINGS};
use super::super::rows::Row;
use super::super::tests::{press, runtime, scene};
use super::super::{ChangeView, Mode, dwell};
use super::DIFF_KEY;
use crate::state::Rundr;
use opencode_code_view::diff::RowLoc;
use rune::{Runtime, Tx};
use rune_kit::diff::Side;
use rundr_explain::coverage::Tick;

pub(super) fn view(s: &Rundr) -> &ChangeView {
    &s.changes["sp1"]
}

/// What the window does each frame of the clock: the models' poll, which brings the code view up to date.
pub(super) fn settle(s: &mut Rundr) {
    let mut tx = Tx::default();
    s.poll_change_at(1.0, &mut tx);
}

pub(super) fn next(name: &str, scene_name: &str) -> Rundr {
    let mut s = scene(name, scene_name);
    settle(&mut s);
    s
}

pub(super) fn at(s: &Rundr) -> Row {
    view(s).rows[view(s).cursor]
}

pub(super) fn act(s: &mut Rundr, act: Act) {
    let mut tx = Tx::default();
    s.change_act(act, &mut tx);
    settle(s);
}

/// A window of `w`×`h` over the scene, a few frames in.
pub(super) fn shown(name: &str, scene_name: &str, size: (f32, f32)) -> Runtime<Rundr> {
    let mut rt = runtime(next(name, scene_name), size);
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

pub(super) fn rect(rt: &Runtime<Rundr>, key: &str) -> [f32; 4] {
    let els = rt.elements();
    let found: Vec<_> = els.iter().filter(|e| e.key.as_deref() == Some(key)).collect();
    assert_eq!(found.len(), 1, "{key}: {} elements", found.len());
    found[0].rect
}

pub(super) fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key))
}

// ---- the setting -------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_setting_is_classic_unless_a_file_or_the_environment_says_next() {
    use crate::settings::{ChangesUi, Settings};
    assert_eq!(Settings::default().changes_ui, ChangesUi::Classic);
    assert_eq!(Settings::parse("{}").unwrap().changes_ui, ChangesUi::Classic, "a file from before the setting existed");
    assert_eq!(Settings::parse(r#"{"changes_ui": "next"}"#).unwrap().changes_ui, ChangesUi::Next);
    assert!(Settings::parse(r#"{"changes_ui": "newest"}"#).is_err());
    let next = Settings { changes_ui: ChangesUi::Next, ..Default::default() };
    assert!(next.text().contains(r#""changes_ui": "next""#), "{}", next.text());
    // The environment wins over the file, either way, and says nothing when it is not a view's name.
    assert_eq!(ChangesUi::parse("next"), Some(ChangesUi::Next));
    assert_eq!(ChangesUi::parse(" Classic "), Some(ChangesUi::Classic));
    assert_eq!(ChangesUi::parse("fancy"), None);
    assert!(Settings::default().change_next_wrap, "long lines wrap in the next view unless it is turned off");
}

#[test]
fn a_view_is_drawn_by_next_when_the_window_says_so_and_goes_back_when_it_stops() {
    let mut s = scene("switch", "change-review");
    let classic = view(&s).rows.len();
    assert!(!view(&s).next.on);
    s.settings.changes_ui = crate::settings::ChangesUi::Next;
    assert!(s.next_apply());
    assert!(view(&s).next.on && !view(&s).rows.iter().any(|r| matches!(r, Row::Hunk { .. })));
    s.settings.changes_ui = crate::settings::ChangesUi::Classic;
    assert!(s.next_apply());
    assert_eq!(view(&s).rows.len(), classic, "the classic rows are back, with their hunk headers");
}

// ---- rows, motions, the cursor -----------------------------------------------------------------------------------------------------------

#[test]
fn next_has_no_row_for_a_hunk_s_header_and_every_other_row_is_the_classic_view_s() {
    let classic = scene("rows-classic", "change-review");
    let c = view(&classic);
    let hunks = c.rows.iter().filter(|r| matches!(r, Row::Hunk { .. })).count();
    assert_eq!(hunks, 3, "the fixture has three hunks");
    let s = next("rows-next", "next-review");
    let v = view(&s);
    assert!(!v.rows.iter().any(|r| matches!(r, Row::Hunk { .. } | Row::Ws { .. } | Row::HiddenTests { .. })));
    let without: Vec<Row> = c.rows.iter().copied().filter(|r| !matches!(r, Row::Hunk { .. })).collect();
    assert_eq!(v.rows, without, "the same rows in the same order, less the hunks' headers");
}

#[test]
fn hunk_motions_land_on_the_first_row_of_a_hunk_where_the_classic_view_lands_on_its_header() {
    let mut s = next("hunks", "next-review");
    act(&mut s, Act::NextHunk);
    assert_eq!(at(&s), Row::Line { f: 0, h: 0, i: 0 });
    act(&mut s, Act::NextHunk);
    assert_eq!(at(&s), Row::Line { f: 0, h: 1, i: 0 });
    act(&mut s, Act::NextHunk);
    assert_eq!(at(&s), Row::Line { f: 1, h: 0, i: 0 }, "into the next file's first hunk");
    act(&mut s, Act::PrevHunk);
    assert_eq!(at(&s), Row::Line { f: 0, h: 1, i: 0 });
    act(&mut s, Act::Down);
    act(&mut s, Act::PrevHunk);
    assert_eq!(at(&s), Row::Line { f: 0, h: 1, i: 0 }, "from inside a hunk, its own start");
    // And the files: `]` and `[` go header to header, as they do in the classic view.
    act(&mut s, Act::NextFile);
    assert_eq!(at(&s), Row::File(1));
    act(&mut s, Act::PrevFile);
    assert_eq!(at(&s), Row::File(0), "from a header, the one before it");
}

#[test]
fn the_code_view_is_given_the_files_the_folds_the_cursor_and_what_is_collapsed_by_the_model() {
    let mut s = next("sync", "next-review");
    let v = view(&s);
    assert_eq!(v.next.doc.files().len(), v.diff.files().len());
    assert_eq!(v.next.doc.mark(), Some(RowLoc::File(0)), "the cursor starts on the first file's header");
    assert!(v.next.doc.collapsed(2) && v.next.doc.collapsed(3), "the lock file and the deleted file start folded, as they do in the model");
    assert_eq!(v.next.doc.gap_shown(0, 1), Some((0, 0)), "nothing of the run between the hunks is open");
    assert_eq!(v.next.doc.hidden(0, 1), Some(21));
    // The cursor moves: the mark follows, on a line by its place in its hunk and on a bar by its gap.
    act(&mut s, Act::Down);
    assert_eq!(view(&s).next.doc.mark(), Some(RowLoc::Gap { file: 0, gap: 0 }));
    act(&mut s, Act::Down);
    assert_eq!(view(&s).next.doc.mark(), Some(RowLoc::Line { file: 0, hunk: 0, line: 0 }));
    // Opening the bar under the cursor opens it in the code view too: the lines the model opened are the ones the code view shows.
    let mut tx = Tx::default();
    for _ in 0..16 {
        act(&mut s, Act::Down);
    }
    let bar = view(&s).rows.iter().position(|r| *r == Row::Bar { f: 0, gap: 1 }).unwrap();
    s.changes.get_mut("sp1").unwrap().move_to(bar, &mut tx);
    s.change_open_bar(0, 1, super::super::Open::Down, &mut tx);
    settle(&mut s);
    let (top, bottom) = view(&s).next.doc.gap_shown(0, 1).unwrap();
    assert_eq!((top, bottom), (20, 0), "twenty lines opened under the hunk above");
    assert_eq!(view(&s).next.doc.hidden(0, 1), Some(1));
}

#[test]
fn a_hunk_s_signature_is_the_faint_text_of_the_bar_above_it_and_a_hunk_without_one_says_nothing() {
    let s = next("section", "next-review");
    let v = view(&s);
    assert_eq!(v.next_section(0, 0).as_deref(), Some("pub fn read_header(text: &str) -> Option<Header> {"));
    assert_eq!(v.next_section(0, 1).as_deref(), Some("pub fn read_line(raw: &str) -> Option<Line> {"));
    assert_eq!(v.next_section(0, 2), None, "no hunk is there");
}

// ---- reading ---------------------------------------------------------------------------------------------------------------------------

/// The rows in sight, as the code view's layout reports them to the model.
fn in_sight(s: &mut Rundr, rows: std::ops::Range<usize>) {
    assert!(s.change_visible("sp1", rows));
}

#[test]
fn lines_are_seen_only_after_a_movement_and_the_dwell_and_the_code_view_dims_their_bars() {
    let dwell = dwell::line_secs();
    let mut s = next("dwell", "next-review");
    in_sight(&mut s, 0..9);
    let mut tx = Tx::default();
    // Opened and not touched: a minute in view marks nothing, whatever is on screen.
    for t in [0.0, dwell, 60.0] {
        s.poll_change_at(t, &mut tx);
    }
    assert_eq!(view(&s).total().lines_seen, 0);
    assert!(!view(&s).next.doc.seen(0, Side::New, 10) && !view(&s).next.doc.seen(0, Side::Old, 10));
    // A key the view uses starts it; the lines in view are due a dwell later and not before.
    assert!(press(&mut s, "j", &mut tx));
    s.poll_change_at(100.0, &mut tx);
    s.poll_change_at(100.0 + dwell - 0.001, &mut tx);
    assert_eq!(view(&s).total().lines_seen, 0, "just short of the dwell");
    s.poll_change_at(100.0 + dwell, &mut tx);
    assert_eq!(view(&s).total().lines_seen, 2, "the two changed lines in sight; the unchanged ones never count");
    // The two changed lines of the first hunk are the removed and the added `let (new, …)`: their bars are the ones that are dimmer.
    let d = &view(&s).next.doc;
    assert!(d.seen(0, Side::Old, 10) && d.seen(0, Side::New, 10));
    assert!(!d.seen(0, Side::New, 13) && !d.seen(0, Side::Old, 13), "the next two are not in sight, so not read");
    // Reading never views a file: that is the person's mark.
    assert_eq!(view(&s).tick(0), None);
    assert!(!view(&s).diff.collapsed(0));
}

#[test]
fn a_file_is_viewed_only_when_it_is_ticked_and_ticking_folds_it_and_the_code_view_with_it() {
    let dwell = dwell::line_secs();
    let mut s = next("viewed", "next-review");
    in_sight(&mut s, 0..40);
    let mut tx = Tx::default();
    assert!(press(&mut s, "j", &mut tx));
    s.poll_change_at(10.0, &mut tx);
    s.poll_change_at(10.0 + dwell, &mut tx);
    let all_seen = view(&s).total().lines_seen;
    assert!(all_seen > 0);
    assert_eq!(view(&s).tick(0), None, "every line of the file may be seen and the file is still not viewed");
    // `M` ticks the file under the cursor: viewed, folded to its header, and the code view folds it too.
    act(&mut s, Act::MarkFile);
    assert_eq!(view(&s).tick(0), Some(Tick::Viewed));
    assert!(view(&s).diff.collapsed(0) && view(&s).next.doc.collapsed(0));
    // Again: the mark comes off, the lines that were seen stay seen.
    let mut tx = Tx::default();
    let header = view(&s).rows.iter().position(|r| *r == Row::File(0)).unwrap();
    s.changes.get_mut("sp1").unwrap().move_to(header, &mut tx);
    act(&mut s, Act::MarkFile);
    assert_eq!(view(&s).tick(0), None);
    assert!(!view(&s).next.doc.collapsed(0));
    assert_eq!(view(&s).total().lines_seen, all_seen);
}

// ---- the drawing -----------------------------------------------------------------------------------------------------------------------

#[test]
fn the_bars_rows_and_controls_are_opencode_s_at_the_three_sizes() {
    for size in [(1000.0, 700.0), (1280.0, 800.0), (1600.0, 1000.0)] {
        let rt = shown("numbers", "next-review", size);
        let tag = format!("{size:?}");
        let card = rect(&rt, "change-card");
        // The pane: 8 pt from the window's edge, nothing between its bars but one hairline.
        let (header, toolbar) = (rect(&rt, "change-header"), rect(&rt, "chg-toolbar"));
        assert_eq!((header[3], toolbar[3]), (48.0, 48.0), "{tag}: the header and the toolbar are 48 high");
        assert_eq!(rect(&rt, "change-rule")[3], 1.0, "{tag}");
        assert_eq!(toolbar[1], header[1] + 48.0 + 1.0, "{tag}: the toolbar is right under the header's hairline");
        assert!((size.0 - (card[0] + card[2]) - 8.0).abs() < 0.5, "{tag}: 8 from the right edge of the window: {card:?}");
        // The controls: icon buttons are 28 high (36 wide alone, 80 in a pair), the tabs 28.
        for key in ["tab-overview", "tab-walkthrough", "tab-review", "change-menu", "change-close", "change-tree-toggle", "file-prev", "file-next", "change-layout"] {
            assert_eq!(rect(&rt, key)[3], 28.0, "{tag}: {key}");
        }
        assert_eq!(rect(&rt, "file-prev")[2], 36.0, "{tag}");
        assert_eq!(rect(&rt, "change-layout")[2], 80.0, "{tag}");
        // The diff: a file's header is 33 and a code row and a separator 24; the first row of code is right under them.
        let first = rect(&rt, "df0");
        assert_eq!(first[3], 33.0, "{tag}: the file header");
        assert_eq!(first[1], toolbar[1] + 48.0, "{tag}: it starts right under the toolbar");
        assert_eq!(rect(&rt, "df0.g0")[3], 24.0, "{tag}: the separator");
        assert_eq!(rect(&rt, "df0.g0")[1], first[1] + 33.0, "{tag}");
        for key in ["df0.c7", "df0.o10", "df0.n10"] {
            assert_eq!(rect(&rt, key)[3], 24.0, "{tag}: {key}");
        }
        // Nothing overlaps: every control of the toolbar is inside it.
        for key in ["change-tree-toggle", "file-prev", "file-next", "change-layout", "change-viewed"] {
            let r = rect(&rt, key);
            assert!(r[0] >= toolbar[0] && r[0] + r[2] <= toolbar[0] + toolbar[2] && r[1] >= toolbar[1] && r[1] + r[3] <= toolbar[1] + toolbar[3], "{tag}: {key} {r:?} in {toolbar:?}");
        }
    }
}

#[test]
fn the_header_is_three_tabs_a_title_and_at_the_right_the_menu_and_close_and_there_is_nothing_under_the_diff() {
    let rt = shown("header", "next-review", (1280.0, 800.0));
    let (o, w, r) = (rect(&rt, "tab-overview"), rect(&rt, "tab-walkthrough"), rect(&rt, "tab-review"));
    assert!(o[0] < w[0] && w[0] < r[0], "Overview, Walkthrough, Review: left to right");
    let title = rect(&rt, "change-title");
    assert!(title[0] > r[0] + r[2], "the title is after the tabs");
    let (menu, close) = (rect(&rt, "change-menu"), rect(&rt, "change-close"));
    assert!(menu[0] > title[0] + 40.0 && close[0] > menu[0], "the menu and close are at the right");
    let els = rt.elements();
    let texts = |key: &str| els.iter().filter(|e| e.key.as_deref() == Some(key)).filter_map(|e| e.text.clone()).collect::<Vec<_>>();
    assert_eq!(texts("count").first().map(String::as_str), Some("4"), "Review carries its file count, faint");
    // The classic view's sub-bar, key-hint footer and hunk rows are not drawn.
    for gone in ["change-subbar", "change-footer", "change-position", "change-mode", "change-files-viewed"] {
        assert!(!has(&rt, gone), "{gone} is gone");
    }
    assert!(!els.iter().any(|e| e.key.as_deref().is_some_and(|k| k.starts_with("f0.h"))), "no hunk rows");
    let card = rect(&rt, "change-card");
    let diff = rect(&rt, DIFF_KEY);
    assert!((diff[1] + diff[3] - (card[1] + card[3])).abs() < 0.5, "the diff runs to the pane's bottom edge: {diff:?} in {card:?}");
}

#[test]
fn the_tabs_press_through_to_the_modes_and_a_press_does_not_take_the_keys() {
    let mut rt = shown("tabs", "next-review", (1280.0, 800.0));
    for (tab, mode) in [("tab-walkthrough", Mode::Walkthrough), ("tab-overview", Mode::Overview), ("tab-review", Mode::Review)] {
        let r = rect(&rt, tab);
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.changes["sp1"].mode, mode, "{tab}");
        assert!(rt.elements().iter().all(|e| !e.focused), "{tab}: a tab leaves the keyboard where it was, with the view");
    }
}

/// Nothing holds the keyboard, as far as the view's keys go: no element is focused but the one focus rests on after a menu has closed (`host::SINK`), which takes
/// no key of its own.
pub(super) fn keyboard_free(rt: &Runtime<Rundr>) -> bool {
    rt.elements().iter().all(|e| !e.focused || e.key.as_deref() == Some(super::host::SINK))
}

/// A press and release in the middle of the element keyed `key`, then the frames the app needs to settle (what a person's click does).
pub(super) fn click(rt: &mut Runtime<Rundr>, key: &str) {
    let r = rect(rt, key);
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..8 {
        rt.frame(1.0 / 60.0);
    }
    settle(&mut rt.state);
    rt.invalidate();
    for _ in 0..8 {
        rt.frame(1.0 / 60.0);
    }
}

#[test]
fn every_entry_of_the_menu_is_there_and_the_keys_are_the_view_s_again_however_it_closes() {
    let mut rt = shown("menu", "next-review", (1280.0, 800.0));
    click(&mut rt, "change-menu");
    let els = rt.elements();
    let items: Vec<String> = els.iter().filter(|e| e.path.contains("popup-menu") && e.role.starts_with("menuitem")).filter_map(|e| e.label.clone()).collect();
    for want in ["Compare against\u{2026}", "Regenerate walkthrough\u{2026}", "Export notes", "Send review\u{2026}", "Diff options", "Keyboard shortcuts"] {
        assert!(items.iter().any(|l| l == want), "{want} is in the menu: {items:?}");
    }
    drop(els);
    // Escape closes it, and the view's keys work at once.
    rt.key(rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() });
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    assert!(!rt.state.next_menu_open());
    assert!(keyboard_free(&rt), "nothing holds the keyboard");
    let before = rt.state.changes["sp1"].cursor;
    let mut tx = Tx::default();
    assert!(press(&mut rt.state, "j", &mut tx));
    assert_eq!(rt.state.changes["sp1"].cursor, before + 1, "j is the view's");
    // A press on the button opens it again; a key the menu does not use closes it and goes to the view.
    click(&mut rt, "change-menu");
    assert!(rt.state.next_menu_open(), "the button opens the menu");
    assert!(!rt.state.change_has_keys(), "while it is open the view has no keys");
    rt.key(rune::KeyEvent { key: rune::Key::Text("j".into()), mods: rune::Mods::default() });
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    assert!(!rt.state.next_menu_open(), "j closes the menu");
    assert_eq!(rt.state.changes["sp1"].cursor, before + 2, "and is the view's");
    assert!(keyboard_free(&rt), "nothing holds the keyboard");
    // A press outside closes it and does nothing else.
    click(&mut rt, "change-menu");
    assert!(rt.state.next_menu_open());
    let scrim = rect(&rt, "popup-scrim");
    let (x, y) = (scrim[0] + 40.0, scrim[1] + 400.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..8 {
        rt.frame(1.0 / 60.0);
    }
    assert!(!rt.state.next_menu_open(), "a press outside closes it");
    assert_eq!(rt.state.changes["sp1"].cursor, before + 2, "and does nothing else");
    assert!(rt.state.change_has_keys() && keyboard_free(&rt));
}

#[test]
fn no_key_and_no_menu_entry_starts_a_generation_or_a_send_by_itself() {
    let mut s = next("nothing-starts", "next-review");
    let mut tx = Tx::default();
    // Every key of the grammar's Review column, pressed in turn: no run starts and nothing is sent.
    for key in ["g", "G", "j", "k", "c", "a", "m", "M", "q", "n", "N", "e", "V", "w", "Enter", "Escape", "?", "r", "p", "o", "1", "2", "3", "ctrl-d", "ctrl-u"] {
        if let Some(plain) = key.strip_prefix("ctrl-") {
            let _ = s.change_key(&rune::KeyEvent { key: rune::Key::Text(plain.to_owned()), mods: rune::Mods { ctrl: true, ..Default::default() } }, &mut tx);
        } else {
            let _ = press(&mut s, key, &mut tx);
        }
        settle(&mut s);
        s.changes.get_mut("sp1").unwrap().mode = Mode::Review;
        s.overlays.clear();
        s.changes.get_mut("sp1").unwrap().reset_layers();
        assert!(!view(&s).generation.running(), "{key} did not start a generation");
        assert!(s.send.is_none(), "{key} did not send");
    }
}

#[test]
fn the_composer_a_saved_note_and_a_thread_are_cards_under_their_line_and_the_gutter_has_a_plus() {
    let rt = shown("cards-composer", "next-compose", (1280.0, 800.0));
    for key in ["change-note-input", "compose-add", "compose-cancel"] {
        assert!(has(&rt, key), "{key}");
    }
    let els = rt.elements();
    let card = els.iter().find(|e| e.key.as_deref() == Some("f0.h0.compose")).expect("the composer's card");
    let line = els.iter().find(|e| e.key.as_deref() == Some("df0.n13")).expect("its line, the last of the selection");
    assert!(card.rect[1] >= line.rect[1] + 24.0 - 0.5, "the card is under the line it is on");
    assert!(card.rect[2] <= 640.0, "at most 640 wide");
    let add = els.iter().find(|e| e.key.as_deref() == Some("compose-add")).unwrap();
    assert_eq!(add.rect[3], 24.0, "Add note is the one filled button, 24 high");
    drop(els);
    let rt = shown("cards-notes", "next-notes", (1280.0, 800.0));
    assert!(has(&rt, "f0.h0.n0") && has(&rt, "f0.h1.n1"), "both saved notes are cards under their lines");
    let rt = shown("cards-thread", "next-thread", (1280.0, 800.0));
    let els = rt.elements();
    assert!(els.iter().filter(|e| e.key.as_deref().is_some_and(|k| k.contains(".t"))).count() >= 2, "threads are cards under their lines");
    // They are aligned with each other, in the code's column and not in the gutter.
    let lefts: Vec<f32> = els.iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("f0.h") && k.contains(".t") && !k.contains("compose"))).map(|e| e.rect[0]).collect();
    assert!(lefts.len() >= 2 && lefts.iter().all(|x| (x - lefts[0]).abs() < 0.5), "{lefts:?}");
    let number = els.iter().find(|e| e.key.as_deref() == Some("df0.n10")).unwrap().rect[0];
    assert!(lefts[0] > number + 20.0, "{lefts:?} is right of the line numbers at {number}");
}

#[test]
fn find_is_a_floating_bar_the_slash_key_opens_and_escape_closes_and_the_keys_are_the_view_s_after() {
    let mut s = next("find", "next-review");
    let mut tx = Tx::default();
    assert!(press(&mut s, "/", &mut tx) || view(&s).search.open);
    settle(&mut s);
    assert!(view(&s).search.open && view(&s).next.doc.find_open(), "the bar is open");
    // The text typed is searched: `section` is on the added line 10 and in the signature-less hunk's lines.
    s.change_edit = rune::TextEdit::new("section");
    s.next_find_changed("sp1", &mut tx);
    assert!(view(&s).next.doc.find_count() >= 2, "matches: {}", view(&s).next.doc.find_count());
    let first = view(&s).next.doc.find_active().expect("a match is lit");
    let Row::Line { f, h, i } = at(&s) else { panic!("the cursor is on a line: {:?}", at(&s)) };
    assert!(view(&s).diff.files()[f as usize].hunks[h as usize].lines[i as usize].text.contains("section"), "the cursor is on a line of the match");
    s.next_find_step("sp1", true, &mut tx);
    assert_ne!(view(&s).next.doc.find_active(), Some(first), "the next match is lit");
    // `n` and `N` step it from the diff, Escape closes the bar and the keys are the view's.
    assert!(press(&mut s, "n", &mut tx));
    s.next_find_close("sp1", &mut tx);
    assert!(!view(&s).search.open && !view(&s).next.doc.find_open());
    assert!(s.change_has_keys(), "the keys are the view's");
}

#[test]
fn the_sidebar_is_the_rail_while_next_is_in_front_and_the_persons_toggle_wins_and_is_remembered() {
    let mut classic = scene("rail-classic", "change-review");
    assert!(!classic.rail(), "the classic view leaves the sidebar as it was");
    classic.toggle_sidebar();
    assert!(classic.rail(), "and the toggle is what it was");
    let mut s = next("rail-next", "next-review");
    assert!(s.rail() && s.sidebar_width() < 100.0, "the sidebar is out of the way while the view is in front");
    s.toggle_sidebar();
    assert!(!s.rail() && s.sidebar_width() >= 200.0, "the toggle opens it");
    assert_eq!(s.ui.changes_sidebar, Some(true), "and the choice is the person's, remembered");
    s.toggle_sidebar();
    assert!(s.rail());
    assert_eq!(s.ui.changes_sidebar, Some(false));
    // With the view behind a tab the sidebar is the person's usual one again, untouched by any of that.
    s.ui.change.get_mut("sp1").unwrap().front = false;
    assert!(!s.rail() && s.sidebar_width() >= 200.0);
}

#[test]
fn the_notes_popover_lists_the_notes_under_the_toolbar_and_the_keys_of_the_list_are_the_view_s() {
    let rt = shown("notes-pop", "next-notes-pop", (1280.0, 800.0));
    assert!(has(&rt, "change-notes") && has(&rt, "notes-row-0") && has(&rt, "notes-row-1"));
    let (pop, trigger) = (rect(&rt, "change-notes"), rect(&rt, "change-notes-trigger"));
    assert!(pop[1] >= trigger[1] + trigger[3], "under the toolbar's \"2 notes\"");
    assert_eq!(rect(&rt, "notes-row-0")[3], 32.0, "32 pt rows");
}

#[test]
fn the_states_with_nothing_to_read_keep_the_header_and_say_one_thing() {
    let rt = shown("empty", "next-empty", (1280.0, 800.0));
    assert!(has(&rt, "change-header") && has(&rt, "change-empty") && !has(&rt, "chg-toolbar"));
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("state-title") && e.text.as_deref() == Some("Nothing ahead of origin/main")));
    let rt = shown("loading", "next-loading", (1280.0, 800.0));
    assert!(has(&rt, "change-loading") && has(&rt, "change-busy"), "the ring is in the header while it reads");
}

#[test]
fn the_other_modes_show_their_classic_content_under_the_new_header() {
    let rt = shown("overview", "next-overview", (1280.0, 800.0));
    assert!(has(&rt, "overview-head") && has(&rt, "change-header") && !has(&rt, "change-subbar"));
    let rt = shown("walk", "next-walk", (1280.0, 800.0));
    assert!(has(&rt, "walk-play") && has(&rt, "change-header"));
}

#[test]
fn the_gutter_s_plus_of_a_line_opens_the_composer_on_that_line_and_only_that_line() {
    let mut rt = shown("plus", "next-review", (1280.0, 800.0));
    let line = rect(&rt, "df0.n10");
    let (x, y) = (line[0] + 30.0, line[1] + 12.0);
    rt.pointer_move(x, y);
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    let plus = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("comment-plus") && e.rect[1] >= line[1] && e.rect[1] < line[1] + 24.0).expect("the line has a +");
    assert!(plus.rect[2] == 20.0 && plus.rect[3] == 20.0, "20 square: {:?}", plus.rect);
    let (px, py) = (plus.rect[0] + 10.0, plus.rect[1] + 10.0);
    rt.pointer_move(px, py);
    rt.pointer_down(px, py);
    rt.pointer_up(px, py);
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    settle(&mut rt.state);
    rt.invalidate();
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    let v = &rt.state.changes["sp1"];
    let sel = v.selection.expect("the line is selected");
    assert_eq!((sel.anchor, sel.head), (sel.head, sel.anchor), "one line");
    assert!(v.compose.is_some(), "the composer is open on it");
    assert!(has(&rt, "change-note-input"));
    let focused: Vec<_> = rt.elements().into_iter().filter(|e| e.focused).collect();
    assert!(focused.len() == 1 && focused[0].path.contains("change-note-input"), "the field has the keyboard, and nothing else: {:?}", focused.iter().map(|e| &e.path).collect::<Vec<_>>());
}

/// What a key did, in terms that do not depend on how the rows are drawn: the same in the classic view and in `next`.
fn outcome(s: &Rundr) -> String {
    let v = view(s);
    let files: Vec<_> = (0..v.diff.files().len()).map(|f| (v.tick(f), v.diff.collapsed(f))).collect();
    let on = v.row(v.cursor).map(Row::file);
    format!(
        "mode {:?}, overlays {}, find {}, composer {}, selection {}, panel {:?}, files {files:?}, cursor in file {on:?}, running {}, sending {}, menu {}",
        v.mode,
        s.overlays.iter().count(),
        v.search.open,
        v.compose.is_some(),
        v.selection.is_some(),
        v.panel,
        v.generation.running(),
        s.send.is_some(),
        s.change_options_open
    )
}

#[test]
fn every_key_of_review_does_in_next_what_it_does_in_the_classic_view() {
    let mut done = Vec::new();
    for (_, key) in BINDINGS {
        // Expand all and collapse all are the next view's own pair (the classic view has no such keys: `grammar::NEXT_ONLY`), tested with it.
        if !honours(Place::Review, *key) || done.contains(key) || super::super::grammar::NEXT_ONLY.contains(key) {
            continue;
        }
        done.push(*key);
        let mut classic = scene("parity-classic", "change-review");
        let mut next = scene("parity-next", "next-review");
        settle(&mut next);
        for s in [&mut classic, &mut next] {
            assert!(s.change_visible("sp1", 0..9));
            let mut tx = Tx::default();
            s.change_act(*key, &mut tx);
            s.poll_change_at(2.0, &mut tx);
        }
        // Where the key ends in the classic view is a row it has and next has not (a hunk's header): the file is what is compared.
        assert_eq!(outcome(&next), outcome(&classic), "{key:?}");
    }
    assert!(done.len() > 30, "the keys of Review: {}", done.len());
}

#[test]
fn compare_against_opens_the_source_picker_in_every_mode_under_the_tabs_where_the_toolbar_has_none() {
    for (scene_name, under_tabs) in [("next-review", false), ("next-overview", true), ("next-walk", true)] {
        let mut s = next("compare", scene_name);
        let mut tx = Tx::default();
        s.run("change.commits", serde_json::Value::Null, &mut tx);
        let mut rt = runtime(s, (1280.0, 800.0));
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        let els = rt.elements();
        let options: Vec<_> = els.iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("change-commits-option-"))).collect();
        assert!(!options.is_empty(), "{scene_name}: the picker lists what to compare against");
        let top = options.iter().map(|e| e.rect[1]).fold(f32::MAX, f32::min);
        let anchor = rect(&rt, if under_tabs { "tab-overview" } else { "change-commits-trigger" });
        assert!(top >= anchor[1] + anchor[3], "{scene_name}: under its anchor ({top} against {anchor:?})");
    }
}

#[test]
fn a_press_on_a_saved_note_puts_the_cursor_on_it_and_the_menu_of_its_more_button_edits_it_as_e_does() {
    let mut rt = shown("note-card", "next-notes", (1280.0, 800.0));
    assert!(!has(&rt, "note-edit") && !has(&rt, "note-delete"), "Edit and Delete are not buttons of the card: they are in its menu (`fixes_tests`)");
    let card = rect(&rt, "f0.h0.n0");
    let (x, y) = (card[0] + card[2] / 2.0, card[1] + card[3] - 6.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    settle(&mut rt.state);
    rt.invalidate();
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(at(&rt.state), Row::Saved { f: 0, h: 0, n: 0 });
    // Its `⋯` opens the menu, and Edit opens the composer on the note, with its words in it.
    let more = rect(&rt, "note-menu-0-trigger");
    let (x, y) = (more[0] + more[2] / 2.0, more[1] + more[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    let edit = rect(&rt, "popup-item-edit");
    let (x, y) = (edit[0] + edit[2] / 2.0, edit[1] + edit[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    let v = &rt.state.changes["sp1"];
    assert!(v.compose.is_some_and(|c| c.existing.is_some()), "the composer is open on the note");
    assert_eq!(rt.state.change_note_edit.text, v.notes.get(0).unwrap().body);
}

#[test]
fn the_notices_are_in_the_header_while_there_are_any_and_not_otherwise() {
    let mut s = scene("notices-next", "change-stale-walk");
    s.settings.changes_ui = crate::settings::ChangesUi::Next;
    s.next_apply();
    // Walkthrough says it in its step list (a row, not a chip); Review has the chip.
    s.changes.get_mut("sp1").unwrap().mode = Mode::Review;
    settle(&mut s);
    let mut rt = runtime(s, (1280.0, 800.0));
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    let header = rect(&rt, "change-header");
    assert!(has(&rt, "change-stale"), "the walkthrough that is out of date is a chip");
    for key in ["change-notices-chips", "change-stale"] {
        let r = rect(&rt, key);
        assert!(r[1] >= header[1] && r[1] + r[3] <= header[1] + header[3], "{key} is inside the 48 pt header: {r:?}");
    }
    assert!(!has(&shown("no-notices", "next-review", (1280.0, 800.0)), "change-newer"), "a view with no notice has no chip");
}

#[test]
fn a_file_viewed_and_pushed_to_since_is_not_viewed_and_the_tree_and_its_header_say_updated() {
    let rt = shown("updated", "next-ticks", (1280.0, 800.0));
    let els = rt.elements();
    let updated: Vec<_> = els.iter().filter(|e| e.key.as_deref() == Some("updated")).collect();
    assert!(!updated.is_empty(), "an \"Updated\" mark is drawn");
    let v = &rt.state.changes["sp1"];
    let changed: Vec<usize> = (0..v.diff.files().len()).filter(|f| v.tick(*f) == Some(Tick::Changed)).collect();
    assert_eq!(changed.len(), 1, "the scene has one such file");
    assert!(!v.diff.collapsed(changed[0]), "it is not folded: only a viewed file is");
}
