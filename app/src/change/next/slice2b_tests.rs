//! The third round of the `next` view: the Overview page, the dialogs, the menus on `opencode-ui`'s popup engine, the toasts and the states. What is drawn in
//! pixels is read back from a picture in `app/tests/next.rs`; this is what the elements say.

use super::super::overview::Item;
use super::super::tests::{runtime, scene};
use super::super::tree::Scope;
use super::super::Mode;
use super::tests::{click, has, keyboard_free, next, rect, settle, shown, view};
use crate::state::{Overlay, Rundr};
use rune::{Key, KeyEvent, Mods, Runtime, Tx};

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn press(rt: &mut Runtime<Rundr>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    frames(rt, 6);
}

/// A window as the app runs it: the chords no control took go to `handle_key`, and the clock polls the models.
fn live(s: Rundr, size: (f32, f32)) -> Runtime<Rundr> {
    let mut rt = runtime(s, size);
    rt.on_key = Some(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.handle_key(ev, tx, false));
    rt.poll = Some(|s: &mut Rundr, _t: f64, tx: &mut Tx| {
        tx.animated();
        s.poll(tx)
    });
    frames(&mut rt, 6);
    rt
}

fn texts_of(rt: &Runtime<Rundr>, under: &str) -> Vec<String> {
    rt.elements().into_iter().filter(|e| e.path.contains(under)).filter_map(|e| e.text).collect()
}

/// The words of each row of the keys help.
fn rows_of(rt: &Runtime<Rundr>) -> Vec<String> {
    rt.elements().into_iter().filter(|e| e.key.as_deref() == Some("about") && e.path.contains("help-dialog")).filter_map(|e| e.text).collect()
}

// ---- the Overview ------------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_overview_is_one_column_of_sections_in_the_order_of_the_page_and_no_row_is_under_48() {
    let rt = shown("ov-order", "next-overview-discussion", (1280.0, 800.0));
    let page = rect(&rt, "overview");
    assert!(page[2] <= 696.0 + 32.0 + 0.5, "the column is OpenCode's settings column: {page:?}");
    let tops: Vec<(&str, f32)> = ["overview-head", "overview-checks", "overview-discussion", "overview-description"].into_iter().map(|k| (k, rect(&rt, k)[1])).collect();
    assert!(tops.windows(2).all(|w| w[0].1 < w[1].1), "head, Checks, Discussion, Description from the top: {tops:?}");
    // Every row of a list (a check, a thread, a commit) is at least 48 pt tall, as OpenCode's settings rows are.
    let rows: Vec<_> = rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("overview-check-") || k.starts_with("overview-thread-") || k.starts_with("overview-commit-"))).collect();
    assert!(rows.len() >= 8, "the checks and the threads are rows: {}", rows.len());
    for r in rows {
        assert!(r.rect[3] >= 48.0 - 0.01, "{:?} is {} tall", r.key, r.rect[3]);
    }
}

#[test]
fn the_checks_say_how_many_fail_and_a_page_where_all_pass_is_one_collapsed_row() {
    let rt = shown("ov-failing", "next-overview", (1280.0, 800.0));
    assert!(texts_of(&rt, "overview-checks-head").iter().any(|t| t == "1 failing"), "the head of Checks counts them");
    assert!(has(&rt, "overview-check-0") && !has(&rt, "overview-checks-summary"), "the checks are listed one by one");
    let rt = shown("ov-passing", "next-overview-passing", (1280.0, 800.0));
    assert!(has(&rt, "overview-checks-summary") && !has(&rt, "overview-check-0"), "all passing: one row");
    assert!(texts_of(&rt, "overview-checks-summary").iter().any(|t| t.contains("8 passing")), "{:?}", texts_of(&rt, "overview-checks-summary"));
}

