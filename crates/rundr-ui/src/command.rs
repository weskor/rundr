//! A command a person runs ([`command_block`]): `rundr board tasks approve 14`, `hc server status`, a prompt to paste. Mono text on a `layer1` surface with a copy button at its top right that
//! turns into a check for a moment once it has copied; one line or several, selectable. Use it wherever the way forward is a command: the Board's approve, an empty page's how-to, an error's
//! fix ([`crate::problem::Failed::command`]). Never draw a command as faint text with no way to copy it.
//!
//! The kit owns the "copied" state: a block is keyed (`key`), the copy remembers its key for [`COPIED_FOR`] and the window's poll ([`tick`]) says when it is over, so a caller keeps no field and no
//! timer. What is copied is the command without its trailing line break: a pasted line that ends in one runs in a terminal before the person has read it.

use crate::tokens::{self, On, Surface, elevation::ring_in, radius, space, ty};
use rune::{El, Tx, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;
use std::cell::RefCell;
use std::collections::HashMap;

/// How long the check shows after a copy, in seconds: the one duration of every "copied".
pub const COPIED_FOR: f64 = 1.5;

#[derive(Default)]
struct Copied {
    /// The app's clock as of the last poll or copy.
    now: f64,
    /// Each copied block's key and the clock at which its check goes.
    until: HashMap<String, f64>,
}

thread_local! {
    static COPIED: RefCell<Copied> = RefCell::new(Copied::default());
}

/// The window's poll says what time it is (the app's clock, virtual in a headless run). Whether a check ended since the last tick: the window then builds its view once more.
pub fn tick(now: f64) -> bool {
    COPIED.with_borrow_mut(|c| {
        c.now = now;
        let before = c.until.len();
        c.until.retain(|_, end| *end > now);
        c.until.len() != before
    })
}

fn is_copied(key: &str) -> bool {
    COPIED.with_borrow(|c| c.until.get(key).is_some_and(|end| *end > c.now))
}

/// The block's key has just been copied, at `now` on the app's clock.
fn copied(key: &str, now: f64) {
    COPIED.with_borrow_mut(|c| {
        c.now = now;
        c.until.insert(key.to_owned(), now + COPIED_FOR);
    });
}

/// What a copy puts on the clipboard: the command as it reads, no trailing line break.
fn body(command: &str) -> &str {
    command.trim_end_matches(['\n', '\r'])
}

/// The command as it is drawn: a space inside quotes is a non-breaking one, so a line breaks only at the spaces that separate words (a quoted sentence is one word, to a line and to the shell). What is
/// copied is [`body`], not this.
fn drawn(command: &str) -> String {
    let mut quote = None;
    command
        .chars()
        .map(|c| match (quote, c) {
            (None, '"' | '\'') => {
                quote = Some(c);
                c
            }
            (Some(q), _) if c == q => {
                quote = None;
                c
            }
            (Some(_), ' ') => '\u{a0}',
            _ => c,
        })
        .collect()
}

/// The copy button, keyed `<key>-copy`: 24 pt, the copy icon, a check for [`COPIED_FOR`] after it copies `body`.
pub fn copy_button<H: 'static>(k: &Kit, key: &str, text_to_copy: &str) -> El {
    let c = tokens::colors(k.dark);
    let (body, id) = (body(text_to_copy).to_owned(), key.to_owned());
    let words = if is_copied(key) { "Copied" } else { "Copy" };
    row()
        .key(format!("{key}-copy"))
        .role("button")
        .focusable(true).press_on_return()
        .preserve_focus_on_press(false)
        .label(words)
        .help(words)
        .size(space::H_SMALL, space::H_SMALL)
        .center()
        .radius(radius::CONTROL)
        .hover(c.hover)
        .press(c.pressed)
        .on_press_tx(move |_: &mut H, tx: &mut Tx| {
            tx.copy(body.clone());
            copied(&id, tx.clock());
            tx.wake_after(std::time::Duration::from_secs_f64(COPIED_FOR));
        })
        .child(if is_copied(key) { rune::icon(&ic::CHECK, 14.0).color(c.icon) } else { rune::icon(&ic::COPY, 14.0).color(c.icon) })
}

/// The block, keyed `key`, sitting on `on` (`On::Card` for a page or a pane): `command` as mono text on the surface one layer up from it (`layer1` on a card, `layer2` on a dialog's `layer1`: a block
/// whose fill is its surface's would lose it and keep only its ring), a command that is longer than the block wraps anywhere (a path or an id has no spaces), and the copy button at its end.
pub fn command_block<H: 'static>(k: &Kit, key: &str, command: &str, on: On) -> El {
    let c = tokens::colors(k.dark);
    let fill = if matches!(on.raised(), On::Surface(Surface::Layer2, _)) { c.layer2 } else { c.layer1 };
    let command = body(command);
    let words = text(drawn(command)).key(format!("{key}-text")).font(ty::CODE).color(c.text).wrap_anywhere().selectable(true).grow(1.0).shrink().min_w(0.0);
    row()
        .key(key.to_owned())
        .w_full()
        .items_start()
        .gap(space::S4)
        .padding(space::S4)
        .radius(radius::CONTROL)
        .fill(fill)
        .box_shadow(ring_in(c.border_muted))
        .child(row().grow(1.0).shrink().min_w(0.0).pl(space::S3).py(space::S2).child(words))
        .child(copy_button::<H>(k, key, command))
}

/// A block that shows its check, for a story (the clock is the story's).
pub(crate) fn show_copied(key: &str) {
    COPIED.with_borrow_mut(|c| c.until.insert(key.to_owned(), f64::INFINITY));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_sentence_is_one_word_to_the_line_and_the_copy_is_the_command_as_it_reads() {
        let command = "rundr board tasks cancel 14 \"no longer needed\" --x 'a b'\n";
        assert_eq!(drawn(command), "rundr board tasks cancel 14 \"no\u{a0}longer\u{a0}needed\" --x 'a\u{a0}b'\n");
        assert_eq!(body(command), "rundr board tasks cancel 14 \"no longer needed\" --x 'a b'");
        // A quote of the other kind inside a quote does not close it.
        assert_eq!(drawn("echo \"it's a b\" c d"), "echo \"it's\u{a0}a\u{a0}b\" c d");
    }
}
