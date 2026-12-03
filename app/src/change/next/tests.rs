//! The `next` view, in process: what its model side does (rows with no hunk headers, the cursor, the code view told what the model holds, the rules of
//! reading) and what it draws, read back from the elements of a frame in a window of a given size. The scenes are `next-*` (`scenes.rs`); what is
//! unchanged from the classic view (every rule of reading, the key grammar) is tested here through `next` as well, since a different drawing is where
//! those rules could silently stop holding.

use super::super::grammar::{Place, honours};
use super::super::keys::{Act, BINDINGS};
use super::super::rows::Row;
use super::super::tests::{press, scene};
use super::super::{ChangeView, Mode};
use crate::state::Rundr;
use rune::{Runtime, Tx};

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

pub(super) fn act(s: &mut Rundr, act: Act) {
    let mut tx = Tx::default();
    s.change_act(act, &mut tx);
    settle(s);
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

// ---- rows, motions, the cursor -----------------------------------------------------------------------------------------------------------

// ---- reading ---------------------------------------------------------------------------------------------------------------------------

// ---- the drawing -----------------------------------------------------------------------------------------------------------------------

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

