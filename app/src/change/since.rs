//! "Since the agent last stopped" and "Since my last look": two more sources of the Changes view, beside All changes, the uncommitted changes and a commit. Each
//! is the working tree as it is now read against a snapshot of it taken at a moment (`rundr_explain::snapshot`: a copy under `$RUNDR_HOME/snapshots`, never a
//! byte inside the repository's `.git` or its working tree), through the same pipeline as the uncommitted changes: files, hunks, notes, and what was read, in a
//! session of their own named by the snapshot (`<snapshot12>..since`), so what is viewed is kept to that source.
//!
//! **When a snapshot is taken**, always off the UI thread and only on an event, never on a timer:
//! - *the agent stopped* (`Tracker::stops`): an agent of the space went from `working` to waiting, done or needing the person. Taken from [`Rundr::sync`]'s look
//!   at the agents; a stop that comes while the last take is still out is coalesced into one more take after it;
//! - *a look ended* ([`Rundr::since_looked`]): the person closed the Changes tab or left it for a terminal.
//!
//! The newest [`snapshot::KEPT`] snapshots of each kind are kept for each working tree, the older ones and the copies only they used are deleted (see the
//! module for the caps: 2,000 files, 512 KB a file, 16 MB a snapshot). A snapshot taken is written down in the view that is open (its rows in the source menu say
//! when), and one that fails (no commit yet, not a repository) says nothing: nothing was promised.
//!
//! **What the view says.** The source menu's rows read "since 14:02, when the agent stopped" (or "…when you last looked"), or "Not recorded yet" and are off while
//! there is no snapshot; the Review header carries the same words and, where a cap left something out, a caveat mark that says what; a source with nothing in it
//! says "Nothing since 14:02, when the agent stopped".
//!
//! **Freshness** is the uncommitted changes': the view is the snapshot against the disk as it is, read again while it is shown and the window is active when the
//! tree's fingerprint moved (`rundr_change::uncommitted::State::behind`), pinned to the snapshot it was opened with, so a newer stop does not move it under the reader.
use rundr_change::since::{Want, capitalised, missing, newer, take, words};

use rundr_change::commits::Source;
use super::ChangeView;
use rundr_change::Load;
use crate::agents::Agent;
use crate::state::{Host, Rundr};
use rune::Tx;
use rundr_explain::snapshot::{self, Brief, Kind};
use std::path::PathBuf;
use std::sync::Arc;
// ---- taking -----------------------------------------------------------------------------------------------------------------

impl Rundr {
    /// What `sync` does with the agents it just looked at: a snapshot for the space of each that stopped working.
    pub fn since_observe(&mut self, rows: &[Agent]) {
        for space in self.tracker.stops(rows) {
            self.since_take(&space, Kind::Stopped);
        }
    }

    /// The person closed or left the Changes tab of `space`: the tree as it is then is what "my last look" is read against.
    pub fn since_looked(&mut self, space: &str) {
        if self.changes.get(space).is_some_and(|v| v.all_ref().ready_to_read() || matches!(v.all_ref().subject.load, Load::Empty)) {
            self.since_take(space, Kind::Look);
        }
    }

    /// Takes a snapshot of `space`'s working tree off the UI thread, unless the settings say not, the space is on another machine or a scene is shown.
    pub fn since_take(&mut self, space: &str, kind: Kind) {
        if crate::scenes::requested() || !self.settings.change_snapshots || self.change_is_remote(space) || self.model.space(space).is_none() {
            return;
        }
        let key = (space.to_owned(), kind);
        if let Some(again) = self.changes.since.out.get_mut(&key) {
            *again = true;
            return;
        }
        self.changes.since.out.insert(key, false);
        let (folder, home, space) = (PathBuf::from(self.folder_for(space)), rundr_settings::home_dir(), space.to_owned());
        self.host.spawn("rundr-since-take", move |host: Host| {
            let taken = take(&folder, &home, kind, rundr_core::model::now_ms());
            host.post(move |s: &mut Rundr, _tx: &mut Tx| s.since_taken(&space, kind, taken));
        });
    }

    /// A snapshot was taken: the open view's picker rows say when. A failure says nothing (no commit yet, not a repository). A take asked for while it was out
    /// goes again.
    pub fn since_taken(&mut self, space: &str, kind: Kind, taken: Result<Brief, String>) {
        let again = self.changes.since.out.remove(&(space.to_owned(), kind)).unwrap_or(false);
        if let (Ok(brief), Some(all)) = (taken, self.change_all_mut(space)) {
            all.subject.worktree.since.set(brief);
        }
        if again {
            self.since_take(space, kind);
        }
    }

