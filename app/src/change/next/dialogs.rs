//! The window's dialogs in OpenCode's presets (`opencode_ui::dialog::DialogSize`; the anatomy is [`super::dialog`]'s): "Replace walkthrough?" and every other confirmation
//! the window asks (whichever Changes view is chosen), the rename prompt, the keys help, the walkthrough instructions, "Ask the agent" and "Which agent?", the summary,
//! and the preview of a review before it is sent. What each does is what the classic dialog does: the same state, the same commands, the same keys; only what is drawn is new.

use super::dialog::{self, Spec, cancel, primary};
use crate::overlay::machine::Kind;
use crate::state::Rundr;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::UI;
use opencode_ui::focus::FocusExt as _;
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

/// A footer button of a dialog takes the keyboard (Tab reaches it, Space presses it, the focus ring shows): a dialog has no other way to say "keep things as they are"
/// from the keys, and a hand-built button takes no focus unless it is told to. The Changes view's own buttons leave the keys with the view (`view::leaves_keys`); a dialog's do not.
pub(crate) fn focusable(p: &Pal, button: El) -> El {
    button.focusable(true).preserve_focus_on_press(false).focus_default(p)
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
    let shell = row().key(format!("{key}-row")).w_full().h(32.0).px(8.0).gap(8.0).center_y().radius(crate::tokens::radius::CONTROL).fill(p.layer2).child(icon(&ic::MAGNIFYING_GLASS, 16.0).color(p.icon_muted));
    (shell, field)
}

