//! The second round of the `next` view: the separators' one button, hiding whitespace changes and test files, expand all and collapse all, the signature
//! of a hunk with no separator above it, the Changes view's setting, files that have no lines, and a narrow window. What is drawn in pixels (the tint of a
//! line a note is on, the grey badge of a file) is read back from a picture in `app/tests/next.rs`.

use super::super::grammar::{self, NEXT_ONLY};
use super::super::keys::Act;
use super::super::rows::Row;
use super::super::tests::{press, runtime, scene};
use super::review::{Bits, Folded};
use super::tests::{act, at, has, next, rect, settle, shown, view};
use crate::keys::Keymap;
use crate::state::Rundr;
use opencode_code_view::diff::RowLoc;
use rune::{Runtime, Tx};

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// A press and release at the middle of `r`, then the frames the app needs to settle.
fn tap(rt: &mut Runtime<Rundr>, r: [f32; 4]) {
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 6);
    settle(&mut rt.state);
    rt.invalidate();
    frames(rt, 60);
}

/// [`tap`] on the element keyed `key`.
fn tap_key(rt: &mut Runtime<Rundr>, key: &str) {
    let r = rect(rt, key);
    tap(rt, r);
}

fn texts(rt: &Runtime<Rundr>) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.text.or(e.label)).collect()
}

// ---- the separator's one button ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_separator_has_one_24_pt_button_with_its_glyph_centred_in_the_gutter_whichever_ends_have_lines_to_open() {
    let rt = shown("gaps", "next-notes", (1280.0, 800.0));
    let els = rt.elements();
    let mut rows = 0;
    for gap in els.iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("df") && k.contains(".g"))) {
        rows += 1;
        let key = gap.key.as_deref().unwrap();
        let inside = |e: &&rune::ElementInfo| e.path.contains(&format!("/{key}/"));
        let buttons: Vec<_> = els.iter().filter(inside).filter(|e| e.role == "button" && e.key.as_deref().is_some_and(|k| ["Up", "Down", "All", "Around"].contains(&k))).collect();
        assert_eq!(buttons.len(), 1, "{key}: one button, not one per end: {:?}", buttons.iter().map(|b| (&b.key, b.rect)).collect::<Vec<_>>());
        let button = buttons[0];
        assert_eq!((button.rect[1], button.rect[3]), (gap.rect[1], 24.0), "{key}: as tall as the row, so nothing is squeezed into half of it");
        let glyphs: Vec<_> = els.iter().filter(inside).filter(|e| e.role == "icon").collect();
        assert_eq!(glyphs.len(), 1, "{key}: one glyph");
        let g = glyphs[0].rect;
        assert!(g[1] >= gap.rect[1] && g[1] + g[3] <= gap.rect[1] + gap.rect[3], "{key}: the glyph is inside the row: {g:?} in {:?}", gap.rect);
        assert!((g[0] + g[2] / 2.0 - (button.rect[0] + button.rect[2] / 2.0)).abs() < 1.0, "{key}: centred in the gutter");
    }
    assert!(rows >= 3, "the scene has separators at the top, between the hunks and under the last: {rows}");
    // The one between the hunks has lines to open at both ends: its button opens twenty at each, as its words do.
    assert!(els.iter().any(|e| e.key.as_deref() == Some("Around") && e.label.as_deref() == Some("Show 20 more lines above and below")));
}

