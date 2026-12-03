//! The person's own instructions for a walkthrough, in the window (`rundr_explain::instructions` is what they are and how they are kept).
//!
//! - **Where they are written.** Globally in the Settings page (`settings.json`'s `explain_instructions`, Walkthrough section), and per repository
//!   in a dialog (drawn here) that the space menu's "Walkthrough instructions for this repository…", the Overview's "⋯" menu and the
//!   palette's `change.instructions` open. The repository's text is rundr's own state, `$RUNDR_HOME/explain/instructions/<repoKey>.md`; nothing is ever read
//!   from a file inside the reviewed repository.
//! - **Which applies.** The repository's own where it has any, else the global text, else none (`instructions::applying`). A run reads that from
//!   disk when it starts (`rundr_change::generate::options`) and records where the text came from and its hash in the walkthrough's `meta.instructions`.
//! - **What the Walkthrough shows of it.** A quiet mark in the sub-bar ([`mark_of`]) while the walkthrough was written with instructions, and
//!   [`changed`] says whether the instructions that apply now are not the ones it was written with (the stale banner names it).
//! - **What is kept in memory** ([`State`]): the repository key of each space on this computer (read with its chip), what applies per repository
//!   (read where it can have changed: a view loads, the dialog saves, settings.json reloads, a run starts), and the dialog's text. Nothing reads
//!   the disk in a frame.
use crate::prelude::*;
use rundr_change::instructions::{instructions_changed, repo_name};

use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::UI;
use rundr_ui::dialog::{self, Spec, cancel, field_box, focusable, primary};
use rune::{El, TextEdit, Tx, col, row, text};
use rundr_explain::instructions::{self, Instructions, MAX_CHARS};
use std::collections::HashMap;
use std::path::PathBuf;

pub const INPUT: &str = "instructions-input";
/// What the dialog's body scrolls in.
pub const SCROLL: &str = "instructions-scroll";

/// The words of the Overview's "⋯" menu item that opens the dialog.
pub const BUTTON_LABEL: &str = "Walkthrough instructions\u{2026}";
/// The space menu's item and the palette's command.
pub const MENU_LABEL: &str = "Walkthrough instructions for this repository\u{2026}";

// ---- the header's mark ----------------------------------------------------------------------------------------------------------

// ---- opening it -------------------------------------------------------------------------------------------------------------------

pub trait InstructionsActs: WalkHost {
    /// The key of the repository `space` is in, where it is on this computer and in one: from its loaded view, else from the sidebar's reading of its folder.
    fn instructions_repo(&self, space: &str) -> Option<String> {
        if self.place(space) == Place::Remote {
            return None;
        }
        let loaded = self.view(space).and_then(|v| v.all_ref().subject.change.as_ref()).map(|c| c.repo_key.clone());
        loaded.or_else(|| self.walk().instructions.repo_of(space).map(str::to_owned))
    }

    /// Notes the repository a space's folder is in (or that it is in none), reading what applies to it when it is new.
    fn instructions_note_repo(&mut self, space: &str, key: Option<String>) {
        match key {
            Some(key) => {
                let known = self.walk_mut().instructions.applying.contains_key(&key);
                self.walk_mut().instructions.repos.insert(space.to_owned(), key.clone());
                if !known {
                    self.instructions_read(&key);
                }
            }
            None => {
                self.walk_mut().instructions.repos.remove(space);
            }
        }
    }

    /// Reads from disk what applies to the repository `key` now: its own text, else the global one.
    fn instructions_read(&mut self, key: &str) {
        let now = instructions::applying(&root(), key, Some(&self.settings().explain_instructions));
        self.walk_mut().instructions.applying.insert(key.to_owned(), now);
    }

    /// Reads what applies to the repository of the view of `space`, as it loads.
    fn instructions_read_for(&mut self, space: &str) {
        if let Some(key) = self.view(space).and_then(|v| v.all_ref().subject.change.as_ref()).map(|c| c.repo_key.clone()) {
            self.instructions_read(&key);
        }
    }

