//! Setting a command's shortcut from the command palette (`docs/window-features.md`, "Set a command's shortcut from the palette"). The palette's lit command row records a key with
//! the Settings page's own machine ([`rundr_settings::recorder`]): [`recorder_event`] runs what it asks for and [`shortcut_edit`] makes the edit, so a key is refused, clashes, is
//! written to `keys.json` and is put to work as the Shortcuts section does it. The recorder is the Shortcuts state's `rebind` (one for the palette, beside the page's own); what is here is its driver (the keys it takes) and its foot.

use crate::shortcuts::{keys_editor, recorder_event};
use crate::PageView;
use opencode_ui::palette::Pal;
use opencode_ui::popover::LIST;
use opencode_ui::style::UI;
use rundr_settings::keysave::{self, Keyed};
use rundr_settings::recorder::{At, Event, Notice, State as Recorder};
use rundr_ui::buttons::text_button;
use rundr_ui::widgets::{KeySize, KeyTone, key_caps, key_hint};
use rune::{Color, El, Key, KeyEvent, Tx, row, text};

/// The height of the palette's foot.
pub const FOOT: f32 = 36.0;

/// What the lit row of the palette is, to the foot.
#[derive(Clone, Copy)]
pub enum Lit<'a> {
    /// A row that is not a command (a space, a tab, an agent, a Settings row), or none.
    Other,
    /// A command that a key may run.
    Command(&'a str),
}

/// The recorder takes `event`.
pub fn rebind_event<H: PageView>(s: &mut H, event: Event, tx: &mut Tx) {
    recorder_event(s, event, tx, |s: &mut H| (&mut s.page_mut().shortcuts.rebind, None));
}

/// Starts recording a key for `action`: it replaces the command's first key, or is its first. A keys file that does not read is said and nothing starts.
pub fn rebind_start<H: PageView>(s: &mut H, action: &str, tx: &mut Tx) {
    match keys_editor(s) {
        Ok(editor) => {
            let replacing = editor.row(action).and_then(|r| r.keys.first().map(|k| k.words.clone()));
            rebind_event(s, Event::Press { id: action.to_owned(), replacing }, tx);
        }
        Err(why) => rebind_event(s, Event::Declined { at: At::Row(action.to_owned()), why }, tx),
    }
}

/// The command's first key taken off.
pub fn rebind_remove<H: PageView>(s: &mut H, action: &str, tx: &mut Tx) {
    let first = keys_editor(s).ok().and_then(|e| e.row(action)).and_then(|r| r.keys.first().map(|k| k.words.clone()));
    if let Some(words) = first {
        rebind_event(s, Event::Unbind { id: action.to_owned(), words }, tx);
    }
}

/// A key typed in the palette's search field: whether the recorder took it (while a shortcut is being recorded or asked about, every key; Ctrl+Enter and Ctrl+Shift+Enter on a
/// command's lit row; Escape that takes away what was said). `action`: the command of the lit row, if it is one.
pub fn rebind_key<H: PageView>(s: &mut H, ev: &KeyEvent, action: Option<&str>, tx: &mut Tx) -> bool {
    if matches!(s.page().shortcuts.rebind, Recorder::Clash { .. }) {
        match ev.key {
            Key::Enter => rebind_event(s, Event::Reassign, tx),
            Key::Escape => rebind_event(s, Event::Dismiss, tx),
            _ => {}
        }
        return true;
    }
    if s.page().shortcuts.rebind.recording().is_some() {
        let keyed = keysave::key_event(&s.page().shortcuts.rebind, s.page().shortcuts.editor.as_ref(), ev, tx);
        tx.instant();
        if let Keyed::Event(event) = keyed {
            rebind_event(s, event, tx);
        }
        return true;
    }
    // What the last change said goes with the next key; Escape only takes it away.
    if s.page().shortcuts.rebind.says() {
        rebind_event(s, Event::Dismiss, tx);
        if ev.key == Key::Escape {
            return true;
        }
    }
    let (set, remove) = (ev.key == Key::Enter && ev.mods.cmd && !ev.mods.shift, ev.key == Key::Enter && ev.mods.cmd && ev.mods.shift);
    match (action, set, remove) {
        (Some(a), true, _) => rebind_start(s, a, tx),
        (Some(a), _, true) if s.keymap().label_for(a).is_some() => rebind_remove(s, a, tx),
        _ => return set || remove,
    }
    true
}

/// The keys that set and remove the lit row's shortcut, as caps: Ctrl+Enter and Ctrl+Shift+Enter (⌘ on a Mac). Enter alone runs the row.
fn set_keys() -> [&'static [&'static str]; 2] {
    [&["mod", "Enter"], &["mod", "Shift", "Enter"]]
}

/// The palette's foot: what the lit row's keys do (Enter runs it; on a command Ctrl+Enter sets its shortcut, and Ctrl+Shift+Enter takes it off where it has one), or, while a shortcut
/// is being set, what the recorder says (the Settings page's words: "Press keys…", why a key was refused, the command that has it with "Replace").
pub fn foot<H: PageView>(s: &H, p: &Pal, lit: Lit<'_>) -> El {
    let bar = row().key("palette-foot").w_full().h(FOOT).px(LIST.label_x()).gap(12.0).center_y();
    let words = |key: &'static str, ink: Color, words: String| text(words).key(key).font(UI).color(ink).grow(1.0).shrink().min_w(0.0).truncate();
    let rec = &s.page().shortcuts.rebind;
    if let Some(id) = rec.subject()
        && let Some(notice) = rec.line_of(id)
    {
        let (said, danger) = notice.words();
        let bar = bar.child(words("foot-said", if danger { p.danger } else { p.muted }, said));
        return match notice {
            Notice::Clash { .. } => bar
                .child(text_button(p, "clash-cancel", "Cancel", false).on_press_tx(|s: &mut H, tx: &mut Tx| rebind_event(s, Event::Dismiss, tx)))
                .child(text_button(p, "clash-replace", "Replace", true).on_press_tx(|s: &mut H, tx: &mut Tx| rebind_event(s, Event::Reassign, tx))),
            _ => bar,
        };
    }
    if rec.recording().is_some() {
        let said = |key: &'static str, what: &str| text(what.to_owned()).key(key).font(UI).color(p.muted).single_line();
        let cap = |keys: &str| key_hint(p, keys, KeySize::Sm, KeyTone::Row);
        return bar.child(
            row().key("foot-said").gap(6.0).center_y().grow(1.0).shrink().min_w(0.0)
                .child(said("foot-said-press", "Press the keys for the shortcut."))
                .child(cap("Esc")).child(said("foot-said-stops", "stops,"))
                .child(cap("Backspace")).child(said("foot-said-last", "takes the last off.")),
        );
    }
    let [set, _] = set_keys();
    // Running is the foot's one line; setting a shortcut is there for who looks for it, in the ink that reads on the card (Ctrl+Shift+Enter, which takes it off, is in the Settings page's words).
    let dim = rundr_ui::tokens::colors(p.dark).dim(rundr_ui::tokens::On::LAYER1);
    let hint = |key: &'static str, caps: &[&str], what: &str, ink: Color| row().key(key).gap(6.0).center_y().child(key_caps(p, caps, KeySize::Sm, KeyTone::Row)).child(text(what.to_owned()).font(UI).color(ink));
    match lit {
        Lit::Command(_) => bar.child(hint("foot-run", &["Enter"], "Run", p.muted)).child(hint("foot-set", set, "Shortcut\u{2026}", dim)),
        Lit::Other => bar.child(hint("foot-run", &["Enter"], "Go", p.muted)),
    }
}

