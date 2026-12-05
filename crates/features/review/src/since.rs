//! "Since the agent last stopped" and "Since my last look": two more sources of the Changes view, beside All changes, the uncommitted changes and a commit. Each
//! is the working tree as it is now read against a snapshot of it taken at a moment (`rundr_explain::snapshot`: a copy under `$RUNDR_HOME/snapshots`, never a
//! byte inside the repository's `.git` or its working tree), through the same pipeline as the uncommitted changes: files, hunks, notes, and what was read, in a
//! session of their own named by the snapshot (`<snapshot12>..since`), so what is viewed is kept to that source.
//!
//! **When a snapshot is taken**, always off the UI thread and only on an event, never on a timer:
//! - *the agent stopped* (`Tracker::stops`): an agent of the space went from `working` to waiting, done or needing the person. Taken from [`Rundr::sync`]'s look
//!   at the agents; a stop that comes while the last take is still out is coalesced into one more take after it;
//! - *a look ended* ([`Rundr::since_looked`]): the person closed the Changes panel or hid it behind the Files panel.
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
use crate::prelude::*;
use rundr_change::since::{Want, capitalised, missing, newer, take, words};

use rundr_change::commits::Source;
use rundr_change::Load;
use rune::Tx;
use rundr_explain::snapshot::{self, Brief, Kind};
use std::path::PathBuf;
use std::sync::Arc;
// ---- taking -----------------------------------------------------------------------------------------------------------------

pub trait SinceActs: ReviewHost {
    /// The person closed or hid the Changes panel of `space`: the tree as it is then is what "my last look" is read against.
    fn since_looked(&mut self, space: &str) {
        if self.view(space).is_some_and(|v| v.all_ref().ready_to_read() || matches!(v.all_ref().subject.load, Load::Empty)) {
            self.since_take(space, Kind::Look);
        }
    }

    /// Takes a snapshot of `space`'s working tree off the UI thread, unless the settings say not, the space is on another machine or a scene is shown.
    fn since_take(&mut self, space: &str, kind: Kind) {
        if self.around().scene || !self.settings().change_snapshots || self.place(space) != Place::Here {
            return;
        }
        let key = (space.to_owned(), kind);
        if let Some(again) = self.review_mut().since.out.get_mut(&key) {
            *again = true;
            return;
        }
        self.review_mut().since.out.insert(key, false);
        let (folder, home, space) = (PathBuf::from(self.folder_for(space)), rundr_settings::home_dir(), space.to_owned());
        self.spawn("rundr-since-take", Box::new(move |post| {
            let taken = take(&folder, &home, kind, rundr_core::model::now_ms());
            post(Box::new(move |s: &mut Self, _tx: &mut Tx| s.since_taken(&space, kind, taken)));
        }));
    }

    /// A snapshot was taken: the open view's picker rows say when. A failure says nothing (no commit yet, not a repository). A take asked for while it was out
    /// goes again.
    fn since_taken(&mut self, space: &str, kind: Kind, taken: Result<Brief, String>) {
        let again = self.review_mut().since.out.remove(&(space.to_owned(), kind)).unwrap_or(false);
        if let (Ok(brief), Some(all)) = (taken, self.change_all_mut(space)) {
            all.subject.worktree.since.set(brief);
        }
        if again {
            self.since_take(space, kind);
        }
    }

    /// Reads which snapshots exist for the space's range, off the UI thread: what its picker's rows say. After the range loads.
    fn since_briefs(&mut self, space: &str) {
        if self.around().scene {
            return;
        }
        let Some(change) = self.view(space).and_then(|v| v.all_ref().subject.change.clone()) else { return };
        let (home, space) = (rundr_settings::home_dir(), space.to_owned());
        self.spawn("rundr-since-briefs", Box::new(move |post| {
            let Ok(dir) = snapshot::dir_for(&home, &change.repo_key, &change.repo_root) else { return };
            let (stopped, look) = snapshot::briefs(&dir);
            post(Box::new(move |s: &mut Self, _tx: &mut Tx| {
                if let Some(all) = s.change_all_mut(&space) {
                    // What a take wrote meanwhile is newer than what was read.
                    all.subject.worktree.since.stopped = newer(all.subject.worktree.since.stopped.take(), stopped);
                    all.subject.worktree.since.look = newer(all.subject.worktree.since.look.take(), look);
                }
            }));
        }));
    }