    /// Reads again what applies to every repository the app has looked at: the global text changed.
    fn instructions_read_all(&mut self) {
        let keys: Vec<String> = self.walk_mut().instructions.applying.keys().cloned().collect();
        for key in keys {
            self.instructions_read(&key);
        }
    }

    /// `change.instructions`: the dialog for the repository of `space` (default: the selected one).
    fn open_instructions(&mut self, space: Option<String>, tx: &mut Tx) -> Result<(), String> {
        let id = space.or_else(|| self.around().selected.map(str::to_owned)).ok_or("no space to write instructions for")?;
        if self.place(&id) == Place::Gone {
            return Err(format!("no space {id:?}"));
        }
        if self.place(&id) == Place::Remote {
            return Err("this space is on another machine: its repository is not on this computer".into());
        }
        let key = self.instructions_repo(&id).ok_or("this space is not in a git repository on this computer")?;
        self.instructions_read(&key);
        let own = instructions::read_repo(&root(), &key).map(|text| instructions::sanitize(&text)).unwrap_or_default();
        self.walk_mut().instructions.edit = TextEdit::new(own);
        self.walk_mut().instructions.edit.focused = true;
        self.open_instructions_dialog(repo_name(&key).to_owned(), key);
        tx.focus(INPUT, false);
        Ok(())
    }

    /// Save: the text becomes the repository's own (a text with nothing left removes them), and the dialog closes.
    fn instructions_save(&mut self, key: &str) {
        let text = self.walk_mut().instructions.edit.text.clone();
        self.instructions_write(key, &text);
    }

    /// Clear: the repository's own instructions are removed, so the global text applies again, and the dialog closes.
    fn instructions_clear(&mut self, key: &str) {
        self.instructions_write(key, "");
    }

    fn instructions_write(&mut self, key: &str, text: &str) {
        if let Err(e) = instructions::write_repo(&root(), key, text) {
            self.toast("Instructions not saved", &format!("{e}"), true);
            return;
        }
        self.instructions_read(key);
        self.finish_instructions_dialog();
    }
}
impl<H: WalkHost> InstructionsActs for H {}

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
    pub fn cap(&mut self) {
        if let Some((at, _)) = self.edit.text.char_indices().nth(MAX_CHARS) {
            let kept = self.edit.text[..at].to_owned();
            self.edit.replace_text(kept);
        }
    }
}

/// Where rundr keeps the explain data, and so the repositories' instructions.
fn root() -> PathBuf {
    rundr_settings::home_dir().join("explain")
}

/// [`instructions_changed`] for the walkthrough `v` shows, against what applies now to its repository. False for a view with no walkthrough or whose
/// repository's instructions were not read yet (a view reads them as it loads), so a banner never claims what it has not checked.
pub fn changed<H: WalkHost>(v: &CV<H>, s: &H) -> bool {
    let v = v.all_ref();
    let (Some(walkthrough), Some(change)) = (v.lesson.walkthrough.as_ref(), v.subject.change.as_ref()) else { return false };
    s.walk().instructions.applying(&change.repo_key).is_some_and(|now| instructions_changed(&walkthrough.meta, now.as_ref()))
}

// ---- the dialog ---------------------------------------------------------------------------------------------------------------------

