//! Reviewing one commit at a time. The Change view shows one source: "All changes" (the range `merge-base..HEAD`, as ever) or one commit of
//! it, against its first parent. A commit's view is a [`ChangeView`] like the range's, with its own session (`<parent12>..<sha12>`, made
//! through `rundr_explain::store`), so everything Review has works in it. While one is shown it is the space's view (`Rundr.changes`), and the
//! range's view is parked inside it ([`ChangeView::parked`]); the keys, the rows, the dwell, the notes and the search therefore act on what is
//! on screen without knowing about sources, and only what is the range's (its load, its refresh, its walkthrough, the sidebar's chip) goes to
//! [`ChangeView::all_ref`] and [`ChangeView::all_mut`].
//!
//! **Reading adds up.** An added line of the range was written by one commit of it (`git blame`, [`rundr_explain::blame`]); the same line is in
//! that commit's diff. A line read in one view counts as read in the other, and only that (`rundr_explain::credit`): a line a later commit
//! rewrote has the later commit as its origin, and removed lines are never credited. Credits are not stored. They are made again from the
//! origins whenever either side was read ([`ChangeView::refresh_credits`], run by the poll), so a rebase, which changes the origins, cannot leave
//! a stale one; a commit session whose commit has left the range is kept on disk and credits nothing.
//!
//! **What is loaded when.** The commit list and the origin table are read off the UI thread after the range loads ([`Rundr::change_load_commits`]);
//! the sessions of commits that have something saved come with the table (they have to, to credit the range), and any other commit's session is
//! loaded when it is first opened. The picker therefore ticks a commit it knows to be read: one whose session is loaded.
//!
//! Notes written in a commit's view stay in its session and are shown in All changes too, on the line they map to or, where they map to none,
//! listed under "From commit": see `rundr_explain::credit::map_notes`.

use super::blobs::Blobs;
use super::cover::Cover;
use super::notes::Notes;
use super::{ChangeView, Loaded, Mode};
use crate::state::{Host, Rundr};
use rune::Tx;
use rundr_explain::blame::OriginTable;
use rundr_explain::commits::{self as lib, CommitInfo};
use rundr_explain::coverage::{self, Excluded, Tally};
use rundr_explain::credit::{self, CommitNote, Links};
use rundr_explain::model::{CoverageFile, DiffIndex, Marker, NotesFile, ResolvedChange, Sha};
use rundr_explain::{paths, store};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// What a view shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// The whole range.
    #[default]
    All,
    /// One commit of it, against its first parent.
    Commit(CommitInfo),
    /// What is on disk against HEAD, before it is committed (see `uncommitted`).
    Worktree,
    /// What changed in the working tree since a snapshot of it: since the agent last stopped, or since the person last looked (see `since`).
    Since(super::since::Kind),
}

/// Which source a request names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    All,
    /// By full commit id.
    Commit(Sha),
    /// The uncommitted changes of the worktree.
    Worktree,
    /// What changed since a snapshot of the working tree (see `since`).
    Since(super::since::Kind),
}

/// Where the list of commits stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Listing {
    #[default]
    NotAsked,
    Loading,
    Ready,
    Failed(String),
}

/// What reads a commit's own view from fixed data.
pub type FixedLoader = Rc<dyn Fn(&CommitInfo) -> Result<Loaded, String>>;

#[derive(Clone)]
pub enum Loader {
    /// From the repository, on a worker, and its session under `root`.
    Git { repo: PathBuf, root: PathBuf },
    /// From fixed data, at once: a scene's.
    Fixed(FixedLoader),
}

impl std::fmt::Debug for Loader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Loader::Git { repo, .. } => write!(f, "Git({})", repo.display()),
            Loader::Fixed(_) => f.write_str("Fixed"),
        }
    }
}

/// A commit's session as this process holds it: its diff and the handles to what was read and noted in it.
#[derive(Clone)]
pub struct Session {
    pub index: DiffIndex,
    pub cover: Cover,
    pub notes: Notes,
}

