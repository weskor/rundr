//! The uncommitted changes as a source of the Change view: what is on disk in the worktree against the commit HEAD is at, before anyone commits it.
//! rundr hosts agents that edit a worktree, and the reader wants to see what is there while it is being written. A third kind of source after "All
//! changes" and a commit (see `commits`): the same [`ChangeView`] over a [`DiffIndex`](rundr_explain::model::DiffIndex) that
//! `rundr_explain::worktree` makes (staged and unstaged changes of tracked files together, and untracked files that are not ignored as added files),
//! parked under it the way a commit's view parks the range's. **This is the first place rundr reads a working tree** (everything else reads the object
//! database); it is read-only (no index write, no ref moved, no file made in the repository: see that module for how that is kept true).
//!
//! - **In the picker** (`commitpick`): "Uncommitted changes", with `+N −M` and its file count, after "All changes" and before the commits, while the tree is
//!   dirty; "Working tree clean", disabled, while it is not. In the `]g` and `[g` ring between the newest commit and All changes, and `change.commit` with
//!   `worktree`. In All changes the sub-bar's "N uncommitted files" is a quiet link to it.
//! - **What a look costs.** [`State::probe`] is the cheap question (`git status` and a `numstat`, the files' times): asked after the range loads, after each
//!   look at the repository, when the picker opens, and by the poll: every 2 s while this source is in front and the window is active, 10 s after a minute with
//!   nothing changed, and every 10 s in All changes for the link's figure. Nothing is asked while the view is not in front, the window is not active, or in a scene.
//! - **Freshness.** When the fingerprint differs from the one the shown changes were read at, they are read again on a worker and put in, keeping the
//!   reader's place: the cursor on the same file and the nearest line, the folded files folded ([`ChangeView::reload_worktree`]). An open note composer, a
//!   selection or a panel postpones that: the sub-bar shows a "Changed on disk" chip (a notice, see [`super::notices`]) whose popover has "Refresh", and the reload goes ahead when they are gone (or when Refresh is pressed).
//! - **Coverage and notes** are in a session of their own, `<head12>..worktree` (`rundr_explain::paths`). Hunk ids are hashes of their content, so what was read of a
//!   hunk that did not change is read after a reload and a hunk that changed is unseen again; a note on a hunk that changed is kept and listed as unanchored, as any
//!   note whose hunk is gone. **Nothing here counts toward All changes or the sidebar's chip**, and what is read does not carry into the commit these lines end
//!   up in (the credit between a commit and All changes goes by `git blame` of the range's lines, and a working tree has no origin to blame): the sub-bar says so with the shared caveat mark ([`rundr_change::caveat::uncommitted`]).
//! - Walkthrough mode shows a card, "Walkthroughs cover committed changes" (nothing is generated for uncommitted changes); the Overview is the range's page with
//!   a line, "N uncommitted files".
use super::ext::*;
use rundr_change::uncommitted::{CLEAN, Fixed, Job, TITLE, interval};


use rundr_change::commits::Source;
use super::ChangeView;
use rundr_change::Left;
use rundr_change::uncommitted::{fresh, look};
use rundr_change::{Load, Loaded};
use crate::state::{Host, Rundr};
use rune::Tx;
use rundr_explain::worktree::{self, Probe};
use std::path::PathBuf;
use std::sync::Arc;

impl Rundr {
    /// The state side of a pick: says what to read. `None` when the uncommitted changes are shown already; an error when there is nothing to show them
    /// against (the range is not loaded) or the last look found the tree clean.
    pub fn begin_worktree_pick(&mut self, space: &str) -> Result<Option<Job>, String> {
        let v = self.changes.get(space).ok_or("the change is not loaded")?;
        if v.is_worktree() {
            return Ok(None);
        }
        let all = v.all_ref();
        let Some(range) = all.subject.change.clone().filter(|_| matches!(all.subject.load, Load::Ready | Load::Empty)) else { return Err("the change is not loaded".into()) };
        if all.subject.worktree.clean() {
            return Err(format!("{CLEAN}: nothing on disk differs from the last commit"));
        }
        let fixed = all.subject.worktree.fixed.clone();
        self.changes.loads += 1;
        let load_id = self.changes.loads;
        if let Some(all) = self.change_all_mut(space) {
            all.subject.worktree.pending = Some(load_id);
        }
        Ok(Some(Job { space: space.to_owned(), load_id, range, root: rundr_settings::home_dir().join("explain"), fixed, since: None }))
    }

