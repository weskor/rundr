//! Slice 2a, the polish the second round left: what can be read back from the elements of a frame (the tabs' gap, the
//! hairline, the cards' padding, "Show all" under its text, the `⋯` of a note and its menu, the ghost button, the file header's chevron, the colours of the
//! inks) and what the palette's inks measure under the WCAG ratio. What only a picture shows (the fold's text, the find bar's fill, a rule at scale 1) is in
//! `app/tests/next.rs`.

use super::super::keys::Act;
use super::super::rows::Row;
use super::super::tests::{runtime, scene};
use super::super::view::row_key;
use super::super::Load;
use super::cards::preview;
use super::tests::{at, has, next, rect, settle, view};
use crate::settings::Theme;
use crate::state::Rundr;
use opencode_ui::palette::{Pal, flat, pal};
use rune::{Color, ElementInfo, Env, Key, KeyEvent, Mods, Runtime};
use rundr_explain::coverage::Tick;

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// A window over `scene_name`, a few frames in, at `scale`, in the dark or the light appearance.
fn built(name: &str, scene_name: &str, size: (f32, f32), scale: f32, dark: bool) -> Runtime<Rundr> {
    let mut s = scene(name, scene_name);
    if !dark {
        s.settings.theme = Theme::Light;
    }
    settle(&mut s);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, size, Env::new(dark, scale), text);
    frames(&mut rt, 6);
    rt
}

fn drawn(name: &str, scene_name: &str, size: (f32, f32)) -> Runtime<Rundr> {
    built(name, scene_name, size, 1.0, true)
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
    frames(rt, 30);
}

fn key(rt: &mut Runtime<Rundr>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    frames(rt, 6);
    settle(&mut rt.state);
    rt.invalidate();
    frames(rt, 6);
}

fn find(els: &[ElementInfo], key: &str) -> ElementInfo {
    els.iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key:?}")).clone()
}

fn opacity(rt: &Runtime<Rundr>, key: &str) -> f32 {
    find(&rt.elements(), key).opacity
}

fn overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] - 0.01 && b[0] < a[0] + a[2] - 0.01 && a[1] < b[1] + b[3] - 0.01 && b[1] < a[1] + a[3] - 0.01
}

fn row_of(s: &Rundr, want: fn(&Row) -> bool) -> Row {
    *view(s).rows.iter().find(|r| want(r)).expect("the scene has such a row")
}

const SIZES: [(f32, f32); 3] = [(1000.0, 700.0), (1280.0, 800.0), (1600.0, 1000.0)];

// ---- 1. the tabs ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_three_mode_tabs_are_8_pt_apart_at_three_sizes() {
    for size in SIZES {
        let rt = drawn("tab-gap", "next-review", size);
        let tabs = ["tab-overview", "tab-walkthrough", "tab-review"].map(|k| rect(&rt, k));
        for pair in tabs.windows(2) {
            let gap = pair[1][0] - (pair[0][0] + pair[0][2]);
            assert!((gap - 8.0).abs() < 0.01, "{size:?}: {gap} between {pair:?}");
        }
    }
}

// ---- 2. the hairline -----------------------------------------------------------------------------------------------------------------------

#[test]
fn the_rule_under_the_header_is_half_a_point_at_scale_2_and_one_device_pixel_at_scale_1_in_the_border_ink() {
    for (scale, want) in [(2.0, 0.5), (1.0, 1.0)] {
        let rt = built("rule", "next-review", (1280.0, 800.0), scale, true);
        let els = rt.elements();
        let rule = find(&els, "change-rule");
        assert!((rule.rect[3] - want).abs() < 0.001, "scale {scale}: the rule is {} pt tall", rule.rect[3]);
        assert!((rule.rect[3] * scale - 1.0).abs() < 0.001, "one device pixel at scale {scale}");
        assert_eq!(rule.rect[0], find(&els, "change-card").rect[0], "it runs the card's width");
        assert_eq!(rule.border_color, Some(pal(true).border), "OpenCode's tab strip rule is `border`, not `border_muted`");
        // The toolbar and the file header keep what OpenCode draws: no rule under the toolbar, a 1 pt rule under the file header (2 device pixels at scale 2).
        assert!(!els.iter().any(|e| e.key.as_deref() == Some("chg-toolbar") && e.border_color.is_some()));
    }
}

// ---- 6. the cards' padding ------------------------------------------------------------------------------------------------------------------

