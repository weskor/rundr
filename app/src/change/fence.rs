//! The keys of a dialog's body. The height rule of every dialog (at most the window less [`layout::dialog::EDGE`] on each side, the body scrolling between the title and
//! the footer) is the preset's (`next::dialog::layer`), which draws the dialogs of both Changes views.
//!
//! A body with no list selection of its own is [`body`]: a focusable scroll that takes the keyboard when the dialog opens and answers to `j` `k`, the arrows,
//! `space`, Page Up and Page Down, Home and End. A dialog whose list has a selection (the notes, the summary, the agents) keeps `j` and `k` for that.

use super::layout;
use crate::state::Rundr;
use rune::{El, Key, KeyEvent, ScrollSpec, Tx, col};

/// How far `j`, `k` and the arrows scroll a body: a list row and a point.
const LINE: f32 = layout::row::LIST;

/// How tall the window is, as the last layout found it (a window not laid out yet is as tall as the smallest the app is made for).
pub fn window_h() -> f32 {
    rune::memo::layout_size("window").map_or(700.0, |size| size[1])
}

/// A scrolling body, keyed `key`, that holds `children` and answers to the keys (see the module): for a dialog with no list of its own.
pub fn body(s: &Rundr, key: &'static str, children: impl IntoIterator<Item = El>) -> El {
    let seen = s.dialog_scroll.clone();
    let hand = |s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| keys(s, ev, tx, key);
    col().key(key).w_full().focusable(true).autofocus().scroll(ScrollSpec { stick_bottom: false }).on_scroll_offset(move |p: rune::ScrollPos| seen.set([p.offset[1], p.max[1], p.viewport[1]])).on_key(hand).children(children)
}

/// The keys of [`body`]: where it goes, and whether the key was one of those.
fn keys(s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx, key: &str) -> bool {
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo {
        return false;
    }
    let [at, max, view] = s.dialog_scroll.get();
    let page = (view * 0.9).max(LINE);
    let to = match &ev.key {
        Key::Down => at + LINE,
        Key::Up => at - LINE,
        Key::PageDown => at + page,
        Key::PageUp => at - page,
        Key::Home => 0.0,
        Key::End => max,
        Key::Text(t) if !ev.mods.shift => match t.as_str() {
            "j" => at + LINE,
            "k" => at - LINE,
            " " => at + page,
            _ => return false,
        },
        _ => return false,
    };
    tx.scroll_to_y(key, to.clamp(0.0, max));
    true
}
