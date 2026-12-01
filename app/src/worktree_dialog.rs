//! The "New worktree" dialog's state and what its controls do (`worktree_view` draws it, `worktree` decides what the form comes to and runs git). It opens with
//! `worktree.new` (the palette, a key the person binds, the space menu's "New worktree…"), reads the repository off the UI thread, and on "Create worktree" runs one
//! `git worktree add` off the UI thread (`worktree::Git`: a scene and the tests hold another). It never deletes anything and never touches the checkout it was opened
//! from; with "Open as a new space" on, the new folder becomes a space like any `space.new` with a folder, and the sidebar nests it under its main checkout.
//!
//! While git runs the dialog cannot be closed (Escape, the cross and a press outside do nothing): the process is quick and is never killed halfway, so a worktree
//! is never left half made by closing the window it was asked from. When git fails the dialog stays, with git's own words and "Copy details".

use crate::state::{Overlay, Rundr};
use crate::worktree::{self, Facts, Failed, Form, Git, HEAD, Mode, Plan, Refusal, Verdict};
use rune::{Key, KeyEvent, TextEdit, Tx};
use serde_json::json;

/// The refusal for a space on another machine: git runs here, on a folder of this computer.
pub const REMOTE_ONLY: &str = "Only for spaces on this computer";

/// The space menu's row and the palette's entry.
pub const MENU_LABEL: &str = "New worktree\u{2026}";

/// What the dialog knows of the repository.
pub enum Phase {
    /// Git is being asked.
    Reading,
    Ready(Box<Facts>),
    /// The folder is not one to make a worktree of.
    Refused(Refusal),
}

/// Where the creating is.
pub enum Run {
    Idle,
    Creating,
    /// Git said no: its words stay in the dialog.
    Failed(Failed),
}

pub struct State {
    pub git: Git,
    pub folder: String,
    /// Counts the openings: an answer for an older one is dropped.
    pub token: u64,
    pub phase: Phase,
    pub run: Run,
    pub mode: Mode,
    pub name: TextEdit,
    /// What a new branch starts from: `HEAD` (the checkout's own commit) or a branch of the list.
    pub base: String,
    /// The branch an existing-branch worktree is of.
    pub existing: Option<String>,
    /// The branch list under the form's field is open, its filter and the row the keys are on.
    pub picker: bool,
    pub search: TextEdit,
    pub highlight: Option<String>,
    pub open_space: bool,
}

impl Default for State {
    fn default() -> State {
        State {
            git: worktree::default_git(),
            folder: String::new(),
            token: 0,
            phase: Phase::Reading,
            run: Run::Idle,
            mode: Mode::NewBranch,
            name: State::name_field(""),
            base: HEAD.to_owned(),
            existing: None,
            picker: false,
            search: TextEdit::new(""),
            highlight: None,
            open_space: true,
        }
    }
}

impl State {
    /// The branch name's field, with the keyboard: the dialog opens with it in the field.
    pub fn name_field(text: &str) -> TextEdit {
        let mut field = TextEdit::new(text);
        field.focused = true;
        field
    }

    pub fn creating(&self) -> bool {
        matches!(self.run, Run::Creating)
    }

    pub fn facts(&self) -> Option<&Facts> {
        match &self.phase {
            Phase::Ready(f) => Some(f),
            _ => None,
        }
    }

    /// What the form comes to, once the repository has been read.
    pub fn verdict(&self) -> Option<Verdict> {
        let facts = self.facts()?;
        Some(worktree::evaluate(facts, &Form { mode: self.mode, name: &self.name.text, base: &self.base, existing: self.existing.as_deref() }))
    }

    /// The rows of the open list, filtered by what is typed: best match first, the list's own order while nothing is.
    pub fn rows(&self) -> Vec<worktree::Choice> {
        let Some(facts) = self.facts() else { return Vec::new() };
        let all = if self.mode == Mode::NewBranch { facts.base_choices() } else { facts.existing_choices() };
        let query = self.search.text.trim().to_lowercase();
        if query.is_empty() {
            return all;
        }
        let mut hits: Vec<(usize, i32, worktree::Choice)> = all.into_iter().enumerate().filter_map(|(i, c)| crate::change::commitpick::score(&query, &c.label).map(|s| (i, s, c))).collect();
        hits.sort_by_key(|(i, s, _)| (std::cmp::Reverse(*s), *i));
        hits.into_iter().map(|(.., c)| c).collect()
    }
}