/// What the range's view knows of its commits.
#[derive(Default)]
pub struct Commits {
    pub state: Listing,
    /// Newest first, at most [`rundr_explain::commits::PICKER_MAX`].
    pub list: Vec<CommitInfo>,
    /// The commits of the range (the list is the newest of them).
    pub total: usize,
    pub loader: Option<Loader>,
    /// The commits whose sessions are loaded: those that had something saved, and those opened.
    pub sessions: BTreeMap<Sha, Session>,
    table: OriginTable,
    links: Links,
    /// The origin table has arrived: credits can be made.
    pub linked: bool,
    /// The sum of what was read and noted in every session when the credits were last made.
    stamp: Option<u64>,
    /// A commit being read: its id and the load it answers.
    pub pending: Option<(Sha, u64)>,
}

impl Commits {
    /// The commits of a fixture: listed, their lines' origins known and the loader the fixture's.
    pub fn fixed(list: Vec<CommitInfo>, total: usize, loader: Loader, table: OriginTable) -> Commits {
        Commits { state: Listing::Ready, list, total, loader: Some(loader), table, linked: true, ..Commits::default() }
    }

    /// The origins of the range's lines.
    #[cfg(test)]
    pub fn table(&self) -> &OriginTable {
        &self.table
    }

    /// The position of `sha` in the list (0 is the newest).
    pub fn index_of(&self, sha: &str) -> Option<usize> {
        self.list.iter().position(|c| c.sha == sha)
    }

    /// The commit's place among the range's commits counted from the oldest, as "3 of 7" says it.
    pub fn number(&self, sha: &str) -> Option<(usize, usize)> {
        let at = self.index_of(sha)?;
        Some((self.total.max(self.list.len()) - at, self.total.max(self.list.len())))
    }

    /// What was read of a commit whose session is loaded: its changed lines seen and in all, and its files viewed and in all.
    pub fn figure(&self, sha: &str) -> Option<Tally> {
        let s = self.sessions.get(sha)?;
        let t = s.cover.summary().total;
        (t.lines_total > 0).then_some(t)
    }

    /// Every file of the commit that counts is viewed in its own view (and there is one). Unknown for a commit whose session is not loaded.
    pub fn done(&self, sha: &str) -> bool {
        self.figure(sha).is_some_and(|t| t.files_total > 0 && t.files_viewed == t.files_total)
    }

    /// What the picker and the overview mark a commit with, from what was ticked anywhere: [`tick_of`]. `range` is All changes' diff and `cov` and
    /// `excluded` what it shows as read: a file of it that is viewed there counts for the commit that wrote the lines in it.
    pub fn ticks(&self, range: &DiffIndex, cov: &CoverageFile, excluded: &Excluded) -> BTreeMap<Sha, Tick> {
        let tallies = origin_tallies(range, &self.table, cov, excluded);
        self.list
            .iter()
            .map(|c| {
                let in_range = tallies.get(&c.sha).is_some_and(|&(viewed, total)| total > 0 && viewed == total);
                let own = self.sessions.get(&c.sha).filter(|_| c.deletions > 0).is_some_and(|s| {
                    let t = coverage::summarize(&s.index, &s.cover.own(), &Excluded::new()).total;
                    t.files_total > 0 && t.files_viewed == t.files_total
                });
                (c.sha.clone(), tick_of(in_range || self.done(&c.sha), own, c.deletions))
            })
            .collect()
    }

    /// The source `]g` (`forward`) or `[g` goes to from `from`, round a ring: All changes, the commits from the oldest to the newest, the uncommitted
    /// changes (while the working tree is `dirty`, or while they are shown), and back to All changes; `[g` goes the other way. Where there is
    /// nothing but All changes it stays on it.
    pub fn neighbour(&self, from: &Source, forward: bool, dirty: bool) -> Pick {
        let n = self.list.len();
        let slots = n + 1 + usize::from(dirty || *from == Source::Worktree);
        if slots == 1 {
            return Pick::All;
        }
        // The list is newest first; slot k (1 to n) is the k-th commit in the order they were written, so `list[n - k]`.
        let at = match from {
            Source::All | Source::Since(_) => 0,
            Source::Commit(c) => self.index_of(&c.sha).map_or(0, |i| n - i),
            Source::Worktree => n + 1,
        };
        match if forward { (at + 1) % slots } else { (at + slots - 1) % slots } {
            0 => Pick::All,
            k if k <= n => Pick::Commit(self.list[n - k].sha.clone()),
            _ => Pick::Worktree,
        }
    }

