//! The file jump, the whole-file buffer and the repository search of the `next` view, in process: each opens by its key and by its palette command, has the
//! measures OpenCode's presets give (rows of 32, the palette's 12 pt corners, a dialog at most the window less 64 high), closes with Escape and leaves nothing
//! holding the keyboard, and does what the classic view's does with the same model (a file chosen opens the buffer, a result opens it on its line, `q` is the way back).
//! The fixture is `change-review`: seven files at the head (parse.rs and fold.rs touched by the change), `parse.rs` with lines 10 and 13 added.

use super::super::tests::scene;
use super::tests::settle;
use crate::state::Rundr;
use rune::{ElementInfo, Env, Key, KeyEvent, Mods, Runtime, Tx};

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// A window over `s`, with the app's own chords (what a key no control took does: `handle_key`) as the window gives them.
fn drawn(s: Rundr, size: (f32, f32)) -> Runtime<Rundr> {
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, size, Env::new(true, 1.0), text);
    rt.on_key = Some(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.handle_key(ev, tx, false));
    // The app's clock, as the window runs it: the models' poll, with the frame's own `Tx` (what it scrolls to is asked of that).
    rt.poll = Some(|s: &mut Rundr, _t: f64, tx: &mut Tx| {
        tx.animated();
        s.poll(tx)
    });
    frames(&mut rt, 6);
    rt
}

fn settled(rt: &mut Runtime<Rundr>) {
    frames(rt, 6);
    rt.invalidate();
    frames(rt, 6);
}

fn send(rt: &mut Runtime<Rundr>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    settled(rt);
}

/// A key as the person types it, plain.
fn press(rt: &mut Runtime<Rundr>, key: Key) {
    send(rt, key, Mods::default());
}

fn text(rt: &mut Runtime<Rundr>, words: &str) {
    for c in words.chars() {
        press(rt, Key::Text(c.to_string()));
    }
}

/// `space` and then `key`, as the sequencer takes them.
fn leader(rt: &mut Runtime<Rundr>, key: &str) {
    press(rt, Key::Text(" ".into()));
    press(rt, Key::Text(key.into()));
}

fn els(rt: &Runtime<Rundr>) -> Vec<ElementInfo> {
    rt.elements()
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    els(rt).iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

// ---- the file jump ----------------------------------------------------------------------------------------------------------------------------

// ---- the whole-file buffer --------------------------------------------------------------------------------------------------------------------

#[test]
fn a_file_cut_at_the_cap_says_so_by_the_caveat_mark_in_its_head_and_a_stopped_search_by_the_mark_in_its_status() {
    let caveats = |name: &str| {
        let mut s = scene(name, "change-caveats-review");
        s.settings.changes_ui = crate::settings::ChangesUi::Next;
        s.next_apply();
        settle(&mut s);
        drawn(s, (1280.0, 800.0))
    };
    let mut rt = caveats("buffer-cut");
    leader(&mut rt, "f");
    text(&mut rt, "log");
    press(&mut rt, Key::Enter);
    let all = els(&rt);
    let mark = all.iter().find(|e| e.key.as_deref() == Some("caveat-buffer") && e.path.contains("buffer-head")).expect("the mark is in the head");
    assert_eq!(mark.label.as_deref(), Some("Caveat: Only the first 2 MB of this file are shown"));
    let mut rt = caveats("grep-cut");
    leader(&mut rt, "g");
    text(&mut rt, "needle");
    press(&mut rt, Key::Enter);
    let all = els(&rt);
    assert!(all.iter().any(|e| e.key.as_deref() == Some("caveat-grep") && e.path.contains("grep-status")), "the mark is by the count");
    let said = all.iter().find(|e| e.key.as_deref() == Some("grep-status-text")).and_then(|e| e.text.clone());
    assert_eq!(said.as_deref(), Some("The first 3 matches, in 1 file: the search stopped there. Narrow the query."));
    // A search that found them all has none.
    let mut rt = caveats("grep-whole");
    leader(&mut rt, "g");
    text(&mut rt, "needle one");
    press(&mut rt, Key::Enter);
    assert!(!has(&rt, "caveat-grep"));
}

// ---- the repository search --------------------------------------------------------------------------------------------------------------------