#[test]
fn a_dirty_tree_is_the_row_before_the_commits_and_the_commits_count_from_the_first_commit_not_the_tree() {
    let mut s = next("ov-dirty", "next-uncommitted");
    s.run("change.mode", serde_json::json!({ "mode": "overview" }), &mut Tx::default());
    settle(&mut s);
    // The commit under the cursor is the second one listed, not the one before it in the picker's list (which starts with the tree).
    s.changes.get_mut("sp1").unwrap().overview.cursor = Some(Item::Commit(1));
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    assert!(has(&rt, "overview-uncommitted"), "the working tree has its row");
    let commits: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).filter(|k| k.starts_with("overview-commit-")).collect();
    assert_eq!(commits.len(), 3, "the three commits and no fourth row for the tree: {commits:?}");
    let lit: Vec<_> = rt.elements().into_iter().filter(|e| e.key.as_deref() == Some("cursor") && e.path.contains("overview-commit-")).collect();
    assert_eq!(lit.len(), 1);
    assert!(lit[0].path.contains(&commits[1]), "the cursor is on the second commit: {}", lit[0].path);
    // No tick slot while no row has a tick: a commit's title starts where the tree row's does.
    let left = |key: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key}")).rect[0];
    assert_eq!(left("overview-uncommitted"), left(&commits[0]));
    assert!(rt.elements().iter().all(|e| e.key.as_deref() != Some("tick-slot")), "no empty slot in front of the titles");
}

#[test]
fn the_header_has_the_request_s_number_and_what_fails_and_pressing_that_shows_the_checks() {
    let mut s = next("ov-chip", "next-overview");
    s.run("change.mode", serde_json::json!({ "mode": "review" }), &mut Tx::default());
    settle(&mut s);
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    assert!(has(&rt, "change-request"), "the number, a link");
    assert_eq!(texts_of(&rt, "change-request-failing"), ["1 check failing"]);
    click(&mut rt, "change-request-failing");
    assert_eq!(view(&rt.state).mode, Mode::Overview);
}

#[test]
fn a_branch_with_no_request_has_a_page_with_what_applies_and_nothing_else() {
    let rt = shown("ov-none", "next-overview-none", (1280.0, 800.0));
    assert!(has(&rt, "overview-none") && has(&rt, "overview-commits") && has(&rt, "overview-kinds"));
    assert!(!has(&rt, "overview-checks") && !has(&rt, "overview-discussion"), "no request: no checks and no discussion");
    assert!(!has(&rt, "change-request"), "and no number in the header");
}

// ---- dialogs -------------------------------------------------------------------------------------------------------------------------------

/// The dialogs, each by the scene that opens it and the key of its card.
const DIALOGS: [(&str, &str); 6] = [
    ("next-send", "send-review-dialog"),
    ("next-summary", "change-summary-dialog"),
    ("next-ask", "change-ask-dialog"),
    ("next-instructions-dialog", "instructions-dialog"),
    ("next-confirm", "confirm-dialog"),
    ("next-grep", "change-grep-dialog"),
];

#[test]
fn every_dialog_fits_the_window_less_64_at_three_sizes_and_its_card_is_inside_it() {
    for (scene_name, card) in DIALOGS {
        for size in [(1280.0, 800.0), (1000.0, 700.0), (900.0, 600.0)] {
            let rt = shown("dlg-fit", scene_name, size);
            let r = rect(&rt, card);
            assert!(r[3] <= size.1 - 64.0 + 0.5, "{scene_name} at {size:?}: {} tall", r[3]);
            assert!(r[0] >= 0.0 && r[0] + r[2] <= size.0 + 0.5 && r[1] >= 0.0 && r[1] + r[3] <= size.1 + 0.5, "{scene_name} at {size:?}: {r:?} is inside");
        }
    }
}