#[test]
fn the_one_button_of_a_range_with_lines_at_both_ends_opens_twenty_at_each_and_the_keys_still_open_one_end() {
    let mut s = next("around", "next-notes");
    let mut tx = Tx::default();
    let hidden = view(&s).next.doc.hidden(0, 1).unwrap();
    assert!(hidden > 20, "{hidden}");
    s.next_open_gap(0, 1, opencode_code_view::fold::Reveal::Around, &mut tx);
    settle(&mut s);
    let (top, bottom) = view(&s).next.doc.gap_shown(0, 1).unwrap();
    assert_eq!(top + bottom, hidden.min(2 * 20), "twenty lines at each end, or all there are");
    // One end at a time is the keys `z k` and `z j` on the bar, as in the classic view.
    let mut s = next("around-keys", "next-notes");
    let bar = view(&s).rows.iter().position(|r| *r == Row::Bar { f: 0, gap: 1 }).unwrap();
    s.changes.get_mut("sp1").unwrap().move_to(bar, &mut tx);
    act(&mut s, Act::OpenDown);
    assert_eq!(view(&s).next.doc.gap_shown(0, 1), Some((20, 0)));
}

// ---- hide whitespace changes -------------------------------------------------------------------------------------------------------------------

/// What the rows of a view are, less the hunks' headers (the classic view has them and next has none).
fn without_headers(s: &Rundr) -> Vec<Row> {
    view(s).rows.iter().copied().filter(|r| !matches!(r, Row::Hunk { .. })).collect()
}

#[test]
fn hiding_whitespace_changes_in_next_leaves_the_classic_view_s_rows_and_the_code_view_draws_those_rows() {
    let classic = scene("ws-classic", "change-spaces-hidden");
    let mut s = next("ws-next", "next-spaces");
    assert!(view(&s).hide_ws);
    assert!(view(&s).rows.iter().any(|r| matches!(r, Row::Ws { .. })), "a hunk of nothing but whitespace is one row");
    let classic_rows: Vec<Row> = view(&classic).rows.iter().copied().filter(|r| !matches!(r, Row::Hunk { .. })).collect();
    assert_eq!(without_headers(&s), classic_rows, "the same rows the classic view has, less the headers");
    // The code view draws them: the removed half of a pair has no row, the added half does, and the one bar of a hunk is a row of its own.
    let d = &view(&s).next.doc;
    let v = view(&s);
    let mut pairs = 0;
    for (f, file) in v.diff.files().iter().enumerate() {
        for (h, hunk) in file.hunks.iter().enumerate() {
            if v.rows.contains(&Row::Ws { f: f as u32, h: h as u32 }) {
                assert!(d.row_at(RowLoc::Fold { file: f, hunk: h }).is_some(), "the bar of {f}.{h}");
                continue;
            }
            for i in 0..hunk.lines.len() {
                if v.line_hidden(f, h, i) {
                    pairs += 1;
                    assert_eq!(d.row_at(RowLoc::Line { file: f, hunk: h, line: i }), None, "the removed half of a pair is no row");
                    let partner = v.quiet_partner(f, h, i).unwrap();
                    assert!(d.row_at(RowLoc::Line { file: f, hunk: h, line: partner as usize }).is_some(), "its partner is");
                }
            }
        }
    }
    assert!(pairs > 0, "the fixture has pairs");
    // Pressing the bar opens its hunk, as it does in the classic view.
    let ws = view(&s).rows.iter().position(|r| matches!(r, Row::Ws { .. })).unwrap();
    let Row::Ws { f, h } = view(&s).rows[ws] else { unreachable!() };
    let mut tx = Tx::default();
    s.change_open_ws(f as usize, h as usize, &mut tx);
    settle(&mut s);
    assert!(!view(&s).rows.contains(&Row::Ws { f, h }), "the hunk is open");
    assert!(view(&s).next.doc.row_at(RowLoc::Fold { file: f as usize, hunk: h as usize }).is_none());
    assert!(matches!(at(&s), Row::Line { f: rf, h: rh, .. } if (rf, rh) == (f, h)), "the cursor is on its first line");
}

