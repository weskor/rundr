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
//! tree's fingerprint moved (`uncommitted::State::behind`), pinned to the snapshot it was opened with, so a newer stop does not move it under the reader.

use super::blobs::Blobs;
use super::commits::Source;
use super::layout::space;
use super::{ChangeView, Extra, Load, Loaded};
use crate::agents::Agent;
use crate::settings;
use crate::state::{Host, Rundr};
use rune::{El, Tx};
use rune_kit::Kit;
use rundr_explain::model::ResolvedChange;
use rundr_explain::snapshot::{self, Brief, Capped, Manifest};
use rundr_explain::worktree;
use rundr_explain::{kinds, store};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use rundr_explain::snapshot::Kind;

/// The id of the source's row in the picker, and the argument `change.commit` takes.
pub const STOPPED_ID: &str = "since-stopped";
pub const LOOK_ID: &str = "since-look";

/// The kind a picker row's id names.
pub fn kind_of_id(id: &str) -> Option<Kind> {
    match id {
        STOPPED_ID => Some(Kind::Stopped),
        LOOK_ID => Some(Kind::Look),
        _ => None,
    }
}

pub fn id_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Stopped => STOPPED_ID,
        Kind::Look => LOOK_ID,
    }
}

/// What the picker's row calls the source.
pub fn title(kind: Kind) -> &'static str {
    match kind {
        Kind::Stopped => "Since the agent last stopped",
        Kind::Look => "Since my last look",
    }
}

/// What the header's control says: it shares a narrow column with the tree's toggle and the totals, so it is the shorter of the two.
pub fn short_title(kind: Kind) -> &'static str {
    match kind {
        Kind::Stopped => "Since agent stopped",
        Kind::Look => "Since my last look",
    }
}

/// What a reference to the source says ("`[rundr] … on since the agent last stopped`" reads as a sentence).
pub fn words(kind: Kind) -> &'static str {
    match kind {
        Kind::Stopped => "since the agent last stopped",
        Kind::Look => "since my last look",
    }
}

/// `14:02` and what the snapshot was for: "since 14:02, when the agent stopped".
pub fn when_text(kind: Kind, taken_at: u64) -> String {
    let at = clock(taken_at);
    match kind {
        Kind::Stopped => format!("since {at}, when the agent stopped"),
        Kind::Look => format!("since {at}, when you last looked"),
    }
}

/// The time of a snapshot as the person reads it: local, and in UTC at a fixed hour in a scene (which reads the same on every machine and every day).
pub fn clock(at: u64) -> String {
    if crate::scenes::seams_allowed() { snapshot::clock_text(at, at, true) } else { snapshot::clock_text(at, rundr_core::model::now_ms(), false) }
}

/// What the picker says of a source with no snapshot.
pub const NOT_RECORDED: &str = "Not recorded yet";

/// What a cap left out of a snapshot, in words, for a caveat mark and the row's tooltip.
pub fn capped_text(c: Capped) -> Option<String> {
    if !c.any() {
        return None;
    }
    let mut parts = Vec::new();
    if c.files_over > 0 {
        parts.push(format!("{} changed {} past the {} the snapshot records, so {} shown against the last commit as a whole", c.files_over, if c.files_over == 1 { "file" } else { "files" }, snapshot::FILES_MAX, if c.files_over == 1 { "it is" } else { "they are" }));
    }
    if c.unkept > 0 {
        parts.push(format!("{} {} over {} KB (or past {} MB in all), kept without a copy of {}, so a change to {} shows as a row with no lines", c.unkept, if c.unkept == 1 { "file" } else { "files" }, snapshot::KEEP_FILE_MAX / 1024, snapshot::KEEP_TOTAL_MAX / (1024 * 1024), if c.unkept == 1 { "its text" } else { "their text" }, if c.unkept == 1 { "it" } else { "them" }));
    }
    Some(format!("The snapshot is capped: {}.", parts.join("; ")))
}

/// What the Changes view knows of the snapshots of a space: the newest of each kind (the picker's rows), and what a scene gives in place of the disk.
#[derive(Default)]
pub struct State {
    pub stopped: Option<Brief>,
    pub look: Option<Brief>,
    /// The scene's loader: the changes are not read from a snapshot on a disk.
    pub fixed: Option<Fixed>,
}

/// What a scene gives a view for a "Since" source in place of the disk.
pub type Fixed = Arc<dyn Fn(Kind) -> Result<Loaded, String> + Send + Sync>;

impl State {
    pub fn brief(&self, kind: Kind) -> Option<&Brief> {
        match kind {
            Kind::Stopped => self.stopped.as_ref(),
            Kind::Look => self.look.as_ref(),
        }
    }

    fn set(&mut self, brief: Brief) {
        match brief.kind {
            Kind::Stopped => self.stopped = Some(brief),
            Kind::Look => self.look = Some(brief),
        }
    }
}

/// Which snapshot a load reads against: the newest of a kind, or the one with this id (a reload of what is shown).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    pub kind: Kind,
    pub id: Option<String>,
}