    /// Shows the uncommitted changes as the space's source: read on a worker (at once for a scene's fixed data).
    pub(super) fn change_pick_worktree(&mut self, space: &str, tx: &mut Tx) -> Result<(), String> {
        let Some(job) = self.begin_worktree_pick(space)? else { return Ok(()) };
        if job.fixed.is_some() {
            let loaded = job.run();
            self.change_worktree_loaded(space, job.load_id, loaded, tx);
        } else {
            self.host.spawn("rundr-change-worktree", move |host: Host| {
                let loaded = job.run();
                host.post(move |s: &mut Rundr, tx: &mut Tx| s.change_worktree_loaded(&job.space, job.load_id, loaded, tx));
            });
        }
        Ok(())
    }

    /// A press on the Overview's "N uncommitted files": Review first, then the uncommitted changes (as a press on a commit does).
    pub fn overview_open_worktree(&mut self, space: &str, tx: &mut Tx) {
        self.change_mode(rundr_change::Mode::Review, tx);
        if let Err(message) = self.change_pick_source(space, rundr_change::commits::Pick::Worktree, tx) {
            self.change_mode(rundr_change::Mode::Overview, tx);
            self.toast(TITLE, message, false, None);
        }
    }

    /// The uncommitted changes arrived: they become the space's view, the range's parked under it (as a commit's view does), and the poll watches the
    /// disk for them from the fingerprint they were read at.
    pub fn change_worktree_loaded(&mut self, space: &str, load_id: u64, loaded: Result<Loaded, String>, tx: &mut Tx) {
        self.change_local_loaded(space, load_id, loaded, Source::Worktree, tx);
    }

    /// [`Rundr::change_worktree_loaded`] for either source that reads the working tree: the uncommitted changes or what changed since a snapshot (`source`).
    pub fn change_local_loaded(&mut self, space: &str, load_id: u64, loaded: Result<Loaded, String>, source: Source, tx: &mut Tx) {
        let Some(mut cur) = self.changes.remove(space) else { return };
        if cur.all_ref().subject.worktree.pending != Some(load_id) {
            self.changes.insert(space.to_owned(), cur);
            return;
        }
        cur.all_mut().subject.worktree.pending = None;
        let loaded = match loaded {
            Ok(loaded) => loaded,
            Err(message) => {
                self.changes.insert(space.to_owned(), cur);
                self.toast(if matches!(source, Source::Since(_)) { "Could not read what changed since the snapshot" } else { "Could not read the uncommitted changes" }, message, true, None);
                return;
            }
        };
        let (warning, print) = (loaded.warning.clone(), loaded.extra.print);
        let mut all = match cur.parked.take() {
            Some(all) => {
                let _ = (cur.reading.cover.flush(), cur.writing.notes.flush());
                *all
            }
            None => cur,
        };
        let _ = (all.reading.cover.flush(), all.writing.notes.flush());
        let mut view = self.change_fresh_view(load_id);
        view.fill(loaded, None);
        view.subject.source = source;
        view.mode = all.mode;
        view.browse.tree.card_w = all.browse.tree.card_w;
        view.nav.scroll_box.set(all.nav.scroll_box.get());
        all.subject.worktree.fresh.send(fresh::Event::Shown { print });
        all.subject.worktree.changed_at = tx.clock();
        view.parked = Some(Box::new(all));
        self.changes.insert(space.to_owned(), view);
        if let Some(message) = warning {
            self.toast("Coverage will not be saved", message, true, None);
        }
        self.change_load_files(space);
        self.change_remember(tx);
    }

    // ---- looking at the tree ----------------------------------------------------------------------------------------------

    /// The state side of a look: where the repository is and the range's load the answer is for, for a view with a range and no look out. A scene's has
    /// no disk, so none.
    pub fn begin_uncommitted_probe(&mut self, space: &str) -> Option<(PathBuf, u64)> {
        let all = self.change_all_mut(space).filter(|v| matches!(v.subject.load, Load::Ready | Load::Empty) && v.subject.worktree.fixed.is_none())?;
        let repo = PathBuf::from(&all.subject.change.as_ref()?.repo_root);
        let load_id = all.subject.load_id;
        if !all.subject.worktree.look.send(look::Event::Ask { load_id }).contains(&look::Effect::Look) {
            return None;
        }
        Some((repo, all.subject.load_id))
    }