impl Rundr {
    /// `worktree.new`: the dialog for the repository `space` (default: the selected one) is in. A space on another machine has no folder here to make a worktree
    /// in, so it is refused with a reason; a folder that is no repository opens the dialog, which says so.
    pub fn open_worktree(&mut self, space: Option<String>) -> Result<(), String> {
        let id = space.or_else(|| self.model.active.clone()).ok_or("no space to make a worktree of")?;
        if self.model.space(&id).is_none() {
            return Err(format!("no space {id:?}"));
        }
        if self.change_is_remote(&id) {
            return Err(REMOTE_ONLY.into());
        }
        let folder = self.folder_for(&id);
        let (git, token) = (self.worktree.git, self.worktree.token);
        self.worktree = State { git, token: token + 1, folder: folder.clone(), ..State::default() };
        self.open_overlay(Overlay::NewWorktree);
        let (token, root, home) = (self.worktree.token, worktree::default_root(), rundr_core::core_bin::home().to_string_lossy().into_owned());
        self.host.spawn("rundr-worktree-read", move |host| {
            let looked = git.inspect;
            let answer = looked(&folder, &root, &home);
            host.post(move |s: &mut Rundr, _tx: &mut Tx| s.worktree_read(token, answer));
        });
        Ok(())
    }

    /// Git has answered about the repository.
    pub fn worktree_read(&mut self, token: u64, answer: Result<Facts, Refusal>) {
        if token != self.worktree.token || !self.worktree_open() {
            return;
        }
        self.worktree.phase = match answer {
            Ok(facts) => Phase::Ready(Box::new(facts)),
            Err(refusal) => Phase::Refused(refusal),
        };
    }

    pub fn worktree_open(&self) -> bool {
        self.overlays.iter().any(|o| matches!(o, Overlay::NewWorktree))
    }

    /// Whether git has said that the folder of `space` is in a repository (the sidebar's facts for it): the space menu offers the dialog only there.
    pub fn worktree_repo_known(&self, space: &str) -> bool {
        self.model.space(space).and_then(|p| self.model.space_info(p)).is_some_and(|i| !i.repo.is_empty())
    }

    /// Escape, the cross, a press outside, Cancel: it closes, unless git is at work.
    pub fn worktree_close(&mut self) {
        if !self.worktree.creating() {
            self.overlays.retain(|o| !matches!(o, Overlay::NewWorktree));
        }
    }

    pub fn worktree_mode(&mut self, mode: Mode) {
        if self.worktree.creating() || self.worktree.mode == mode {
            return;
        }
        self.worktree.mode = mode;
        self.worktree.run = Run::Idle;
        self.worktree_picker_close();
        // Taking an existing branch is choosing one: the list is open under the field.
        if mode == Mode::Existing && self.worktree.existing.is_none() {
            self.worktree_picker_toggle();
        }
        if mode == Mode::NewBranch {
            self.worktree.name.focused = true;
        }
    }

    /// Opens or closes the branch list under the field: an empty filter that has the keys.
    pub fn worktree_picker_toggle(&mut self) {
        if self.worktree.creating() {
            return;
        }
        if self.worktree.picker {
            self.worktree_picker_close();
        } else {
            self.worktree.picker = true;
            self.worktree.search = TextEdit::new("");
            self.worktree.search.focused = true;
            self.worktree.highlight = None;
        }
    }

    pub fn worktree_picker_close(&mut self) {
        self.worktree.picker = false;
        self.worktree.highlight = None;
    }

    /// A row of the list was chosen: it is the base (New branch) or the branch (Existing), and the list closes. A row that is off is not chosen.
    pub fn worktree_choose(&mut self, id: &str) {
        let Some(row) = self.worktree.rows().into_iter().find(|c| c.id == id) else { return };
        if row.disabled.is_some() {
            return;
        }
        match self.worktree.mode {
            Mode::NewBranch => self.worktree.base = row.id,
            Mode::Existing => self.worktree.existing = Some(row.id),
        }
        self.worktree.run = Run::Idle;
        self.worktree_picker_close();
    }

    /// The name changed: a failure shown for the last try is not about this one.
    pub fn worktree_edited(&mut self) {
        if !self.worktree.creating() {
            self.worktree.run = Run::Idle;
        }
    }