#[test]
fn hide_whitespace_is_the_diff_option_with_its_key_the_figure_leaves_those_lines_out_and_says_so_and_a_toggle_puts_them_back() {
    let mut s = next("ws-toggle", "next-spaces");
    let counted = view(&s).total();
    let mut tx = Tx::default();
    // The key is the one the classic view has: `space w`.
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "w", &mut tx));
    settle(&mut s);
    assert!(!s.settings.change_hide_whitespace && !view(&s).hide_ws, "the setting and the view follow the key");
    assert!(!view(&s).rows.iter().any(|r| matches!(r, Row::Ws { .. })));
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "w", &mut tx));
    settle(&mut s);
    assert!(s.settings.change_hide_whitespace && view(&s).hide_ws);
    assert_eq!(view(&s).total().lines_total, counted.lines_total, "hiding is display only: nothing that is counted changes");
    // It is a setting of the window (`settings.json`), so it is remembered: what is written has it, and a new view takes it.
    assert!(s.settings.text().contains("\"change_hide_whitespace\": true"), "{}", s.settings.text());
    assert!(s.change_fresh_view(9).hide_ws);
    // The figure says what it leaves out, with the caveat's mark.
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    let mark = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("caveat-whitespace")).expect("the mark");
    assert!(mark.label.unwrap().contains("whitespace-only"));
}

// ---- hide test files ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn hiding_test_files_in_next_lists_no_row_of_them_counts_them_all_the_same_and_the_toolbar_says_so() {
    let mut s = next("tests", "next-tests-hidden");
    let v = view(&s);
    assert!(v.hide_tests);
    let hidden = v.hidden_files();
    assert_eq!(hidden.len(), 2, "the fixture has two test files");
    assert!(v.rows.iter().all(|r| !matches!(r, Row::HiddenTests { .. }) && !hidden.contains(&(r.file() as u32))), "no row of a hidden file, and no bar for them (the toolbar's chip is it)");
    let doc = &v.next.doc;
    for f in &hidden {
        assert_eq!(doc.file_row(*f as usize).and_then(|r| doc.row_loc(r)), None, "the code view lists neither its header nor its lines");
    }
    // Hidden is not read: the figures are what they were with them listed.
    let counted = v.total();
    let mut tx = Tx::default();
    s.run("change.option", serde_json::json!({ "name": "tests", "value": "off" }), &mut tx);
    settle(&mut s);
    assert_eq!(view(&s).total().lines_total, counted.lines_total);
    assert!(view(&s).hidden_files().is_empty() && view(&s).next.doc.file_row(*hidden.iter().next().unwrap() as usize).and_then(|r| view(&s).next.doc.row_loc(r)).is_some());
    s.run("change.option", serde_json::json!({ "name": "tests", "value": "on" }), &mut tx);
    settle(&mut s);
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    let said = texts(&rt);
    assert!(said.iter().any(|t| t == "2 test files hidden"), "{said:?}");
    let mark = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("caveat-hidden-tests")).expect("the mark");
    assert_eq!(mark.label.as_deref(), Some("Caveat: 2 test files hidden, still counted"));
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("chg-index") && e.text.as_deref().is_some_and(|t| t.starts_with("1/7"))), "the index counts the files that are listed");
    // A press on the chip lists them again.
    let chip = rect(&rt, "change-hidden-tests");
    tap(&mut rt, chip);
    assert!(rt.state.changes["sp1"].hidden_files().is_empty() && !rt.state.settings.change_hide_tests);
}

#[test]
fn the_diff_options_submenu_lists_hide_whitespace_changes_and_hide_test_files_with_their_keys_and_a_pick_sets_them() {
    let s = next("options", "next-review");
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 8);
    super::tests::click(&mut rt, "change-menu");
    // The pointer on "Diff options" opens its submenu beside it.
    let r = rect(&rt, "popup-item-diff-options");
    rt.pointer_move(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    frames(&mut rt, 12);
    let items = ["Hide whitespace changes", "Hide test files", "Wrap lines"];
    let said = texts(&rt);
    for item in items {
        assert!(said.iter().any(|t| t == item), "{item}: {said:?}");
    }
    assert!(said.iter().any(|t| t == "W") && said.iter().any(|t| t == "H") && said.iter().filter(|t| *t == "SPACE").count() >= 2, "their keys, as keycaps: {said:?}");
    let item = rt.elements().into_iter().find(|e| e.text.as_deref() == Some("Hide test files")).unwrap();
    tap(&mut rt, item.rect);
    assert!(rt.state.settings.change_hide_tests, "a pick is `space h`");
}