    /// Looks at the worktree's changes off the UI thread: [`worktree::probe`].
    pub fn change_probe_uncommitted(&mut self, space: &str) {
        if crate::scenes::requested() {
            return;
        }
        let Some((repo, load_id)) = self.begin_uncommitted_probe(space) else { return };
        let space = space.to_owned();
        self.host.spawn("rundr-change-uncommitted", move |host: Host| {
            let probe = worktree::probe(&repo).map_err(|e| e.message);
            host.post(move |s: &mut Rundr, tx: &mut Tx| s.change_uncommitted_probed(&space, load_id, probe, tx.clock()));
        });
    }

    /// The answer of a look, at `now` on the window's clock: the picker's and the link's figures are what it says, and the shown uncommitted changes, when
    /// they are not what the disk has now, are marked behind (the poll reloads them, or the chip says why not yet).
    pub fn change_uncommitted_probed(&mut self, space: &str, load_id: u64, result: Result<Probe, String>, now: f64) {
        let Some(all) = self.change_for_load(space, load_id) else { return };
        all.subject.worktree.look.send(look::Event::Answered { load_id });
        all.subject.worktree.checked_at = Some(now);
        let probe = match result {
            Ok(probe) => probe,
            Err(message) => {
                all.subject.worktree.failed = Some(message);
                return;
            }
        };
        all.subject.worktree.failed = None;
        if all.subject.worktree.probe.map(|p| p.print) != Some(probe.print) {
            all.subject.worktree.changed_at = now;
        }
        all.subject.worktree.probe = Some(probe);
        if let Some(all) = self.changes.get_mut(space).filter(|v| v.is_local_tree()).and_then(|v| v.parked.as_deref_mut()) {
            all.subject.worktree.fresh.send(fresh::Event::Saw { print: probe.print });
        }
    }

    /// What the poll does for the uncommitted changes: a reload that was postponed goes ahead once nothing is in its way, and a look at the tree is asked
    /// for when it is due. True when something began.
    pub(super) fn poll_uncommitted(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(space) = self.change_front().map(str::to_owned) else { return false };
        let mut changed = false;
        if let Some(job) = self.begin_uncommitted_reload(&space, false) {
            self.spawn_uncommitted_reload(job);
            changed = true;
        }
        if crate::scenes::requested() || !self.window_active {
            return changed;
        }
        let Some(v) = self.changes.get(&space) else { return changed };
        let all = v.all_ref();
        let interval = interval(v.is_local_tree(), now - all.subject.worktree.changed_at);
        match all.subject.worktree.checked_at {
            Some(at) if now < at + interval => tx.wake_at(at + interval),
            _ => self.change_probe_uncommitted(&space),
        }
        changed
    }

    // ---- reloading -------------------------------------------------------------------------------------------------------------

    /// The state side of a reload: for the space's uncommitted changes when they are behind the disk and no reload is out. Not while a composer, a
    /// selection or a panel is open, unless `force` (the chip's press). The old session's coverage and notes are written first.
    pub fn begin_uncommitted_reload(&mut self, space: &str, force: bool) -> Option<Job> {
        let v = self.changes.get_mut(space).filter(|v| v.is_local_tree())?;
        let blocked = v.blocks_reload();
        let load_id = v.subject.load_id;
        let since = v.since_want();
        let (cover, notes) = (v.reading.cover.clone(), v.writing.notes.clone());
        let all = v.parked.as_deref_mut()?;
        let range = all.subject.change.clone()?;
        if !all.subject.worktree.fresh.send(fresh::Event::Wanted { blocked: blocked && !force }).contains(&fresh::Effect::Reload) {
            return None;
        }
        let fixed = match &since {
            Some(want) => all.subject.worktree.since.fixed.clone().map(|make| -> Fixed {
                let kind = want.kind;
                Arc::new(move || make(kind))
            }),
            None => all.subject.worktree.fixed.clone(),
        };
        let _ = (cover.flush(), notes.flush());
        Some(Job { space: space.to_owned(), load_id, range, root: rundr_settings::home_dir().join("explain"), fixed, since })
    }

