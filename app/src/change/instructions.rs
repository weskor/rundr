//! The person's own instructions for a walkthrough, in the window (`rundr_explain::instructions` is what they are and how they are kept).
//!
//! - **Where they are written.** Globally in the Settings window (`settings.json`'s `explain_instructions`, `settings_instructions`), and per repository
//!   in a dialog ([`dialog`]) that the space menu's "Walkthrough instructions for this repository…", the Overview's button and the palette's
//!   `change.instructions` open. The repository's text is rundr's own state, `$RUNDR_HOME/explain/instructions/<repoKey>.md`; nothing is ever read
//!   from a file inside the reviewed repository.
//! - **Which applies.** The repository's own where it has any, else the global text, else none (`instructions::applying`). A run reads that from
//!   disk when it starts (`generate::options`) and records where the text came from and its hash in the walkthrough's `meta.instructions`.
//! - **What the Walkthrough shows of it.** A quiet mark in the sub-bar ([`mark_of`]) while the walkthrough was written with instructions, and
//!   [`changed`] says whether the instructions that apply now are not the ones it was written with (the stale banner names it).
//! - **What is kept in memory** ([`State`]): the repository key of each space on this computer (read with its chip), what applies per repository
//!   (read where it can have changed: a view loads, the dialog saves, settings.json reloads, a run starts), and the dialog's text. Nothing reads
//!   the disk in a frame.

use super::{ChangeView, caveat};
use crate::state::{Overlay, Rundr};
use rune::{El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Dialog, Kit, TextArea};
use rune_theme_opencode::icons as ic;
use rundr_explain::instructions::{self, Instructions, MAX_CHARS};
use rundr_explain::model::{InstructionsScope, WalkthroughMeta};
use std::collections::HashMap;
use std::path::PathBuf;

/// The header's mark, the dialog's field, and the Overview's button.
pub const MARK_KEY: &str = "instructions-mark";
pub const INPUT: &str = "instructions-input";
pub const OVERVIEW_BUTTON: &str = "overview-instructions";

/// The words of a button that opens the dialog.
pub const BUTTON_LABEL: &str = "Walkthrough instructions\u{2026}";
/// The space menu's item and the palette's command.
pub const MENU_LABEL: &str = "Walkthrough instructions for this repository\u{2026}";

/// What the app keeps of the instructions (see the module's docs).
pub struct State {
    /// The repository key of each space on this computer that is in a repository, by space id.
    repos: HashMap<String, String>,
    /// What applies now to each repository the app has looked at (`None`: no instructions), by repository key.
    applying: HashMap<String, Option<Instructions>>,
    /// The dialog's text.
    pub edit: TextEdit,
}

impl Default for State {
    fn default() -> Self {
        State { repos: HashMap::new(), applying: HashMap::new(), edit: TextEdit::new("") }
    }
}

impl State {
    /// What applies to the repository `key` as last read; `None` until it was read.
    pub fn applying(&self, key: &str) -> Option<&Option<Instructions>> {
        self.applying.get(key)
    }

    /// The repository a space is in, as the sidebar's reading of its folder found it.
    pub fn repo_of(&self, space: &str) -> Option<&str> {
        self.repos.get(space).map(String::as_str)
    }

    /// Cuts the dialog's text at [`MAX_CHARS`] characters, the caret at the end.
    pub(super) fn cap(&mut self) {
        if let Some((at, _)) = self.edit.text.char_indices().nth(MAX_CHARS) {
            let kept = self.edit.text[..at].to_owned();
            self.edit.replace_text(kept);
        }
    }
}

/// Where rundr keeps the explain data, and so the repositories' instructions.
fn root() -> PathBuf {
    crate::settings::home_dir().join("explain")
}