// ---- expand all and collapse all -----------------------------------------------------------------------------------------------------------

fn bars(s: &Rundr) -> usize {
    view(s).rows.iter().filter(|r| matches!(r, Row::Bar { .. })).count()
}

#[test]
fn expand_all_opens_every_range_of_every_file_and_collapse_all_folds_them_again_on_the_keys_and_on_the_toolbar() {
    let mut s = next("fold-all", "next-review");
    let (rows, bars_at_first) = (view(&s).rows.len(), bars(&s));
    assert!(bars_at_first >= 3);
    let mut tx = Tx::default();
    // `z R`, the keys' own sequence.
    for key in ["z", "R"] {
        assert!(press(&mut s, key, &mut tx), "{key}");
    }
    settle(&mut s);
    assert_eq!(bars(&s), 0, "no range is left folded");
    assert!(view(&s).rows.len() > rows);
    assert_eq!(view(&s).next.doc.hidden(0, 1), Some(0), "and the code view shows them");
    for key in ["z", "M"] {
        assert!(press(&mut s, key, &mut tx), "{key}");
    }
    settle(&mut s);
    assert!(view(&s).rows.iter().all(|r| !matches!(r, Row::Ctx { .. })), "no line stays open");
    assert!(bars(&s) >= bars_at_first, "every range is a bar again (a file whose text arrived has its last range too)");
    assert_eq!(view(&s).next.doc.hidden(0, 1), Some(21));
    // The toolbar's pair does the same: 80 wide, two 40 wide halves.
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    let group = rect(&rt, "change-fold");
    assert_eq!((group[2], group[3]), (80.0, 28.0));
    let (expand, collapse) = (rect(&rt, "fold-expand"), rect(&rt, "fold-collapse"));
    assert_eq!((expand[2], expand[3], collapse[2], collapse[3]), (40.0, 28.0, 40.0, 28.0));
    tap(&mut rt, expand);
    assert_eq!(bars(&rt.state), 0);
    tap(&mut rt, collapse);
    assert!(rt.state.changes["sp1"].rows.iter().all(|r| !matches!(r, Row::Ctx { .. })) && bars(&rt.state) >= bars_at_first);
}

#[test]
fn the_pair_s_keys_are_in_the_keys_help_of_next_only_are_free_keys_and_do_nothing_in_the_classic_view() {
    let keymap = Keymap::defaults();
    let listed = |rows: &[grammar::Row], keys: &str| rows.iter().any(|r| r.keys == keys && r.place == grammar::Place::Review);
    for keys in ["z R", "z M"] {
        assert!(listed(&grammar::rows_for(&keymap, true), keys), "{keys} in the help of next");
        assert!(!listed(&grammar::rows(&keymap), keys), "{keys} not in the classic view's");
        // Free: nothing else in any place has the same keys, with another meaning.
        let meanings: std::collections::BTreeSet<&str> = grammar::rows_for(&keymap, true).iter().filter(|r| r.keys == keys).map(|r| r.about).collect();
        assert_eq!(meanings.len(), 1, "{keys}: {meanings:?}");
    }
    assert_eq!(NEXT_ONLY, [Act::ExpandAll, Act::CollapseAll]);
    // In the classic view the keys are nothing.
    let mut classic = scene("fold-classic", "change-review");
    let before = classic.changes["sp1"].rows.clone();
    let mut tx = Tx::default();
    for key in ["z", "R", "z", "M"] {
        press(&mut classic, key, &mut tx);
    }
    assert_eq!(classic.changes["sp1"].rows, before);
}