    /// Reads which snapshots exist for the space's range, off the UI thread: what its picker's rows say. After the range loads.
    pub fn since_briefs(&mut self, space: &str) {
        if crate::scenes::requested() {
            return;
        }
        let Some(change) = self.changes.get(space).and_then(|v| v.all_ref().subject.change.clone()) else { return };
        let (home, space) = (rundr_settings::home_dir(), space.to_owned());
        self.host.spawn("rundr-since-briefs", move |host: Host| {
            let Ok(dir) = snapshot::dir_for(&home, &change.repo_key, &change.repo_root) else { return };
            let (stopped, look) = snapshot::briefs(&dir);
            host.post(move |s: &mut Rundr, _tx: &mut Tx| {
                if let Some(all) = s.change_all_mut(&space) {
                    // What a take wrote meanwhile is newer than what was read.
                    all.subject.worktree.since.stopped = newer(all.subject.worktree.since.stopped.take(), stopped);
                    all.subject.worktree.since.look = newer(all.subject.worktree.since.look.take(), look);
                }
            });
        });
    }

    // ---- choosing ----------------------------------------------------------------------------------------------------------

    /// Shows what changed since the snapshot of `kind` as the space's source: read on a worker (at once for a scene's fixed data). Says why it cannot when
    /// there is no snapshot, or the change is not loaded.
    pub(super) fn change_pick_since(&mut self, space: &str, kind: Kind, tx: &mut Tx) -> Result<(), String> {
        let v = self.changes.get(space).ok_or("the change is not loaded")?;
        if v.subject.source == Source::Since(kind) {
            return Ok(());
        }
        let all = v.all_ref();
        let Some(range) = all.subject.change.clone().filter(|_| matches!(all.subject.load, Load::Ready | Load::Empty)) else { return Err("the change is not loaded".into()) };
        let fixed = all.subject.worktree.since.fixed.clone();
        let id = match (&fixed, all.subject.worktree.since.brief(kind)) {
            (None, None) => return Err(missing(kind)),
            (_, brief) => brief.map(|b| b.id.clone()),
        };
        self.changes.loads += 1;
        let load_id = self.changes.loads;
        if let Some(all) = self.change_all_mut(space) {
            all.subject.worktree.pending = Some(load_id);
        }
        let job = rundr_change::uncommitted::Job::since(space, load_id, range, fixed.map(|f| -> rundr_change::uncommitted::Fixed { Arc::new(move || f(kind)) }), Want { kind, id });
        if job.is_fixed() {
            let loaded = job.run();
            self.change_local_loaded(space, job.load_id, loaded, Source::Since(kind), tx);
        } else {
            self.host.spawn("rundr-change-since", move |host: Host| {
                let loaded = job.run();
                host.post(move |s: &mut Rundr, tx: &mut Tx| s.change_local_loaded(&job.space, job.load_id, loaded, Source::Since(kind), tx));
            });
        }
        Ok(())
    }
}

/// The time of a snapshot as the person reads it: local, and in UTC at a fixed hour in a scene (which reads the same on every machine and every day).
pub fn clock(at: u64) -> String {
    if crate::scenes::seams_allowed() { snapshot::clock_text(at, at, true) } else { snapshot::clock_text(at, rundr_core::model::now_ms(), false) }
}

/// The methods of the view the window keeps (they need the window); the model's are `rundr_change::Change`'s.
pub trait SinceExt {
    /// The title and the line under it of a "Since" source with nothing in it.
    fn since_empty(&self) -> Option<(String, String)>;

    /// "since 14:02, when the agent stopped" for a "Since" view that has its snapshot (a scene's too).
    fn since_text(&self) -> Option<String>;
}

impl SinceExt for ChangeView {
    /// The title and the line under it of a "Since" source with nothing in it.
    fn since_empty(&self) -> Option<(String, String)> {
        let Source::Since(kind) = self.subject.source else { return None };
        let when = self.since_text().unwrap_or_else(|| words(kind).to_owned());
        let title = format!("Nothing {when}");
        let detail = match kind {
            Kind::Stopped => "No file changed since the agent stopped. Edits show here as they are made.",
            Kind::Look => "No file changed since you last looked. Edits show here as they are made.",
        };
        Some((capitalised(&title), detail.to_owned()))
    }

    /// "since 14:02, when the agent stopped" for a "Since" view that has its snapshot (a scene's too).
    fn since_text(&self) -> Option<String> {
        let Source::Since(kind) = self.subject.source else { return None };
        let at = self.since_manifest().map(|m| m.taken_at).or_else(|| self.all_ref().subject.worktree.since.brief(kind).map(|b| b.taken_at))?;
        Some(rundr_change::since::when_text(kind, &clock(at)))
    }
}