fn missing(kind: Kind) -> String {
    format!("No snapshot is recorded for \u{201c}{}\u{201d} yet. It is taken {}.", title(kind), match kind {
        Kind::Stopped => "when an agent of this space stops working",
        Kind::Look => "when you close or leave the Changes tab",
    })
}

/// Reads what changed since the snapshot `want` names, against the working tree of `range`, and opens its session under `root` (runs git and reads files;
/// writes nothing in the repository).
pub fn load(range: &ResolvedChange, root: &Path, want: &Want) -> Result<Loaded, String> {
    let repo = Path::new(&range.repo_root);
    let dir = snapshot::dir_for(&settings::home_dir(), &range.repo_key, &range.repo_root).map_err(|e| e.message)?;
    let manifest = match &want.id {
        Some(id) => snapshot::find(&dir, id),
        None => snapshot::latest(&dir, want.kind),
    }
    .ok_or_else(|| missing(want.kind))?;
    let print = worktree::probe(repo).ok().map(|p| p.print);
    let read = snapshot::load(repo, &dir, &manifest).map_err(|e| e.message)?;
    let mut change = worktree::change_of(range, &read.head);
    change.base = manifest.id.clone();
    change.title = title(want.kind).to_owned();
    let (session, warning) = match store::open_session(root, &change, &read.index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let paths: Vec<&str> = read.index.files.iter().map(|f| f.path.as_str()).collect();
    let generated = kinds::generated_by_attrs(repo, &paths);
    let notices = read.notices.iter().map(|n| (n.path.clone(), n.why.clone())).collect();
    let blobs = Blobs::Since { repo: repo.to_owned(), dir, manifest: Arc::new(manifest) };
    Ok(Loaded { change, patch: read.patch, index: read.index, blobs, session, warning, extra: Extra { notices, generated, print } })
}

impl ChangeView {
    /// Whether the view shows what changed since a snapshot.
    pub fn is_since(&self) -> bool {
        matches!(self.source, Source::Since(_))
    }

    /// Whether the view shows the working tree against something (HEAD, or a snapshot): what is read here is not a commit's, and the disk is watched for it.
    pub fn is_local_tree(&self) -> bool {
        self.is_worktree() || self.is_since()
    }

    /// The snapshot the view is read against.
    pub fn since_manifest(&self) -> Option<&Manifest> {
        match self.blobs.as_ref()? {
            Blobs::Since { manifest, .. } => Some(manifest),
            _ => None,
        }
    }

    /// What a "Since" view was read against, for a reload: the kind and the snapshot's id.
    pub fn since_want(&self) -> Option<Want> {
        let Source::Since(kind) = self.source else { return None };
        Some(Want { kind, id: self.since_manifest().map(|m| m.id.clone()) })
    }

    /// "since 14:02, when the agent stopped" for a "Since" view that has its snapshot (a scene's too).
    pub fn since_text(&self) -> Option<String> {
        let Source::Since(kind) = self.source else { return None };
        let at = self.since_manifest().map(|m| m.taken_at).or_else(|| self.all_ref().worktree.since.brief(kind).map(|b| b.taken_at))?;
        Some(when_text(kind, at))
    }

    /// What a cap left out of the snapshot shown, in words.
    pub fn since_capped(&self) -> Option<String> {
        let Source::Since(kind) = self.source else { return None };
        // The manifest the view was read against, or (a scene's) what the picker's row knows of the snapshot.
        let capped = self.since_manifest().map(|m| m.capped).or_else(|| self.all_ref().worktree.since.brief(kind).map(|b| b.capped))?;
        capped_text(capped)
    }

    /// The title and the line under it of a "Since" source with nothing in it.
    pub fn since_empty(&self) -> Option<(String, String)> {
        let Source::Since(kind) = self.source else { return None };
        let when = self.since_text().unwrap_or_else(|| words(kind).to_owned());
        let title = format!("Nothing {when}");
        let detail = match kind {
            Kind::Stopped => "No file changed since the agent stopped. Edits show here as they are made.",
            Kind::Look => "No file changed since you last looked. Edits show here as they are made.",
        };
        Some((capitalised(&title), detail.to_owned()))
    }
}

fn capitalised(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The Review header's quiet line for a "Since" view: the snapshot's time, and the caveat mark where a cap left something out.
pub(super) fn figure(v: &ChangeView, k: &Kit) -> Option<El> {
    let words = v.since_text()?;
    let mut line = rune::row().key("change-since").gap(space::XS).center_y().child(rune::text(words).font(super::layout::ty::figure(k)).color(k.c.text_muted).single_line().key("change-since-text"));
    if let Some(what) = v.since_capped() {
        line = line.child(super::caveat::mark(k, KEY_CAPPED, what));
    }
    Some(line)
}

/// The key of the caveat mark of a capped snapshot.
pub const KEY_CAPPED: &str = "caveat-snapshot";

// ---- taking -----------------------------------------------------------------------------------------------------------------

/// What takes snapshots in flight, by space and kind: a take that is asked for while one is out is one more, after it (the second's tree is the newer).
#[derive(Default)]
pub struct Hub {
    out: HashMap<(String, Kind), bool>,
}

impl Hub {
    /// No take is out.
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.out.is_empty()
    }
}

/// Takes a snapshot of the working tree `folder` is in under `home`, and says what it is. Runs git and reads files; writes under `home` only.
pub fn take(folder: &Path, home: &Path, kind: Kind, now_ms: u64) -> Result<Brief, String> {
    let (root, key) = rundr_explain::change::work_tree_of(folder).ok_or("not in a git repository")?;
    let dir = snapshot::dir_for(home, &key, &root.to_string_lossy()).map_err(|e| e.message)?;
    snapshot::take(&root, &dir, kind, now_ms).map(|m| m.brief()).map_err(|e| e.message)
}

impl Rundr {
    /// What `sync` does with the agents it just looked at: a snapshot for the space of each that stopped working.
    pub fn since_observe(&mut self, rows: &[Agent]) {
        for space in self.tracker.stops(rows) {
            self.since_take(&space, Kind::Stopped);
        }
    }

    /// The person closed or left the Changes tab of `space`: the tree as it is then is what "my last look" is read against.
    pub fn since_looked(&mut self, space: &str) {
        if self.changes.get(space).is_some_and(|v| v.all_ref().ready_to_read() || matches!(v.all_ref().load, Load::Empty)) {
            self.since_take(space, Kind::Look);
        }
    }

    /// Takes a snapshot of `space`'s working tree off the UI thread, unless the settings say not, the space is on another machine or a scene is shown.
    pub fn since_take(&mut self, space: &str, kind: Kind) {
        if crate::scenes::requested() || !self.settings.change_snapshots || self.change_is_remote(space) || self.model.space(space).is_none() {
            return;
        }
        let key = (space.to_owned(), kind);
        if let Some(again) = self.since.out.get_mut(&key) {
            *again = true;
            return;
        }
        self.since.out.insert(key, false);
        let (folder, home, space) = (PathBuf::from(self.folder_for(space)), settings::home_dir(), space.to_owned());
        self.host.spawn("rundr-since-take", move |host: Host| {
            let taken = take(&folder, &home, kind, rundr_core::model::now_ms());
            host.post(move |s: &mut Rundr, _tx: &mut Tx| s.since_taken(&space, kind, taken));
        });
    }

    /// A snapshot was taken: the open view's picker rows say when. A failure says nothing (no commit yet, not a repository). A take asked for while it was out
    /// goes again.
    pub fn since_taken(&mut self, space: &str, kind: Kind, taken: Result<Brief, String>) {
        let again = self.since.out.remove(&(space.to_owned(), kind)).unwrap_or(false);
        if let (Ok(brief), Some(all)) = (taken, self.change_all_mut(space)) {
            all.worktree.since.set(brief);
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
        let Some(change) = self.changes.get(space).and_then(|v| v.all_ref().change.clone()) else { return };
        let (home, space) = (settings::home_dir(), space.to_owned());
        self.host.spawn("rundr-since-briefs", move |host: Host| {
            let Ok(dir) = snapshot::dir_for(&home, &change.repo_key, &change.repo_root) else { return };
            let (stopped, look) = snapshot::briefs(&dir);
            host.post(move |s: &mut Rundr, _tx: &mut Tx| {
                if let Some(all) = s.change_all_mut(&space) {
                    // What a take wrote meanwhile is newer than what was read.
                    all.worktree.since.stopped = newer(all.worktree.since.stopped.take(), stopped);
                    all.worktree.since.look = newer(all.worktree.since.look.take(), look);
                }
            });
        });
    }

    // ---- choosing ----------------------------------------------------------------------------------------------------------

    /// Shows what changed since the snapshot of `kind` as the space's source: read on a worker (at once for a scene's fixed data). Says why it cannot when
    /// there is no snapshot, or the change is not loaded.
    pub(super) fn change_pick_since(&mut self, space: &str, kind: Kind, tx: &mut Tx) -> Result<(), String> {
        let v = self.changes.get(space).ok_or("the change is not loaded")?;
        if v.source == Source::Since(kind) {
            return Ok(());
        }
        let all = v.all_ref();
        let Some(range) = all.change.clone().filter(|_| matches!(all.load, Load::Ready | Load::Empty)) else { return Err("the change is not loaded".into()) };
        let fixed = all.worktree.since.fixed.clone();
        let id = match (&fixed, all.worktree.since.brief(kind)) {
            (None, None) => return Err(missing(kind)),
            (_, brief) => brief.map(|b| b.id.clone()),
        };
        self.change_loads += 1;
        let load_id = self.change_loads;
        if let Some(all) = self.change_all_mut(space) {
            all.worktree.pending = Some(load_id);
        }
        let job = super::uncommitted::Job::since(space, load_id, range, fixed.map(|f| -> super::uncommitted::Fixed { Arc::new(move || f(kind)) }), Want { kind, id });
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

/// The newer of two briefs of one kind.
fn newer(a: Option<Brief>, b: Option<Brief>) -> Option<Brief> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if a.taken_at >= b.taken_at { a } else { b }),
        (a, b) => a.or(b),
    }
}