// ---- a hunk with no separator above it ------------------------------------------------------------------------------------------------------

#[test]
fn a_hunk_with_no_separator_above_it_has_its_signature_on_a_24_pt_row_of_its_own_and_one_with_a_separator_has_none() {
    let mut s = next("label", "next-files");
    settle(&mut s);
    let d = &view(&s).next.doc;
    assert!(d.row_at(RowLoc::Label { file: 0, gap: 0 }).is_some(), "the first hunk starts on line 1: no separator, so the label");
    assert!(d.row_at(RowLoc::Label { file: 0, gap: 1 }).is_none(), "the second has its separator, which carries the words");
    assert!(d.row_at(RowLoc::Gap { file: 0, gap: 1 }).is_some());
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    let label = rect(&rt, "df0.s0");
    assert_eq!(label[3], 24.0);
    let file = rect(&rt, "df0");
    assert_eq!(label[1], file[1] + file[3], "right under the file's header");
    let words: Vec<String> = rt.elements().into_iter().filter(|e| e.path.contains("/df0.s0/") && e.text.is_some()).filter_map(|e| e.text).collect();
    assert_eq!(words, ["pub fn open(path: &str) -> Reader {"]);
    // The model's rows have nothing for it: the cursor never stops there, and a note on the hunk is on the hunk's first line.
    let v = rt.state.changes.get("sp1").unwrap();
    assert!(!v.rows.iter().any(|r| matches!(r, Row::Hunk { .. } | Row::Ws { .. })));
    let first = v.rows.iter().position(|r| *r == Row::Line { f: 0, h: 0, i: 0 }).unwrap();
    assert_eq!(v.rows[first - 1], Row::File(0), "the first line follows the header in the model's rows");
    let mut s = std::mem::replace(&mut rt.state, scene("scrap", "next-review"));
    let mut tx = Tx::default();
    s.changes.get_mut("sp1").unwrap().move_to(first, &mut tx);
    s.run("change.note", serde_json::json!({ "scope": "hunk" }), &mut tx);
    settle(&mut s);
    assert!(view(&s).next.under.contains_key(&(0, 0, 0)), "the card hangs under the hunk's first line");
}

#[test]
fn the_separator_that_is_opened_all_the_way_leaves_the_signature_on_a_label_row_above_the_hunk() {
    let mut s = next("label-open", "next-review");
    assert!(view(&s).next.doc.row_at(RowLoc::Label { file: 0, gap: 0 }).is_none(), "the bar is above the first hunk");
    let mut tx = Tx::default();
    s.change_open_bar(0, 0, super::super::Open::All, &mut tx);
    settle(&mut s);
    assert!(view(&s).next.doc.row_at(RowLoc::Gap { file: 0, gap: 0 }).is_none(), "nothing is folded above it now");
    assert!(view(&s).next.doc.row_at(RowLoc::Label { file: 0, gap: 0 }).is_some(), "so its signature has a row");
}

// ---- the setting ----------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_changes_tab_opened_after_the_setting_changed_is_drawn_by_the_view_the_setting_names_without_a_restart() {
    let mut s = scene("setting", "change-review");
    assert!(!s.change_fresh_view(1).next.on, "classic is the default");
    s.settings.changes_ui = crate::settings::ChangesUi::Next;
    assert!(s.change_fresh_view(2).next.on, "a view made now is next's");
    assert!(!s.changes["sp1"].next.on, "one that was open keeps what it was until the window applies the setting");
    assert!(s.next_apply());
    assert!(s.changes["sp1"].next.on);
    s.settings.changes_ui = crate::settings::ChangesUi::Classic;
    assert!(!s.change_fresh_view(3).next.on);
}

// ---- files that have no lines ------------------------------------------------------------------------------------------------------------------