    fn stamp_of(&self, range: &Cover, range_notes: &Notes) -> u64 {
        let own = range.generation().wrapping_add(range_notes.generation());
        self.sessions.values().fold(own.wrapping_add(self.sessions.len() as u64), |sum, s| sum.wrapping_add(s.cover.generation()).wrapping_add(s.notes.generation()))
    }
}

impl ChangeView {
    /// Whether the view shows one commit.
    pub fn is_commit(&self) -> bool {
        matches!(self.source, Source::Commit(_))
    }

    /// Whether the view shows the uncommitted changes of the worktree (see `uncommitted`).
    pub fn is_worktree(&self) -> bool {
        self.source == Source::Worktree
    }

    /// Whether the view shows the range, All changes: what only the range has (its walkthrough, its closing summary, its refresh) is for it alone.
    pub fn on_range(&self) -> bool {
        self.source == Source::All
    }

    /// The commit shown, if one is.
    pub fn commit(&self) -> Option<&CommitInfo> {
        match &self.source {
            Source::Commit(c) => Some(c),
            Source::All | Source::Worktree | Source::Since(_) => None,
        }
    }

    /// The view of the range: this one, or the one parked under a commit's.
    pub fn all_ref(&self) -> &ChangeView {
        self.parked.as_deref().unwrap_or(self)
    }

    pub fn all_mut(&mut self) -> &mut ChangeView {
        if self.parked.is_some() {
            return self.parked.as_deref_mut().unwrap_or_else(|| unreachable!("parked was just seen"));
        }
        self
    }

    /// Whether the header has the source picker: the range is loaded, with commits to read or with none (a branch with nothing committed yet still has the
    /// uncommitted changes to choose).
    pub fn has_picker(&self) -> bool {
        let all = self.all_ref();
        all.change.is_some() && matches!(all.load, super::Load::Ready | super::Load::Empty)
    }

    /// The commit's session, as the range's view holds it.
    pub fn commit_session(&self) -> Option<(Sha, Session)> {
        let (c, index) = (self.commit()?, self.index.clone()?);
        Some((c.sha.clone(), Session { index, cover: self.cover.clone(), notes: self.notes.clone() }))
    }

    /// The header's words for the source: "All changes" (the count is the sub-bar's), or "3 of 7 · the subject".
    pub fn source_text(&self) -> String {
        let all = self.all_ref();
        match &self.source {
            Source::Since(kind) => super::since::short_title(*kind).to_owned(),
            Source::All => super::commitpick::ALL.to_owned(),
            Source::Worktree => match self.index.as_ref().map(|i| i.files.len()) {
                Some(0) => format!("{} \u{b7} {}", super::uncommitted::TITLE, super::uncommitted::CLEAN.to_lowercase()),
                Some(n) => format!("{} \u{b7} {}", super::uncommitted::TITLE, super::uncommitted::files_count(n as u32)),
                None => super::uncommitted::TITLE.to_owned(),
            },
            Source::Commit(c) => match all.commits.number(&c.sha) {
                Some((n, of)) => format!("{n} of {of} \u{b7} {}", c.subject),
                None => c.subject.clone(),
            },
        }
    }

    /// Makes the links between the range's added lines and the diffs of the commits whose sessions are loaded, and the credits from them.
    pub fn relink(&mut self) {
        let Some(range) = self.index.as_ref() else { return };
        let sessions: Vec<(Sha, &DiffIndex)> = self.commits.sessions.iter().map(|(sha, s)| (sha.clone(), &s.index)).collect();
        self.commits.links = credit::link(range, &self.commits.table, &sessions);
        self.commits.stamp = None;
        self.refresh_credits();
    }

