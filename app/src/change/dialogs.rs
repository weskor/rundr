//! The window's dialogs in OpenCode's presets (`opencode_ui::dialog::DialogSize`; the anatomy is [`rundr_ui::dialog`]'s): "Replace walkthrough?" and every other confirmation
//! the window asks (whichever Changes view is chosen), the rename prompt, the keys help, the walkthrough instructions, "Ask the agent" and "Which agent?", the summary,
//! and the preview of a review before it is sent. What each does is in the model: the same state, the same commands and the same keys whatever draws them.

use rundr_ui::dialog::{self, Spec, cancel, focusable, primary};
use crate::overlay::machine::Kind;
use crate::state::Rundr;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::UI;
use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Keybind, TextInput};
use rune_theme_opencode::icons as ic;
use serde_json::Value;

/// The window's size: what dialogs fit themselves to.
pub fn window(s: &Rundr) -> [f32; 2] {
    let size = rune::memo::layout_size("window").unwrap_or([1280.0, 800.0]);
    let zoom = s.settings.zoom.max(0.5);
    [size[0] / zoom, size[1] / zoom]
}

/// "Replace walkthrough?" and the window's other confirmations: a muted sentence, Cancel (the one the dialog opens on, so Enter keeps things as they are) and the
/// one filled button, which names what it does.
pub fn confirm(s: &Rundr, p: &'static Pal, title: &str, detail: &str, action: &str, command: &str, args: &Value) -> Vec<El> {
    let (command, args) = (command.to_owned(), args.clone());
    let ok = focusable(p, primary(p, "confirm-ok", action, move |s: &mut Rundr, tx: &mut Tx| {
        s.finish_overlay(Kind::Confirm);
        s.run(&command, args.clone(), tx);
    }));
    let spec = Spec::new("confirm", title, DialogSize::Normal, |s: &mut Rundr| s.cancel_overlay(Kind::Confirm))
        .body(text(detail.to_owned()).font(UI.lh(20.0)).color(p.muted).wrap().w_full().key("confirm-detail"))
        .own_keys()
        .button(focusable(p, cancel(p, "confirm-cancel", "Cancel", |s: &mut Rundr| s.cancel_overlay(Kind::Confirm))).autofocus())
        .button(ok);
    dialog::layer(s, p, window(s), spec)
}

/// The rename prompt (a space or a tab): a field with the name it has, what an empty name does under it, Cancel and "Rename". Return in the field renames; Escape closes.
pub fn prompt(s: &Rundr, p: &'static Pal, title: &str, hint: &str, command: &str, args: &Value) -> Vec<El> {
    let (command, args) = (command.to_owned(), args.clone());
    let again = (command.clone(), args.clone());
    let input = TextInput::new(&s.prompt)
        .placeholder(hint.to_owned())
        .label(title.to_owned())
        .on_edit(|s: &mut Rundr| &mut s.prompt)
        .on_key(|s: &mut Rundr, ev: &rune::KeyEvent, _tx: &mut Tx| s.prompt_key(ev))
        .on_submit(move |s: &mut Rundr, tx: &mut Tx| s.commit_prompt(&again.0, &again.1, tx))
        .build(kit(p))
        .key("prompt-input");
    let body = col().key("prompt-body").w_full().gap(8.0).child(input).child(text(hint.to_owned()).font(rune::TextStyle::new(12.0, 440.0).lh(18.0)).color(p.faint).key("prompt-hint"));
    let spec = Spec::new("prompt", title, DialogSize::Normal, |s: &mut Rundr| s.cancel_overlay(Kind::Prompt))
        .body(body)
        .own_keys()
        .button(focusable(p, cancel(p, "prompt-cancel", "Cancel", |s: &mut Rundr| s.cancel_overlay(Kind::Prompt))))
        .button(focusable(p, primary(p, "prompt-ok", "Rename", move |s: &mut Rundr, tx: &mut Tx| s.commit_prompt(&command, &args, tx))));
    dialog::layer(s, p, window(s), spec)
}

// ---- the keys help ----------------------------------------------------------------------------------------------------------------------------