/// Whether a walkthrough written with `meta`'s instructions was not written with the ones that `applying` is: true where the hash of the text that applies
/// now differs from the recorded one, where some were recorded and none apply now, and where none were recorded and some apply now.
pub fn instructions_changed(meta: &WalkthroughMeta, applying: Option<&Instructions>) -> bool {
    match (meta.instructions.as_ref(), applying) {
        (None, None) => false,
        (Some(recorded), Some(now)) => recorded.sha256 != now.sha256(),
        (Some(_), None) | (None, Some(_)) => true,
    }
}

/// [`instructions_changed`] for the walkthrough `v` shows, against what applies now to its repository. False for a view with no walkthrough or whose
/// repository's instructions were not read yet (a view reads them as it loads), so a banner never claims what it has not checked.
pub fn changed(v: &ChangeView, s: &Rundr) -> bool {
    let v = v.all_ref();
    let (Some(walkthrough), Some(change)) = (v.walkthrough.as_ref(), v.change.as_ref()) else { return false };
    s.instructions.applying(&change.repo_key).is_some_and(|now| instructions_changed(&walkthrough.meta, now.as_ref()))
}

/// The repository's name, from its key (`rundr-5c1e9a3f`: its name and eight hex digits).
pub fn repo_name(key: &str) -> &str {
    match key.rsplit_once('-') {
        Some((name, hash)) if !name.is_empty() && hash.len() == 8 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => name,
        _ => key,
    }
}

/// The scope as a word of a sentence: "global", "repository" or "file".
pub fn scope_word(scope: InstructionsScope) -> &'static str {
    match scope {
        InstructionsScope::Global => "global",
        InstructionsScope::Repo => "repository",
        InstructionsScope::File => "file",
    }
}

/// What the dialog says applies to the repository: the first line under its title.
pub fn applies_words(applying: Option<&Instructions>) -> String {
    let which = match applying.map(|i| i.scope) {
        Some(InstructionsScope::Repo) => "its own instructions",
        Some(InstructionsScope::Global) => "the global instructions (Settings)",
        Some(InstructionsScope::File) => "an instructions file",
        None => "none",
    };
    format!("Applies to this repository: {which}")
}

/// The dialog's counter: how much of the cap the text uses.
pub fn counter(chars: usize) -> String {
    format!("{chars} of {MAX_CHARS}")
}

// ---- the header's mark ----------------------------------------------------------------------------------------------------------

/// The quiet mark for a walkthrough written with instructions: a 14 pt sliders glyph in the muted icon colour (it is information, not a warning, so it is
/// not a caveat), with the scope in its accessible name and the tooltip. A picture, not a control.
pub fn mark(k: &Kit, scope: InstructionsScope) -> El {
    let word = scope_word(scope);
    icon(&ic::SLIDERS, caveat::SIZE).color(k.c.icon_muted).key(MARK_KEY).role("img").label(format!("Custom instructions: {word}")).help(format!("Written with your {word} instructions"))
}

/// The mark of the walkthrough `v` shows, when it was written with instructions.
pub fn mark_of(v: &ChangeView, k: &Kit) -> Option<El> {
    v.walkthrough.as_ref()?.meta.instructions.as_ref().map(|i| mark(k, i.scope))
}

// ---- opening it -------------------------------------------------------------------------------------------------------------------

impl Rundr {
    /// The key of the repository `space` is in, where it is on this computer and in one: from its loaded view, else from the sidebar's reading of its folder.
    pub fn instructions_repo(&self, space: &str) -> Option<String> {
        if self.change_is_remote(space) {
            return None;
        }
        let loaded = self.changes.get(space).and_then(|v| v.all_ref().change.as_ref()).map(|c| c.repo_key.clone());
        loaded.or_else(|| self.instructions.repo_of(space).map(str::to_owned))
    }

    /// Notes the repository a space's folder is in (or that it is in none), reading what applies to it when it is new.
    pub(super) fn instructions_note_repo(&mut self, space: &str, key: Option<String>) {
        match key {
            Some(key) => {
                let known = self.instructions.applying.contains_key(&key);
                self.instructions.repos.insert(space.to_owned(), key.clone());
                if !known {
                    self.instructions_read(&key);
                }
            }
            None => {
                self.instructions.repos.remove(space);
            }
        }
    }

