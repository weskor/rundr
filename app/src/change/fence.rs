//! One rule for the height of every dialog of the Changes view (the summary, the notes list, the repository search, the walkthrough instructions, the agent
//! chooser, the keys help, and the send review's preview that has it in its own way): at most the window less [`layout::dialog::EDGE`] on each side, with the
//! kit `Dialog`'s header and the footer where they are and the body scrolling between them. The kit's `Dialog` does not bound its panel ("content taller than
//! the window isn't scrolled"), so what a dialog builds is [`fenced`]: one column no taller than what the header leaves, the part that scrolls shrinking inside it.
//!
//! A body with no list selection of its own is [`body`]: a focusable scroll that takes the keyboard when the dialog opens and answers to `j` `k`, the arrows,
//! `space`, Page Up and Page Down, Home and End. A dialog whose list has a selection (the notes, the summary, the agents) keeps `j` and `k` for that.

use super::layout::{self, dialog};
use crate::state::Rundr;
use rune::{El, Key, KeyEvent, ScrollSpec, Tx, col};

/// How far `j`, `k` and the arrows scroll a body: a list row and a point.
const LINE: f32 = layout::row::LIST;

/// How tall the window is, as the last layout found it (a window not laid out yet is as tall as the smallest the app is made for).
pub fn window_h() -> f32 {
    rune::memo::layout_size("window").map_or(700.0, |size| size[1])
}

/// What a dialog's body and footer have: the tallest a dialog is, less its header (`header` points: [`dialog::HEADER_H`], and more where the kit draws a description).
pub fn room(header: f32) -> f32 {
    dialog::max_h(window_h()) - header
}

/// `above` (what stays above the scroll), the `scroll` that takes what is left, and the `footer` that stays under it, in one column that is at most [`room`] high
/// and as tall as its content when that is less. `scroll` has its own `.scroll(..)` (and may have a `max_h` of its own where a list should not grow with a tall window).
pub fn fenced(above: impl IntoIterator<Item = El>, scroll: El, footer: Option<El>) -> El {
    fenced_in(dialog::HEADER_H, above, scroll, footer)
}

/// [`fenced`] for a dialog whose header is `header` points high.
pub fn fenced_in(header: f32, above: impl IntoIterator<Item = El>, scroll: El, footer: Option<El>) -> El {
    col().key("dialog-fence").w_full().max_h(room(header)).min_h(0.0).children(above).child(scroll.shrink().min_h(0.0)).children(footer)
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
