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
//!   up in (the credit between a commit and All changes goes by `git blame` of the range's lines, and a working tree has no origin to blame): the sub-bar says so with the shared caveat mark ([`super::caveat::uncommitted`]).
//! - Walkthrough mode shows a card, "Walkthroughs cover committed changes" (nothing is generated for uncommitted changes); the Overview is the range's page with
//!   a line, "N uncommitted files".

use super::blobs::Blobs;
use super::commits::Source;
use super::rows::Row;
use super::layout::{control, space};
use super::view::leaves_keys;
use super::{ChangeView, Extra, Left, Load, Loaded};
use crate::state::{Host, Rundr};
use crate::views;
use rune::{Cursor, El, Tx, row, text};
use rune_kit::Kit;
use rundr_explain::model::ResolvedChange;
use rundr_explain::worktree::{self, Probe};
use rundr_explain::{kinds, store};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What the picker's row and the header's control call the source.
pub const TITLE: &str = "Uncommitted changes";
/// What the picker says while the tree has nothing to show (and the view, when it is empty).
pub const CLEAN: &str = "Working tree clean";
/// How often the tree is looked at while this source is in front, and after a minute with nothing changed; in All changes, for the link's figure.
pub const FAST: f64 = 2.0;
pub const SLOW: f64 = 10.0;
pub const QUIET_AFTER: f64 = 60.0;

/// How long to wait between two looks at the tree: [`FAST`] while the uncommitted changes are `shown` (in front) and something changed in the last
/// [`QUIET_AFTER`] seconds (`since_change`), else [`SLOW`] (All changes only wants the link's figure).
pub fn interval(shown: bool, since_change: f64) -> f64 {
    if shown && since_change < QUIET_AFTER { FAST } else { SLOW }
}

/// `1 file`, `3 files`.
pub fn files_count(n: u32) -> String {
    if n == 1 { "1 file".to_owned() } else { format!("{n} files") }
}

/// `1 uncommitted file`, `3 uncommitted files`: what the link in All changes and the Overview's line say.
pub fn files_text(n: u32) -> String {
    if n == 1 { "1 uncommitted file".to_owned() } else { format!("{n} uncommitted files") }
}

/// What a scene gives a view for the uncommitted changes in place of reading the disk.
pub type Fixed = Arc<dyn Fn() -> Result<Loaded, String> + Send + Sync>;

/// What the range's view knows of the working tree (it is on the range's view whichever source is shown).
#[derive(Default)]
pub struct State {
    /// The last look at the tree: its fingerprint and how big the change is. `None` until the first.
    pub probe: Option<Probe>,
    /// Why the last look failed, if it did.
    pub failed: Option<String>,
    /// A look is out.
    pub probing: bool,
    /// The scene's loader: the changes are not read from a disk.
    pub fixed: Option<Fixed>,
    /// The load a pick is waiting for.
    pub pending: Option<u64>,
    /// When the last look came back, on the window's clock.
    pub checked_at: Option<f64>,
    /// When the tree last looked different from the look before it (or the shown changes were read): what the quiet minute is counted from.
    pub changed_at: f64,
    /// The fingerprint the shown uncommitted changes were read at.
    pub shown: Option<u64>,
    /// The disk is no longer what is shown: a reload is wanted, and waits while a composer, a selection or a panel is open.
    pub behind: bool,
    /// A reload is out.
    pub reloading: bool,
    /// The snapshots "Since the agent last stopped" and "Since my last look" are read against (see `since`).
    pub since: super::since::State,
}

impl State {
    /// The last look, when it found changes.
    pub fn dirty(&self) -> Option<Probe> {
        self.probe.filter(|p| p.files > 0)
    }

    /// A tree the last look found clean.
    pub fn clean(&self) -> bool {
        self.probe.is_some_and(|p| p.files == 0)
    }
}