/// The in-flow children of the element keyed `key` (the cursor's bar is not one).
fn children_of(els: &[ElementInfo], key: &str) -> (ElementInfo, Vec<ElementInfo>) {
    let card = find(els, key);
    let prefix = format!("{}/", card.path);
    let kids = els.iter().filter(|e| e.path.starts_with(&prefix) && !e.path[prefix.len()..].contains('/') && e.key.as_deref() != Some("cursor")).cloned().collect();
    (card, kids)
}

#[test]
fn a_saved_note_the_composer_and_a_thread_have_12_pt_of_padding_on_every_side() {
    for (scene_name, want) in [("next-notes", (|r: &Row| matches!(r, Row::Saved { .. })) as fn(&Row) -> bool), ("next-compose", |r| matches!(r, Row::Compose { .. })), ("next-thread", |r| matches!(r, Row::Thread { .. }))] {
        let rt = drawn("padding", scene_name, (1280.0, 800.0));
        let at = row_of(&rt.state, want);
        let (card, kids) = children_of(&rt.elements(), &row_key(at));
        assert!(!kids.is_empty(), "{scene_name}: a card with something in it");
        let top = kids.iter().map(|k| k.rect[1]).fold(f32::MAX, f32::min);
        let bottom = kids.iter().map(|k| k.rect[1] + k.rect[3]).fold(0.0, f32::max);
        let left = kids.iter().map(|k| k.rect[0]).fold(f32::MAX, f32::min);
        let right = kids.iter().map(|k| k.rect[0] + k.rect[2]).fold(0.0, f32::max);
        assert_eq!(top - card.rect[1], 12.0, "{scene_name}: above");
        assert_eq!(card.rect[1] + card.rect[3] - bottom, 12.0, "{scene_name}: below");
        assert_eq!(left - card.rect[0], 12.0, "{scene_name}: left");
        assert_eq!(card.rect[0] + card.rect[2] - right, 12.0, "{scene_name}: right");
    }
}

// ---- 7. "Show all" ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn show_all_under_a_long_note_overlaps_nothing_at_three_sizes_and_the_preview_is_not_cut_through() {
    for size in SIZES {
        let rt = drawn("show-all", "next-thread", size);
        let els = rt.elements();
        let whole = find(&els, "whole");
        let card = els.iter().find(|e| whole.path.starts_with(&format!("{}/", e.path)) && e.key.as_deref().is_some_and(|k| k.starts_with("f0.h0.t"))).expect("its card").clone();
        let mine = format!("{}/", whole.path);
        let mut checked = 0;
        for e in els.iter().filter(|e| e.path.starts_with(&format!("{}/", card.path)) && e.path != whole.path && !e.path.starts_with(&mine)) {
            if e.rect[2] > 0.0 && e.rect[3] > 0.0 {
                checked += 1;
                assert!(!overlap(e.rect, whole.rect), "{size:?}: {:?} {:?} overlaps \"Show all\" {:?}", e.key, e.rect, whole.rect);
            }
        }
        assert!(checked >= 3, "the card's head, its text and the button at least: {checked}");
        // What the card shows of the note is the first paragraph; the code that follows it is not drawn at all until the button is pressed.
        let words: Vec<String> = els.iter().filter(|e| e.path.starts_with(&format!("{}/", card.path))).filter_map(|e| e.text.clone()).collect();
        assert!(words.iter().any(|w| w.contains("Do we still need")), "{words:?}");
        assert!(!words.iter().any(|w| w.contains("old_start, new_start")), "the fenced code is behind \"Show all\": {words:?}");
    }
}

#[test]
fn pressing_show_all_draws_the_whole_note_and_show_less_the_preview_again() {
    let mut rt = drawn("show-all-toggle", "next-thread", (1280.0, 800.0));
    let r = rect(&rt, "whole");
    tap(&mut rt, r);
    let words: Vec<String> = rt.elements().iter().filter_map(|e| e.text.clone()).collect();
    assert!(words.iter().any(|w| w.contains("old_start, new_start")), "the code is there: it is the note whole");
    assert!(find(&rt.elements(), "whole").label.as_deref() == Some("Show less"));
    let r = rect(&rt, "whole");
    tap(&mut rt, r);
    assert!(find(&rt.elements(), "whole").label.as_deref() == Some("Show all"));
}

