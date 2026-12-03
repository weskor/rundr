use crate::rows::Row;
use crate::Left;
use crate::Loaded;
use std::collections::HashMap;
use std::path::PathBuf;
use crate::{Change, Views};
pub mod fresh;
pub mod look;

use crate::blobs::Blobs;
use crate::{Extra};
use rundr_explain::model::ResolvedChange;
use rundr_explain::worktree::{self, Probe};
use rundr_explain::{kinds, store};
use std::path::{Path};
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
    /// A look at the tree is out (`look`).
    pub look: look::State,
    /// The scene's loader: the changes are not read from a disk.
    pub fixed: Option<Fixed>,
    /// The load a pick is waiting for.
    pub pending: Option<u64>,
    /// When the last look came back, on the window's clock.
    pub checked_at: Option<f64>,
    /// When the tree last looked different from the look before it (or the shown changes were read): what the quiet minute is counted from.
    pub changed_at: f64,
    /// Whether the shown uncommitted changes are what the disk has, and the fingerprint they were read at (`fresh`): when it is not, a reload is wanted, and waits
    /// while a composer, a selection or a panel is open.
    pub fresh: fresh::State,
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
    pub fixed: Option<Fixed>,
    pub since: Option<super::since::Want>,
}

impl Job {
    /// The job of a "Since" source (`fixed`: a scene's loader).
    pub fn since(space: &str, load_id: u64, range: ResolvedChange, fixed: Option<Fixed>, want: super::since::Want) -> Job {
        Job { space: space.to_owned(), load_id, range, root: rundr_settings::home_dir().join("explain"), fixed, since: Some(want) }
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

/// Where the cursor was in a view of changes: the file and the number of the line (the new side's, the old side's for a removed one), when it was on a
/// line or a hunk. What a reload puts it back by, since the hunks and lines of the new diff are not the old ones'.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub path: String,
    pub line: Option<u32>,
    /// The line was on the new side (not a removed one): of two lines with one number, the one of the same side is the nearer.
    pub new_side: bool,
}

impl<V: Views> Change<V> {
    /// A composer, a selection or a panel is open: a reload would take it away, so it waits.
    pub fn blocks_reload(&self) -> bool {
        self.writing.compose.is_some() || self.writing.selection.is_some() || !matches!(self.writing.panel, crate::layers::Panel::None)
    }
    /// Where the cursor is, by its file and line number.
    pub fn place(&self) -> Option<Place> {
        let row = self.row(self.nav.cursor)?;
        let file = self.body.diff.files().get(row.file())?;
        let (line, new_side) = match row {
            Row::Line { h, i, .. } => {
                let l = file.hunks.get(h as usize).and_then(|hunk| hunk.lines.get(i as usize));
                (l.map(crate::rows::line_number), l.is_none_or(|l| l.new.is_some()))
            }
            Row::Ws { h, .. } | Row::Saved { h, .. } | Row::Thread { h, .. } | Row::Compose { h, .. } => (file.hunks.get(h as usize).map(|hunk| crate::rows::hunk_line(file, hunk)), true),
            _ => (None, true),
        };
        Some(Place { path: file.path().to_owned(), line, new_side })
    }
    /// The row nearest to `place` in the rows as they are now: in its file, the line whose number is closest (the first of equals), else the file's header;
    /// `None` when the file is not in the rows.
    pub fn nearest(&self, place: &Place) -> Option<usize> {
        let f = self.body.diff.file_index(&place.path)?;
        let header = crate::rows::file_row(&self.body.rows, f);
        let Some(want) = place.line else { return header };
        let files = self.body.diff.files();
        let near = self
            .body.rows
            .iter()
            .enumerate()
            .filter_map(|(at, row)| match *row {
                Row::Line { f: rf, h, i } if rf as usize == f => files[f].hunks.get(h as usize).and_then(|hunk| hunk.lines.get(i as usize)).map(|l| ((crate::rows::line_number(l).abs_diff(want), l.new.is_some() != place.new_side), at)),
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
        let folds: HashMap<String, bool> = self.body.diff.files().iter().enumerate().map(|(f, file)| (file.path().to_owned(), self.body.diff.collapsed(f))).collect();
        let (started, moved, mode, visit) = (self.reading.started, self.reading.moved, self.mode, self.visit_path());
        let saved = self.fill_carrying(loaded, None, Some(left));
        for (f, file) in self.body.diff.files().to_vec().iter().enumerate() {
            if let Some(folded) = folds.get(file.path()) {
                self.body.diff.set_collapsed(f, *folded);
            }
        }
        self.reading.started = started;
        self.reading.moved = moved;
        self.mode = mode;
        self.rebuild_rows();
        // A hidden test file the reader was in stays in view while the cursor is in it.
        if let Some(path) = visit
            && let Some(f) = self.body.diff.file_index(&path)
        {
            self.show_hidden(f);
        }
        self.nav.cursor = place.and_then(|p| self.nearest(&p)).unwrap_or(0);
        self.prune_visit();
        saved
    }
}
