use crate::Loaded;
use rundr_explain::commits::CommitInfo;
use rundr_explain::credit::{self, CommitNote};
use rundr_explain::model::{CoverageFile, DiffIndex, Sha};
use std::path::PathBuf;
use crate::{Change, Views};
use crate::blobs::Blobs;
use crate::cover::Cover;
use crate::notes::Notes;
use rundr_explain::blame::OriginTable;
use rundr_explain::commits::{self as lib};
use rundr_explain::coverage::{self, Excluded, Tally};
use rundr_explain::credit::Links;
use rundr_explain::model::{Marker, NotesFile, ResolvedChange};
use rundr_explain::{paths, store};
use std::collections::BTreeMap;
use std::path::{Path};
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
    Since(rundr_explain::snapshot::Kind),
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
    Since(rundr_explain::snapshot::Kind),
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
    pub table: OriginTable,
    pub links: Links,
    /// The origin table has arrived: credits can be made.
    pub linked: bool,
    /// The sum of what was read and noted in every session when the credits were last made.
    pub stamp: Option<u64>,
    /// A commit being read: its id and the load it answers.
    pub pending: Option<(Sha, u64)>,
}

impl Commits {
    /// The commits of a fixture: listed, their lines' origins known and the loader the fixture's.
    pub fn fixed(list: Vec<CommitInfo>, total: usize, loader: Loader, table: OriginTable) -> Commits {
        Commits { state: Listing::Ready, list, total, loader: Some(loader), table, linked: true, ..Commits::default() }
    }

    /// The origins of the range's lines.
    #[cfg(any(test, feature = "test-support"))]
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

    pub fn stamp_of(&self, range: &Cover, range_notes: &Notes) -> u64 {
        let own = range.generation().wrapping_add(range_notes.generation());
        self.sessions.values().fold(own.wrapping_add(self.sessions.len() as u64), |sum, s| sum.wrapping_add(s.cover.generation()).wrapping_add(s.notes.generation()))
    }
}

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
    let extra = crate::Extra { generated: rundr_explain::kinds::generated_by_attrs(repo, &paths), ..crate::Extra::default() };
    Ok(Loaded { change, patch, index, blobs, session, warning, extra })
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

impl<V: Views> Change<V> {
    /// Whether the view shows one commit.
    pub fn is_commit(&self) -> bool {
        matches!(self.subject.source, Source::Commit(_))
    }
    /// Whether the view shows the uncommitted changes of the worktree (see `uncommitted`).
    pub fn is_worktree(&self) -> bool {
        self.subject.source == Source::Worktree
    }
    /// Whether the view shows the range, All changes: what only the range has (its walkthrough, its closing summary, its refresh) is for it alone.
    pub fn on_range(&self) -> bool {
        self.subject.source == Source::All
    }
    /// The commit shown, if one is.
    pub fn commit(&self) -> Option<&CommitInfo> {
        match &self.subject.source {
            Source::Commit(c) => Some(c),
            Source::All | Source::Worktree | Source::Since(_) => None,
        }
    }
    /// The view of the range: this one, or the one parked under a commit's.
    pub fn all_ref(&self) -> &Change<V> {
        self.parked.as_deref().unwrap_or(self)
    }
    pub fn all_mut(&mut self) -> &mut Change<V> {
        if self.parked.is_some() {
            return self.parked.as_deref_mut().unwrap_or_else(|| unreachable!("parked was just seen"));
        }
        self
    }
    /// Whether the header has the source picker: the range is loaded, with commits to read or with none (a branch with nothing committed yet still has the
    /// uncommitted changes to choose).
    pub fn has_picker(&self) -> bool {
        let all = self.all_ref();
        all.subject.change.is_some() && matches!(all.subject.load, crate::Load::Ready | crate::Load::Empty)
    }
    /// The commit's session, as the range's view holds it.
    pub fn commit_session(&self) -> Option<(Sha, Session)> {
        let (c, index) = (self.commit()?, self.subject.index.clone()?);
        Some((c.sha.clone(), Session { index, cover: self.reading.cover.clone(), notes: self.writing.notes.clone() }))
    }
    /// The header's words for the source: "All changes" (the count is the sub-bar's), or "3 of 7 · the subject".
    pub fn source_text(&self) -> String {
        let all = self.all_ref();
        match &self.subject.source {
            Source::Since(kind) => crate::since::short_title(*kind).to_owned(),
            Source::All => super::commitpick::ALL.to_owned(),
            Source::Worktree => match self.subject.index.as_ref().map(|i| i.files.len()) {
                Some(0) => format!("{} \u{b7} {}", crate::uncommitted::TITLE, crate::uncommitted::CLEAN.to_lowercase()),
                Some(n) => format!("{} \u{b7} {}", crate::uncommitted::TITLE, crate::uncommitted::files_count(n as u32)),
                None => crate::uncommitted::TITLE.to_owned(),
            },
            Source::Commit(c) => match all.subject.commits.number(&c.sha) {
                Some((n, of)) => format!("{n} of {of} \u{b7} {}", c.subject),
                None => c.subject.clone(),
            },
        }
    }
    /// Makes the links between the range's added lines and the diffs of the commits whose sessions are loaded, and the credits from them.
    pub fn relink(&mut self) {
        let Some(range) = self.subject.index.as_ref() else { return };
        let sessions: Vec<(Sha, &DiffIndex)> = self.subject.commits.sessions.iter().map(|(sha, s)| (sha.clone(), &s.index)).collect();
        self.subject.commits.links = credit::link(range, &self.subject.commits.table, &sessions);
        self.subject.commits.stamp = None;
        self.refresh_credits();
    }
    /// Makes the credits and the notes the commits give the range again when something was read or noted anywhere since they were made (a
    /// count of what was, summed). True when what is shown changed.
    pub fn refresh_credits(&mut self) -> bool {
        if !self.subject.commits.linked || self.subject.index.is_none() {
            return false;
        }
        let stamp = self.subject.commits.stamp_of(&self.reading.cover, &self.writing.notes);
        if self.subject.commits.stamp == Some(stamp) {
            return false;
        }
        self.subject.commits.stamp = Some(stamp);
        let Some(range) = self.subject.index.as_ref() else { return false };
        let range_own = self.reading.cover.own().clone();
        let owns: Vec<(Sha, CoverageFile)> = self.subject.commits.sessions.iter().map(|(sha, s)| (sha.clone(), s.cover.own().clone())).collect();
        let refs: BTreeMap<Sha, &CoverageFile> = owns.iter().map(|(sha, cov)| (sha.clone(), cov)).collect();
        let credited = credit::credits(&self.subject.commits.links, &range_own, &refs);
        let mut changed = self.reading.cover.set_credits(range, credited.range);
        for (sha, s) in &self.subject.commits.sessions {
            changed |= s.cover.set_credits(&s.index, credited.commits.get(sha).cloned().unwrap_or_default());
        }
        // The notes written in the commits, oldest commit first, each in the order it was written.
        let mut foreign: Vec<CommitNote> = Vec::new();
        for info in self.subject.commits.list.iter().rev() {
            if let Some(s) = self.subject.commits.sessions.get(&info.sha) {
                foreign.extend(credit::map_notes(&self.subject.commits.links, &info.sha, &s.notes.file().notes, range));
            }
        }
        if self.writing.notes.set_foreign(foreign) {
            changed = true;
            let keep = self.body.rows.get(self.nav.cursor).copied();
            self.rebuild_rows_keeping(keep);
        }
        changed
    }
}
