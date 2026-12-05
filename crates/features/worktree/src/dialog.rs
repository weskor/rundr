//! The "New worktree" dialog's state and what its controls do (`view` draws it, `model` decides what the form comes to and runs git). It opens with
//! `worktree.new` (the palette, a key the person binds, the space menu's "New worktree…"), reads the repository off the UI thread, and on "Create worktree" runs one
//! `git worktree add` off the UI thread (`model::Git`: a scene and the tests hold another). It never deletes anything and never touches the checkout it was opened
//! from; with "Open as a new space" on, the new folder becomes a space like any `space.new` with a folder, and the sidebar nests it under its main checkout.
//!
//! While git runs the dialog cannot be closed (Escape, the cross and a press outside do nothing): the process is quick and is never killed halfway, so a worktree
//! is never left half made by closing the window it was asked from. When git fails the dialog stays, with git's own words and "Copy details".
//!
//! Every function takes the window as a [`WorktreeHost`]: the state is [`State`], which the window owns as a field.

use crate::WorktreeHost;
use crate::model::{self, Facts, Failed, Form, Git, HEAD, Mode, Plan, Refusal, Verdict};
use rune::{Key, KeyEvent, TextEdit, Tx};
use rundr_ui::fuzzy::score;

/// The refusal for a space on another machine: git runs here, on a folder of this computer.
pub const REMOTE_ONLY: &str = "Only for spaces on this computer";

/// The space menu's row and the palette's entry.
pub const MENU_LABEL: &str = "New worktree\u{2026}";

