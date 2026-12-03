//! The Changes view, in process: what its model side does (rows with no hunk headers, the cursor, the code view told what the model holds, the rules of
//! reading) and what it draws, read back from the elements of a frame in a window of a given size. The scenes are `change-*` (`scenes.rs`). The helpers
//! here (`window`, `settle`, `act`) are the other test files' too.

use rundr_settings::seq::Act;
use super::tests::{press, scene};
use super::ChangeView;
use rundr_change::Mode;
use crate::state::Rundr;
use rune::{Runtime, Tx};

pub(crate) fn view(s: &Rundr) -> &ChangeView {
    &s.changes["sp1"]
}

/// What the window does each frame of the clock: the models' poll, which brings the code view up to date.
pub(crate) fn settle(s: &mut Rundr) {
    let mut tx = Tx::default();
    s.poll_change_at(1.0, &mut tx);
}

pub(crate) fn window(name: &str, scene_name: &str) -> Rundr {
    let mut s = scene(name, scene_name);
    settle(&mut s);
    s
}

pub(crate) fn act(s: &mut Rundr, act: Act) {
    let mut tx = Tx::default();
    s.change_act(act, &mut tx);
    settle(s);
}

pub(crate) fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key))
}

// ---- rows, motions, the cursor -----------------------------------------------------------------------------------------------------------

// ---- reading ---------------------------------------------------------------------------------------------------------------------------

// ---- the drawing -----------------------------------------------------------------------------------------------------------------------

#[test]
fn no_key_and_no_menu_entry_starts_a_generation_or_a_send_by_itself() {
    let mut s = window("nothing-starts", "change-review");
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
        assert!(!view(&s).lesson.generation.running(), "{key} did not start a generation");
        assert!(s.changes.review.send.is_none(), "{key} did not send");
    }
}
