//! The third round of the `next` view: the Overview page, the dialogs, the menus on `opencode-ui`'s popup engine, the toasts and the states. What is drawn in
//! pixels is read back from a picture in `app/tests/next.rs`; this is what the elements say.

use super::super::overview::Item;
use super::super::tests::{runtime, scene};
use super::tests::{has, next, settle};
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

// ---- the Overview ------------------------------------------------------------------------------------------------------------------------------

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

// ---- dialogs -------------------------------------------------------------------------------------------------------------------------------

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

// ---- menus ---------------------------------------------------------------------------------------------------------------------------------

// ---- toasts --------------------------------------------------------------------------------------------------------------------------------

// ---- states --------------------------------------------------------------------------------------------------------------------------------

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
