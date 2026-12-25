//! The window's dialogs in OpenCode's presets (`opencode_ui::dialog::DialogSize`; the anatomy is [`rundr_ui::dialog`]'s): "Regenerate walkthrough?" and every other confirmation the window asks, the
//! rename prompt and the keys help. They are the window's, not a view's: whichever view is chosen (or none) draws the same dialog, and what each does is the command or the overlay it names. The
//! dialogs of a feature (the walkthrough's instructions, "Ask the agent", the summary, the review being sent) are drawn by the feature's own crate.

use rundr_ui::dialog::{self, Spec, cancel, focusable, primary};
use rundr_ui::tokens::ty;
use crate::overlay::machine::Kind;
use crate::state::Rundr;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::UI;
use rune::{El, Tx, col, icon, row, text};
use rune_kit::TextInput;
use rune_theme_opencode::icons as ic;
use serde_json::Value;

/// The window's size: what dialogs fit themselves to.
pub fn window(s: &Rundr) -> [f32; 2] {
    let size = rune::memo::layout_size("window").unwrap_or([1280.0, 800.0]);
    let zoom = s.settings.zoom.max(0.5);
    [size[0] / zoom, size[1] / zoom]
}

/// "Regenerate walkthrough?" and the window's other confirmations: a muted sentence, Cancel (the one the dialog opens on, so Enter keeps things as they are) and the
/// one filled button, which names what it does.
pub fn confirm(s: &Rundr, p: &'static Pal, title: &str, detail: &str, action: &str, command: &str, args: &Value) -> Vec<El> {
    let (command, args) = (command.to_owned(), args.clone());
    // What destroys is a fact of the command table (`commands::destroys`): its confirm is `Spec::destroys`, every other one the neutral primary.
    let destroys = crate::commands::destroys(&command);
    let run = move |s: &mut Rundr, tx: &mut Tx| {
        s.finish_overlay(Kind::Confirm);
        s.run(&command, args.clone(), tx);
    };
    let spec = Spec::new("confirm", title, DialogSize::Normal, |s: &mut Rundr| s.cancel_overlay(Kind::Confirm))
        .body(text(detail.to_owned()).font(ty::BODY).color(rundr_ui::tokens::colors(p.dark).dim(rundr_ui::tokens::On::LAYER1)).wrap().w_full().key("confirm-detail"))
        .own_keys();
    if destroys {
        dialog::layer(s, p, window(s), spec.destroys(("confirm-cancel", "confirm-ok"), "Cancel", action, run))
    } else {
        let spec = spec.button(focusable(p, cancel(p, "confirm-cancel", "Cancel", |s: &mut Rundr| s.cancel_overlay(Kind::Confirm))).autofocus()).button(focusable(p, primary(p, "confirm-ok", action, run)));
        dialog::layer(s, p, window(s), spec)
    }
}

/// The prompt (a rename of a space or a tab, a colour scheme to import): a field, what it means under it, Cancel and "Rename" ("Import"). Return in the field renames; Escape closes.
pub fn prompt(s: &Rundr, p: &'static Pal, title: &str, hint: &str, command: &str, args: &Value) -> Vec<El> {
    let ok = if command.starts_with("terminal.colors") { "Import" } else if command == "folder.new" { "Create" } else { "Rename" };
    let (command, args) = (command.to_owned(), args.clone());
    let again = (command.clone(), args.clone());
    let input = TextInput::new(&s.over.prompt)
        .placeholder(hint.to_owned())
        .label(title.to_owned())
        .on_edit(|s: &mut Rundr| &mut s.over.prompt)
        .on_key(|s: &mut Rundr, ev: &rune::KeyEvent, _tx: &mut Tx| s.prompt_key(ev))
        .on_submit(move |s: &mut Rundr, tx: &mut Tx| s.commit_prompt(&again.0, &again.1, tx))
        .build(kit(p))
        .key("prompt-input");
    let body = col().key("prompt-body").w_full().gap(8.0).child(input).child(text(hint.to_owned()).font(ty::NOTE).color(rundr_ui::tokens::colors(p.dark).dim(rundr_ui::tokens::On::LAYER1)).key("prompt-hint"));
    let spec = Spec::new("prompt", title, DialogSize::Normal, |s: &mut Rundr| s.cancel_overlay(Kind::Prompt))
        .body(body)
        .own_keys()
        .button(focusable(p, cancel(p, "prompt-cancel", "Cancel", |s: &mut Rundr| s.cancel_overlay(Kind::Prompt))))
        .button(focusable(p, primary(p, "prompt-ok", ok, move |s: &mut Rundr, tx: &mut Tx| s.commit_prompt(&command, &args, tx))));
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
    let query = s.over.help_search.text.trim().to_lowercase();
    let (shell, field) = search(p, "help-search", &s.over.help_search, "Search keyboard shortcuts\u{2026}");
    let field = field.on_edit(|s: &mut Rundr| &mut s.over.help_search).autofocus();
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
            let caps = rundr_ui::widgets::key_alternatives(p, keys.iter().map(|k| k.as_str()), rundr_ui::widgets::KeySize::Md, rundr_ui::widgets::KeyTone::Row, rundr_ui::tokens::On::Card).key("keys");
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
        rows.push(text(format!("No key matches \u{201c}{}\u{201d}.", s.over.help_search.text.trim())).font(ty::BODY).color(p.muted).key("help-none"));
    }
    let small = ty::NOTE;
    let mut notes = col().key("help-notes").w_full().pt(12.0).gap(6.0);
    if !s.keys.problems.is_empty() {
        notes = notes.child(text(format!("keys.json: {}", s.keys.problems.join("; "))).font(small).color(rundr_ui::tokens::colors(p.dark).words_on(rundr_ui::tokens::Hue::Danger, rundr_ui::tokens::Surface::Layer1, rundr_ui::tokens::Ground::Base)).wrap());
    }
    notes = notes.child(text("Inside a list, tabs or a row of controls \u{2191} \u{2193} \u{2190} \u{2192} move, Enter acts and Esc goes back to the terminal.").font(small).color(p.muted).key("help-arrows").wrap());
    notes = notes.child(text("Override them in keys.json in rundr\u{2019}s folder (herdr-app\u{2019}s format).").font(small).color(p.muted).wrap());
    // Not a key, so not in the lists above: the one thing of the change view that asks a model and can replace a file.
    notes = notes.child(text("Making a walkthrough has no key: use Generate walkthrough in the change view or in the palette.").font(small).color(p.muted).key("help-generate").wrap());
    let spec = Spec::new("help", "Keyboard shortcuts", DialogSize::Large, |s: &mut Rundr| s.cancel_overlay(Kind::Help))
        .pinned(shell.child(field))
        .own_keys()
        .body(col().key("help-list").w_full().children(rows).child(notes));
    dialog::layer(s, p, window(s), spec)
}
