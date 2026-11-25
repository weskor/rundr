//! "Newer commits available": the view pins the range it loaded (`merge-base(target, HEAD)..HEAD` at that moment), so what is read
//! and noted keeps its meaning while an agent commits on. When the worktree's HEAD or merge-base no longer matches, the header
//! says so and offers "Refresh"; nothing is ever refreshed on its own.
//!
//! - **Noticing.** The `folders` watcher already looks at a repository again when a commit, a checkout or a fetch moves a file, and
//!   answers through [`Rundr::folder_answered`]; that asks [`Rundr::change_folder_moved`], which resolves the worktree's range again on
//!   a worker ([`newer_of`]) and compares it with the pinned one.
//! - **Refreshing.** [`Rundr::change_refresh`] loads the new range's session on a worker ([`Refresh::run`]). The view stays usable
//!   while that runs, so nothing is blocked: what is done in it meanwhile goes to the old range's coverage and notes, and when the new
//!   range lands [`ChangeView::fill_carrying`] adds the old ones to the new session's as they are *then*: coverage for each hunk whose
//!   id (a hash of its path, header and body) is still in the diff, and every note. A note whose hunk is gone is kept in the new session
//!   and is listed as unanchored (in the notes list and in the export). A composer that is open is put back under its hunk with what
//!   was typed; where the hunk is gone the text is saved as a note, so none of it is lost.
//! - The old session's files stay where they are. The walkthrough is the old range's: the new range has the one its session has, and where it has
//!   none [`load`] carries the lineage's latest one into it, re-fitted to the new diff (`rundr_explain::lineage`, and `stale`).

use super::{ChangeView, Left, Loaded, load};
use crate::state::{Host, Rundr};
use rune::{TextEdit, Tx};
use rundr_explain::model::ResolvedChange;
use std::path::{Path, PathBuf};

/// A range newer than the pinned one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newer {
    pub base: String,
    pub head: String,
    pub commits: usize,
}

/// Where a view stands with the repository's range.
#[derive(Debug, Default)]
pub struct Range {
    pub newer: Option<Newer>,
    /// A look at the repository is out.
    pub checking: bool,
    /// A refresh is loading.
    pub refreshing: bool,
}

/// The worktree's range as it is now.
pub fn newer_of(folder: &Path) -> Result<ResolvedChange, String> {
    rundr_explain::change::for_space(folder).map_err(|e| e.message().to_owned())
}

/// A refresh to run off the UI thread: the space and load it answers, where the worktree is and the session root.
pub struct Refresh {
    pub space: String,
    pub load_id: u64,
    pub folder: PathBuf,
    pub root: PathBuf,
}

impl Refresh {
    /// The new range read as a first load reads it. What was done in the old range is added to it on the UI thread, when it lands.
    pub fn run(&self) -> Result<Loaded, String> {
        load(&self.folder, &self.root)
    }
}

impl Rundr {
    /// A look at `cwd` (on `machine`) came back: each ready view of a space there asks whether its range moved.
    pub fn change_folder_moved(&mut self, machine: Option<&str>, cwd: &str) {
        if machine.is_some() {
            return;
        }
        let spaces: Vec<String> = self.changes.keys().filter(|id| self.folder_for(id) == cwd).cloned().collect();
        for id in spaces {
            self.change_check_newer(&id);
            // A commit, a checkout or a fetch is a reason to look at the tree again too.
            self.change_probe_uncommitted(&id);
        }
    }

    /// Resolves the worktree's range again, off the UI thread, for a view that has one pinned.
    pub fn change_check_newer(&mut self, space: &str) {
        if crate::scenes::requested() {
            return;
        }
        let Some((folder, load_id)) = self.begin_check_newer(space) else { return };
        let id = space.to_owned();
        self.host.spawn("rundr-change-newer", move |host: Host| {
            let now = newer_of(&folder);
            host.post(move |s: &mut Rundr, _tx: &mut Tx| s.change_newer_checked(&id, load_id, now));
        });
    }

    /// The state side of a look: marks it as going on and says what to resolve, for a ready view with nothing else out.
    pub fn begin_check_newer(&mut self, space: &str) -> Option<(PathBuf, u64)> {
        let folder = PathBuf::from(self.folder_for(space));
        let v = self.change_all_mut(space).filter(|v| v.ready_to_read() && !v.range.checking && !v.range.refreshing)?;
        v.range.checking = true;
        Some((folder, v.load_id))
    }

    /// The answer of a look: the notice is up when the range is not the pinned one. An error leaves things as they are (the repository may
    /// be in the middle of a rebase).
    pub fn change_newer_checked(&mut self, space: &str, load_id: u64, now: Result<ResolvedChange, String>) {
        let Some(v) = self.change_for_load(space, load_id) else { return };
        v.range.checking = false;
        let (Ok(now), Some(pinned)) = (now, v.change.as_ref()) else { return };
        v.range.newer = (now.base != pinned.base || now.head != pinned.head).then(|| Newer { base: now.base.clone(), head: now.head.clone(), commits: now.commits.len() });
    }

    /// `change.refresh`: the front view takes the repository's range as it is now. Coverage and notes are carried over (see the module).
    pub fn change_refresh(&mut self) -> Result<(), String> {
        let job = self.begin_refresh()?;
        self.host.spawn("rundr-change-refresh", move |host: Host| {
            let loaded = job.run();
            host.post(move |s: &mut Rundr, tx: &mut Tx| s.change_refreshed(&job.space, job.load_id, loaded, tx.clock()));
        });
        Ok(())
    }