    /// Makes the credits and the notes the commits give the range again when something was read or noted anywhere since they were made (a
    /// count of what was, summed). True when what is shown changed.
    pub fn refresh_credits(&mut self) -> bool {
        if !self.commits.linked || self.index.is_none() {
            return false;
        }
        let stamp = self.commits.stamp_of(&self.cover, &self.notes);
        if self.commits.stamp == Some(stamp) {
            return false;
        }
        self.commits.stamp = Some(stamp);
        let Some(range) = self.index.as_ref() else { return false };
        let range_own = self.cover.own().clone();
        let owns: Vec<(Sha, CoverageFile)> = self.commits.sessions.iter().map(|(sha, s)| (sha.clone(), s.cover.own().clone())).collect();
        let refs: BTreeMap<Sha, &CoverageFile> = owns.iter().map(|(sha, cov)| (sha.clone(), cov)).collect();
        let credited = credit::credits(&self.commits.links, &range_own, &refs);
        let mut changed = self.cover.set_credits(range, credited.range);
        for (sha, s) in &self.commits.sessions {
            changed |= s.cover.set_credits(&s.index, credited.commits.get(sha).cloned().unwrap_or_default());
        }
        // The notes written in the commits, oldest commit first, each in the order it was written.
        let mut foreign: Vec<CommitNote> = Vec::new();
        for info in self.commits.list.iter().rev() {
            if let Some(s) = self.commits.sessions.get(&info.sha) {
                foreign.extend(credit::map_notes(&self.commits.links, &info.sha, &s.notes.file().notes, range));
            }
        }
        if self.notes.set_foreign(foreign) {
            changed = true;
            let keep = self.rows.get(self.cursor).copied();
            self.rebuild_rows_keeping(keep);
        }
        changed
    }
}

// ---- what the workers read ------------------------------------------------------------------------------------------------

/// A commit's session with something saved in it, read from disk.
pub struct Saved {
    pub info: CommitInfo,
    pub index: DiffIndex,
    pub coverage: CoverageFile,
    pub notes: NotesFile,
    pub dir: PathBuf,
}

/// What the second worker brings back: where each added line of the range was written, and the commits' sessions that have something saved.
pub struct Linked {
    pub table: OriginTable,
    pub sessions: Vec<Saved>,
}

/// The commits of the range, newest first, for the picker.
pub fn list(change: &ResolvedChange) -> Result<Vec<CommitInfo>, String> {
    lib::list(Path::new(&change.repo_root), &change.base, &change.head).map_err(|e| e.message)
}

/// The origins of the range's added lines (one `git blame` per file, see `rundr_explain::blame::origin_table`) and the sessions of its
/// commits that have coverage or notes saved. Runs git.
pub fn link_job(change: &ResolvedChange, index: &DiffIndex, commits: &[CommitInfo], root: &Path) -> Linked {
    let repo = Path::new(&change.repo_root);
    let table = rundr_explain::blame::origin_table(repo, index);
    let mut sessions = Vec::new();
    for info in commits {
        let own = lib::change_of(change, info);
        let Ok(dir) = paths::session_dir_in(root, &own) else { continue };
        if !store::present(&dir.join(store::COVERAGE_FILE)) && !store::present(&dir.join(store::NOTES_FILE)) {
            continue;
        }
        let (Ok(coverage), Ok(notes), Ok((_, index))) = (store::load_coverage(&dir), store::load_notes(&dir), rundr_explain::diff::load(repo, &own.base, &own.head)) else { continue };
        sessions.push(Saved { info: info.clone(), index, coverage, notes, dir });
    }
    Linked { table, sessions }
}