    /// A key typed in the branch list's filter: Escape closes the list, Enter chooses the lit row, the arrows move it.
    pub fn worktree_picker_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.worktree.search.is_composing() {
            return false;
        }
        if ev.key == Key::Escape {
            if !tx.key_repeat() {
                self.worktree_picker_close();
                tx.blur();
            }
            return true;
        }
        let rows = self.worktree.rows();
        let ids: Vec<&str> = rows.iter().filter(|c| c.disabled.is_none()).map(|c| c.id.as_str()).collect();
        let at = self.worktree.highlight.as_deref().and_then(|h| ids.iter().position(|i| *i == h)).or((!ids.is_empty()).then_some(0));
        if ev.key == Key::Enter {
            if !tx.key_repeat() && let Some(id) = at.and_then(|i| ids.get(i)).map(|i| (*i).to_owned()) {
                self.worktree_choose(&id);
            }
            return true;
        }
        let control = ev.mods.ctrl && !ev.mods.shift;
        let step: isize = match &ev.key {
            Key::Down if !ev.mods.cmd && !ev.mods.ctrl => 1,
            Key::Up if !ev.mods.cmd && !ev.mods.ctrl => -1,
            Key::Text(c) if control && c == "n" => 1,
            Key::Text(c) if control && c == "p" => -1,
            Key::Command('n') if control => 1,
            Key::Command('p') if control => -1,
            _ => return false,
        };
        if !ids.is_empty() {
            let to = (at.unwrap_or(0) as isize + step).rem_euclid(ids.len() as isize) as usize;
            self.worktree.highlight = Some(ids[to].to_owned());
            tx.scroll_into_view(row_key(ids[to]));
        }
        true
    }

    /// A key typed in the name field: Escape closes the dialog, Enter creates (only where the form is valid).
    pub fn worktree_name_key(&mut self, ev: &KeyEvent) -> bool {
        if ev.key == Key::Escape {
            self.worktree_close();
            return true;
        }
        false
    }

    /// "Copy details": git's whole message.
    pub fn worktree_copy_details(&mut self, tx: &mut Tx) {
        if let Run::Failed(failed) = &self.worktree.run {
            let text = failed.message.clone();
            tx.copy(text);
            self.toast("Details copied", "", false, None);
        }
    }

    /// "Copy" at the folder line.
    pub fn worktree_copy_folder(&mut self, tx: &mut Tx) {
        if let Some(path) = self.worktree.verdict().and_then(|v| v.folder) {
            tx.copy(path.clone());
            self.toast("Folder copied", path, false, None);
        }
    }

    /// "Create worktree" (or Enter in the name field): starts `git worktree add` off the UI thread, when the form is valid and nothing is running.
    pub fn worktree_create(&mut self) {
        if self.worktree.creating() {
            return;
        }
        let Some(plan) = self.worktree.verdict().and_then(|v| v.plan) else { return };
        self.worktree.run = Run::Creating;
        self.worktree_picker_close();
        let (token, add) = (self.worktree.token, self.worktree.git.add);
        self.host.spawn("rundr-worktree-add", move |host| {
            let result = add(&plan);
            host.post(move |s: &mut Rundr, tx: &mut Tx| s.worktree_made(token, plan, result, tx));
        });
    }

    /// Git has ended. Made: the dialog closes, a toast names the folder, and with "Open as a new space" on a space is made for it (the same call as `space.new` with
    /// a folder; the sidebar's facts for it are what git will say, so it is nested under its main checkout at once). Not made: the dialog shows git's words.
    pub fn worktree_made(&mut self, token: u64, plan: Plan, result: Result<(), Failed>, tx: &mut Tx) {
        if token != self.worktree.token || !self.worktree.creating() {
            return;
        }
        match result {
            Err(failed) => self.worktree.run = Run::Failed(failed),
            Ok(()) => {
                let open = self.worktree.open_space;
                let info = self.worktree.facts().map(|f| worktree::folder_info(f, &plan));
                self.worktree.run = Run::Idle;
                self.overlays.retain(|o| !matches!(o, Overlay::NewWorktree));
                let at = worktree::tilde(&plan.path, self.worktree.facts().map_or("", |f| f.home.as_str()));
                self.toast("Worktree created", at, false, None);
                if open {
                    let answer = self.run_as("space.new", json!({ "folder": plan.path }), true, tx);
                    match (answer["error"].as_str(), answer["terminal"].as_str(), info) {
                        (Some(error), ..) => self.toast("The worktree was created, but its space was not", error, true, None),
                        (None, Some(terminal), Some(info)) => {
                            self.model.folder_info.insert(terminal.to_owned(), info);
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

/// The element key of a row of the list.
pub fn row_key(id: &str) -> String {
    format!("worktree-option-{id}")
}

#[cfg(test)]
#[path = "worktree_dialog_tests.rs"]
mod tests;
