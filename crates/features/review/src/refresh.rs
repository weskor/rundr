//! "Newer commits available": the view pins the range it loaded (`merge-base(target, HEAD)..HEAD` at that moment), so what is read
//! and noted keeps its meaning while an agent commits on. When the worktree's HEAD or merge-base no longer matches, the sub-bar gets a
//! "Newer commits" chip (see [`super::notices`]) whose popover offers "Refresh"; nothing is ever refreshed on its own.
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

use crate::prelude::*;
use rundr_change::Left;
use rundr_change::{Loaded, load};
use rundr_change::refresh::{Newer, drift};
use drift::{Effect, Event};
use rune::{TextEdit, Tx};
use rundr_explain::model::ResolvedChange;
use std::path::{Path, PathBuf};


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

pub trait RefreshActs: ReviewHost {
    /// A look at `cwd` (on `machine`) came back: each ready view of a space there asks whether its range moved.
    fn change_folder_moved(&mut self, machine: Option<&str>, cwd: &str) {
        if machine.is_some() {
            return;
        }
        let ids: Vec<String> = self.views_map().keys().cloned().collect();
        let spaces: Vec<String> = ids.into_iter().filter(|id| self.folder_for(id) == cwd).collect();
        for id in spaces {
            self.change_check_newer(&id);
            // A commit, a checkout or a fetch is a reason to look at the tree again too.
            self.change_probe_uncommitted(&id);
        }
    }

    /// Resolves the worktree's range again, off the UI thread, for a view that has one pinned.
    fn change_check_newer(&mut self, space: &str) {
        if self.scene_run() {
            return;
        }
        let Some((folder, load_id)) = self.begin_check_newer(space) else { return };
        let id = space.to_owned();
        self.spawn("rundr-change-newer", Box::new(move |post| {
            let now = newer_of(&folder);
            post(Box::new(move |s: &mut Self, _tx: &mut Tx| s.change_newer_checked(&id, load_id, now)));
        }));
    }

    /// The state side of a look: marks it as going on and says what to resolve, for a ready view with nothing else out.
    fn begin_check_newer(&mut self, space: &str) -> Option<(PathBuf, u64)> {
        let folder = PathBuf::from(self.folder_for(space));
        let v = self.change_all_mut(space).filter(|v| v.ready_to_read())?;
        let asked = drift::step(&mut v.subject.range, Event::Look);
        asked.contains(&Effect::Resolve).then_some((folder, v.subject.load_id))
    }

    /// The answer of a look: the notice is up when the range is not the pinned one. An error leaves things as they are (the repository may
    /// be in the middle of a rebase).
    fn change_newer_checked(&mut self, space: &str, load_id: u64, now: Result<ResolvedChange, String>) {
        let Some(v) = self.change_for_load(space, load_id) else { return };
        let event = match (now, v.subject.change.as_ref()) {
            (Ok(now), Some(pinned)) if now.base != pinned.base || now.head != pinned.head => Event::Found(Newer { base: now.base.clone(), head: now.head.clone(), commits: now.commits.len() }),
            (Ok(_), Some(_)) => Event::Unchanged,
            _ => Event::LookFailed,
        };
        drift::step(&mut v.subject.range, event);
    }

    /// `change.refresh`: the front view takes the repository's range as it is now. Coverage and notes are carried over (see the module).
    fn change_refresh(&mut self) -> Result<(), String> {
        let job = self.begin_refresh()?;
        self.spawn("rundr-change-refresh", Box::new(move |post| {
            let loaded = job.run();
            post(Box::new(move |s: &mut Self, tx: &mut Tx| s.change_refreshed(&job.space, job.load_id, loaded, tx.clock())));
        }));
        Ok(())
    }