/// One commit read as a view's load reads a range: its diff against the first parent and its session, which is made now when it is new.
pub fn load_commit(repo: &Path, root: &Path, range: &ResolvedChange, info: &CommitInfo) -> Result<Loaded, String> {
    let change = lib::change_of(range, info);
    let (patch, index) = rundr_explain::diff::load(repo, &change.base, &change.head).map_err(|e| e.message)?;
    let blobs = Blobs::Git { repo: repo.to_owned(), base: change.base.clone(), head: change.head.clone() };
    let (session, warning) = match store::open_session(root, &change, &index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let paths: Vec<&str> = index.files.iter().map(|f| f.path.as_str()).collect();
    let extra = super::Extra { generated: rundr_explain::kinds::generated_by_attrs(repo, &paths), ..super::Extra::default() };
    Ok(Loaded { change, patch, index, blobs, session, warning, extra })
}

// ---- the window's side ----------------------------------------------------------------------------------------------------

impl Rundr {
    /// The space's view of its range, whichever source is shown.
    pub(super) fn change_all_mut(&mut self, space: &str) -> Option<&mut ChangeView> {
        self.changes.get_mut(space).map(ChangeView::all_mut)
    }

    /// The view an answer to load `load_id` is for: the space's own, or the range's parked under a commit's.
    pub(super) fn change_for_load(&mut self, space: &str, load_id: u64) -> Option<&mut ChangeView> {
        let v = self.changes.get_mut(space)?;
        if v.load_id == load_id {
            return Some(v);
        }
        v.parked.as_deref_mut().filter(|p| p.load_id == load_id)
    }

    /// Reads the commits of the range for the picker, then where their lines come from, off the UI thread. A scene has its own.
    pub fn change_load_commits(&mut self, space: &str) {
        if crate::scenes::requested() {
            return;
        }
        let Some(v) = self.change_all_mut(space).filter(|v| v.ready_to_read()) else { return };
        let (Some(change), Some(index)) = (v.change.clone(), v.index.clone()) else { return };
        let load_id = v.load_id;
        v.commits = Commits { state: Listing::Loading, ..Commits::default() };
        let root = crate::settings::home_dir().join("explain");
        let space = space.to_owned();
        self.host.spawn("rundr-change-commits", move |host: Host| {
            let listed = list(&change);
            let commits = listed.clone().unwrap_or_default();
            {
                let space = space.clone();
                host.post(move |s: &mut Rundr, tx: &mut Tx| s.change_commits_listed(&space, load_id, listed, tx));
            }
            if !commits.is_empty() {
                let linked = link_job(&change, &index, &commits, &root);
                host.post(move |s: &mut Rundr, _tx: &mut Tx| s.change_commits_linked(&space, load_id, linked));
            }
        });
    }

    /// The commit list arrived. A commit that was shown and is not in the range any more (a rebase): back to All changes, with a toast.
    pub fn change_commits_listed(&mut self, space: &str, load_id: u64, listed: Result<Vec<CommitInfo>, String>, tx: &mut Tx) {
        let root = crate::settings::home_dir().join("explain");
        let Some(v) = self.change_for_load(space, load_id) else { return };
        match listed {
            Ok(list) => {
                v.commits.total = v.change.as_ref().map_or(list.len(), |c| c.commits.len()).max(list.len());
                v.commits.list = list;
                v.commits.state = Listing::Ready;
                if let Some(change) = &v.change {
                    v.commits.loader = Some(Loader::Git { repo: PathBuf::from(&change.repo_root), root });
                }
            }
            Err(message) => v.commits.state = Listing::Failed(message),
        }
        self.change_commit_gone(space, tx);
    }

    /// The origin table and the saved commit sessions arrived: the credits are made.
    pub fn change_commits_linked(&mut self, space: &str, load_id: u64, linked: Linked) {
        // The commit on screen, if any, is a session the range knows even when nothing of it is saved yet.
        let shown = self.changes.get(space).and_then(ChangeView::commit_session);
        let Some(v) = self.change_for_load(space, load_id) else { return };
        let Linked { table, sessions } = linked;
        v.commits.table = table;
        v.commits.sessions.clear();
        for saved in sessions {
            let Saved { info, index, coverage, notes, dir } = saved;
            let session = Session { cover: Cover::open(&index, coverage, Some(dir.clone())), notes: Notes::open(notes, Some(dir)), index };
            v.commits.sessions.insert(info.sha, session);
        }
        if let Some((sha, session)) = shown.filter(|(sha, _)| v.commits.index_of(sha).is_some()) {
            v.commits.sessions.insert(sha, session);
        }
        v.commits.linked = true;
        v.relink();
    }

    /// Back to All changes when the commit on screen is not one of the range's commits: a refresh moved the range under it.
    pub(super) fn change_commit_gone(&mut self, space: &str, tx: &mut Tx) {
        let gone = self.changes.get(space).and_then(|v| v.commit().filter(|c| v.all_ref().commits.state == Listing::Ready && v.all_ref().commits.index_of(&c.sha).is_none()).cloned());
        if let Some(c) = gone {
            self.change_leave_commit(space, tx);
            self.toast("Back to all changes", format!("Commit {} is not in the range any more.", short(&c.sha)), false, None);
        }
    }

    /// Shows `want` as the space's source. Says why it cannot when the change or its commits are not loaded or the commit is not one of them.
    pub fn change_pick_source(&mut self, space: &str, want: Pick, tx: &mut Tx) -> Result<(), String> {
        match &want {
            Pick::Worktree => return self.change_pick_worktree(space, tx),
            Pick::Since(kind) => return self.change_pick_since(space, *kind, tx),
            // Back to All changes, which a range with no commits has too: the uncommitted changes of a branch with nothing committed yet are the one thing it can leave.
            Pick::All if self.changes.get(space).is_some_and(|v| !v.on_range() && v.all_ref().change.is_some()) => {
                self.change_leave_commit(space, tx);
                return Ok(());
            }
            _ => {}
        }
        let v = self.changes.get(space).filter(|v| v.all_ref().ready_to_read()).ok_or("the change is not loaded")?;
        let all = v.all_ref();
        match want {
            // Taken above: it needs no commits to be read.
            Pick::Worktree | Pick::Since(_) => Ok(()),
            Pick::All => {
                if !v.on_range() {
                    self.change_leave_commit(space, tx);
                }
                Ok(())
            }
            Pick::Commit(sha) => {
                if v.commit().is_some_and(|c| c.sha == sha) {
                    return Ok(());
                }
                if all.commits.state != Listing::Ready {
                    return Err("the commits of the change are still being read".into());
                }
                let info = all.commits.list.iter().find(|c| c.sha == sha).cloned().ok_or_else(|| format!("{} is not one of the first {} commits of the change", short(&sha), rundr_explain::commits::PICKER_MAX))?;
                let (Some(loader), Some(change)) = (all.commits.loader.clone(), all.change.clone()) else { return Err("the change is not loaded".into()) };
                self.change_loads += 1;
                let load_id = self.change_loads;
                if let Some(all) = self.change_all_mut(space) {
                    all.commits.pending = Some((sha, load_id));
                }
                match loader {
                    Loader::Fixed(make) => {
                        let loaded = make(&info);
                        self.change_commit_loaded(space, load_id, info, loaded, tx);
                    }
                    Loader::Git { repo, root } => {
                        let space = space.to_owned();
                        self.host.spawn("rundr-change-commit", move |host: Host| {
                            let loaded = load_commit(&repo, &root, &change, &info);
                            host.post(move |s: &mut Rundr, tx: &mut Tx| s.change_commit_loaded(&space, load_id, info, loaded, tx));
                        });
                    }
                }
                Ok(())
            }
        }
    }

    /// A commit's view arrived: it becomes the space's view, the range's parked under it, and its reading and notes are known to the range.
    pub fn change_commit_loaded(&mut self, space: &str, load_id: u64, info: CommitInfo, loaded: Result<Loaded, String>, tx: &mut Tx) {
        let Some(mut cur) = self.changes.remove(space) else { return };
        let asked = cur.all_ref().commits.pending.as_ref().is_some_and(|(sha, id)| *sha == info.sha && *id == load_id);
        if !asked {
            self.changes.insert(space.to_owned(), cur);
            return;
        }
        cur.all_mut().commits.pending = None;
        let loaded = match loaded {
            Ok(loaded) => loaded,
            Err(message) => {
                self.changes.insert(space.to_owned(), cur);
                self.toast(format!("Could not read commit {}", short(&info.sha)), message, true, None);
                return;
            }
        };
        let (warning, problem) = (loaded.warning.clone(), loaded.session.as_ref().and_then(|s| s.walkthrough_problem.clone()));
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
        view.source = Source::Commit(info.clone());
        view.mode = all.mode;
        view.tree.card_w = all.tree.card_w;
        view.scroll_box.set(all.scroll_box.get());
        if let Some((sha, session)) = view.commit_session() {
            all.commits.sessions.insert(sha, session);
        }
        all.commits.pending = None;
        all.relink();
        view.parked = Some(Box::new(all));
        self.changes.insert(space.to_owned(), view);
        if let Some(message) = warning {
            self.toast("Coverage will not be saved", message, true, None);
        }
        if let Some(message) = problem {
            self.toast("The walkthrough file could not be read", message, true, None);
        }
        self.change_load_files(space);
        self.change_remember(tx);
    }

    /// Back to All changes: the commit's view goes (what was read and noted in it is written first and stays in its session), and the
    /// range's, where it was left, is the space's again.
    pub fn change_leave_commit(&mut self, space: &str, tx: &mut Tx) {
        let Some(mut cur) = self.changes.remove(space) else { return };
        let Some(all) = cur.parked.take() else {
            self.changes.insert(space.to_owned(), cur);
            return;
        };
        let failed: Vec<(&str, String)> = [("coverage", cur.cover.flush().err()), ("notes", cur.notes.flush().err())].into_iter().filter_map(|(what, e)| e.map(|e| (what, e.to_string()))).collect();
        let mut all = *all;
        // Review or the player is the person's choice, whichever source it was made in.
        all.mode = cur.mode;
        // What was read in the commit is in the range's coverage already (the poll made the credits); make sure of it before the range is drawn.
        all.refresh_credits();
        all.started = false;
        all.forget_movement();
        all.unwatch();
        all.show_cursor(tx);
        self.changes.insert(space.to_owned(), all);
        for (what, message) in failed {
            self.toast(format!("Could not save {what}"), message, true, None);
        }
        self.change_remember(tx);
    }

    /// A step of the walkthrough in a commit's card: All changes comes back, in the player, on that step.
    pub fn change_commit_step(&mut self, n: usize, tx: &mut Tx) {
        let Some(space) = self.change_front().map(str::to_owned) else { return };
        self.change_leave_commit(&space, tx);
        self.change_mode(Mode::Walkthrough, tx);
        self.walk_goto(n, tx);
    }

    /// `]g` and `[g`: the next or the previous source round the ring of All changes, the commits (oldest to newest) and the uncommitted changes while the tree
    /// is dirty (see [`Commits::neighbour`]).
    pub fn change_step_commit(&mut self, forward: bool, tx: &mut Tx) {
        let Some(space) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get(&space).filter(|v| v.all_ref().change.is_some()) else { return };
        let all = v.all_ref();
        if all.ready_to_read() && all.commits.state != Listing::Ready {
            return self.toast("Commits", "The commits of the change are still being read.", false, None);
        }
        let to = all.commits.neighbour(&v.source, forward, all.worktree.dirty().is_some());
        if let Err(message) = self.change_pick_source(&space, to, tx) {
            self.toast("Commits", message, false, None);
        }
    }

    /// `space c`: the commit picker, opened over the view.
    pub fn change_open_commits(&mut self, space: &str) -> bool {
        let Some(v) = self.changes.get_mut(space) else { return true };
        v.compose_cancel();
        v.panel = super::Panel::None;
        self.change_picker.close();
        self.change_options_open = false;
        // What is on disk now: the picker's uncommitted row is as fresh as opening it.
        self.change_probe_uncommitted(space);
        self.change_commits.open();
        true
    }

    /// `change.commit`: `next`, `prev`, `all`, `worktree` (the uncommitted changes), or a commit by its id (a prefix of at least 4 characters of the id, which names one commit).
    pub fn change_commit_command(&mut self, to: &str, tx: &mut Tx) -> Result<(), String> {
        let space = self.change_front().map(str::to_owned).ok_or("no Change view is shown")?;
        match to {
            "next" | "prev" => {
                self.change_step_commit(to == "next", tx);
                Ok(())
            }
            "all" => self.change_pick_source(&space, Pick::All, tx),
            "worktree" => self.change_pick_source(&space, Pick::Worktree, tx),
            super::since::STOPPED_ID => self.change_pick_source(&space, Pick::Since(super::since::Kind::Stopped), tx),
            super::since::LOOK_ID => self.change_pick_source(&space, Pick::Since(super::since::Kind::Look), tx),
            prefix => {
                let all = self.changes.get(&space).map(ChangeView::all_ref).ok_or("the change is not loaded")?;
                let mut found = all.commits.list.iter().filter(|c| prefix.len() >= 4 && c.sha.starts_with(prefix));
                match (found.next(), found.next()) {
                    (Some(c), None) => {
                        let sha = c.sha.clone();
                        self.change_pick_source(&space, Pick::Commit(sha), tx)
                    }
                    (None, _) => Err(format!("change.commit: no commit {prefix:?} in the change: next, prev, all, or at least 4 characters of a commit's id")),
                    _ => Err(format!("change.commit: {prefix:?} names more than one commit")),
                }
            }
        }
    }
}

/// Seven characters of a commit id.
pub fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// What a commit's row shows of how much of it was viewed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// Nothing, or not all of it.
    None,
    /// Every added line that counts is in a viewed file of All changes, and the commit removed lines, which count there only.
    Half,
    /// Every file of the commit that counts is viewed in the commit's own view.
    Done,
}