/// What the dialog knows of the repository.
pub enum Phase {
    /// Git is being asked.
    Reading,
    Ready(Box<Facts>),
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

impl State {
    /// A closed dialog that runs `git`: the real one, except where the window holds another (a scene, a test).
    pub fn new(git: Git) -> State {
        State {
            git,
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
        Some(model::evaluate(facts, &Form { mode: self.mode, name: &self.name.text, base: &self.base, existing: self.existing.as_deref() }))
    }

    /// The rows of the open list, filtered by what is typed: best match first, the list's own order while nothing is.
    pub fn rows(&self) -> Vec<model::Choice> {
        let Some(facts) = self.facts() else { return Vec::new() };
        let all = if self.mode == Mode::NewBranch { facts.base_choices() } else { facts.existing_choices() };
        let query = self.search.text.trim().to_lowercase();
        if query.is_empty() {
            return all;
        }
        let mut hits: Vec<(usize, i32, model::Choice)> = all.into_iter().enumerate().filter_map(|(i, c)| score(&query, &c.label).map(|s| (i, s, c))).collect();
        hits.sort_by_key(|(i, s, _)| (std::cmp::Reverse(*s), *i));
        hits.into_iter().map(|(.., c)| c).collect()
    }
}

/// `worktree.new`: the dialog for the repository `space` (default: the selected one) is in. A space on another machine has no folder here to make a worktree
/// in, so it is refused with a reason; a folder that is no repository (or bare, or with no commits) is refused when git has answered, in a toast.
pub fn open(host: &mut dyn WorktreeHost, space: Option<&str>) -> Result<(), String> {
    let folder = host.worktree_folder_of(space)?;
    let (git, token) = (host.worktree().git, host.worktree().token + 1);
    *host.worktree_mut() = State { token, folder: folder.clone(), ..State::new(git) };
    host.worktree_overlay_open();
    let (root, home) = (model::default_root(), rundr_core::core_bin::home().to_string_lossy().into_owned());
    host.worktree_work(
        "rundr-worktree-read",
        Box::new(move || {
            let answer = (git.inspect)(&folder, &root, &home);
            Box::new(move |host: &mut dyn WorktreeHost, _tx: &mut Tx| read(host, token, answer))
        }),
    );
    Ok(())
}

/// Git has answered about the repository. A folder that is no place for a worktree is a refused command, not a form: the dialog goes and a toast says why (there is nothing to do in it).
pub fn read(host: &mut dyn WorktreeHost, token: u64, answer: Result<Facts, Refusal>) {
    if token != host.worktree().token || !host.worktree_is_open() {
        return;
    }
    match answer {
        Ok(facts) => host.worktree_mut().phase = Phase::Ready(Box::new(facts)),
        Err(refusal) => {
            let home = rundr_core::core_bin::home().to_string_lossy().into_owned();
            let words = refusal.words(&host.worktree().folder, &home);
            host.worktree_overlay_cancel();
            host.toast("Couldn\u{2019}t make a worktree", &words, true);
        }
    }
}

/// Escape, the cross, a press outside, Cancel: it closes, unless git is at work.
pub fn close(host: &mut dyn WorktreeHost) {
    if !host.worktree().creating() {
        host.worktree_overlay_cancel();
    }
}

pub fn set_mode(host: &mut dyn WorktreeHost, mode: Mode) {
    let w = host.worktree();
    if w.creating() || w.mode == mode {
        return;
    }
    let w = host.worktree_mut();
    w.mode = mode;
    w.run = Run::Idle;
    picker_close(host);
    // Taking an existing branch is choosing one: the list is open under the field.
    if mode == Mode::Existing && host.worktree().existing.is_none() {
        picker_toggle(host);
    }
    if mode == Mode::NewBranch {
        host.worktree_mut().name.focused = true;
    }
}

/// Opens or closes the branch list under the field: an empty filter that has the keys.
pub fn picker_toggle(host: &mut dyn WorktreeHost) {
    if host.worktree().creating() {
        return;
    }
    if host.worktree().picker {
        picker_close(host);
    } else {
        let w = host.worktree_mut();
        w.picker = true;
        w.search = TextEdit::new("");
        w.search.focused = true;
        w.highlight = None;
    }
}

pub fn picker_close(host: &mut dyn WorktreeHost) {
    let w = host.worktree_mut();
    w.picker = false;
    w.highlight = None;
}

/// A row of the list was chosen: it is the base (New branch) or the branch (Existing), and the list closes. A row that is off is not chosen.
pub fn choose(host: &mut dyn WorktreeHost, id: &str) {
    let Some(row) = host.worktree().rows().into_iter().find(|c| c.id == id) else { return };
    if row.disabled.is_some() {
        return;
    }
    let w = host.worktree_mut();
    match w.mode {
        Mode::NewBranch => w.base = row.id,
        Mode::Existing => w.existing = Some(row.id),
    }
    w.run = Run::Idle;
    picker_close(host);
}

/// The name changed: a failure shown for the last try is not about this one.
pub fn edited(host: &mut dyn WorktreeHost) {
    if !host.worktree().creating() {
        host.worktree_mut().run = Run::Idle;
    }
}

/// The one-press fix of a refused name: the name put right ([`model::fixed_name`]) replaces what was typed.
pub fn use_name(host: &mut dyn WorktreeHost, name: &str) {
    host.worktree_mut().name = State::name_field(name);
    edited(host);
}

/// A key typed in the branch list's filter: Escape closes the list, Enter chooses the lit row, the arrows move it.
pub fn picker_key(host: &mut dyn WorktreeHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if host.worktree().search.is_composing() {
        return false;
    }
    if ev.key == Key::Escape {
        if !tx.key_repeat() {
            picker_close(host);
            tx.blur();
        }
        return true;
    }
    let rows = host.worktree().rows();
    let ids: Vec<&str> = rows.iter().filter(|c| c.disabled.is_none()).map(|c| c.id.as_str()).collect();
    let at = host.worktree().highlight.as_deref().and_then(|h| ids.iter().position(|i| *i == h)).or((!ids.is_empty()).then_some(0));
    if ev.key == Key::Enter {
        if !tx.key_repeat() && let Some(id) = at.and_then(|i| ids.get(i)).map(|i| (*i).to_owned()) {
            choose(host, &id);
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
        let lit = ids[to].to_owned();
        tx.scroll_into_view(row_key(&lit));
        host.worktree_mut().highlight = Some(lit);
    }
    true
}

/// A key typed in the name field: Escape closes the dialog, Enter creates (only where the form is valid).
pub fn name_key(host: &mut dyn WorktreeHost, ev: &KeyEvent) -> bool {
    if ev.key == Key::Escape {
        close(host);
        return true;
    }
    false
}

/// "Copy details": git's whole message.
pub fn copy_details(host: &mut dyn WorktreeHost, tx: &mut Tx) {
    if let Run::Failed(failed) = &host.worktree().run {
        let text = failed.message.clone();
        tx.copy(text);
        host.toast("Details copied", "", false);
    }
}

/// "Copy" at the folder line.
pub fn copy_folder(host: &mut dyn WorktreeHost, tx: &mut Tx) {
    if let Some(path) = host.worktree().verdict().and_then(|v| v.folder) {
        tx.copy(path.clone());
        host.toast("Folder copied", &path, false);
    }
}

/// "Create worktree" (or Enter in the name field): starts `git worktree add` off the UI thread, when the form is valid and nothing is running.
pub fn create(host: &mut dyn WorktreeHost) {
    if host.worktree().creating() {
        return;
    }
    let Some(plan) = host.worktree().verdict().and_then(|v| v.plan) else { return };
    host.worktree_mut().run = Run::Creating;
    picker_close(host);
    let (token, add) = (host.worktree().token, host.worktree().git.add);
    host.worktree_work(
        "rundr-worktree-add",
        Box::new(move || {
            let result = add(&plan);
            Box::new(move |host: &mut dyn WorktreeHost, tx: &mut Tx| made(host, token, plan, result, tx))
        }),
    );
}

/// Git has ended. Made: the dialog closes, a toast names the folder, and with "Open as a new space" on a space is made for it (the same call as `space.new` with
/// a folder; the sidebar's facts for it are what git will say, so it is nested under its main checkout at once). Not made: the dialog shows git's words.
pub fn made(host: &mut dyn WorktreeHost, token: u64, plan: Plan, result: Result<(), Failed>, tx: &mut Tx) {
    if token != host.worktree().token || !host.worktree().creating() {
        return;
    }
    match result {
        Err(failed) => host.worktree_mut().run = Run::Failed(failed),
        Ok(()) => {
            let open = host.worktree().open_space;
            let info = host.worktree().facts().map(|f| model::folder_info(f, &plan));
            host.worktree_mut().run = Run::Idle;
            host.worktree_overlay_finish();
            let at = model::tilde(&plan.path, host.worktree().facts().map_or("", |f| f.home.as_str()));
            host.toast("Worktree created", &at, false);
            if open {
                match (host.worktree_open_space(&plan.path, tx), info) {
                    (Err(error), _) => host.toast("The worktree was created, but its space was not", &error, true),
                    (Ok(Some(pane)), Some(info)) => host.worktree_folder_info(&pane, info),
                    _ => {}
                }
            }
        }
    }
}

/// The element key of a row of the list.
pub fn row_key(id: &str) -> String {
    format!("worktree-option-{id}")
}