/// The keys help (`?`): grouped under the headings of the classic help, each key one row (what it does, and its keys as keycaps at the right), found in by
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
                caps = caps.child(Keybind::new(&crate::views::keycaps(k)).build(nk));
            }
            rows.push(
                row()
                    .key(key.clone())
                    .w_full()
                    .h(32.0)
                    .px(8.0)
                    .gap(12.0)
                    .center_y().radius(crate::tokens::radius::CONTROL)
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

/// A multiline field in a dialog: `layer2` with 4 pt corners (the kit's text area, drawn on OpenCode's kit), no outline of its own.
pub(crate) fn field_box(p: &Pal, field: El) -> El {
    col().key("field-box").w_full().radius(crate::tokens::radius::SMALL).fill(p.layer2).child(field)
}

/// "Walkthrough instructions": which instructions apply to this repository (its own, the global ones, none), the global text where it is what applies, the
/// repository's own text in a field with its counter, and `Clear` (leading), `Cancel` and the one filled `Save`. Escape and Cancel write nothing; Command or Ctrl
/// with Return saves. Nothing here makes a walkthrough.
pub fn instructions(s: &Rundr, p: &'static Pal, key: &str, name: &str) -> Vec<El> {
    use super::super::instructions as ins;
    use rune::{Key, KeyEvent};
    use rundr_explain::instructions::MAX_CHARS;
    use rundr_explain::model::InstructionsScope;
    let nk = kit(p);
    let small = rune::TextStyle::new(12.0, 440.0).lh(18.0);
    let applying = s.instructions.applying(key).and_then(Option::as_ref);
    let own = applying.is_some_and(|i| i.scope == InstructionsScope::Repo);
    let mut body = col()
        .key("instructions-body")
        .w_full()
        .gap(12.0)
        .child(text(format!("Repository: {name}")).font(small).color(p.muted).single_line().key("instructions-repo"))
        .child(text(ins::applies_words(applying)).font(UI.lh(20.0)).color(p.text).wrap().key("instructions-applies"));
    // Where the global text is what applies, it is shown: the repository's own text, once saved, replaces it for this repository.
    if let Some(global) = applying.filter(|i| i.scope == InstructionsScope::Global) {
        body = body.child(crate::scrolls::area(
            p,
            "instructions-global",
            crate::scrolls::Cue::List,
            col().w_full().max_h(96.0).radius(crate::tokens::radius::SMALL).fill(p.layer2),
            col().w_full().px(12.0).py(8.0).child(text(global.text.clone()).font(small).color(p.muted).wrap().selectable(true).key("instructions-global-text")),
        ));
    }
    let chars = s.instructions.edit.text.chars().count();
    let save_key = key.to_owned();
    let field = rune_kit::TextArea::new(&s.instructions.edit)
        .placeholder("Instructions for walkthroughs of this repository\u{2026}")
        .label("Walkthrough instructions for this repository")
        .width(None)
        .auto_grow(5, 10)
        .on_edit(|s: &mut Rundr| &mut s.instructions.edit)
        // Return is a newline here; the platform's chord (Command or Ctrl with Return) saves, and Escape closes without writing.
        .on_key(move |s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape if !tx.key_repeat() => {
                s.cancel_overlay(Kind::Instructions);
                true
            }
            Key::Enter if ev.mods.cmd || ev.mods.ctrl || ev.mods.logo => {
                if !tx.key_repeat() {
                    s.instructions_save(&save_key);
                }
                true
            }
            Key::PageDown | Key::PageUp if !ev.mods.shift => {
                // The dialog's body (the preset's own scroll, `dialog::layer`) is what a page moves; the field's arrows are its caret's.
                tx.scroll_page("dialog-body", if ev.key == Key::PageDown { 1 } else { -1 });
                true
            }
            Key::Enter if !ev.mods.shift && !ev.mods.alt => {
                if s.instructions.edit.text.chars().count() < MAX_CHARS {
                    s.instructions.edit.insert("\n");
                }
                true
            }
            _ => false,
        })
        .on_change(|s: &mut Rundr, _tx: &mut Tx| s.instructions.cap())
        .build(nk)
        .key(ins::INPUT)
        // The dialog opens with the keyboard in the field, as the classic one did.
        .autofocus();
    body = body.child(field_box(p, field)).child(
        row()
            .key("instructions-foot")
            .w_full()
            .gap(8.0)
            .items_start()
            .child(text("They change emphasis and ordering only, not the layout or which files are covered. Saved in rundr\u{2019}s own folder, never in the repository.").font(small).color(p.muted).wrap().grow(1.0).min_w(0.0).key("instructions-help"))
            .child(text(ins::counter(chars)).font(small).color(p.muted).single_line().key("instructions-count")),
    );
    let (clear_key, save_key) = (key.to_owned(), key.to_owned());
    let mut clear = super::frame::ghost_button(p, "instructions-clear", "Clear").help("Remove this repository\u{2019}s own instructions").on_press(move |s: &mut Rundr| s.instructions_clear(&clear_key));
    if !own {
        clear = clear.opacity(0.5).inert();
    }
    let spec = Spec::new("instructions", "Walkthrough instructions", DialogSize::Normal, |s: &mut Rundr| s.cancel_overlay(Kind::Instructions))
        .own_keys()
        .body(col().key(ins::SCROLL).w_full().child(body))
        .lead(clear)
        .button(focusable(p, cancel(p, "instructions-cancel", "Cancel", |s: &mut Rundr| s.cancel_overlay(Kind::Instructions))))
        .button(focusable(p, primary(p, "instructions-save", "Save", move |s: &mut Rundr, _tx: &mut Tx| s.instructions_save(&save_key))));
    dialog::layer(s, p, window(s), spec)
}

// ---- asking the agent --------------------------------------------------------------------------------------------------------------------------