    /// Reads from disk what applies to the repository `key` now: its own text, else the global one.
    pub fn instructions_read(&mut self, key: &str) {
        let now = instructions::applying(&root(), key, Some(&self.settings.explain_instructions));
        self.instructions.applying.insert(key.to_owned(), now);
    }

    /// Reads what applies to the repository of the view of `space`, as it loads.
    pub(super) fn instructions_read_for(&mut self, space: &str) {
        if let Some(key) = self.changes.get(space).and_then(|v| v.all_ref().change.as_ref()).map(|c| c.repo_key.clone()) {
            self.instructions_read(&key);
        }
    }

    /// Reads again what applies to every repository the app has looked at: the global text changed.
    pub fn instructions_read_all(&mut self) {
        let keys: Vec<String> = self.instructions.applying.keys().cloned().collect();
        for key in keys {
            self.instructions_read(&key);
        }
    }

    /// `change.instructions`: the dialog for the repository of `space` (default: the selected one).
    pub fn open_instructions(&mut self, space: Option<String>, tx: &mut Tx) -> Result<(), String> {
        let id = space.or_else(|| self.model.active.clone()).ok_or("no space to write instructions for")?;
        if self.model.space(&id).is_none() {
            return Err(format!("no space {id:?}"));
        }
        if self.change_is_remote(&id) {
            return Err("this space is on another machine: its repository is not on this computer".into());
        }
        let key = self.instructions_repo(&id).ok_or("this space is not in a git repository on this computer")?;
        self.instructions_read(&key);
        let own = instructions::read_repo(&root(), &key).map(|text| instructions::sanitize(&text)).unwrap_or_default();
        self.instructions.edit = TextEdit::new(own);
        self.instructions.edit.focused = true;
        self.open_overlay(Overlay::Instructions { name: repo_name(&key).to_owned(), repo_key: key });
        tx.focus(INPUT, false);
        Ok(())
    }

    /// Save: the text becomes the repository's own (a text with nothing left removes them), and the dialog closes.
    pub fn instructions_save(&mut self, key: &str) {
        let text = self.instructions.edit.text.clone();
        self.instructions_write(key, &text);
    }

    /// Clear: the repository's own instructions are removed, so the global text applies again, and the dialog closes.
    pub fn instructions_clear(&mut self, key: &str) {
        self.instructions_write(key, "");
    }

    fn instructions_write(&mut self, key: &str, text: &str) {
        if let Err(e) = instructions::write_repo(&root(), key, text) {
            self.toast("Instructions not saved", format!("{e}"), true, None);
            return;
        }
        self.instructions_read(key);
        self.close_overlay();
    }
}

// ---- the dialog ---------------------------------------------------------------------------------------------------------------------