    /// The state side of a refresh: what was done is on disk (as far as it can be written), the model that was asked about the old range
    /// stops, and the work to do is returned. An error when there is nothing to refresh to. The view is not blocked: see the module.
    pub fn begin_refresh(&mut self) -> Result<Refresh, String> {
        let space = self.change_front().map(str::to_owned).ok_or("no Change view is shown")?;
        let folder = PathBuf::from(self.folder_for(&space));
        let root = crate::settings::home_dir().join("explain");
        let load_id = self.change_loads + 1;
        let Some(v) = self.change_all_mut(&space).filter(|v| v.ready_to_read()) else { return Err("the change is not loaded".into()) };
        if v.range.newer.is_none() || v.range.refreshing {
            return Err("there are no newer commits to refresh to".into());
        }
        // A write that fails here leaves the change unsaved in the handle, which the refresh carries.
        let _ = v.cover.flush();
        let _ = v.notes.flush();
        v.generation.run = None;
        v.range.refreshing = true;
        v.load_id = load_id;
        self.change_loads = load_id;
        Ok(Refresh { space, load_id, folder, root })
    }

    /// The refresh's answer, at `now` on the window's clock: the view takes the new range, with the cursor kept where it was by what is under
    /// it, and with what was read, noted or typed in the old range since the refresh began (see [`ChangeView::fill_carrying`]).
    pub fn change_refreshed(&mut self, space: &str, load_id: u64, loaded: Result<Loaded, String>, now: f64) {
        let draft = self.change_note_edit.text.clone();
        let Some(v) = self.change_for_load(space, load_id) else { return };
        v.range.refreshing = false;
        match loaded {
            Ok(loaded) => {
                v.range = Range::default();
                let anchor = v.anchor();
                let mode = v.mode;
                let warning = loaded.warning.clone();
                let problem = loaded.session.as_ref().and_then(|s| s.walkthrough_problem.clone());
                let (cover, notes) = (v.cover.clone(), v.notes.clone());
                let had_composer = v.compose.is_some();
                let draft_saved = v.fill_carrying(loaded, anchor.as_ref(), Some(Left { cover: &cover, notes: &notes, draft: &draft, now }));
                v.mode = mode;
                let kept_composer = v.compose.is_some();
                // What the old range held is the new one's now: written at once, and a write that fails is tried again.
                let failed: Vec<(&str, String)> = [("coverage", v.cover.flush().err()), ("notes", v.notes.flush().err())].into_iter().filter_map(|(what, e)| e.map(|e| (what, e.to_string()))).collect();
                if had_composer && !kept_composer {
                    self.change_note_edit = TextEdit::new("");
                }
                if let Some(message) = warning {
                    self.toast("Coverage will not be saved", message, true, None);
                }
                if let Some(message) = problem {
                    self.toast("The walkthrough file could not be read", format!("{message}. The change opens without it; remove or fix the file to see it."), true, None);
                }
                for (what, message) in failed {
                    self.toast(format!("Could not save {what}"), message, true, None);
                }
                if draft_saved {
                    self.toast("Your note was kept", "The code it was written on is not in the newer commits, so it is saved with the notes whose code moved. The notes list has it as unanchored.", true, None);
                }
                self.change_load_files(space);
                self.change_check_newer(space);
                // The picker's list is the new range's; a commit that was shown and is not in it goes back to All changes when the list lands.
                self.change_load_commits(space);
            }
            // The notice stays: the range is still behind, and pressing Refresh tries again.
            Err(message) => self.toast("Could not refresh the change", message, true, None),
        }
    }
}

// ---- the notice ---------------------------------------------------------------------------------------------------------------

/// The notice under the header while a newer range is known: "Newer commits available" and "Refresh" (or, while it loads, that it is
/// refreshing). A strip of its own rather than a part of the 44 pt header, which already holds the change, its figures, the file jump and
/// the mode switch at the narrowest window.
pub fn strip(v: &ChangeView, k: &rune_kit::Kit) -> Option<rune::El> {
    use rune::{col, el, row, text};
    use rune_kit::{Button, ButtonVariant, ControlSize, Spinner};
    let c = &k.c;
    let newer = v.range.newer.as_ref()?;
    let now = match newer.commits {
        0 => String::new(),
        1 => "1 commit now".to_owned(),
        n => format!("{n} commits now"),
    };
    let action = if v.range.refreshing {
        row().key("change-refreshing").gap(8.0).center_y().child(Spinner::new().size(14.0).color(c.icon_accent).build(k)).child(text("Refreshing\u{2026}").font(k.ty.small).color(c.text_muted).single_line())
    } else {
        row().key("change-refresh-actions").child(
            Button::new("Refresh")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.refresh", serde_json::Value::Null, tx))
                .build(k)
                .key("change-refresh"),
        )
    };
    let strip = row()
        .key("change-newer")
        .w_full()
        .h(32.0)
        .px(14.0)
        .gap(12.0)
        .center_y()
        .fill(c.layer_01)
        .child(text("Newer commits available").font(k.ty.small_medium).color(c.text_muted).single_line().key("change-newer-text"))
        .child(text(now).font(k.ty.small).color(c.text_faint).single_line().key("change-newer-count"))
        .child(el().key("grow").grow(1.0).min_w(0.0))
        .child(action);
    Some(col().key("change-newer-strip").w_full().child(strip).child(el().key("change-newer-rule").w_full().h(1.0).fill(c.border_weak)))
}