    /// The state side of a refresh: what was done is on disk (as far as it can be written), the model that was asked about the old range
    /// stops, and the work to do is returned. An error when there is nothing to refresh to. The view is not blocked: see the module.
    fn begin_refresh(&mut self) -> Result<Refresh, String> {
        let space = self.change_front().map(str::to_owned).ok_or("no Change view is shown")?;
        let folder = PathBuf::from(self.folder_for(&space));
        let root = rundr_settings::home_dir().join("explain");
        let load_id = *self.loads_mut() + 1;
        let Some(v) = self.change_all_mut(&space).filter(|v| v.ready_to_read()) else { return Err("the change is not loaded".into()) };
        if drift::step(&mut v.subject.range, Event::Refresh).contains(&Effect::Declined) {
            return Err("there are no newer commits to refresh to".into());
        }
        // A write that fails here leaves the change unsaved in the handle, which the refresh carries.
        let _ = v.reading.cover.flush();
        let _ = v.writing.notes.flush();
        drop(v.lesson.generation.send(rundr_change::generate::machine::Event::Dropped));
        // The refresh replaces a look that is out: its answer is dropped on the new load id, and the machine no longer waits for it.
        v.subject.load_id = load_id;
        drop(v.subject.worktree.look.send(rundr_change::uncommitted::look::Event::Moved { load_id }));
        *self.loads_mut() = load_id;
        Ok(Refresh { space, load_id, folder, root })
    }

    /// The refresh's answer, at `now` on the window's clock: the view takes the new range, with the cursor kept where it was by what is under
    /// it, and with what was read, noted or typed in the old range since the refresh began (see [`Change::fill_carrying`]).
    fn change_refreshed(&mut self, space: &str, load_id: u64, loaded: Result<Loaded, String>, now: f64) {
        let draft = self.review_mut().note_edit.text.clone();
        let Some(v) = self.change_for_load(space, load_id) else { return };
        drift::step(&mut v.subject.range, if loaded.is_ok() { Event::Refreshed } else { Event::RefreshFailed });
        match loaded {
            Ok(loaded) => {
                // What the refresh loaded is the pinned range now: the machine settled on it above.
                let anchor = v.anchor();
                let mode = v.mode;
                let warning = loaded.warning.clone();
                let problem = loaded.session.as_ref().and_then(|s| s.walkthrough_problem.clone());
                let (cover, notes) = (v.reading.cover.clone(), v.writing.notes.clone());
                let had_composer = v.writing.compose.is_some();
                let draft_saved = v.fill_carrying(loaded, anchor.as_ref(), Some(Left { cover: &cover, notes: &notes, draft: &draft, now }));
                v.mode = mode;
                let kept_composer = v.writing.compose.is_some();
                // What the old range held is the new one's now: written at once, and a write that fails is tried again.
                let failed: Vec<(&str, String)> = [("coverage", v.reading.cover.flush().err()), ("notes", v.writing.notes.flush().err())].into_iter().filter_map(|(what, e)| e.map(|e| (what, e.to_string()))).collect();
                if had_composer && !kept_composer {
                    self.review_mut().note_edit = TextEdit::new("");
                }
                if let Some(message) = warning {
                    self.toast("Coverage will not be saved", &message, true);
                }
                if let Some(message) = problem {
                    self.toast("The walkthrough file could not be read", &format!("{message}. The change opens without it; remove or fix the file to see it."), true);
                }
                for (what, message) in failed {
                    self.toast(&format!("Could not save {what}"), &message, true);
                }
                if draft_saved {
                    self.toast("Your note was kept", "The code it was written on is not in the newer commits, so it is saved with the notes whose code moved. The notes list has it as unanchored.", true);
                }
                self.change_load_files(space);
                self.change_check_newer(space);
                // The picker's list is the new range's; a commit that was shown and is not in it goes back to All changes when the list lands.
                self.change_load_commits(space);
            }
            // The notice stays: the range is still behind, and pressing Refresh tries again.
            Err(message) => self.toast("Could not refresh the change", &message, true),
        }
    }
}
impl<H: ReviewHost> RefreshActs for H {}

// ---- the notice ---------------------------------------------------------------------------------------------------------------

/// What the sub-bar's "Newer commits" notice says while a newer range is known (see [`super::notices`]): the sentence of its popover and whether the
/// refresh is running. The "Refresh" button and the chip are the notices module's; the notice is a chip rather than a strip because the 44 pt header
/// is full at the narrowest window and a band of its own costs the code 32 pt.
pub fn notice<V: ReviewViews>(v: &Change<V>) -> Option<(String, bool)> {
    let newer = v.subject.range.newer()?;
    let now = match newer.commits {
        0 => "The branch has moved on".to_owned(),
        1 => "The branch has 1 commit now".to_owned(),
        n => format!("The branch has {n} commits now"),
    };
    Some((format!("{now}, and this view still shows the commits it was opened with. Refresh reads the new range; what you marked and noted comes with it."), v.subject.range.is_refreshing()))
}