/// The dialog: which instructions apply to this repository, the repository's own text in a multiline field with its counter, and Clear, Cancel and Save.
/// Escape and Cancel write nothing; Command or Ctrl with Return saves.
pub fn dialog(s: &Rundr, k: &Kit, key: &str, name: &str, layer: &mut Vec<El>) {
    let c = &k.c;
    let applying = s.instructions.applying(key).and_then(Option::as_ref);
    let own = applying.is_some_and(|i| i.scope == InstructionsScope::Repo);
    let mut body = col()
        .key("instructions-body")
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(12.0)
        .child(text(format!("Repository: {name}")).font(k.ty.small).color(c.text_muted).single_line().key("instructions-repo"))
        .child(text(applies_words(applying)).font(k.ty.ui).color(c.text_base).wrap().key("instructions-applies"));
    // Where the global text is what applies, it is shown: the repository's own text, once saved, replaces it for this repository.
    if let Some(global) = applying.filter(|i| i.scope == InstructionsScope::Global) {
        let shown = col()
            .key("instructions-global")
            .w_full()
            .max_h(96.0)
            .px(10.0)
            .py(8.0)
            .radius(k.radius.md)
            .fill(c.layer_02)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(text(global.text.clone()).font(k.ty.small).color(c.text_muted).wrap().selectable(true).key("instructions-global-text"));
        body = body.child(shown);
    }
    let chars = s.instructions.edit.text.chars().count();
    let field = TextArea::new(&s.instructions.edit)
        .placeholder("Instructions for walkthroughs of this repository\u{2026}")
        .label("Walkthrough instructions for this repository")
        .width(None)
        .auto_grow(5, 10)
        .on_edit(|s: &mut Rundr| &mut s.instructions.edit)
        // Return is a newline here; the platform's chord (Command or Ctrl with Return) saves, and Escape closes without writing.
        .on_key({
            let key = key.to_owned();
            move |s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                Key::Escape if !tx.key_repeat() => {
                    s.close_overlay();
                    true
                }
                Key::Enter if ev.mods.cmd || ev.mods.ctrl || ev.mods.logo => {
                    if !tx.key_repeat() {
                        s.instructions_save(&key);
                    }
                    true
                }
                Key::Enter if !ev.mods.shift && !ev.mods.alt => {
                    if s.instructions.edit.text.chars().count() < MAX_CHARS {
                        s.instructions.edit.insert("\n");
                    }
                    true
                }
                _ => false,
            }
        })
        .on_change(|s: &mut Rundr, _tx: &mut Tx| s.instructions.cap())
        .build(k)
        .key(INPUT);
    body = body.child(field).child(
        row()
            .key("instructions-foot")
            .w_full()
            .gap(12.0)
            .items_start()
            .child(
                text("They change emphasis and ordering only, not the layout or which files are covered. Saved in rundr\u{2019}s own folder, never in the repository.")
                    .font(k.ty.small)
                    .color(c.text_faint)
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0)
                    .key("instructions-help"),
            )
            .child(text(counter(chars)).font(k.ty.small).color(if chars >= MAX_CHARS { c.text_muted } else { c.text_faint }).single_line().key("instructions-count")),
    );
    let (clear_key, save_key) = (key.to_owned(), key.to_owned());
    let buttons = row()
        .key("instructions-buttons")
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            Button::new("Clear")
                .variant(ButtonVariant::Ghost)
                .disabled(!own)
                .on_press(move |s: &mut Rundr| s.instructions_clear(&clear_key))
                .build(k)
                .key("instructions-clear")
                .help("Remove this repository\u{2019}s own instructions"),
        )
        .child(row().key("instructions-space").grow(1.0).a11y_hidden())
        .child(Button::new("Cancel").variant(ButtonVariant::Neutral).on_press(|s: &mut Rundr| s.close_overlay()).build(k).key("instructions-cancel"))
        .child(Button::new("Save").variant(ButtonVariant::Contrast).on_press(move |s: &mut Rundr| s.instructions_save(&save_key)).build(k).key("instructions-save"));
    body = body.child(buttons);
    Dialog::new("instructions", "Walkthrough instructions").width(520.0).open(true).on_close(|s: &mut Rundr| s.close_overlay()).fit().child(body).build(k, layer);
}

// ---- the Overview's button -----------------------------------------------------------------------------------------------------------

/// The Overview's quiet button that opens the dialog, for a view whose repository is known.
pub fn overview_button(v: &ChangeView, k: &Kit, space: &str) -> Option<El> {
    v.all_ref().change.as_ref()?;
    let target = space.to_owned();
    let button = Button::new(BUTTON_LABEL)
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("change.instructions", serde_json::json!({ "space": target }), tx))
        .build(k)
        .key(OVERVIEW_BUTTON);
    Some(row().key("overview-instructions-row").w_full().child(crate::views::tip(super::view::leaves_keys(button), "Your instructions for walkthroughs of this repository")))
}