#[test]
fn the_keys_help_is_a_searchable_list_of_what_the_keys_do_and_a_key_with_two_chords_is_one_row() {
    let mut s = next("dlg-help", "next-review");
    s.run("app.help", serde_json::Value::Null, &mut Tx::default());
    let mut rt = live(s, (1280.0, 800.0));
    assert!(rt.state.overlays.iter().any(|o| matches!(o, Overlay::Help)), "the help is open");
    let abouts = rows_of(&rt);
    for (title, n) in [("Show the keys", 1), ("Zoom in", 1), ("Command palette", 1)] {
        assert_eq!(abouts.iter().filter(|t| *t == title).count(), n, "{title}: {abouts:?}");
    }
    assert!(!abouts.iter().any(|t| t == "app.palette"), "a command with no palette title is not shown by its id");
    // Typing narrows it to what mentions it; Escape closes it and the view's keys are back.
    for c in "note".chars() {
        rt.key(KeyEvent { key: Key::Text(c.to_string()), mods: Mods::default() });
    }
    frames(&mut rt, 60);
    let narrowed = rows_of(&rt);
    assert!(!narrowed.is_empty() && narrowed.iter().all(|t| t.to_lowercase().contains("note")), "only what mentions it: {narrowed:?}");
    press(&mut rt, Key::Escape);
    assert!(rt.state.overlays.is_empty());
    assert!(rt.state.change_has_keys() && keyboard_free(&rt), "the keys are the view's again");
}

#[test]
fn escape_closes_the_send_preview_and_sends_nothing_and_the_keys_are_the_view_s() {
    let mut rt = live(next("dlg-send", "next-send"), (1280.0, 800.0));
    assert!(rt.state.overlays.iter().any(|o| matches!(o, Overlay::SendReview)), "the preview is open");
    // Enter does not send: only the one filled button does.
    press(&mut rt, Key::Enter);
    assert!(rt.state.send.as_ref().is_some_and(|s| !s.working()), "Enter does not send");
    assert!(rt.state.overlays.iter().any(|o| matches!(o, Overlay::SendReview)), "and the preview is still there");
    press(&mut rt, Key::Escape);
    assert!(rt.state.overlays.is_empty(), "Escape closes it");
    assert!(rt.state.send.is_none(), "nothing was sent");
    assert!(rt.state.change_has_keys());
}

#[test]
fn the_replace_dialog_replaces_only_on_its_button_and_escape_keeps_the_walkthrough() {
    let mut rt = live(next("dlg-replace", "next-confirm"), (1280.0, 800.0));
    assert!(has(&rt, "confirm-dialog"));
    let before = rt.state.changes["sp1"].generation.running();
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.changes["sp1"].generation.running(), before, "Enter alone makes nothing");
    press(&mut rt, Key::Escape);
    assert!(rt.state.overlays.is_empty() && !rt.state.changes["sp1"].generation.running(), "Escape closed it, and no model was asked");
}

#[test]
fn below_768_wide_a_dialog_is_a_sheet_at_the_foot_of_the_window() {
    let rt = shown("dlg-sheet", "next-send", (700.0, 700.0));
    let r = rect(&rt, "send-review-sheet");
    assert!(r[0].abs() < 1.0 && (r[2] - 700.0).abs() < 1.0, "the sheet is the window's width: {r:?}");
    assert!((r[1] + r[3] - 700.0).abs() < 1.0, "and sits on its foot: {r:?}");
}

// ---- menus ---------------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_tree_s_funnel_lists_what_the_tree_shows_and_a_pick_changes_it() {
    let mut rt = shown("menu-funnel", "next-kinds", (1280.0, 800.0));
    click(&mut rt, "change-tree-funnel");
    assert!(rt.state.next_menu_open());
    let items: Vec<String> = rt.elements().into_iter().filter(|e| e.path.contains("popup-menu") && e.role == "menuitem").filter_map(|e| e.label).collect();
    assert_eq!(&items[..2], ["Changed files", "All files"], "{items:?}");
    assert!(items.iter().any(|l| l.starts_with("Every kind")) && items.iter().any(|l| l.starts_with("Tests")), "the kinds of this change: {items:?}");
    // A kind narrows the tree and nothing else; the menu closes and the view has its keys.
    let all = view(&rt.state).tree.model.visible_len();
    click(&mut rt, "popup-item-kind-tests");
    assert!(!rt.state.next_menu_open() && keyboard_free(&rt));
    let v = view(&rt.state);
    assert_eq!(v.tree.kind, Some(rundr_explain::kinds::Kind::Tests));
    assert!(v.tree.model.visible_len() < all, "a narrower tree");
    assert_eq!(v.diff.files().len(), 9, "the diff keeps every file");
    // All files is the other scope.
    click(&mut rt, "change-tree-funnel");
    click(&mut rt, "popup-item-scope-all");
    assert_eq!(view(&rt.state).tree.scope, Scope::All);
}