/// A field of a dialog: a 32 pt row on `layer2` with 6 pt corners, the glass and the text input of OpenCode's search rows. `edit` is its model; the caller
/// gives it `.on_edit` (the field is an element, not a widget with a state of its own).
fn search(p: &Pal, key: &'static str, edit: &rune::TextEdit, placeholder: &str) -> (El, El) {
    let field = opencode_ui::popover::search_field(p, key, edit, placeholder);
    let shell = row().key(format!("{key}-row")).w_full().h(32.0).px(8.0).gap(8.0).center_y().radius(rundr_ui::tokens::radius::CONTROL).fill(p.layer2).child(icon(&ic::MAGNIFYING_GLASS, 16.0).color(p.icon_muted));
    (shell, field)
}

/// The keys help (`?`): grouped under headings, each key one row (what it does, and its keys as keycaps at the right), found in by
/// typing (what a row does, or its keys). The rows are the keymap's real bindings and the table the view's dispatch is built on (`views::overlays::help_groups`).
pub fn help(s: &Rundr, p: &'static Pal) -> Vec<El> {
    let nk = kit(p);
    let query = s.help_search.text.trim().to_lowercase();
    let (shell, field) = search(p, "help-search", &s.help_search, "Search the keys");
    let field = field.on_edit(|s: &mut Rundr| &mut s.help_search).autofocus();
    let mut rows: Vec<El> = Vec::new();
    for group in crate::views::overlays::help_groups(s) {
        let kept: Vec<_> = group.rows.iter().filter(|(_, keys, about)| query.is_empty() || about.to_lowercase().contains(&query) || keys.to_lowercase().contains(&query)).collect();
        if kept.is_empty() {
            continue;
        }
        rows.push(opencode_ui::popover::group_header(p, opencode_ui::popover::LIST, group.key.clone(), &group.title, if rows.is_empty() { 0.0 } else { 16.0 }));
        // One row for what has more than one key (Zoom in: Ctrl + and Ctrl =), its keys side by side.
        let mut merged: Vec<(&String, Vec<&String>, &String)> = Vec::new();
        for (key, keys, about) in kept {
            match merged.iter_mut().find(|(_, _, a)| *a == about) {
                Some((_, all, _)) => {
                    if !all.contains(&keys) {
                        all.push(keys);
                    }
                }
                None => merged.push((key, vec![keys], about)),
            }
        }
        for (key, keys, about) in merged {
            let mut caps = row().key("keys").gap(8.0).center_y();
            for k in &keys {
                caps = caps.child(Keybind::new(&rundr_ui::widgets::keycaps(k)).build(nk));
            }
            rows.push(
                row()
                    .key(key.clone())
                    .w_full()
                    .h(32.0)
                    .px(8.0)
                    .gap(12.0)
                    .center_y().radius(rundr_ui::tokens::radius::CONTROL)
                    .hover(p.hover)
                    .label(format!("{about}: {}", keys.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", ")))
                    .child(text(about.clone()).font(UI).color(p.text).truncate().grow(1.0).shrink().min_w(0.0).key("about"))
                    .child(caps),
            );
        }
    }
    if rows.is_empty() {
        rows.push(text(format!("No key matches \u{201c}{}\u{201d}.", s.help_search.text.trim())).font(UI.lh(20.0)).color(p.muted).key("help-none"));
    }
    let small = rune::TextStyle::new(12.0, 440.0).lh(18.0);
    let mut notes = col().key("help-notes").w_full().pt(12.0).gap(6.0);
    if !s.keys_problems.is_empty() {
        notes = notes.child(text(format!("keys.json: {}", s.keys_problems.join("; "))).font(small).color(p.danger).wrap());
    }
    notes = notes.child(text("Override them in keys.json in rundr\u{2019}s folder (herdr-app\u{2019}s format).").font(small).color(p.muted).wrap());
    // Not a key, so not in the lists above: the one thing of the change view that asks a model and can replace a file.
    notes = notes.child(text("Making a walkthrough has no key: use Generate walkthrough in the change view or in the palette.").font(small).color(p.muted).key("help-generate").wrap());
    let spec = Spec::new("help", "Keyboard shortcuts", DialogSize::Large, |s: &mut Rundr| s.cancel_overlay(Kind::Help))
        .pinned(shell.child(field))
        .own_keys()
        .body(col().key("help-list").w_full().children(rows).child(notes))
        .button(focusable(p, cancel(p, "help-close", "Close", |s: &mut Rundr| s.cancel_overlay(Kind::Help))));
    dialog::layer(s, p, window(s), spec)
}

// ---- the walkthrough instructions -------------------------------------------------------------------------------------------------------------