/// "Ask the agent": the lines it is about (`parse.rs:10-11`, muted), one field on `layer2`, `Cancel` and the one filled `Ask agent`. Enter sends and Escape
/// cancels, as in the prompt under the diff of the classic view; the question is typed into an agent's terminal, which is all that happens (nothing is sent to a
/// model, no key starts a generation).
pub fn ask(s: &Rundr, v: &super::super::ChangeView, p: &'static Pal) -> Vec<El> {
    use super::super::ask::{ASK_INPUT, Ask};
    use rune::{Key, KeyEvent};
    let Some(Ask::Prompt(about)) = &v.ask else { return Vec::new() };
    let what = format!("Ask the agent about {}", about.place());
    let input = rune_kit::TextInput::new(&s.change_ask_edit)
        .plain()
        .placeholder("Ask a question\u{2026}")
        .label(what.clone())
        .width(None)
        .on_edit(|s: &mut Rundr| &mut s.change_ask_edit)
        .on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape => {
                s.change_ask_cancel(tx);
                true
            }
            Key::Enter => {
                s.change_ask_send(tx);
                true
            }
            _ => false,
        })
        .build(kit(p))
        .key(ASK_INPUT)
        .autofocus();
    let place = text(about.place()).font(rune::TextStyle::new(12.0, 440.0).mono().lh(16.0)).color(p.muted).truncate_head().w_full().key("change-ask-place");
    let spec = Spec::new("change-ask", "Ask the agent", DialogSize::Normal, |s: &mut Rundr| s.change_dialog_close())
        .own_keys()
        .body(col().key("ask-body").w_full().gap(12.0).child(place).child(field_box(p, input)).child(text("The question is typed into the agent\u{2019}s terminal with a reference to these lines, never the code. Enter asks, Escape cancels.").font(rune::TextStyle::new(12.0, 440.0).lh(18.0)).color(p.muted).wrap().key("change-ask-help")))
        .button(cancel(p, "change-ask-cancel", "Cancel", |s: &mut Rundr| s.change_dialog_close()))
        .button(primary(p, "change-ask-send", "Ask agent", |s: &mut Rundr, tx: &mut Tx| s.change_ask_send(tx)));
    dialog::layer(s, p, window(s), spec)
}

/// "Which agent?": where a space has several, the list of them (the most recently focused first, the keys on one: `j` `k` move, Enter types the question into
/// that terminal), as rows of 32 in the list look. Escape and a press outside cancel; nothing is typed.
pub fn agents(s: &Rundr, v: &super::super::ChangeView, p: &'static Pal) -> Vec<El> {
    use super::super::ask::{Ask, PICKER};
    let Some(Ask::Pick(pending)) = &v.ask else { return Vec::new() };
    let nk = kit(p);
    let rows: Vec<El> = pending
        .agents
        .iter()
        .enumerate()
        .map(|(n, agent)| {
            let here = n == pending.active;
            let mark = match &agent.icon {
                Some(name) => crate::views::program_icon(s, nk, name, agent.tint, 16.0, p.text),
                None => rune::el().size(16.0, 16.0),
            };
            row()
                .key(super::super::askview::agent_key(n))
                .w_full()
                .h(32.0)
                .px(8.0)
                .gap(8.0)
                .center_y().radius(crate::tokens::radius::CONTROL)
                .fill(if here { p.row_active } else { rune::Color::TRANSPARENT })
                .hover(p.row_active)
                .role("button")
                .label(format!("{} in {}", agent.name, agent.tab_title))
                .child(mark)
                .child(text(agent.name.clone()).font(UI).color(p.text).single_line().key("agent-name"))
                .child(text(agent.tab_title.clone()).font(UI).color(p.muted).truncate_fade().min_w(0.0).shrink().key("agent-tab"))
                .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_ask_choose(n, tx))
        })
        .collect();
    let list = super::super::panels::keyed(col().key(PICKER).w_full().gap(2.0).children(rows));
    let spec = Spec::new("change-ask-agents", "Which agent?", DialogSize::Normal, |s: &mut Rundr| s.change_dialog_close())
        .own_keys()
        .body(col().key("ask-agents-body").w_full().gap(8.0).child(text("This space has several. The one you used last is first.").font(UI.lh(20.0)).color(p.muted).wrap().key("ask-agents-help")).child(list))
        .lead(text("j k move \u{b7} Enter types it into that terminal \u{b7} Escape cancels").font(rune::TextStyle::new(12.0, 440.0).lh(16.0)).color(p.muted).wrap().shrink().min_w(0.0).key("ask-agents-keys"))
        .button(cancel(p, "change-ask-agents-cancel", "Cancel", |s: &mut Rundr| s.change_dialog_close()));
    dialog::layer(s, p, window(s), spec)
}