#[test]
fn a_long_note_is_shown_by_whole_blocks_and_a_block_that_does_not_fit_is_cut_at_a_word_or_a_line() {
    // Whole blocks while they fit in three lines: the first paragraph, and not the fenced code after it.
    let body = "Do we still need `old_len`?\n\n```rust\nSome(Header { old_start })\n```";
    assert_eq!(preview(body), "Do we still need `old_len`?");
    // Two short paragraphs fit in three lines (a blank one counts), a third does not.
    assert_eq!(preview("one\n\ntwo\n\nthree"), "one\n\ntwo");
    // One paragraph longer than 280 characters is cut at a space, and says so.
    let long = "word ".repeat(120);
    let cut = preview(&long);
    assert!(cut.chars().count() <= 281 && cut.ends_with('\u{2026}') && !cut.contains("\u{2026} "), "{cut:?}");
    assert!(cut.trim_end_matches('\u{2026}').trim_end().split(' ').all(|w| w == "word"), "cut between words: {cut:?}");
    // A fenced block of many lines: its first three, and the fence closed again, so what the card draws is a whole code block.
    let code = format!("```rust\n{}```", (1..=9).map(|i| format!("line {i}\n")).collect::<String>());
    assert_eq!(preview(&code), "```rust\nline 1\nline 2\nline 3\n```");
    // A paragraph of several lines is cut at its third, with an ellipsis.
    assert_eq!(preview("a\nb\nc\nd\ne"), "a\nb\nc\u{2026}");
}

// ---- 8. the note's `⋯` ----------------------------------------------------------------------------------------------------------------------

const MORE: &str = "note-menu-0-trigger";

/// The labels of the menu items that are open.
fn entries(rt: &Runtime<Rundr>) -> Vec<String> {
    rt.elements().into_iter().filter(|e| e.path.contains("popup-menu") && e.role == "menuitem").filter_map(|e| e.label).collect()
}

#[test]
fn a_saved_note_has_a_more_button_at_its_top_right_that_shows_under_the_pointer_and_with_the_cursor_on_the_card() {
    let mut rt = drawn("more", "next-notes", (1280.0, 800.0));
    let els = rt.elements();
    let (card, more) = (find(&els, "f0.h0.n0"), find(&els, MORE));
    assert_eq!((more.rect[2], more.rect[3]), (20.0, 20.0));
    assert_eq!(more.rect[0] + more.rect[2], card.rect[0] + card.rect[2] - 12.0, "20 square, at the card's right padding");
    assert_eq!(more.rect[1], card.rect[1] + 12.0, "and its top padding: the top right");
    assert!(!has(&rt, "note-edit") && !has(&rt, "note-delete"), "Edit and Delete are in the menu, not buttons of the card");
    assert_eq!(more.opacity, 0.0, "hidden while the pointer is elsewhere and the cursor is not on the card");
    // Under the pointer.
    rt.pointer_move(card.rect[0] + 40.0, card.rect[1] + 60.0);
    frames(&mut rt, 12);
    assert_eq!(opacity(&rt, MORE), 1.0, "the card under the pointer shows it, fading in over HOVER_FADE (0.15 s)");
    rt.pointer_move(5.0, 5.0);
    frames(&mut rt, 12);
    assert_eq!(opacity(&rt, MORE), 0.0, "and the pointer gone hides it");
    // The cursor on the card.
    let on = view(&rt.state).rows.iter().position(|r| matches!(r, Row::Saved { n: 0, .. })).unwrap();
    rt.state.changes.get_mut("sp1").unwrap().move_to(on, &mut rune::Tx::default());
    settle(&mut rt.state);
    rt.invalidate();
    frames(&mut rt, 6);
    // (It fades in on the control spring, so a few more frames than a hover's instant one.)
    frames(&mut rt, 40);
    assert_eq!(opacity(&rt, MORE), 1.0, "the cursor on the card shows it with the pointer elsewhere");
    // The second note, the cursor not on it, has its own, hidden.
    assert_eq!(opacity(&rt, "note-menu-1-trigger"), 0.0);
}