#[test]
fn a_binary_file_a_file_that_was_moved_and_a_file_too_large_to_read_say_so_in_the_code_view_s_row() {
    let mut s = next("kinds-of-file", "next-files");
    let files: Vec<String> = view(&s).diff.files().iter().map(|f| f.path().to_owned()).collect();
    let (logo, moved, large) = (files.iter().position(|p| p == "assets/logo.png").unwrap(), files.iter().position(|p| p == "src/new_name.rs").unwrap(), files.iter().position(|p| p == "data/dump.json").unwrap());
    // The binary files start folded (as in the classic view); the one that was moved has no lines and shows its row.
    let mut tx = Tx::default();
    for f in [logo, large] {
        let at = view(&s).rows.iter().position(|r| *r == Row::File(f as u32)).unwrap();
        s.changes.get_mut("sp1").unwrap().move_to(at, &mut tx);
        act(&mut s, Act::Activate);
        assert!(!view(&s).diff.collapsed(f), "{f} is open");
    }
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    let note = |rt: &Runtime<Rundr>, f: usize| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(&format!("df{f}.note"))).map(|e| (e.rect, e.label.unwrap_or_default()));
    for (f, words) in [(logo, "Binary file"), (moved, "File moved without changes"), (large, "Too large to show (over 2 MB)")] {
        let (r, label) = note(&rt, f).unwrap_or_else(|| panic!("{f} has a row"));
        assert_eq!(r[3], opencode_code_view::NOTE_H, "{f}: a row of the code view's note height");
        assert!(label.contains(words), "{f}: {label:?}");
    }
    // Each is a row of the model too, so the cursor can stand on it.
    for f in [logo, moved, large] {
        assert!(rt.state.changes["sp1"].rows.contains(&Row::Note(f as u32)));
    }
}

#[test]
fn the_gutter_s_plus_and_the_file_header_s_viewed_toggle_show_only_under_the_pointer() {
    let mut rt = shown("hover", "next-review", (1280.0, 800.0));
    let plus_of = |rt: &Runtime<Rundr>| rt.elements().into_iter().filter(|e| e.key.as_deref() == Some("comment-plus") && e.opacity > 0.0).count();
    assert_eq!(plus_of(&rt), 0, "no `+` anywhere while the pointer is elsewhere");
    let viewed = |rt: &Runtime<Rundr>| rt.elements().into_iter().find(|e| e.key.as_deref() == Some("viewed") && e.path.contains("/df0/")).map(|e| e.opacity).unwrap();
    assert_eq!(viewed(&rt), 0.0, "the toggle is hidden until the header is under the pointer");
    let line = rect(&rt, "df0.n10");
    rt.pointer_move(line[0] + 30.0, line[1] + 12.0);
    frames(&mut rt, 12);
    assert_eq!(plus_of(&rt), 1, "one `+`, on the line under the pointer");
    let head = rect(&rt, "df0");
    rt.pointer_move(head[0] + 200.0, head[1] + 16.0);
    frames(&mut rt, 12);
    assert_eq!(viewed(&rt), 1.0, "the header under the pointer shows its toggle");
    assert_eq!(plus_of(&rt), 0);
}

// ---- a narrow window ---------------------------------------------------------------------------------------------------------------------------

/// What the diff's toolbar still shows at each width, and the width where each control goes: the order is the same, fold, layout, counts, viewed.
#[test]
fn the_toolbar_gives_controls_up_in_a_stated_order_as_the_room_shrinks() {
    let s = next("order", "next-notes");
    let bits = Bits::of(view(&s));
    let mut went = [None; 4];
    for avail in (100..=1100).rev() {
        let f = Folded::at(avail as f32, &bits, true);
        for (i, gone) in [f.fold, f.layout, f.counts, f.viewed].into_iter().enumerate() {
            if gone && went[i].is_none() {
                went[i] = Some(avail);
            }
        }
        // A control that has gone has not come back at a narrower width.
        for (i, gone) in [f.fold, f.layout, f.counts, f.viewed].into_iter().enumerate() {
            assert!(gone || went[i].is_none(), "{avail}: control {i} is back");
        }
    }
    let [fold, layout, counts, viewed] = went.map(|w| w.expect("goes at some width"));
    assert!(fold > layout && layout > counts && counts > viewed, "{went:?}: the pair goes first, the layout, the counts, the viewed toggle last");
    assert_eq!(Folded::at(0.0, &bits, true), Folded::default(), "a width not known yet folds nothing");
}