/// "Walkthrough instructions": which instructions apply to this repository (its own, the global ones, none), the global text where it is what applies, the
/// repository's own text in a field with its counter, and `Clear` (leading), `Cancel` and the one filled `Save`. Escape and Cancel write nothing; Command or Ctrl
/// with Return saves. Nothing here makes a walkthrough.
pub fn dialog<H: WalkHost>(s: &H, p: &'static Pal, key: &str, name: &str) -> Vec<El> {
    use crate::instructions as ins;
    use rune::{Key, KeyEvent};
    use rundr_explain::instructions::MAX_CHARS;
    use rundr_explain::model::InstructionsScope;
    let nk = kit(p);
    let small = rune::TextStyle::new(12.0, 440.0).lh(18.0);
    let applying = s.walk().instructions.applying(key).and_then(Option::as_ref);
    let own = applying.is_some_and(|i| i.scope == InstructionsScope::Repo);
    let mut body = col()
        .key("instructions-body")
        .w_full()
        .gap(12.0)
        .child(text(format!("Repository: {name}")).font(small).color(p.muted).single_line().key("instructions-repo"))
        .child(text(rundr_change::instructions::applies_words(applying)).font(UI.lh(20.0)).color(p.text).wrap().key("instructions-applies"));
    // Where the global text is what applies, it is shown: the repository's own text, once saved, replaces it for this repository.
    if let Some(global) = applying.filter(|i| i.scope == InstructionsScope::Global) {
        body = body.child(rundr_ui::scrolls::area(
            p,
            "instructions-global",
            rundr_ui::scrolls::Cue::List,
            col().w_full().max_h(96.0).radius(rundr_ui::tokens::radius::SMALL).fill(p.layer2),
            col().w_full().px(12.0).py(8.0).child(text(global.text.clone()).font(small).color(p.muted).wrap().selectable(true).key("instructions-global-text")),
        ));
    }
    let chars = s.walk().instructions.edit.text.chars().count();
    let save_key = key.to_owned();
    let field = rune_kit::TextArea::new(&s.walk().instructions.edit)
        .placeholder("Instructions for walkthroughs of this repository\u{2026}")
        .label("Walkthrough instructions for this repository")
        .width(None)
        .auto_grow(5, 10)
        .on_edit(|s: &mut H| &mut s.walk_mut().instructions.edit)
        // Return is a newline here; the platform's chord (Command or Ctrl with Return) saves, and Escape closes without writing.
        .on_key(move |s: &mut H, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape if !tx.key_repeat() => {
                s.cancel_instructions_dialog();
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
                if s.walk().instructions.edit.text.chars().count() < MAX_CHARS {
                    s.walk_mut().instructions.edit.insert("\n");
                }
                true
            }
            _ => false,
        })
        .on_change(|s: &mut H, _tx: &mut Tx| s.walk_mut().instructions.cap())
        .build(nk)
        .key(ins::INPUT)
        // The dialog opens with the keyboard in the field.
        .autofocus();
    body = body.child(field_box(p, field)).child(
        row()
            .key("instructions-foot")
            .w_full()
            .gap(8.0)
            .items_start()
            .child(text("They change emphasis and ordering only, not the layout or which files are covered. Saved in rundr\u{2019}s own folder, never in the repository.").font(small).color(p.muted).wrap().grow(1.0).min_w(0.0).key("instructions-help"))
            .child(text(rundr_change::instructions::counter(chars)).font(small).color(p.muted).single_line().key("instructions-count")),
    );
    let (clear_key, save_key) = (key.to_owned(), key.to_owned());
    let mut clear = rundr_ui::buttons::ghost_button(p, "instructions-clear", "Clear").help("Remove this repository\u{2019}s own instructions").on_press(move |s: &mut H| s.instructions_clear(&clear_key));
    if !own {
        clear = clear.opacity(0.5).inert();
    }
    let spec = Spec::new("instructions", "Walkthrough instructions", DialogSize::Normal, |s: &mut H| s.cancel_instructions_dialog())
        .own_keys()
        .body(col().key(ins::SCROLL).w_full().child(body))
        .lead(clear)
        .button(focusable(p, cancel(p, "instructions-cancel", "Cancel", |s: &mut H| s.cancel_instructions_dialog())))
        .button(focusable(p, primary(p, "instructions-save", "Save", move |s: &mut H, _tx: &mut Tx| s.instructions_save(&save_key))));
    dialog::layer(s, p, s.window_size(), spec)
}