#[test]
fn the_more_button_opens_edit_delete_and_copy_reference_under_it_and_the_keys_are_the_view_s_when_it_closes() {
    let mut rt = drawn("more-menu", "next-notes", (1280.0, 800.0));
    let more = rect(&rt, MORE);
    tap(&mut rt, more);
    assert_eq!(entries(&rt), ["Edit", "Delete", "Copy reference", "Send to agent\u{2026}"]);
    assert_eq!(at(&rt.state), Row::Saved { f: 0, h: 0, n: 0 }, "the cursor went to the card");
    assert!(rt.state.next_menu_open() && rt.state.oc.popup.open_at("note-menu-0-trigger"));
    assert!(!rt.state.change_has_keys(), "while it is open the view has no keys");
    let menu = rect(&rt, "popup-menu");
    assert!(menu[0] + menu[2] <= more[0] + more[2] + 4.0 && menu[0] + menu[2] >= more[0] + more[2] - 4.0, "its end under the button's");
    assert!(menu[1] >= more[1] + more[3], "under it");
    // Escape closes it and the view's keys work at once (`k` is the view's own move, which from a card goes where the view's rules say); the button does not
    // hold the keyboard.
    let on = view(&rt.state).cursor;
    key(&mut rt, Key::Escape);
    assert!(!rt.state.next_menu_open());
    assert!(super::tests::keyboard_free(&rt), "nothing holds the keyboard");
    assert!(rt.state.change_has_keys(), "the keys are the view's");
    assert_eq!(view(&rt.state).cursor, on, "Escape did nothing else");
    assert!(super::super::tests::press(&mut rt.state, "k", &mut rune::Tx::default()));
    assert_ne!(view(&rt.state).cursor, on, "k is the view's");
    // A key the menu does not use closes it and goes to the view.
    let more = rect(&rt, MORE);
    tap(&mut rt, more);
    assert!(rt.state.next_menu_open());
    assert_eq!(view(&rt.state).cursor, on, "the cursor is on the card again");
    key(&mut rt, Key::Text("k".into()));
    assert!(!rt.state.next_menu_open(), "k closes the menu");
    assert_ne!(view(&rt.state).cursor, on, "and is the view's");
    // The header's `⋯` is the other menu: it opens its own, with none of the note's entries.
    let head = rect(&rt, "change-menu");
    tap(&mut rt, head);
    assert!(rt.state.next_menu_open() && rt.state.oc.popup.open_at("change-menu"));
    assert!(entries(&rt).iter().all(|l| l != "Edit" && l != "Delete" && l != "Copy reference"));
}

fn pick(rt: &mut Runtime<Rundr>, label: &str) {
    let item = rt.elements().into_iter().find(|e| e.role == "menuitem" && e.label.as_deref() == Some(label) && e.path.contains("popup-menu")).unwrap_or_else(|| panic!("{label} is in the menu"));
    tap(rt, item.rect);
}

#[test]
fn edit_opens_the_composer_on_the_note_and_delete_removes_it_as_the_keys_do() {
    let mut rt = drawn("more-edit", "next-notes", (1280.0, 800.0));
    let (count, body) = (view(&rt.state).notes.count(), view(&rt.state).notes.get(0).unwrap().body.clone());
    let more = rect(&rt, MORE);
    tap(&mut rt, more);
    pick(&mut rt, "Edit");
    let v = view(&rt.state);
    assert!(v.compose.is_some_and(|c| c.existing == Some(0)), "the composer is open on the note");
    assert_eq!(rt.state.change_note_edit.text, body);
    assert!(!rt.state.next_menu_open());
    // Delete.
    let mut rt = drawn("more-delete", "next-notes", (1280.0, 800.0));
    let more = rect(&rt, MORE);
    tap(&mut rt, more);
    pick(&mut rt, "Delete");
    assert_eq!(view(&rt.state).notes.count(), count - 1, "the note is gone");
    assert!(!rt.state.next_menu_open());
    // The keys are the same: `e` on the card opens the composer, and so does `d d` delete.
    let mut s = next("more-keys", "next-notes");
    let on = view(&s).rows.iter().position(|r| matches!(r, Row::Saved { n: 0, .. })).unwrap();
    s.changes.get_mut("sp1").unwrap().move_to(on, &mut rune::Tx::default());
    super::tests::act(&mut s, Act::NoteEdit);
    assert!(view(&s).compose.is_some_and(|c| c.existing == Some(0)));
    let mut s = next("more-keys-d", "next-notes");
    s.changes.get_mut("sp1").unwrap().move_to(on, &mut rune::Tx::default());
    super::tests::act(&mut s, Act::NoteDelete);
    assert_eq!(view(&s).notes.count(), count - 1);
}