#[test]
fn at_900_and_760_nothing_is_clipped_and_below_768_the_tree_is_a_sheet_the_toggle_opens() {
    for (w, h, narrow) in [(900.0, 600.0, false), (760.0, 700.0, true)] {
        let mut rt = shown("narrow", "next-notes", (w, h));
        // The widths animate (the tree leaves, the diff takes its room): a second of frames.
        frames(&mut rt, 90);
        let card = rect(&rt, "change-card");
        for e in rt.elements().into_iter().filter(|e| e.path.contains("/chg-toolbar/") || e.path.contains("/change-header/")) {
            if e.rect[2] == 0.0 || e.rect[3] == 0.0 {
                continue;
            }
            assert!(e.rect[0] >= card[0] - 0.5 && e.rect[0] + e.rect[2] <= card[0] + card[2] + 0.5, "{w}: {:?} {:?} is inside the card {card:?}", e.key, e.rect);
        }
        let toolbar = rect(&rt, "chg-toolbar");
        assert_eq!(toolbar[3], 48.0);
        // Below 768 the tree is not beside the diff; at 900 the window's own rule (it needs room) decides, and it never overlaps the diff either way.
        let beside = has(&rt, "chg-tree");
        assert!(!(narrow && beside), "{w}: no column of the tree in a narrow window");
        if beside {
            let (tree, diff) = (rect(&rt, "chg-tree"), rect(&rt, "chg-diff-col"));
            assert!(tree[0] + tree[2] <= diff[0] + 0.5, "{w}: the tree {tree:?} is beside the diff {diff:?}");
        }
        if narrow {
            assert!(!has(&rt, "chg-tree-sheet"));
            tap_key(&mut rt, "change-tree-toggle");
            assert!(has(&rt, "chg-tree-sheet") && has(&rt, "chg-tree-scrim"), "the toggle opens the tree as a sheet");
            let sheet = rect(&rt, "chg-tree-sheet");
            let diff = rect(&rt, "chg-diff-col");
            assert!(sheet[0] >= diff[0] - 0.5 && sheet[0] + sheet[2] <= diff[0] + diff[2] - 40.0, "over the diff's left edge and leaving it room: {sheet:?} over {diff:?}");
            // A file chosen in it closes it, and goes there.
            let row = rt.elements().into_iter().find(|e| e.role == "treeitem" && e.label.as_deref().is_some_and(|l| l.contains("fold.rs"))).expect("the tree's row");
            tap(&mut rt, row.rect);
            assert!(!has(&rt, "chg-tree-sheet"), "the sheet closes");
            assert_eq!(rt.state.changes["sp1"].row(rt.state.changes["sp1"].cursor).map(|r| r.file()), Some(1));
            // The toggle again, and the scrim closes it without choosing.
            tap_key(&mut rt, "change-tree-toggle");
            assert!(has(&rt, "chg-tree-sheet"));
            tap_key(&mut rt, "chg-tree-scrim");
            assert!(!has(&rt, "chg-tree-sheet"));
        }
    }
}