/// Reads the uncommitted changes of `range`'s worktree and opens their session under `root` (runs git and reads files; changes nothing in the repository).
/// The fingerprint is taken first, so a change made while the files are read is another look.
pub fn load(range: &ResolvedChange, root: &Path) -> Result<Loaded, String> {
    let repo = Path::new(&range.repo_root);
    let head = worktree::head_of(repo).map_err(|e| e.message)?;
    let print = worktree::probe(repo).ok().map(|p| p.print);
    let change = worktree::change_of(range, &head);
    let read = worktree::load(repo, &head).map_err(|e| e.message)?;
    let blobs = Blobs::Worktree { repo: repo.to_owned(), head };
    let (session, warning) = match store::open_session(root, &change, &read.index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let paths: Vec<&str> = read.index.files.iter().map(|f| f.path.as_str()).collect();
    let generated = kinds::generated_by_attrs(repo, &paths);
    let notices = read.notices.iter().map(|n| (n.path.clone(), n.why.clone())).collect();
    Ok(Loaded { change, patch: read.patch, index: read.index, blobs, session, warning, extra: Extra { notices, generated, print } })
}

/// A pick or a reload to run off the UI thread: the space and the load it answers, the range it is for and where the sessions are. `since`: what it reads is
/// what changed since a snapshot (see `since`), not the uncommitted changes.
pub struct Job {
    pub space: String,
    pub load_id: u64,
    pub range: ResolvedChange,
    pub root: PathBuf,
    fixed: Option<Fixed>,
    since: Option<super::since::Want>,
}

impl Job {
    /// The job of a "Since" source (`fixed`: a scene's loader).
    pub fn since(space: &str, load_id: u64, range: ResolvedChange, fixed: Option<Fixed>, want: super::since::Want) -> Job {
        Job { space: space.to_owned(), load_id, range, root: crate::settings::home_dir().join("explain"), fixed, since: Some(want) }
    }

    /// Whether the answer comes from a scene's fixed data (at once, on the UI thread).
    pub fn is_fixed(&self) -> bool {
        self.fixed.is_some()
    }

    /// The changes read as a first load reads them (or the scene's).
    pub fn run(&self) -> Result<Loaded, String> {
        match (&self.fixed, &self.since) {
            (Some(make), _) => make(),
            (None, Some(want)) => super::since::load(&self.range, &self.root, want),
            (None, None) => load(&self.range, &self.root),
        }
    }
}

impl Rundr {
    /// The state side of a pick: says what to read. `None` when the uncommitted changes are shown already; an error when there is nothing to show them
    /// against (the range is not loaded) or the last look found the tree clean.
    pub fn begin_worktree_pick(&mut self, space: &str) -> Result<Option<Job>, String> {
        let v = self.changes.get(space).ok_or("the change is not loaded")?;
        if v.is_worktree() {
            return Ok(None);
        }
        let all = v.all_ref();
        let Some(range) = all.change.clone().filter(|_| matches!(all.load, Load::Ready | Load::Empty)) else { return Err("the change is not loaded".into()) };
        if all.worktree.clean() {
            return Err(format!("{CLEAN}: nothing on disk differs from the last commit"));
        }
        let fixed = all.worktree.fixed.clone();
        self.change_loads += 1;
        let load_id = self.change_loads;
        if let Some(all) = self.change_all_mut(space) {
            all.worktree.pending = Some(load_id);
        }
        Ok(Some(Job { space: space.to_owned(), load_id, range, root: crate::settings::home_dir().join("explain"), fixed, since: None }))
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
        self.change_mode(super::Mode::Review, tx);
        if let Err(message) = self.change_pick_source(space, super::commits::Pick::Worktree, tx) {
            self.change_mode(super::Mode::Overview, tx);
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
        if cur.all_ref().worktree.pending != Some(load_id) {
            self.changes.insert(space.to_owned(), cur);
            return;
        }
        cur.all_mut().worktree.pending = None;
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
                let _ = (cur.cover.flush(), cur.notes.flush());
                *all
            }
            None => cur,
        };
        let _ = (all.cover.flush(), all.notes.flush());
        let mut view = self.change_fresh_view(load_id);
        view.fill(loaded, None);
        view.source = source;
        view.mode = all.mode;
        view.tree.card_w = all.tree.card_w;
        view.scroll_box.set(all.scroll_box.get());
        all.worktree.shown = print;
        all.worktree.behind = false;
        all.worktree.reloading = false;
        all.worktree.changed_at = tx.clock();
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
        let all = self.change_all_mut(space).filter(|v| matches!(v.load, Load::Ready | Load::Empty) && !v.worktree.probing && v.worktree.fixed.is_none())?;
        let repo = PathBuf::from(&all.change.as_ref()?.repo_root);
        all.worktree.probing = true;
        Some((repo, all.load_id))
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
        all.worktree.probing = false;
        all.worktree.checked_at = Some(now);
        let probe = match result {
            Ok(probe) => probe,
            Err(message) => {
                all.worktree.failed = Some(message);
                return;
            }
        };
        all.worktree.failed = None;
        if all.worktree.probe.map(|p| p.print) != Some(probe.print) {
            all.worktree.changed_at = now;
        }
        all.worktree.probe = Some(probe);
        if let Some(all) = self.changes.get_mut(space).filter(|v| v.is_local_tree()).and_then(|v| v.parked.as_deref_mut()) {
            match all.worktree.shown {
                None => all.worktree.shown = Some(probe.print),
                Some(shown) if shown != probe.print => all.worktree.behind = true,
                Some(_) => {}
            }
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
        let interval = interval(v.is_local_tree(), now - all.worktree.changed_at);
        match all.worktree.checked_at {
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
        let load_id = v.load_id;
        let since = v.since_want();
        let (cover, notes) = (v.cover.clone(), v.notes.clone());
        let all = v.parked.as_deref_mut()?;
        if !all.worktree.behind || all.worktree.reloading || (blocked && !force) {
            return None;
        }
        let range = all.change.clone()?;
        all.worktree.reloading = true;
        let fixed = match &since {
            Some(want) => all.worktree.since.fixed.clone().map(|make| -> Fixed {
                let kind = want.kind;
                Arc::new(move || make(kind))
            }),
            None => all.worktree.fixed.clone(),
        };
        let _ = (cover.flush(), notes.flush());
        Some(Job { space: space.to_owned(), load_id, range, root: crate::settings::home_dir().join("explain"), fixed, since })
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
            all.worktree.behind = true;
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
        let draft = self.change_note_edit.text.clone();
        let Some(v) = self.changes.get_mut(space).filter(|v| v.is_local_tree() && v.load_id == load_id) else { return };
        if let Some(all) = v.parked.as_deref_mut() {
            all.worktree.reloading = false;
        }
        match loaded {
            Ok(loaded) => {
                let (warning, print) = (loaded.warning.clone(), loaded.extra.print);
                let (cover, notes) = (v.cover.clone(), v.notes.clone());
                let had_composer = v.compose.is_some();
                v.reload_worktree(loaded, Left { cover: &cover, notes: &notes, draft: &draft, now });
                let kept_composer = v.compose.is_some();
                let failed: Vec<(&str, String)> = [("coverage", v.cover.flush().err()), ("notes", v.notes.flush().err())].into_iter().filter_map(|(what, e)| e.map(|e| (what, e.to_string()))).collect();
                if let Some(all) = v.parked.as_deref_mut() {
                    // What the new look will be compared with: what was read, or, with none, what the last look saw.
                    all.worktree.shown = print.or(all.worktree.probe.map(|p| p.print));
                    all.worktree.behind = false;
                    all.worktree.changed_at = now;
                }
                v.show_cursor(tx);
                if had_composer && !kept_composer {
                    self.change_note_edit = rune::TextEdit::new("");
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
                    all.worktree.shown = all.worktree.probe.map(|p| p.print);
                    all.worktree.behind = false;
                }
                self.toast("Could not read the uncommitted changes", message, true, None);
            }
        }
    }
}

/// Where the cursor was in a view of changes: the file and the number of the line (the new side's, the old side's for a removed one), when it was on a
/// line or a hunk. What a reload puts it back by, since the hunks and lines of the new diff are not the old ones'.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub path: String,
    pub line: Option<u32>,
    /// The line was on the new side (not a removed one): of two lines with one number, the one of the same side is the nearer.
    pub new_side: bool,
}

impl ChangeView {
    /// A composer, a selection or a panel is open: a reload would take it away, so it waits.
    pub fn blocks_reload(&self) -> bool {
        self.compose.is_some() || self.selection.is_some() || !matches!(self.panel, super::Panel::None)
    }

    /// Where the cursor is, by its file and line number.
    pub fn place(&self) -> Option<Place> {
        let row = self.row(self.cursor)?;
        let file = self.diff.files().get(row.file())?;
        let (line, new_side) = match row {
            Row::Line { h, i, .. } => {
                let l = file.hunks.get(h as usize).and_then(|hunk| hunk.lines.get(i as usize));
                (l.map(super::rows::line_number), l.is_none_or(|l| l.new.is_some()))
            }
            Row::Hunk { h, .. } | Row::Ws { h, .. } | Row::Saved { h, .. } | Row::Thread { h, .. } | Row::Compose { h, .. } => (file.hunks.get(h as usize).map(|hunk| super::rows::hunk_line(file, hunk)), true),
            _ => (None, true),
        };
        Some(Place { path: file.path().to_owned(), line, new_side })
    }

    /// The row nearest to `place` in the rows as they are now: in its file, the line whose number is closest (the first of equals), else the file's header;
    /// `None` when the file is not in the rows.
    pub fn nearest(&self, place: &Place) -> Option<usize> {
        let f = self.diff.file_index(&place.path)?;
        let header = super::rows::file_row(&self.rows, f);
        let Some(want) = place.line else { return header };
        let files = self.diff.files();
        let near = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(at, row)| match *row {
                Row::Line { f: rf, h, i } if rf as usize == f => files[f].hunks.get(h as usize).and_then(|hunk| hunk.lines.get(i as usize)).map(|l| ((super::rows::line_number(l).abs_diff(want), l.new.is_some() != place.new_side), at)),
                _ => None,
            })
            .min_by_key(|(distance, _)| *distance);
        near.map(|(_, at)| at).or(header)
    }

    /// [`ChangeView::fill_carrying`] for the uncommitted changes read again: the reader's place is kept, not the anchor's (a hunk and line index of the old
    /// diff mean nothing in the new one): the cursor goes to the same file and the nearest line, every file that was folded is folded and every one that was
    /// open is open (a file that is new has the usual start), and reading goes on without a key being pressed again. True when a draft was saved as a note.
    pub fn reload_worktree(&mut self, loaded: Loaded, left: Left<'_>) -> bool {
        let place = self.place();
        let folds: HashMap<String, bool> = self.diff.files().iter().enumerate().map(|(f, file)| (file.path().to_owned(), self.diff.collapsed(f))).collect();
        let (started, moved, mode, visit) = (self.started, self.moved, self.mode, self.visit_path());
        let saved = self.fill_carrying(loaded, None, Some(left));
        for (f, file) in self.diff.files().to_vec().iter().enumerate() {
            if let Some(folded) = folds.get(file.path()) {
                self.diff.set_collapsed(f, *folded);
            }
        }
        self.started = started;
        self.moved = moved;
        self.mode = mode;
        self.rebuild_rows();
        // A hidden test file the reader was in stays in view while the cursor is in it.
        if let Some(path) = visit
            && let Some(f) = self.diff.file_index(&path)
        {
            self.show_hidden(f);
        }
        self.cursor = place.and_then(|p| self.nearest(&p)).unwrap_or(0);
        self.prune_visit();
        saved
    }
}