/// The rule of the mark: `added_viewed` says every countable added line of the commit that is in All changes is in a viewed file there (ticked there, or
/// every hunk marked); `own_done` says every file of the commit's own view is viewed; `removed` is how many lines the commit removed. A commit with no
/// removed lines is done when its added lines are; one with some is done only in its own view, and its added lines alone give the half mark.
pub fn tick_of(added_viewed: bool, own_done: bool, removed: u32) -> Tick {
    if own_done || (added_viewed && removed == 0) {
        Tick::Done
    } else if added_viewed {
        Tick::Half
    } else {
        Tick::None
    }
}

/// For each commit, the countable added lines of the range it introduced that are in a viewed file of All changes, and all of them: (viewed, total). A
/// line in `excluded` is not counted. Lines without an origin in the table, and a commit with none, are not there. Lines that were only seen (by dwell,
/// or credited from a commit) are not viewed: the mark is a tick of files.
pub fn origin_tallies(range: &DiffIndex, table: &OriginTable, cov: &CoverageFile, excluded: &Excluded) -> BTreeMap<Sha, (u32, u32)> {
    let ticks = coverage::summarize(range, cov, excluded).ticks;
    let mut out: BTreeMap<Sha, (u32, u32)> = BTreeMap::new();
    for file in range.files.iter().filter(|f| coverage::is_countable(f)) {
        let viewed = ticks.get(&file.path) == Some(&coverage::Tick::Viewed);
        for hunk in &file.hunks {
            for (i, line) in hunk.lines.iter().enumerate() {
                let (Marker::Add, Some(n)) = (line.marker, line.new_no) else { continue };
                if excluded.get(&hunk.id).is_some_and(|lines| lines.contains(&(i as u32))) {
                    continue;
                }
                let Some(origin) = table.origin(&file.path, n) else { continue };
                let t = out.entry(origin.commit.clone()).or_default();
                t.1 += 1;
                t.0 += u32::from(viewed);
            }
        }
    }
    out
}

impl ChangeView {
    /// The seven-character id of the commit whose reading made line `i` of hunk `h` of file `f` count as seen, in All changes: the line was read
    /// through that commit's own view and not here. `None` for a line read here, an unread one, and any line of a commit's view.
    pub fn line_credit(&self, f: usize, h: usize, i: usize) -> Option<String> {
        if self.is_commit() {
            return None;
        }
        let (_, hunk) = super::index_hunk(&self.index, &self.file_map, f, h)?;
        if !self.cover.line_credited(hunk, i as u32) {
            return None;
        }
        self.commits.links.commit_of(&hunk.id, i as u32).map(|sha| short(sha).to_owned())
    }

    /// [`ChangeView::line_credit`] for the code line shown in row `row`; `None` for any other row.
    pub fn row_credit(&self, row: usize) -> Option<String> {
        match *self.rows.get(row)? {
            super::rows::Row::Line { f, h, i } => self.line_credit(f as usize, h as usize, i as usize),
            _ => None,
        }
    }
}