    // ---- choosing ----------------------------------------------------------------------------------------------------------

    /// Shows what changed since the snapshot of `kind` as the space's source: read on a worker (at once for a scene's fixed data). Says why it cannot when
    /// there is no snapshot, or the change is not loaded.
    fn change_pick_since(&mut self, space: &str, kind: Kind, tx: &mut Tx) -> Result<(), String> {
        let v = self.view(space).ok_or("the change is not loaded")?;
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
        let load_id = self.next_load();
        if let Some(all) = self.change_all_mut(space) {
            all.subject.worktree.pending = Some(load_id);
        }
        let job = rundr_change::uncommitted::Job::since(space, load_id, range, fixed.map(|f| -> rundr_change::uncommitted::Fixed { Arc::new(move || f(kind)) }), Want { kind, id });
        if job.is_fixed() {
            let loaded = job.run();
            self.change_local_loaded(space, job.load_id, loaded, Source::Since(kind), tx);
        } else {
            self.spawn("rundr-change-since", Box::new(move |post| {
                let loaded = job.run();
                post(Box::new(move |s: &mut Self, tx: &mut Tx| s.change_local_loaded(&job.space, job.load_id, loaded, Source::Since(kind), tx)));
            }));
        }
        Ok(())
    }
}
impl<H: ReviewHost> SinceActs for H {}

/// The methods of the view the window keeps (they need the window); the model's are `rundr_change::Change`'s.
pub trait SinceExt {
    /// The title and the line under it of a "Since" source with nothing in it.
    fn since_empty(&self) -> Option<(String, String)>;

    /// "since 14:02, when the agent stopped" for a "Since" view that has its snapshot (a scene's too).
    fn since_text(&self) -> Option<String>;
}

/// The time of the snapshot a "Since" view is read against, `14:02`: what the source's name says after it (`Since your note \u{b7} 14:02`).
pub fn since_clock<V: ReviewViews>(v: &Change<V>) -> Option<String> {
    let Source::Since(kind) = v.subject.source else { return None };
    // A send's snapshot may be shared by sends with no edit between them: the time said is the send's own (the brief's), not the snapshot's.
    let brief = v.all_ref().subject.worktree.since.brief(kind).filter(|b| kind == Kind::Send && v.since_manifest().is_none_or(|m| m.id == b.id)).map(|b| b.taken_at);
    let at = brief.or_else(|| v.since_manifest().map(|m| m.taken_at)).or_else(|| v.all_ref().subject.worktree.since.brief(kind).map(|b| b.taken_at))?;
    Some(rundr_change::since::clock(at, v.views.seams_allowed()))
}

impl<V: ReviewViews> SinceExt for Change<V> {
    /// The title and the line under it of a "Since" source with nothing in it.
    fn since_empty(&self) -> Option<(String, String)> {
        let Source::Since(kind) = self.subject.source else { return None };
        let when = self.since_text().unwrap_or_else(|| words(kind).to_owned());
        let title = format!("Nothing {when}");
        let detail = match kind {
            Kind::Stopped => "No file changed since the agent stopped. Edits show here as they are made.",
            Kind::Look => "No file changed since you last looked. Edits show here as they are made.",
            Kind::Send => "No file changed since you sent your note. Edits show here as they are made.",
        };
        Some((capitalised(&title), detail.to_owned()))
    }

    /// "since 14:02, when the agent stopped" for a "Since" view that has its snapshot (a scene's too).
    fn since_text(&self) -> Option<String> {
        let Source::Since(kind) = self.subject.source else { return None };
        Some(rundr_change::since::when_text(kind, &since_clock(self)?))
    }
}