#[test]
fn the_menu_s_rows_have_their_keys_as_keycaps_and_a_disabled_row_takes_no_press() {
    let mut rt = shown("menu-caps", "next-overview", (1280.0, 800.0));
    click(&mut rt, "change-menu");
    let caps = texts_of(&rt, "popup-item-compare");
    assert!(caps.iter().any(|t| t == "SPACE") && caps.iter().any(|t| t == "C"), "Compare against… has Space C: {caps:?}");
    // On the Overview "Diff options" is a row that does nothing.
    assert!(has(&rt, "popup-item-diff-options"), "the row is there");
    click(&mut rt, "popup-item-diff-options");
    assert!(rt.state.next_menu_open() && !has(&rt, "popup-item-whitespace"), "and opens nothing");
    press(&mut rt, Key::Escape);
    assert!(!rt.state.next_menu_open() && keyboard_free(&rt));
}

// ---- toasts --------------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_toast_is_at_the_window_s_lower_right_with_the_words_it_was_given() {
    let mut rt = live(scene("toast", "next-toasts"), (1280.0, 800.0));
    frames(&mut rt, 30);
    let titles = rt.state.toast_titles();
    assert!(titles.iter().any(|t| t == "Search"), "the newest is there: {titles:?}");
    let title = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("toast-title") && e.text.as_deref() == Some("Search")).expect("a toast is drawn");
    let [x, y, w, h] = title.rect;
    assert!(x + w <= 1280.0 && x > 1280.0 - 360.0, "in the right-hand 360 pt: {:?}", title.rect);
    assert!(y + h <= 800.0 && y > 800.0 - 160.0, "in the lower 160 pt: {:?}", title.rect);
}

// ---- states --------------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_states_say_what_they_are_and_offer_the_one_thing_to_do_about_it() {
    // Failed: why, and the one filled button.
    let rt = shown("st-failed", "next-failed", (1280.0, 800.0));
    assert_eq!(texts_of(&rt, "change-failed").first().map(String::as_str), Some("Can\u{2019}t read this change"));
    assert!(has(&rt, "change-try-again"));
    // Loading: the tree's column is skeleton rows, no sentence and no spinner, and there is nothing to press in the body.
    let rt = shown("st-loading", "next-loading", (1280.0, 800.0));
    assert!(has(&rt, "change-loading") && !has(&rt, "change-try-again") && has(&rt, "loading-rows"));
    assert!(texts_of(&rt, "change-loading").is_empty(), "a loading list says nothing");
    // Empty: compare against something else.
    let rt = shown("st-empty", "next-empty", (1280.0, 800.0));
    assert!(has(&rt, "change-empty") && has(&rt, "change-compare"));
    // Another machine: no view, no spinner.
    let rt = shown("st-remote", "next-remote", (1280.0, 800.0));
    assert!(has(&rt, "change-remote") && !has(&rt, "change-busy"), "nothing is being read");
}

// ---- keys that mean nothing here -------------------------------------------------------------------------------------------------------------

#[test]
fn the_diff_style_key_says_next_has_one_style_and_changes_nothing_while_classic_still_cycles_it() {
    use super::super::keys::Act;
    let mut s = next("style", "next-review");
    let before = s.settings.change_style;
    let mut tx = Tx::default();
    assert!(s.change_option_act(Act::CycleStyle, &mut tx), "the key is the option's");
    s.pump_toasts(&mut tx);
    assert_eq!(s.settings.change_style, before, "the setting is the classic view's and is left as it was");
    assert!(s.toast_titles().iter().any(|t| t == "Diff style"), "and it says why: {:?}", s.toast_titles());
    let mut c = scene("style-classic", "change-review");
    let before = c.settings.change_style;
    assert!(c.change_option_act(Act::CycleStyle, &mut tx));
    assert_ne!(c.settings.change_style, before, "the classic view cycles it");
}