#[test]
fn copy_reference_puts_path_and_line_on_the_clipboard_and_says_so_in_a_toast() {
    let mut rt = drawn("more-copy", "next-notes", (1280.0, 800.0));
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    for (n, key) in [(0, "note-menu-0-trigger"), (1, "note-menu-1-trigger")] {
        // The second note is on a hunk's line range further down: the reference is `path:line` or `path:start-end`, as the export has it.
        let more = rect(&rt, key);
        tap(&mut rt, more);
        let item = rt.elements().into_iter().find(|e| e.role == "menuitem" && e.label.as_deref() == Some("Copy reference")).expect("in the menu");
        tap(&mut rt, item.rect);
        let copied = board.text().map(|t| t.to_string()).unwrap_or_default();
        // What the notes list and the export call the note's place, less the old side's mark.
        let place = view(&rt.state).note_line(n).unwrap().0;
        assert_eq!(copied, place.trim_end_matches(" (old)"), "note {n}");
        let numbers = copied.rsplit_once(':').unwrap().1;
        assert!(numbers.split('-').all(|p| p.parse::<u32>().is_ok()) && numbers.split('-').count() <= 2, "{copied:?}: a line or a range");
        rt.state.pump_toasts(&mut rune::Tx::default());
        let toasts = rt.state.toast_titles();
        assert!(toasts.iter().any(|t| t == "Reference copied"), "{toasts:?}");
        assert!(!rt.state.change_options_open, "the menu closed");
    }
}

// ---- 9. the empty state's button ----------------------------------------------------------------------------------------------------------------