    fn spawn_uncommitted_reload(&mut self, job: Job) {
        if job.fixed.is_some() {
            let loaded = job.run();
            return self.change_uncommitted_reloaded(&job.space, job.load_id, loaded, 0.0, &mut Tx::default());
        }
        self.host.spawn("rundr-change-reload", move |host: Host| {
            let loaded = job.run();
            host.post(move |s: &mut Rundr, tx: &mut Tx| s.change_uncommitted_reloaded(&job.space, job.load_id, loaded, tx.clock(), tx));
        });
    }

    /// `change.reload` and the chip's press: the uncommitted changes are read again now, whatever is open over them.
    pub fn change_reload_uncommitted(&mut self) -> Result<(), String> {
        let space = self.change_front().map(str::to_owned).ok_or("no Change view is shown")?;
        if !self.changes.get(&space).is_some_and(ChangeView::is_local_tree) {
            return Err("the uncommitted changes are not shown".into());
        }
        // A press is a reason to read the disk even when no look has said it changed.
        if let Some(all) = self.change_all_mut(&space) {
            all.subject.worktree.fresh.send(fresh::Event::Disagree);
        }
        match self.begin_uncommitted_reload(&space, true) {
            Some(job) => {
                self.spawn_uncommitted_reload(job);
                Ok(())
            }
            None => Err("the uncommitted changes are being read".into()),
        }
    }

    /// The reload's answer at `now`: the view takes the changes as they are on disk, with the cursor kept where it was by its file and nearest line, the
    /// folded files still folded, what was read and noted carried over (see [`ChangeView::reload_worktree`]).
    pub fn change_uncommitted_reloaded(&mut self, space: &str, load_id: u64, loaded: Result<Loaded, String>, now: f64, tx: &mut Tx) {
        let draft = self.changes.note_edit.text.clone();
        let Some(v) = self.changes.get_mut(space).filter(|v| v.is_local_tree() && v.subject.load_id == load_id) else { return };
        match loaded {
            Ok(loaded) => {
                let (warning, print) = (loaded.warning.clone(), loaded.extra.print);
                let (cover, notes) = (v.reading.cover.clone(), v.writing.notes.clone());
                let had_composer = v.writing.compose.is_some();
                v.reload_worktree(loaded, Left { cover: &cover, notes: &notes, draft: &draft, now });
                let kept_composer = v.writing.compose.is_some();
                let failed: Vec<(&str, String)> = [("coverage", v.reading.cover.flush().err()), ("notes", v.writing.notes.flush().err())].into_iter().filter_map(|(what, e)| e.map(|e| (what, e.to_string()))).collect();
                if let Some(all) = v.parked.as_deref_mut() {
                    // What the new look will be compared with: what was read, or, with none, what the last look saw.
                    let print = print.or(all.subject.worktree.probe.map(|p| p.print));
                    all.subject.worktree.fresh.send(fresh::Event::Shown { print });
                    all.subject.worktree.changed_at = now;
                }
                v.show_cursor(tx);
                if had_composer && !kept_composer {
                    self.changes.note_edit = rune::TextEdit::new("");
                }
                if let Some(message) = warning {
                    self.toast("Coverage will not be saved", message, true, None);
                }
                for (what, message) in failed {
                    self.toast(format!("Could not save {what}"), message, true, None);
                }
                self.change_load_files(space);
            }
            // Not tried again until the disk changes again: a failure that stays would otherwise be asked about every two seconds.
            Err(message) => {
                if let Some(all) = v.parked.as_deref_mut() {
                    let print = all.subject.worktree.probe.map(|p| p.print);
                    all.subject.worktree.fresh.send(fresh::Event::Shown { print });
                }
                self.toast("Could not read the uncommitted changes", message, true, None);
            }
        }
    }
}
// ---- drawing --------------------------------------------------------------------------------------------------------------------

/// The sub-bar's "Changed on disk" notice while the disk has moved on and the reload waits for the composer, the selection or the panel (see
/// [`super::notices`]): the sentence of its popover, whose "Refresh" reads the files again now (`change.reload`).
pub(super) fn notice(v: &ChangeView) -> Option<&'static str> {
    (v.is_local_tree() && v.all_ref().subject.worktree.fresh.behind()).then_some("The files changed on disk while a note or a selection was open, so this view still shows the earlier ones. Refresh reads them again.")
}