#[test]
fn the_controls_the_toolbar_has_no_room_for_are_items_of_the_header_s_menu() {
    // Each width is one where one more control has gone: the pair, then the layout, then the counts, then the viewed toggle. A window under 768 has no sidebar
    // beside the card (it is a drawer, and the card has the whole window), so each step comes at the window width the card has: the same four steps
    // of the ladder that came at 700, 640, 540 and 440 when the sidebar was beside the card.
    for (width, gone, menu) in [
        (640.0, vec!["change-fold"], vec!["Expand all unmodified lines", "Collapse all unmodified lines"]),
        (560.0, vec!["change-fold", "change-layout"], vec!["Expand all unmodified lines", "Collapse all unmodified lines"]),
        (480.0, vec!["change-fold", "change-layout", "change-notes-trigger"], vec!["2 notes"]),
        (432.0, vec!["change-fold", "change-layout", "change-notes-trigger", "change-viewed"], vec!["Viewed"]),
    ] {
        let s = next("narrow-menu", "next-notes");
        let mut rt = runtime(s, (width, 600.0));
        frames(&mut rt, 40);
        super::tests::click(&mut rt, "change-menu");
        frames(&mut rt, 40);
        let said = texts(&rt);
        for item in &menu {
            assert!(said.iter().any(|t| t == item), "{width}: {item}: {said:?}");
        }
        for key in gone {
            assert!(!has(&rt, key), "{width}: the toolbar has no {key}");
        }
        assert!(has(&rt, "file-prev") && has(&rt, "file-next") && has(&rt, "chg-index"), "{width}: the arrows and the index stay");
    }
    // At a width with room the menu does not repeat them.
    let s = next("wide-menu", "next-notes");
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 40);
    super::tests::click(&mut rt, "change-menu");
    frames(&mut rt, 40);
    assert!(!texts(&rt).iter().any(|t| t == "Expand all unmodified lines"));
    assert!(has(&rt, "change-fold") && has(&rt, "change-layout"));
}

/// The ladder above used to be drawn at the window widths 700, 640, 540 and 440; they are all under 768, where the sidebar is a drawer and the card has the whole window,
/// so it has more room than it had and fewer controls have gone: at 700 none, at 640 the pair, at 540 the pair and the layout, and only at 440 all four. What went to
/// the menu is in the menu, and the drawer's toggle is in the titlebar in place of the sidebar.
#[test]
fn at_the_old_window_widths_the_card_has_the_whole_window_so_fewer_controls_have_gone_and_the_drawer_stands_in_for_the_sidebar() {
    const ALL: [&str; 4] = ["change-fold", "change-layout", "change-notes-trigger", "change-viewed"];
    for (width, gone, menu) in [
        (700.0, 0, vec![]),
        (640.0, 1, vec!["Expand all unmodified lines", "Collapse all unmodified lines"]),
        (540.0, 2, vec!["Expand all unmodified lines", "Collapse all unmodified lines"]),
        (440.0, 4, vec!["Viewed"]),
    ] {
        let s = next("narrow-old", "next-notes");
        let mut rt = runtime(s, (width, 600.0));
        frames(&mut rt, 40);
        assert!(rt.state.narrow.is_narrow(), "{width}: under the breakpoint");
        assert!(has(&rt, "titlebar-sidebar-toggle") && !has(&rt, "sidebar"), "{width}: the drawer's toggle is in the titlebar and no sidebar is beside the card");
        for (n, key) in ALL.iter().enumerate() {
            assert_eq!(!has(&rt, key), n < gone, "{width}: {key} is {}", if n < gone { "in the menu" } else { "in the toolbar" });
        }
        assert!(has(&rt, "file-prev") && has(&rt, "file-next") && has(&rt, "chg-index"), "{width}: the arrows and the index stay");
        super::tests::click(&mut rt, "change-menu");
        frames(&mut rt, 40);
        let said = texts(&rt);
        for item in &menu {
            assert!(said.iter().any(|t| t == item), "{width}: {item}: {said:?}");
        }
        if gone == 0 {
            assert!(!said.iter().any(|t| t == "Expand all unmodified lines"), "{width}: with room, the menu does not repeat the controls");
        }
    }
}