// ---- drawing --------------------------------------------------------------------------------------------------------------------

/// The quiet link in All changes' sub-bar while the tree is dirty: "N uncommitted files". A press shows them (`change.commit` with `worktree`).
pub(super) fn link(v: &ChangeView, k: &Kit) -> Option<El> {
    let c = &k.c;
    let dirty = v.all_ref().worktree.dirty()?;
    let words = files_text(dirty.files);
    let link = row()
        .key("change-uncommitted-link")
        .h(control::SMALL)
        .px(space::XS)
        .center()
        .radius(k.radius.sm)
        .hover(c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{words}: show them"))
        .child(text(words).font(k.ty.text_xsmall).color(c.text_muted).single_line().a11y_hidden())
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.commit", json!({ "to": "worktree" }), tx));
    Some(leaves_keys(views::tip(link, &format!("Show what is on disk and not committed yet: {} added, {} removed", dirty.additions, dirty.deletions))))
}

/// The sub-bar's "Changed on disk" notice while the disk has moved on and the reload waits for the composer, the selection or the panel (see
/// [`super::notices`]): the sentence of its popover, whose "Refresh" reads the files again now (`change.reload`).
pub(super) fn notice(v: &ChangeView) -> Option<&'static str> {
    (v.is_local_tree() && v.all_ref().worktree.behind).then_some("The files changed on disk while a note or a selection was open, so this view still shows the earlier ones. Refresh reads them again.")
}