#[test]
fn compare_against_is_a_ghost_button_and_try_again_is_the_one_filled_button_of_the_failed_state() {
    let p = pal(true);
    let rt = drawn("ghost", "next-empty", (1280.0, 800.0));
    let els = rt.elements();
    let compare = find(&els, "change-compare");
    assert_eq!(compare.fill.a, 0.0, "no fill until it is hovered");
    assert_eq!(compare.role, "button");
    let filled = |els: &[ElementInfo]| els.iter().filter(|e| e.role == "button" && e.fill == p.interactive).count();
    assert_eq!(filled(&els), 0, "nothing on the empty screen is filled");
    // Hovered, it takes the hover overlay (the instant hover of the window).
    let r = compare.rect;
    let mut rt = rt;
    rt.pointer_move(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    frames(&mut rt, 4);
    assert!(find(&rt.elements(), "change-compare").hover > 0.0);
    // The failed state: "Try again" is the one filled button there.
    let mut s = next("failed", "next-empty");
    s.changes.get_mut("sp1").unwrap().load = Load::Failed("git is not here".into());
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    let els = rt.elements();
    assert_eq!(filled(&els), 1);
    assert_eq!(find(&els, "change-try-again").fill, p.interactive);
    assert!(!has(&rt, "change-compare"));
}

// ---- 11. the file header's chevron ----------------------------------------------------------------------------------------------------------------

#[test]
fn the_chevron_of_a_file_header_shows_only_under_the_pointer_viewed_or_not_and_a_checked_box_stays() {
    let mut rt = drawn("chevron", "next-ticks", (1280.0, 800.0));
    let v = view(&rt.state);
    let viewed: Vec<usize> = (0..v.diff.files().len()).filter(|f| v.tick(*f) == Some(Tick::Viewed)).collect();
    assert!(!viewed.is_empty() && viewed.iter().all(|f| v.diff.collapsed(*f)), "the scene has viewed files, which are folded");
    let header_of = |els: &[ElementInfo], key: &str, f: usize| els.iter().find(|e| e.key.as_deref() == Some(key) && e.path.contains(&format!("/df{f}/"))).cloned();
    let els = rt.elements();
    let mut seen = 0;
    for f in 0..view(&rt.state).diff.files().len() {
        let Some(fold) = header_of(&els, "fold", f) else { continue };
        seen += 1;
        assert_eq!(fold.opacity, 0.0, "file {f}: hidden while the pointer is elsewhere (it was always shown on a folded file)");
        if viewed.contains(&f) {
            let checked = header_of(&els, "viewed", f).expect("a viewed file has its box");
            assert_eq!(checked.opacity, 1.0, "file {f}: the checked box stays");
        }
    }
    assert!(seen >= 2, "headers are in the window: {seen}");
    // A viewed (folded) file's header under the pointer shows it.
    let f = viewed.iter().copied().find(|f| header_of(&els, "fold", *f).is_some()).expect("a viewed file's header is in the window");
    let head = rect(&rt, &format!("df{f}"));
    rt.pointer_move(head[0] + 200.0, head[1] + 16.0);
    frames(&mut rt, 12);
    assert_eq!(header_of(&rt.elements(), "fold", f).unwrap().opacity, 1.0);
}

// ---- 4 and 10. contrast ----------------------------------------------------------------------------------------------------------------------

/// WCAG 2.x relative luminance of an opaque colour, from its sRGB bytes.
fn luminance(c: Color) -> f64 {
    let h = c.hex();
    let lin = |i: usize| {
        let v = f64::from(u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0)) / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(1) + 0.7152 * lin(3) + 0.0722 * lin(5)
}

/// WCAG contrast ratio of `ink` on `ground` (`ink` laid over `ground` first when it is translucent).
fn contrast(ink: Color, ground: Color) -> f64 {
    let (a, b) = (luminance(flat(ink, ground)), luminance(ground));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The grounds a muted ink is set on in the `next` view: the pane, a card, a card under the cursor, the fold row, the code, a selected and a hovered row.
fn grounds(p: &Pal) -> [(&'static str, Color); 7] {
    [("bg_base", p.bg_base), ("layer1", p.layer1), ("layer2", p.layer2), ("fold", p.diff.separator), ("code_bg", p.code_bg), ("pressed", flat(p.pressed, p.bg_base)), ("hover", flat(p.hover, p.bg_base))]
}

#[test]
fn the_muted_ink_is_4_5_to_1_or_more_on_every_ground_it_is_set_on_in_both_appearances() {
    for dark in [true, false] {
        let p = pal(dark);
        for (name, ground) in grounds(p) {
            let ratio = contrast(p.muted, ground);
            assert!(ratio >= 4.5, "dark={dark}: muted on {name} is {ratio:.2}");
        }
    }
}

/// The ink of the first text element with `key` whose path holds `within`.
fn ink(els: &[ElementInfo], key: &str, within: &str) -> Color {
    els.iter().find(|e| e.key.as_deref() == Some(key) && e.path.contains(within)).unwrap_or_else(|| panic!("no text {key:?} in {within:?}")).text_color.expect("a text")
}

#[test]
fn every_small_text_of_the_view_is_drawn_in_an_ink_that_is_4_5_to_1_on_its_ground_in_both_appearances() {
    for dark in [true, false] {
        let p = pal(dark);
        let mut checks: Vec<(String, Color, Color)> = Vec::new();
        let mut add = |what: &str, ink: Color, ground: Color| checks.push((what.to_owned(), ink, ground));
        // Review: the toolbar's index, a tab's count, a file header's folder, the fold row's count and the signature after it.
        let rt = built("ink-review", "next-review", (1280.0, 800.0), 1.0, dark);
        let els = rt.elements();
        add("the toolbar's index", ink(&els, "chg-index", ""), p.bg_base);
        add("a tab's count", ink(&els, "count", "tab-review"), p.layer2);
        add("a file header's folder", ink(&els, "dir", "/df0/"), p.bg_base);
        add("the fold row's count", ink(&els, "count", "/df0.g"), p.diff.separator);
        add("the fold row's signature", ink(&els, "hint", "/df0.g"), p.diff.separator);
        // The cards.
        let rt = built("ink-notes", "next-notes", (1280.0, 800.0), 1.0, dark);
        let els = rt.elements();
        add("a note's place", ink(&els, "place", "f0.h0.n0"), p.layer1);
        let rt = built("ink-thread", "next-thread", (1280.0, 800.0), 1.0, dark);
        let els = rt.elements();
        add("a thread's age", ink(&els, "age", "f0.h0.t0"), p.layer1);
        add("a folded thread's line", ink(&els, "folded", "f0.h1.t2"), opencode_code_view::notes::comment_bg(p));
        // An empty state.
        let rt = built("ink-empty", "next-empty", (1280.0, 800.0), 1.0, dark);
        let els = rt.elements();
        add("an empty state's detail", ink(&els, "state-detail", ""), p.bg_base);
        for (what, ink, ground) in checks {
            let ratio = contrast(ink, ground);
            assert!(ratio >= 4.5, "dark={dark}: {what} is {ratio:.2}:1");
        }
    }
}
