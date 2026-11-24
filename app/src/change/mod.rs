//! The Change view: what a worktree space has done (`merge-base(target, HEAD)..HEAD`, committed work only), read in
//! the window. It is a tab of the space's tab strip, the last one, drawn by rundr and not part of the layout the core syncs
//! ([`CHANGES_TAB`]); while it is in front it takes the space's pane area and no real tab looks selected, and a real tab pressed
//! puts it behind, still in the strip. The titlebar's Changes button is the way in and the toggle. It is app-local state (`Rundr.changes`, and `Ui.change` in ui.json for whether it is open, in front, its mode and
//! its cursor), never part of the layout the core syncs, so no other client sees it.
//!
//! - [`ChangeView`]: the resolved change, its [`DiffIndex`](rundr_explain::model::DiffIndex) and a kit
//!   [`DiffState`] fed the same patch text, the rows over them ([`rows`]), the cursor, the keys typed so far
//!   ([`keys`]) and the search.
//! - Loading (`for_space` and `diff::load`) runs on a worker thread, only for a space on this computer.
//! - [`view`] draws it; [`fixture`] is the synthetic change of the `change-*` scenes.
//! - The Walkthrough mode is a lesson player over the session's walkthrough: [`walk`] (schedule, clock, arrival and dwell, pure),
//!   [`reveal`] and [`diagram`] (what shows when, the layout and the drawing of the diagram), [`playback`] (keys, the poll, the way
//!   to and from Review) and [`player`] (the view). The one [`walk::Walk`] a view holds is shared with Review's step strip and `w`.
//!
//! Why the app draws the rows itself: the kit's `DiffView` names a hunk by its `@@` numbers, draws no header at all where
//! no lines are folded above a hunk, folds unchanged lines into a bar that cannot be re-worded, has no cursor and
//! tints no search hits, and its rows are private to it. The kit still holds everything else: the parsed files, which are
//! collapsed, how many lines of each unchanged range are hidden and the expansion of them (`DiffState::expand`).

pub mod blobs;
pub mod cover;
pub mod diagram;
pub mod dwell;
pub mod files;
pub mod fixture;
pub mod generate;
pub mod genview;
pub mod keys;
pub mod layers;
pub mod layout;
pub mod note;
pub mod notes;
pub mod pan;
pub mod panels;
pub mod plan;
pub mod playback;
pub mod player;
pub mod reveal;
pub mod refresh;
pub mod request;
pub mod rows;
pub mod select;
pub mod shared;
pub mod sizing;
pub mod steps;
pub mod tree;
pub mod treeview;
pub mod view;
pub mod walk;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tab_tests;
#[cfg(test)]
pub(crate) mod entry_tests;

use crate::state::{Host, Rundr};
use blobs::Blobs;
use files::{Buffer, FileList, GrepState};
use keys::{Act, Sequencer};
pub use layers::Panel;
use note::Compose;
use notes::Notes;
use rows::{Reveals, Row};
use select::Selection;
use cover::Cover;
use dwell::Dwell;
use rundr_explain::coverage::{HunkTally, Tally, is_countable};
use rundr_explain::model::{CoverageFile, DiffFile, DiffIndex, Hunk, NotesFile, ResolvedChange, Step, Walkthrough};
use rundr_explain::{paths, store};
use steps::Check;
use rune::{TextEdit, Tx};
use rune_kit::diff::{DiffState, Expand, FileDiff, Side};
use rune_kit::syntax::{Highlight, Highlighter};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

/// What the view shows besides the diff.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The walkthrough player (see `walk`, `playback`, `player`): a lesson over the change's steps; a card instead where it has none.
    Walkthrough,
    #[default]
    Review,
}

impl Mode {
    pub fn parse(name: &str) -> Option<Mode> {
        match name {
            "walkthrough" => Some(Mode::Walkthrough),
            "review" => Some(Mode::Review),
            _ => None,
        }
    }
}

/// Where the cursor was, by what is under it rather than its row number, so it survives a restart and a rebuild: a
/// file, a hunk of it, a line of the hunk.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hunk: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

/// What `ui.json` keeps of a space's Change view.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangeUi {
    /// The view exists for the space: the titlebar's Changes button has its dot while a tab is in front.
    pub open: bool,
    /// It is in front of the panes (a tab selected leaves it open, behind).
    pub front: bool,
    pub mode: Mode,
    pub cursor: Option<Anchor>,
    /// Whether the file tree beside the diff was shown or hidden by hand (see `tree`); by default it shows where there is room.
    #[serde(skip_serializing_if = "tree::Pref::is_auto")]
    pub tree: tree::Pref,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    Loading,
    Ready,
    Failed(String),
    /// Nothing is ahead of the target branch, or the diff is empty.
    Empty,
}

/// What the worker brings back (all of it `Send`; the kit's files are not, so the patch is parsed on the UI thread).
pub struct Loaded {
    pub change: ResolvedChange,
    pub patch: String,
    pub index: DiffIndex,
    pub blobs: Blobs,
    /// The session on disk; `None` when it could not be opened (`warning` says why) or the change has none.
    pub session: Option<store::Session>,
    pub warning: Option<String>,
}

/// Reads the change of the worktree at `folder` (runs git) and opens its session under `root`.
pub fn load(folder: &Path, root: &Path) -> Result<Loaded, String> {
    let change = rundr_explain::change::for_space(folder).map_err(|e| e.message().to_owned())?;
    let repo = Path::new(&change.repo_root);
    let (patch, index) = rundr_explain::diff::load(repo, &change.base, &change.head).map_err(|e| e.message)?;
    let blobs = Blobs::Git { repo: repo.to_owned(), base: change.base.clone(), head: change.head.clone() };
    let (session, warning) = match store::open_session(root, &change, &index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    Ok(Loaded { change, patch, index, blobs, session, warning })
}

/// What a space's sidebar row can show of its change while its Change view is not open: whether a session exists for the change, and
/// the figure of it. Read where the view is not open. Runs git.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Probe {
    /// A session (`session.json`) exists for the change.
    pub session: bool,
    /// The lines of it seen and the lines that count; `None` when nothing is there to read.
    pub figure: Option<Tally>,
}

/// [`Probe`] of the worktree at `folder`; `None` when it has no change to read: no commits its target lacks (see
/// `rundr_explain::change::commits_ahead`, one `rev-list --count` after the target is found, which is all a worktree with nothing to
/// review costs), not a repository, or git could not say.
pub fn probe_session(folder: &Path, root: &Path) -> Option<Probe> {
    if rundr_explain::change::commits_ahead(folder)? == 0 {
        return None;
    }
    let change = rundr_explain::change::for_space(folder).ok()?;
    let dir = paths::session_dir_in(root, &change).ok()?;
    if !dir.join(store::SESSION_FILE).is_file() {
        return Some(Probe { session: false, figure: None });
    }
    let figure = rundr_explain::diff::load(Path::new(&change.repo_root), &change.base, &change.head)
        .ok()
        .zip(store::load_coverage(&dir).ok())
        .map(|((_, index), coverage)| rundr_explain::coverage::summarize(&index, &coverage).total)
        .filter(|t| t.lines_total > 0);
    Some(Probe { session: true, figure })
}

/// What a space's sidebar row shows of its change while its Change view is not open. Read again after each look at the repository
/// (`Rundr::change_looks`: a commit, a checkout, a fetch, or the folder watcher's own periodic look), so a new commit is a new session
/// and a push, which changes neither the commits nor the target, changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chip {
    /// The look at the folder this was read for (or is being read for): the chip is stale when `Rundr::change_looks` has moved on.
    pub look: u64,
    /// `None` until it is read, and where the worktree has no commits its target lacks (or git could not say).
    pub session: Option<bool>,
    /// `None` until it is read, and for a space with no session or nothing to read.
    pub figure: Option<Tally>,
}

/// The chip in a space's row: the figure of the change it has a session for, or, quietly, the way in for a worktree that has commits
/// its target lacks and no session yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Figure(Tally),
    Review,
}

/// How a press on a bar or header opens lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// The whole range of unchanged lines (a bar).
    All,
    /// Twenty lines above and below a hunk (its header).
    Around,
    /// A chunk of [`EXPAND_STEP`] lines of a range, the ones next to the hunk below it (a bar's up button). The range
    /// after the last hunk has no hunk below: it grows only downward.
    Up,
    /// A chunk of the lines next to the hunk above a range (a bar's down button).
    Down,
}

/// Opening lines of a file that has no texts yet: what to fetch, and what to do with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Want {
    pub file: usize,
    pub gap: usize,
    pub how: Open,
}

/// The search: `/` opens its input, Enter keeps the query and Escape puts the cursor back.
#[derive(Debug, Default)]
pub struct Search {
    pub open: bool,
    /// The query whose matches are tinted: the one being typed, else the last one kept.
    pub query: String,
    /// Row and column of the match the cursor is on.
    pub at: Option<(usize, usize)>,
    /// Where things stood when `/` was pressed.
    origin: Option<Origin>,
}

/// The cursor, the query and the match the cursor was on when `/` was pressed.
type Origin = (usize, String, Option<(usize, usize)>);

/// Syntax colours of one hunk, per side, and the byte range of each of its lines in its side's text.
struct Light {
    old: Rc<[Highlight]>,
    new: Rc<[Highlight]>,
    range: Vec<Range<usize>>,
}

pub struct ChangeView {
    /// Which load this view waits for: an answer for an older one is dropped.
    pub load_id: u64,
    pub load: Load,
    pub mode: Mode,
    pub change: Option<ResolvedChange>,
    pub index: Option<DiffIndex>,
    /// The kit's state over the same patch text.
    pub diff: DiffState,
    pub blobs: Option<Blobs>,
    reveals: Reveals,
    /// The expansions that did something, in order: replayed when a file gains its texts (the kit resets them all).
    history: Vec<(usize, usize, Expand)>,
    pub rows: Vec<Row>,
    /// Bumped whenever the rows change, so the list re-reads its keys.
    pub rows_rev: u64,
    pub cursor: usize,
    pub seq: Sequencer,
    pub search: Search,
    /// The rows in the scroll viewport, as the list last reported.
    pub visible: Range<usize>,
    /// What has been read, and the session it is saved in.
    pub cover: Cover,
    /// The session's walkthrough: its steps are the rail's rows.
    pub walkthrough: Option<Walkthrough>,
    pub rail: Rail,
    /// The player: the step it is on, whether it plays, how the step was reached and where it is inside it. The one copy of all of
    /// it, which Review's "Step n of m" strip and `w` read too (see `walk`).
    pub walk: walk::Walk,
    /// What the diagram shows at each step (see `reveal`).
    pub plan: reveal::Plan,
    /// The diagram placed in the stage, for the stage's size when it was last laid out (see `playback::ChangeView::placed`).
    placed: RefCell<Option<([i32; 2], Rc<diagram::Placed>)>>,
    /// Where the stage is scrolled over a diagram larger than it, and what moves it (see `pan`).
    pub pan: pan::Pan,
    /// The size of the diagram's stage as the last layout reported it.
    pub stage: [f32; 2],
    /// The size of the player's main column (strip, stage, caption band, transport, code), as the last layout reported it: what
    /// `sizing::sizes` shares out, and the width the caption band's lines are counted at.
    pub main_h: f32,
    pub main_w: f32,
    /// How the last build of the player shared the column out (`sizing::sizes`): what the keys and the drag that resize the code panel start
    /// from, and the code panel's viewport for its scroll.
    pub sized: Cell<Option<sizing::Sizes>>,
    /// How tall the stage has to be for the diagram, for a stage of a width in a column of a height (see `playback::ChangeView::need`).
    needed: RefCell<Option<([i32; 2], diagram::Need)>>,
    /// The word being spoken moved: the caption band is to be scrolled to it by the next poll (`playback::Rundr::walk_follow`).
    pub follow: bool,
    /// The lines of a step's excerpt Review is picking out after "Open in Review".
    pub emphasis: Option<playback::Emphasis>,
    /// The narration's spans for a step, word and appearance: built again only when one of them changes.
    pub spans: RefCell<Option<player::Spans>>,
    /// The changed lines in view that are not seen yet, and since when.
    dwell: Dwell,
    /// A key has been handled by the view since it was opened: until then nothing is marked.
    pub started: bool,
    /// Lines opened above the cursor's row pushed it toward the window's bottom edge: the row it was on, to scroll from by the
    /// next `change_remember` (the margin of a move down).
    reveal: Option<usize>,
    /// For each file of the kit's state, its file in the index: the same patch, found by path.
    file_map: Vec<Option<usize>>,
    /// Per expanded file, where each line of its new text starts and ends.
    new_lines: HashMap<usize, Vec<(u32, u32)>>,
    light: RefCell<HashMap<(usize, usize), Rc<Light>>>,
    /// Files whose texts are being fetched.
    pub fetching: Vec<Want>,
    /// The widest line of any file, in columns (tabs counted to four), and the most digits a line number takes.
    pub columns: u32,
    pub digits: u32,
    pub highlighter: Highlighter,
    /// The lines a note is about to be written on, or `c` writes on (see `select`).
    pub selection: Option<Selection>,
    /// The open composer (see `note`).
    pub compose: Option<Compose>,
    /// The notes of the change, as `notes.json` has them (see `notes`).
    pub notes: Notes,
    /// The panel in front of the diff (see `layers`).
    pub panel: Panel,
    /// The repository's files at the head, for the file jump (see `files`).
    pub files: FileList,
    /// The whole file open in place of the diff, if one is (see `files`).
    pub buffer: Option<Buffer>,
    /// The repository search's state (see `files`).
    pub grep: GrepState,
    /// The footer offers the closing summary: the last hunk that counts has just been read, and the panel has not been opened since.
    pub offer: bool,
    /// Whether every hunk that counted was read when last looked at (`None` before the first look, so a change that is already
    /// read when it opens offers nothing).
    pub was_read: Option<bool>,
    /// Making a walkthrough from this window: the run that is going on and what the last one left (see `generate`).
    pub generation: generate::Gen,
    /// Where the pinned range stands with the repository: a newer one known, a look or a refresh going on (see `refresh`).
    pub range: refresh::Range,
    /// The file tree beside the diff: its model, scope, filter and what it follows (see `tree`).
    pub tree: tree::Pane,
}

impl ChangeView {
    /// A view waiting for its change.
    pub fn new(load_id: u64) -> ChangeView {
        ChangeView {
            load_id,
            load: Load::Loading,
            mode: Mode::default(),
            change: None,
            index: None,
            diff: DiffState::default(),
            blobs: None,
            reveals: Reveals::default(),
            history: Vec::new(),
            rows: Vec::new(),
            rows_rev: 0,
            cursor: 0,
            seq: Sequencer::default(),
            search: Search::default(),
            visible: 0..0,
            cover: Cover::default(),
            walkthrough: None,
            rail: Rail::default(),
            walk: walk::Walk::default(),
            plan: reveal::Plan::default(),
            placed: RefCell::new(None),
            pan: pan::Pan::default(),
            stage: [0.0; 2],
            main_h: 0.0,
            main_w: 0.0,
            sized: Cell::new(None),
            needed: RefCell::new(None),
            follow: false,
            emphasis: None,
            spans: RefCell::new(None),
            dwell: Dwell::default(),
            started: false,
            reveal: None,
            file_map: Vec::new(),
            new_lines: HashMap::new(),
            light: RefCell::new(HashMap::new()),
            fetching: Vec::new(),
            selection: None,
            compose: None,
            notes: Notes::default(),
            panel: Panel::None,
            files: FileList::default(),
            buffer: None,
            grep: GrepState::default(),
            offer: false,
            generation: generate::Gen::default(),
            range: refresh::Range::default(),
            tree: tree::Pane::default(),
            was_read: None,
            columns: 0,
            digits: 3,
            highlighter: Highlighter::builtin(),
        }
    }

    /// A view that has its change: the patch parsed again by the kit (the same text the index was made from).
    pub fn ready(load_id: u64, loaded: Loaded, anchor: Option<&Anchor>) -> ChangeView {
        let mut v = ChangeView::new(load_id);
        v.fill(loaded, anchor);
        v
    }

    /// The load's answer.
    pub fn fill(&mut self, loaded: Loaded, anchor: Option<&Anchor>) {
        self.fill_carrying(loaded, anchor, None);
    }

    /// [`ChangeView::fill`] for a refresh: what the view had in the range it leaves (`left`) goes with it. Coverage and notes are added to
    /// the new session's (see [`cover::Cover::absorb`], [`notes::Notes::absorb`]), so what was read or written while the new range
    /// loaded is not lost, and the open composer is put back under the same hunk; where its hunk is gone, what was typed is saved as a
    /// note (listed as unanchored) rather than dropped. True when that is what became of the draft.
    pub fn fill_carrying(&mut self, loaded: Loaded, anchor: Option<&Anchor>, left: Option<Left<'_>>) -> bool {
        let Loaded { change, patch, index, blobs, session, .. } = loaded;
        // The composer first, while the range it is in is still the view's.
        let mut put_back = None;
        let mut draft_saved = false;
        if let (Some(left), Some(compose)) = (left.as_ref(), self.compose)
            && let Some(place) = self.compose_place(compose)
        {
            if index.files.iter().any(|f| f.path == place.path && f.hunks.iter().any(|h| h.id == place.hunk_id)) {
                put_back = Some((compose, place));
            } else {
                draft_saved = matches!(self.compose_save(left.draft, left.now), Some(notes::Outcome::Created(_) | notes::Outcome::Updated(_)));
            }
        }
        let files = rune_kit::diff::parse(&patch);
        self.reveals = Reveals::new(&files);
        self.history.clear();
        self.new_lines.clear();
        self.light.borrow_mut().clear();
        self.columns = files.iter().flat_map(|f| f.hunks.iter().flat_map(|h| h.lines.iter())).map(|l| columns(&l.text)).max().unwrap_or(0);
        let last = files.iter().flat_map(|f| f.hunks.last().map(|h| h.new_start.max(h.old_start) + h.new_count.max(h.old_count))).max().unwrap_or(0);
        self.digits = (last.max(1).ilog10() + 1).max(3);
        self.diff = DiffState::new(files);
        for (f, file) in self.diff.files().to_vec().iter().enumerate() {
            let lock = index.files.iter().find(|x| x.path == file.path()).is_some_and(|x| x.is_lock);
            if rows::initially_collapsed(file, lock) {
                self.diff.set_collapsed(f, true);
            }
        }
        self.file_map = self.diff.files().iter().map(|file| index.files.iter().position(|x| x.path == file.path()).filter(|n| index.files[*n].hunks.len() == file.hunks.len())).collect();
        let (dir, coverage, walkthrough, notes) = match session {
            Some(s) => (Some(s.dir), s.coverage, s.walkthrough, s.notes),
            None => (None, CoverageFile::default(), None, NotesFile::default()),
        };
        self.cover = Cover::open(&index, coverage, dir.clone());
        self.notes = Notes::open(notes, dir);
        if let Some(left) = &left {
            self.cover.absorb(&index, left.cover, left.now);
            self.notes.absorb(left.notes, left.now);
        }
        self.install_walkthrough(walkthrough);
        self.selection = None;
        self.compose = None;
        self.panel = Panel::None;
        self.buffer = None;
        self.offer = false;
        self.was_read = None;
        self.rail = Rail::default();
        self.dwell.clear();
        self.started = false;
        self.load = if index.files.is_empty() { Load::Empty } else { Load::Ready };
        self.change = Some(change);
        self.index = Some(index);
        self.blobs = Some(blobs);
        self.tree_rebuild();
        if let Some((compose, place)) = put_back {
            self.compose = self.compose_placed(compose, &place);
        }
        self.rebuild_rows();
        self.cursor = anchor.and_then(|a| self.locate(a)).unwrap_or(0);
        // A change that is read when it opens offers nothing: the offer is for the hunk that completes it while it is being read.
        self.was_read = Some(self.all_read());
        draft_saved
    }

    pub fn fail(&mut self, message: String) {
        self.load = Load::Failed(message);
    }

    /// Whether there is a diff to read.
    pub fn ready_to_read(&self) -> bool {
        self.load == Load::Ready
    }

    // ---- coverage and the steps ---------------------------------------------------------------

    /// Whether line `i` of hunk `h` of file `f` has been seen.
    pub fn line_seen(&self, f: usize, h: usize, i: usize) -> bool {
        index_hunk(&self.index, &self.file_map, f, h).is_some_and(|(_, hunk)| self.cover.line_seen(hunk, i as u32))
    }

    /// A hunk's figures when it counts toward coverage: its changed lines seen and in all, and whether it is read.
    pub fn hunk_figures(&self, f: usize, h: usize) -> Option<HunkTally> {
        let (_, hunk) = index_hunk(&self.index, &self.file_map, f, h)?;
        self.cover.summary().hunks.get(&hunk.id).copied().filter(|t| t.countable && t.tally.lines_total > 0)
    }

    /// A file's figures when it counts (it has changed lines and is not a lock file, a deleted file or a binary one).
    pub fn file_figures(&self, f: usize) -> Option<Tally> {
        let path = self.diff.files().get(f)?.path();
        self.cover.summary().files.get(path).copied().filter(|t| t.lines_total > 0)
    }

    /// The change's changed lines seen and in all, and its hunks read and in all.
    pub fn total(&self) -> Tally {
        self.cover.summary().total
    }

    /// A changed line of a counted file that has not been seen yet.
    fn unseen(&self, f: u32, h: u32, i: u32) -> bool {
        index_hunk(&self.index, &self.file_map, f as usize, h as usize).is_some_and(|(file, hunk)| is_countable(file) && hunk.lines.get(i as usize).is_some_and(|l| l.is_changed()) && !self.cover.line_seen(hunk, i))
    }

    /// Looks at what is in view at `now` (the window's clock) and marks the changed lines that have been in view for
    /// `dwell` seconds. `active`: watching is allowed (the window is active, this view is in front in Review, nothing is
    /// open over it and a key has been pressed); when it is not, what was watched is forgotten, so the time starts
    /// again. True when coverage changed.
    pub fn watch(&mut self, active: bool, now: f64, dwell: f64) -> bool {
        if !active || !self.ready_to_read() {
            self.dwell.clear();
            return false;
        }
        let end = self.visible.end.min(self.rows.len());
        let in_view: Vec<dwell::Key> = self.rows[self.visible.start.min(end)..end]
            .iter()
            .filter_map(|row| match *row {
                Row::Line { f, h, i } if self.unseen(f, h, i) => Some((f, h, i)),
                _ => None,
            })
            .collect();
        self.dwell.observe(in_view, now);
        let mut by_hunk: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
        for (f, h, i) in self.dwell.take_due(now, dwell) {
            by_hunk.entry((f, h)).or_default().push(i);
        }
        let mut changed = false;
        for ((f, h), lines) in by_hunk {
            if let (Some(index), Some((file, hunk))) = (self.index.as_ref(), index_hunk(&self.index, &self.file_map, f as usize, h as usize)) {
                changed |= self.cover.mark_seen(index, file, hunk, &lines, now);
            }
        }
        changed
    }

    /// When the first line in view is due to be marked, on the window's clock.
    pub fn next_due(&self, dwell: f64) -> Option<f64> {
        self.dwell.next_due(dwell)
    }

    /// Forgets what was in view: the view lost the keyboard or the screen.
    pub fn unwatch(&mut self) {
        self.dwell.clear();
    }

    /// `m` marks the hunk under the cursor as read (or takes the mark off), `M` every hunk of its file; on a file's
    /// header both mean the file. A file that is not counted says so instead.
    pub fn mark(&mut self, whole_file: bool, now: f64) -> Result<(), String> {
        let Some(row) = self.row(self.cursor) else { return Ok(()) };
        let Some(file) = index_file(&self.index, &self.file_map, row.file()) else { return Ok(()) };
        if !is_countable(file) {
            return Err(format!("{} is not counted toward coverage", file.path));
        }
        let hunk = match row {
            Row::Hunk { h, .. } | Row::Line { h, .. } | Row::Saved { h, .. } | Row::Compose { h, .. } => Some(h as usize),
            Row::Bar { gap, .. } | Row::Ctx { gap, .. } => Some(gap as usize),
            Row::File(_) | Row::Note(_) | Row::Code { .. } => None,
        };
        let hunks: Vec<usize> = match hunk.filter(|_| !whole_file) {
            Some(h) => vec![h],
            None => (0..file.hunks.len()).collect(),
        };
        if let Some(index) = self.index.as_ref() {
            self.cover.toggle_marked(index, file, &hunks, now);
        }
        Ok(())
    }

    /// The steps of the session's walkthrough (none for a summary, or no walkthrough).
    pub fn steps(&self) -> &[Step] {
        steps::of(self.walkthrough.as_ref())
    }

    /// Whether Review shows the rail of steps.
    pub fn has_rail(&self) -> bool {
        self.mode == Mode::Review && self.ready_to_read() && !self.steps().is_empty()
    }

    /// How step `n`'s box in the rail looks.
    pub fn check_of(&self, n: usize) -> Check {
        match (self.steps().get(n), self.index.as_ref()) {
            (Some(step), Some(index)) => steps::check(step, index, &self.cover.file()),
            _ => Check::Open,
        }
    }

    /// How many changed lines of step `n`'s excerpt are still to be read, where its hunk is in the diff.
    pub fn unread_of(&self, n: usize) -> Option<usize> {
        steps::unread(self.steps().get(n)?, self.index.as_ref()?, &self.cover.file())
    }

    /// The step the cursor is in: the one the player is on (`walk.step`) when its excerpt holds the cursor's line, so Review and the
    /// player agree about the step when two overlap; else the step that owns the hunk under the cursor: the first on that hunk whose
    /// lines hold the cursor's line, else the first on the hunk; none when no step is on it (or the cursor is on a file's header).
    pub fn step_at_cursor(&self) -> Option<usize> {
        let (f, h, line) = match self.row(self.cursor)? {
            Row::Hunk { f, h } | Row::Saved { f, h, .. } | Row::Compose { f, h } => (f, h, None),
            Row::Line { f, h, i } => (f, h, Some(i)),
            Row::Bar { f, gap } | Row::Ctx { f, gap, .. } => (f, gap, None),
            Row::File(_) | Row::Note(_) | Row::Code { .. } => return None,
        };
        let (_, hunk) = index_hunk(&self.index, &self.file_map, f as usize, h as usize)?;
        let shown = self.steps().get(self.walk.step).filter(|s| s.hunk_id == hunk.id && line.is_some_and(|l| (s.line_start..=s.line_end).contains(&l)));
        if shown.is_some() {
            return Some(self.walk.step);
        }
        steps::owner(self.steps(), &hunk.id, line)
    }

    /// Moves the cursor to the first line of step `n`'s excerpt, unfolding its file when it is folded. The keyboard goes
    /// back to the diff. False when the step's hunk is not in this diff.
    pub fn show_step(&mut self, n: usize, tx: &mut Tx) -> bool {
        let Some(step) = self.steps().get(n).cloned() else { return false };
        let Some(f) = self.diff.file_index(&step.path) else { return false };
        let Some(h) = index_file(&self.index, &self.file_map, f).and_then(|file| file.hunks.iter().position(|h| h.id == step.hunk_id)) else { return false };
        if self.diff.collapsed(f) {
            self.diff.set_collapsed(f, false);
            self.rebuild_rows();
        }
        let (f, h) = (f as u32, h as u32);
        let at = self.rows.iter().position(|r| *r == Row::Line { f, h, i: step.line_start }).or_else(|| self.rows.iter().position(|r| *r == Row::Hunk { f, h }));
        let Some(at) = at else { return false };
        self.rail = Rail { focus: false, cursor: n };
        self.move_to(at, tx);
        true
    }

    /// `space s`: the keys go to the rail of steps, or back to the diff. Without a rail nothing moves.
    pub fn toggle_rail(&mut self) {
        if !self.has_rail() {
            return;
        }
        if !self.rail.focus {
            self.rail.cursor = self.step_at_cursor().unwrap_or(self.rail.cursor).min(self.steps().len() - 1);
        }
        self.rail.focus = !self.rail.focus;
    }

    /// `j` and `k` while the rail has the keys.
    pub fn rail_move(&mut self, down: bool, tx: &mut Tx) {
        let last = self.steps().len().saturating_sub(1);
        self.rail.cursor = if down { (self.rail.cursor + 1).min(last) } else { self.rail.cursor.saturating_sub(1) };
        tx.scroll_into_view(view::step_key(self.rail.cursor));
    }

    // ---- rows ---------------------------------------------------------------------

    fn rebuild_rows(&mut self) {
        let before = self.rows.get(self.cursor).copied();
        self.rebuild_rows_keeping(before);
    }

    /// [`ChangeView::rebuild_rows`] with the cursor kept on `before` (`None`: on its place in the list). While the file buffer
    /// is open the diff's rows are not the ones drawn: they are laid out again when it closes.
    pub(super) fn rebuild_rows_keeping(&mut self, before: Option<Row>) {
        if self.defer_rows() {
            return;
        }
        self.rows = rows::build_with(&self.diff, &self.reveals, &self.inserts());
        self.rows_rev += 1;
        if let Some(row) = before {
            self.cursor = rows::keep(&self.rows, row, self.cursor);
        }
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
    }

    pub fn row(&self, i: usize) -> Option<Row> {
        self.rows.get(i).copied()
    }

    /// Where the cursor's row is, by what is on it.
    pub fn anchor(&self) -> Option<Anchor> {
        let row = self.row(self.cursor)?;
        // A line of the file buffer is nowhere in the diff: the cursor that is remembered is the diff's, which waits.
        let file = self.diff.files().get(row.file())?;
        let path = file.path().to_owned();
        let hunks = file.hunks.len() as u32;
        Some(match row {
            Row::File(_) | Row::Note(_) | Row::Code { .. } => Anchor { path, hunk: None, line: None },
            Row::Hunk { h, .. } | Row::Saved { h, .. } | Row::Compose { h, .. } => Anchor { path, hunk: Some(h), line: None },
            Row::Line { h, i, .. } => Anchor { path, hunk: Some(h), line: Some(i) },
            Row::Bar { gap, .. } | Row::Ctx { gap, .. } => Anchor { path, hunk: Some(gap).filter(|g| *g < hunks), line: None },
        })
    }

    /// The row an anchor names, or its hunk's header, or its file's.
    pub fn locate(&self, a: &Anchor) -> Option<usize> {
        let f = self.diff.file_index(&a.path)? as u32;
        let find = |row: Row| self.rows.iter().position(|r| *r == row);
        let in_file = || find(Row::File(f));
        match (a.hunk, a.line) {
            (Some(h), Some(i)) => find(Row::Line { f, h, i }).or_else(|| find(Row::Hunk { f, h })).or_else(in_file),
            (Some(h), None) => find(Row::Hunk { f, h }).or_else(in_file),
            _ => in_file(),
        }
    }

    /// The title a hunk's header shows: the signature in the index (what git found above the hunk), else the kit's
    /// own reading of the same patch, else `path:line`.
    pub fn hunk_title(&self, f: usize, h: usize) -> String {
        let Some(file) = self.diff.files().get(f) else { return String::new() };
        let Some(hunk) = file.hunks.get(h) else { return String::new() };
        let section = self
            .index
            .as_ref()
            .and_then(|i| i.files.iter().find(|x| x.path == file.path()))
            .filter(|x| x.hunks.len() == file.hunks.len())
            .map_or(hunk.section.as_str(), |x| x.hunks[h].section.as_str());
        rows::hunk_title(section, file.path(), rows::hunk_line(file, hunk))
    }

    /// The words of a bar.
    pub fn bar_text(&self, f: usize, gap: usize) -> String {
        match self.diff.hidden(f, gap).unwrap_or(0) {
            1 => "1 unmodified line".to_owned(),
            n => format!("{n} unmodified lines"),
        }
    }

    /// The line numbers a bar stands for, in the muted words after its text: `17–37`, or `17` for one line.
    pub fn bar_range(&self, f: usize, gap: usize) -> String {
        match rows::bar_range(&self.diff, &self.reveals, f, gap) {
            Some((a, b)) if a == b => a.to_string(),
            Some((a, b)) => format!("{a}\u{2013}{b}"),
            None => String::new(),
        }
    }

    /// An unchanged line opened from a range, from the file's whole new text.
    pub fn ctx_text(&self, f: usize, new: u32) -> &str {
        let (Some(file), Some(lines)) = (self.diff.files().get(f), self.new_lines.get(&f)) else { return "" };
        let (Some(text), Some(&(a, b))) = (file.text(Side::New), lines.get((new as usize).wrapping_sub(1))) else { return "" };
        text.get(a as usize..b as usize).unwrap_or("")
    }

    /// What a row says, which is also what search looks through.
    pub fn text_of(&self, row: Row) -> Cow<'_, str> {
        let files = self.diff.files();
        match row {
            Row::File(f) => Cow::Borrowed(files[f as usize].path()),
            Row::Note(_) | Row::Compose { .. } => Cow::Borrowed(""),
            Row::Bar { f, gap } => Cow::Owned(self.bar_text(f as usize, gap as usize)),
            Row::Ctx { f, new, .. } => Cow::Borrowed(self.ctx_text(f as usize, new)),
            Row::Hunk { f, h } => Cow::Owned(self.hunk_title(f as usize, h as usize)),
            Row::Line { f, h, i } => Cow::Borrowed(files[f as usize].hunks[h as usize].lines[i as usize].text.as_str()),
            Row::Saved { n, .. } => Cow::Owned(self.notes.get(n as usize).map(|note| note.body.clone()).unwrap_or_default()),
            Row::Code { no } => Cow::Borrowed(self.buffer_text(no)),
        }
    }

    /// Syntax colours of line `i` of hunk `h` of file `f`, relative to the line's text.
    pub fn line_colours(&self, f: usize, h: usize, i: usize) -> Vec<Highlight> {
        let Some(file) = self.diff.files().get(f) else { return Vec::new() };
        let Some(lang) = file.language() else { return Vec::new() };
        let light = {
            let mut cache = self.light.borrow_mut();
            cache
                .entry((f, h))
                .or_insert_with(|| {
                    let lines = &file.hunks[h].lines;
                    let (mut old, mut new) = (String::new(), String::new());
                    let mut range = Vec::with_capacity(lines.len());
                    for l in lines {
                        let side = if l.kind == rune_kit::diff::LineKind::Removed { &mut old } else { &mut new };
                        let start = side.len();
                        side.push_str(&l.text);
                        range.push(start..side.len());
                        side.push('\n');
                        // A context line is on both sides.
                        if l.kind == rune_kit::diff::LineKind::Context {
                            old.push_str(&l.text);
                            old.push('\n');
                        }
                    }
                    Rc::new(Light { old: self.highlighter.highlight(Some(lang), &old), new: self.highlighter.highlight(Some(lang), &new), range })
                })
                .clone()
        };
        let line = &file.hunks[h].lines[i];
        let range = light.range[i].clone();
        // A removed line is the old text's; the rest are read from the new text, where context lines sit at the same offsets.
        let marks = if line.kind == rune_kit::diff::LineKind::Removed { &light.old } else { &light.new };
        slice(marks, range)
    }

    /// Syntax colours of an unchanged line opened from a range.
    pub fn ctx_colours(&self, f: usize, new: u32) -> Vec<Highlight> {
        let Some(file) = self.diff.files().get(f) else { return Vec::new() };
        let (Some(lang), Some(text), Some(lines)) = (file.language(), file.text(Side::New), self.new_lines.get(&f)) else { return Vec::new() };
        let Some(&(a, b)) = lines.get((new as usize).wrapping_sub(1)) else { return Vec::new() };
        let marks = self.highlighter.highlight(Some(lang), text);
        slice(&marks, a as usize..b as usize)
    }

    // ---- the cursor -----------------------------------------------------------------

    /// Puts the cursor on row `to` and keeps it in view with the margin.
    pub fn move_to(&mut self, to: usize, tx: &mut Tx) {
        let to = to.min(self.rows.len().saturating_sub(1));
        let from = self.cursor;
        self.cursor = to;
        self.show(from, tx);
    }

    /// Scrolls so the cursor has [`rows::SCROLL_MARGIN`] rows to spare in the direction it moved from `from`.
    fn show(&self, from: usize, tx: &mut Tx) {
        if self.rows.is_empty() {
            return;
        }
        let at = rows::margin_row(self.rows.len(), from, self.cursor);
        tx.scroll_into_view(view::row_key(self.rows[at]));
    }

    /// One motion of the buffer: where the cursor goes.
    fn motion(&self, act: Act) -> Option<usize> {
        let n = self.rows.len();
        let page = self.visible.len().max(2);
        Some(match act {
            Act::Down => rows::line_down(n, self.cursor),
            Act::Up => rows::line_up(n, self.cursor),
            Act::Top => 0,
            Act::Bottom => rows::to_bottom(n),
            Act::HalfDown => rows::half_page_down(n, self.cursor, page),
            Act::HalfUp => rows::half_page_up(n, self.cursor, page),
            Act::NextHunk => rows::next_hunk(&self.rows, self.cursor),
            Act::PrevHunk => rows::prev_hunk(&self.rows, self.cursor),
            Act::NextFile => rows::next_file(&self.rows, self.cursor),
            Act::PrevFile => rows::prev_file(&self.rows, self.cursor),
            _ => return None,
        })
    }

    // ---- folding and opening ------------------------------------------------------------

    /// `z a`, and `Enter` on a file's header: fold the cursor's file, or unfold it. The cursor stays on the file's
    /// header when it folds.
    pub fn toggle_file(&mut self, tx: &mut Tx) {
        let Some(row) = self.row(self.cursor) else { return };
        let f = row.file();
        if self.diff.files().get(f).is_none_or(|file| file.hunks.is_empty()) {
            return;
        }
        let folded = self.diff.collapsed(f);
        self.diff.set_collapsed(f, !folded);
        self.rebuild_rows();
        if let Some(i) = rows::file_row(&self.rows, f) {
            self.move_to(i, tx);
        }
    }

    /// What `z o` and `Enter` open under the cursor: the bar's lines, the code around a hunk, a folded file. `Err` has
    /// what has to be fetched first.
    pub fn open_at_cursor(&mut self, tx: &mut Tx) -> Result<bool, Want> {
        let Some(row) = self.row(self.cursor) else { return Ok(false) };
        let want = match row {
            Row::Bar { f, gap } => Want { file: f as usize, gap: gap as usize, how: Open::All },
            Row::Hunk { f, h } => Want { file: f as usize, gap: h as usize, how: Open::Around },
            Row::File(f) if self.diff.collapsed(f as usize) => {
                self.diff.set_collapsed(f as usize, false);
                self.rebuild_rows();
                if let Some(i) = rows::file_row(&self.rows, f as usize) {
                    self.move_to(i, tx);
                }
                return Ok(true);
            }
            _ => return Ok(false),
        };
        self.open(want).map(|_| true)
    }

    /// `z k` and `z j` on a bar: opens a chunk of its lines, up or down. `Err` has what has to be fetched first; `Ok(false)`:
    /// the cursor is not on a bar.
    pub fn open_chunk_at_cursor(&mut self, how: Open) -> Result<bool, Want> {
        let Some(Row::Bar { f, gap }) = self.row(self.cursor) else { return Ok(false) };
        self.open(Want { file: f as usize, gap: gap as usize, how }).map(|_| true)
    }

    /// Opens lines now when the file has its texts; else says what to fetch.
    pub fn open(&mut self, want: Want) -> Result<(), Want> {
        let Some(file) = self.diff.files().get(want.file) else { return Ok(()) };
        if !file.expandable() {
            return Err(want);
        }
        let hunks = file.hunks.len();
        let Want { file: f, gap, how } = want;
        let mut did = false;
        match how {
            Open::All => did |= self.expand(f, gap, Expand::All),
            Open::Around => {
                did |= self.expand(f, gap, Expand::Up);
                did |= self.expand(f, gap + 1, Expand::Down);
            }
            // After the last hunk there is nothing below to grow from: the kit would grow the same lines as `Down`.
            Open::Up if gap < hunks => did |= self.expand(f, gap, Expand::Up),
            Open::Up => {}
            Open::Down => did |= self.expand(f, gap, Expand::Down),
        }
        if did {
            let from = self.cursor;
            self.rebuild_rows();
            if self.cursor > from && self.cursor + rows::SCROLL_MARGIN >= self.visible.end {
                self.reveal = Some(from);
            }
        }
        Ok(())
    }

    fn expand(&mut self, f: usize, gap: usize, how: Expand) -> bool {
        let did = self.reveals.expand(&mut self.diff, f, gap, how);
        if did {
            self.history.push((f, gap, how));
        }
        did
    }

    /// File `file` read as two texts (the answer of a fetch): the file now holds them, and what was waiting opens.
    pub fn texts_arrived(&mut self, want: Want, texts: Result<(String, String), String>) -> Result<(), String> {
        let (old, new) = texts?;
        let Some(original) = self.diff.files().get(want.file) else { return Ok(()) };
        let opened = blobs::opened(original, &old, &new)?;
        let lines = line_offsets(&new);
        // The file's own lines can be wider, and number higher, than anything in a hunk.
        self.digits = self.digits.max((lines.len() as u32).max(1).ilog10() + 1);
        self.columns = self.columns.max(new.lines().map(columns).max().unwrap_or(0));
        let collapsed: Vec<bool> = (0..self.diff.files().len()).map(|f| self.diff.collapsed(f)).collect();
        let mut files: Vec<FileDiff> = self.diff.files().to_vec();
        files[want.file] = opened;
        self.diff.set_files(files);
        for (f, folded) in collapsed.into_iter().enumerate() {
            self.diff.set_collapsed(f, folded);
        }
        self.reveals = Reveals::new(self.diff.files());
        for (f, gap, how) in std::mem::take(&mut self.history) {
            self.expand(f, gap, how);
        }
        self.new_lines.insert(want.file, lines);
        self.light.borrow_mut().retain(|(f, _), _| *f != want.file);
        self.fetching.retain(|w| w.file != want.file);
        // What the person asked for, now that it can be done.
        let _ = self.open(want);
        self.rebuild_rows();
        Ok(())
    }

    // ---- search ----------------------------------------------------------------------

    fn matches(&self) -> Vec<rows::Match> {
        rows::search_rows(self.rows.len(), |i| self.text_of(self.rows[i]), &self.search.query)
    }

    /// `/`: the input opens; Escape will put things back as they are now.
    pub fn search_begin(&mut self) {
        self.search.origin = Some((self.cursor, self.search.query.clone(), self.search.at));
        self.search.open = true;
    }

    /// A key typed in the input: the cursor goes to the first match on or after the row `/` was pressed on.
    pub fn search_preview(&mut self, text: &str, tx: &mut Tx) {
        self.search.query = text.to_owned();
        let origin = self.search.origin.as_ref().map_or(self.cursor, |o| o.0);
        let found = self.matches();
        match rows::match_from(&found, origin) {
            Some(i) => self.land(found[i], tx),
            None => {
                self.search.at = None;
                self.move_to(origin, tx);
            }
        }
    }

    /// Enter: the query stays, the input closes. A query with no match puts the cursor back and says so.
    pub fn search_commit(&mut self, text: &str, tx: &mut Tx) -> Option<String> {
        let mut said = None;
        if !text.is_empty() && rows::match_from(&self.matches_for(text), 0).is_none() {
            said = Some(format!("No match for \u{201c}{text}\u{201d}"));
            if let Some((origin, ..)) = self.search.origin {
                self.move_to(origin, tx);
            }
        }
        self.search.query = text.to_owned();
        self.search.open = false;
        self.search.origin = None;
        said
    }

    fn matches_for(&self, text: &str) -> Vec<rows::Match> {
        rows::search_rows(self.rows.len(), |i| self.text_of(self.rows[i]), text)
    }

    /// Escape: the query, the match and the cursor go back to what they were.
    pub fn search_cancel(&mut self, tx: &mut Tx) {
        if let Some((cursor, query, at)) = self.search.origin.take() {
            self.search.query = query;
            self.search.at = at;
            self.move_to(cursor, tx);
        }
        self.search.open = false;
    }

    /// `n` and `N`: the next or previous match, wrapping round. A message when there is none.
    pub fn search_step(&mut self, forward: bool, tx: &mut Tx) -> Option<String> {
        if self.search.query.is_empty() {
            return Some("Nothing to repeat yet. Press / to search.".into());
        }
        let found = self.matches();
        let here = self.search.at.filter(|(row, _)| *row == self.cursor);
        let from = here.map_or((self.cursor, None), |(row, col)| (row, Some(col)));
        match rows::next_match(&found, from, forward) {
            Some(i) => {
                self.land(found[i], tx);
                None
            }
            None => Some(format!("No match for \u{201c}{}\u{201d}", self.search.query)),
        }
    }

    fn land(&mut self, m: rows::Match, tx: &mut Tx) {
        self.search.at = Some((m.row, m.col));
        self.move_to(m.row, tx);
    }

    /// The hits to tint in row `i`, and the column of the one the cursor is on.
    pub fn hits(&self, i: usize) -> (Vec<rows::Hit>, Option<usize>) {
        if self.search.query.is_empty() {
            return (Vec::new(), None);
        }
        let Some(row) = self.row(i) else { return (Vec::new(), None) };
        let here = self.search.at.filter(|(r, _)| *r == i).map(|(_, c)| c);
        (rows::find_in(&self.text_of(row), &self.search.query), here)
    }

    // ---- what the footer says ----------------------------------------------------------

    pub fn position(&self) -> String {
        rows::position(&self.diff, &self.rows, self.cursor)
    }

    /// The next useful key for what is under the cursor.
    pub fn hint(&self) -> &'static str {
        if self.compose.is_some() {
            return "Tab moves between the note, Add note and Cancel \u{b7} Escape cancels";
        }
        if self.buffer.is_some() {
            return match self.buffer_in_diff(self.cursor as u32 + 1) {
                Some(_) if self.search.query.is_empty() => "Enter jumps to this line in the diff · q back to the diff",
                _ if !self.search.query.is_empty() => "n next match · N previous · q back to the diff",
                _ => "j k move · / search · ] c next added line · q back to the diff",
            };
        }
        if self.selection.is_some() {
            return "j k stretch the selection · c writes a note on it · Escape clears it";
        }
        match self.row(self.cursor) {
            Some(Row::File(f)) if self.diff.collapsed(f as usize) => "Enter unfolds the file",
            Some(Row::File(_)) => "Enter folds the file · ] next file",
            Some(Row::Bar { .. }) => "Enter opens the collapsed lines",
            Some(Row::Hunk { .. }) => "Enter shows the code around it · c note on the hunk · ] c next hunk",
            Some(Row::Saved { .. }) => "e edits the note · d d deletes it",
            Some(Row::Line { .. }) if self.search.query.is_empty() => "j k move · c note · V select lines · / search · q closes the tab",
            Some(_) if !self.search.query.is_empty() => "n next match · N previous",
            Some(_) => "j k move · ] c next hunk · / search · q closes the tab",
            None => "",
        }
    }
}

/// Where each line of `text` starts and ends (bytes), as the kit splits lines.
fn line_offsets(text: &str) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, _) in text.match_indices('\n') {
        let end = if text[..i].ends_with('\r') { i - 1 } else { i };
        out.push((start as u32, end as u32));
        start = i + 1;
    }
    if start < text.len() {
        out.push((start as u32, text.len() as u32));
    }
    out
}

/// The highlights inside `range`, relative to its start.
fn slice(marks: &[Highlight], range: Range<usize>) -> Vec<Highlight> {
    let first = marks.partition_point(|(r, _)| r.end <= range.start);
    marks[first..]
        .iter()
        .take_while(|(r, _)| r.start < range.end)
        .map(|(r, p)| (r.start.max(range.start) - range.start..r.end.min(range.end) - range.start, *p))
        .filter(|(r, _)| !r.is_empty())
        .collect()
}

/// Columns a line takes with tabs stopping every four.
pub fn columns(line: &str) -> u32 {
    line.chars().fold(0, |col, c| if c == '\t' { col + 4 - col % 4 } else { col + 1 })
}

/// The rail of steps: whether it has the keys, and the step its cursor is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rail {
    pub focus: bool,
    pub cursor: usize,
}

/// What a view takes from the range it leaves when it refreshes (see [`ChangeView::fill_carrying`]): its coverage and notes, the text typed in
/// the composer that is open, and the window's clock at that moment.
pub struct Left<'a> {
    pub cover: &'a Cover,
    pub notes: &'a Notes,
    pub draft: &'a str,
    pub now: f64,
}

/// The index's file for the kit's file `f`, when it is the same file (found by path, with the same hunks).
fn index_file<'a>(index: &'a Option<DiffIndex>, map: &[Option<usize>], f: usize) -> Option<&'a DiffFile> {
    index.as_ref()?.files.get((*map.get(f)?)?)
}

/// The index's hunk for hunk `h` of the kit's file `f`.
fn index_hunk<'a>(index: &'a Option<DiffIndex>, map: &[Option<usize>], f: usize, h: usize) -> Option<(&'a DiffFile, &'a Hunk)> {
    let file = index_file(index, map, f)?;
    Some((file, file.hunks.get(h)?))
}

// ---- the window's side ---------------------------------------------------------------------------

/// The id the Changes tab has in the tab strip: no tab id the core makes has a colon (`tb` and 32 hex digits, a machine's `m/…`, the scenes'
/// `tab1`), so a handler told the id of a tab knows which it was. It is never in the model.
pub const CHANGES_TAB: &str = "rundr:changes";

/// One place in the selected space's tab strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A real tab of the space, by id.
    Tab(String),
    /// The Changes tab, which follows the real ones.
    Changes,
}

impl Rundr {
    /// The selected space's id, when it has a Change view in front of its panes.
    pub fn change_front(&self) -> Option<&str> {
        let id = self.model.active.as_deref()?;
        self.ui.change.get(id).filter(|c| c.open && c.front).map(|_| id)
    }

    /// Whether the selected space has the view open, in front or behind: its Changes tab is in the strip.
    pub fn change_open(&self) -> bool {
        self.model.active.as_deref().and_then(|id| self.ui.change.get(id)).is_some_and(|c| c.open)
    }

    /// What the selected space's tab strip shows, left to right: the real tabs it draws (the ones put away stay out unless shown), then
    /// the Changes tab while the view is open.
    pub fn strip_places(&self) -> Vec<Place> {
        let Some(space) = self.model.active_space() else { return Vec::new() };
        let shown = space.active_tab().map(|t| t.id.as_str());
        let tabs = space.tabs.iter().filter(|t| t.settled.is_none() || Some(t.id.as_str()) == shown).map(|t| Place::Tab(t.id.clone()));
        tabs.chain(self.change_open().then_some(Place::Changes)).collect()
    }

    /// The place the strip shows as selected: the Changes tab while the view is in front, else the space's shown tab.
    pub fn strip_selected(&self) -> Option<Place> {
        if self.change_front().is_some() {
            return Some(Place::Changes);
        }
        self.model.active_tab().map(|t| Place::Tab(t.id.clone()))
    }

    /// Shows a place of the strip: a real tab (the view, if it was in front, goes behind it) or the Changes tab (the view comes to the front).
    pub fn show_place(&mut self, place: &Place, tx: &mut Tx) -> bool {
        match place {
            Place::Tab(id) => {
                if !self.model.select_tab(id) {
                    return false;
                }
                self.leave_change(tx);
                true
            }
            Place::Changes => self.open_change(None, tx).is_ok(),
        }
    }

    /// Whether keys go to the view: it is in front, nothing floats over it, and no input of its own (the search, the composer,
    /// the grep, the file picker) is typing.
    pub fn change_has_keys(&self) -> bool {
        self.overlays.is_empty() && !self.change_picker.is_open() && self.change_front().is_some_and(|id| self.changes.get(id).is_none_or(ChangeView::keys_free))
    }

    /// Whether the front view's rows in sight are being read: the window is active, nothing floats over the view, it is in
    /// Review with no search field open and nothing over the diff (a composer, a panel, the file buffer), and a key has been
    /// handled by it since it was opened (opening or restarting marks nothing).
    pub fn change_reading(&self) -> bool {
        self.window_active
            && self.overlays.is_empty()
            && !self.change_picker.is_open()
            && self.change_front().and_then(|id| self.changes.get(id)).is_some_and(|v| v.started && v.mode == Mode::Review && !v.search.open && !v.covered())
    }

    /// A space whose Change view cannot load: it is on another machine.
    pub fn change_is_remote(&self, space: &str) -> bool {
        self.machine_of(space).is_some_and(|m| !m.is_empty())
    }

    /// The figure on a space's sidebar chip: its changed lines seen and the lines that count. From its Change view when
    /// that has loaded (so it moves as it is read), else what was read of its session; none where there is nothing to read.
    pub fn change_figure(&self, space: &str) -> Option<Tally> {
        match self.changes.get(space) {
            Some(v) if v.ready_to_read() => Some(v.total()).filter(|t| t.lines_total > 0),
            _ => self.change_chips.get(space).and_then(|c| c.figure),
        }
    }

    /// What a space's row has in its chip slot: the figure of its change (see [`Rundr::change_figure`]) or, for a linked worktree that has
    /// commits its target lacks (not the commits ahead of its tracking branch: a pushed branch has none and still has work to review)
    /// and no session yet, the quiet "Review" that opens it. Not for a space with nothing to review, one on another machine, or one
    /// whose view has been made (its session is there then).
    pub fn change_entry(&self, space: &str) -> Option<Entry> {
        if let Some(t) = self.change_figure(space) {
            return Some(Entry::Figure(t));
        }
        if self.change_is_remote(space) || self.changes.contains_key(space) {
            return None;
        }
        let info = self.model.space(space).and_then(|sp| self.model.space_info(sp))?;
        let chip = self.change_chips.get(space)?;
        (info.linked && chip.session == Some(false)).then_some(Entry::Review)
    }

    /// The spaces on this computer whose chip is to be read: the space, its folder and the look at it the reading is for. Those with no
    /// chip yet, and those whose folder was looked at since their chip was read.
    pub(super) fn chips_to_read(&self) -> Vec<(String, String, u64)> {
        self.model
            .spaces
            .iter()
            .filter(|sp| !self.change_is_remote(&sp.id) && self.model.space_info(sp).is_some())
            .filter_map(|sp| {
                let folder = self.folder_for(&sp.id);
                let look = self.change_looks.get(&folder).copied().unwrap_or(0);
                let stale = self.change_chips.get(&sp.id).is_none_or(|c| c.look != look);
                stale.then(|| (sp.id.clone(), folder, look))
            })
            .collect()
    }

    /// Reads the change of each space that [`Rundr::chips_to_read`] names, once, off the UI thread.
    fn probe_chips(&mut self) {
        if crate::scenes::requested() {
            return;
        }
        let wants = self.chips_to_read();
        let root = crate::settings::home_dir().join("explain");
        for (id, folder, look) in wants {
            // What was read before stays until the new reading lands, so the chip does not blink at each look.
            self.change_chips.entry(id.clone()).and_modify(|c| c.look = look).or_insert(Chip { look, session: None, figure: None });
            let root = root.clone();
            self.host.spawn("rundr-change-chip", move |host: Host| {
                let probed = probe_session(Path::new(&folder), &root);
                host.post(move |s: &mut Rundr, _tx: &mut Tx| {
                    if let Some(chip) = s.change_chips.get_mut(&id).filter(|c| c.look == look) {
                        chip.session = probed.map(|p| p.session);
                        chip.figure = probed.and_then(|p| p.figure);
                    }
                });
            });
        }
    }

    /// Opens the Change view of `space` (default: the selected one) and brings it in front.
    pub fn open_change(&mut self, space: Option<String>, tx: &mut Tx) -> Result<(), String> {
        let id = space.or_else(|| self.model.active.clone()).ok_or("no space to show a change for")?;
        if self.model.space(&id).is_none() {
            return Err(format!("no space {id:?}"));
        }
        self.model.active = Some(id.clone());
        let ui = self.ui.change.entry(id.clone()).or_default();
        let was_front = ui.open && ui.front;
        (ui.open, ui.front) = (true, true);
        // Opening it marks nothing until a key is pressed in it.
        if !was_front && let Some(v) = self.changes.get_mut(&id) {
            v.started = false;
            v.unwatch();
        }
        self.ensure_change(&id);
        self.change_state_changed(tx);
        Ok(())
    }

    /// Closes the view: its tab leaves the strip and the real tab that was shown before it (the model's, which the view never changed) is back.
    pub fn close_change(&mut self, tx: &mut Tx) {
        let Some(id) = self.model.active.clone() else { return };
        if let Some(ui) = self.ui.change.get_mut(&id) {
            (ui.open, ui.front) = (false, false);
        }
        self.change_picker.close();
        if let Some(v) = self.changes.get_mut(&id) {
            v.seq.reset();
            v.search.open = false;
            v.reset_layers();
            v.unwatch();
            // The model stops with the view: closing it cancels a run that is going on, and says nothing.
            v.generation.run = None;
        }
        self.change_state_changed(tx);
    }

    /// Shows the space's real tab instead of the view; the view stays open, its tab still in the strip, and pressing that tab brings it back.
    pub fn leave_change(&mut self, tx: &mut Tx) {
        let Some(id) = self.model.active.clone() else { return };
        if self.ui.change.get(&id).is_some_and(|c| c.front) {
            if let Some(ui) = self.ui.change.get_mut(&id) {
                ui.front = false;
            }
            self.change_picker.close();
            if let Some(v) = self.changes.get_mut(&id) {
                v.seq.reset();
                v.search.open = false;
                v.reset_layers();
                v.unwatch();
            }
            self.change_state_changed(tx);
        }
    }

    /// The window changed what it shows: the keyboard goes to the panes or away from them, and ui.json says so.
    fn change_state_changed(&mut self, tx: &mut Tx) {
        self.save_ui();
        self.follow_focus(tx);
    }

    /// Makes sure a view exists for an open space and is loading, when it can: this computer's spaces only.
    pub fn ensure_change(&mut self, id: &str) {
        // One that is loading or ready stays (its range is pinned); one that failed or was empty is read again.
        if self.changes.get(id).is_some_and(|v| matches!(v.load, Load::Loading | Load::Ready)) {
            return;
        }
        if self.change_is_remote(id) || self.model.space(id).is_none() {
            return;
        }
        self.change_loads += 1;
        let load_id = self.change_loads;
        self.changes.insert(id.to_owned(), ChangeView::new(load_id));
        let folder = self.folder_for(id);
        let space = id.to_owned();
        let root = crate::settings::home_dir().join("explain");
        self.host.spawn("rundr-change", move |host: Host| {
            let loaded = load(Path::new(&folder), &root);
            host.post(move |s: &mut Rundr, _tx: &mut Tx| s.change_loaded(&space, load_id, loaded));
        });
    }

    /// The worker's answer: dropped when the view was asked again meanwhile.
    pub fn change_loaded(&mut self, space: &str, load_id: u64, loaded: Result<Loaded, String>) {
        let anchor = self.ui.change.get(space).and_then(|c| c.cursor.clone());
        let mode = self.ui.change.get(space).map(|c| c.mode);
        let Some(v) = self.changes.get_mut(space).filter(|v| v.load_id == load_id) else { return };
        let (mut warning, mut problem) = (None, None);
        let ready = loaded.is_ok();
        match loaded {
            Ok(loaded) => {
                warning = loaded.warning.clone();
                problem = loaded.session.as_ref().and_then(|s| s.walkthrough_problem.clone());
                v.fill(loaded, anchor.as_ref());
            }
            Err(message) => v.fail(message),
        }
        if let Some(mode) = mode {
            v.mode = mode;
        }
        if let Some(message) = warning {
            self.toast("Coverage will not be saved", message, true, None);
        }
        if let Some(message) = problem {
            self.toast("The walkthrough file could not be read", format!("{message}. The change opens without it; remove or fix the file to see it."), true, None);
        }
        // Every file at the head, for the file jump: read once per change, off the UI thread, so the picker has them when it opens.
        if ready {
            self.change_load_files(space);
        }
    }

    /// What the poll does for the view: loads one a restart left open, fires a held `]`, reads what stays in view, saves
    /// coverage and the cursor. True when the view changed (a held key fired, a load began, lines were read).
    pub fn poll_change(&mut self, tx: &mut Tx) -> bool {
        self.poll_change_at(tx.clock(), tx)
    }

    /// [`Rundr::poll_change`] at `now` on the window's clock.
    pub fn poll_change_at(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        self.probe_chips();
        changed |= self.change_generate_pump(tx);
        let open: Vec<String> = self.model.active.iter().filter(|id| self.ui.change.get(*id).is_some_and(|c| c.open && c.front) && !self.changes.contains_key(*id)).cloned().collect();
        for id in open {
            self.ensure_change(&id);
            changed = true;
        }
        // A view that is not in front is not being read, and when it comes back nothing is marked until a key is pressed in it.
        let front = self.change_front().map(str::to_owned);
        for v in self.changes.iter_mut().filter(|(id, _)| front.as_deref() != Some(id.as_str())).map(|(_, v)| v) {
            v.started = false;
            v.unwatch();
            v.walk.pause(now);
            v.walk.unwatch();
            v.pan.forget();
        }
        if let Some(id) = front {
            let fired = self.changes.get_mut(&id).and_then(|v| v.seq.lapse(now));
            if let Some(act) = fired {
                self.change_act(act, tx);
                changed = true;
            }
            if let Some(due) = self.changes.get(&id).and_then(|v| v.seq.due()) {
                tx.wake_at(due);
            }
            // What stays in view long enough is read, while the view is being read (`change_reading`).
            let reading = self.change_reading();
            if let Some(v) = self.changes.get_mut(&id) {
                let dwell = dwell::line_secs();
                changed |= v.watch(reading, now, dwell);
                if v.ready_to_read() {
                    v.watch_offer();
                }
                if let Some(due) = v.next_due(dwell) {
                    tx.wake_at(due);
                }
            }
            let watching = self.change_watching_walk();
            if let Some(v) = self.changes.get_mut(&id) {
                changed |= v.walk_tick(watching, now, tx);
                // The lines Review picked out after "Open in Review" are let go of when their moment is over.
                if let Some(e) = v.emphasis {
                    if now >= e.until {
                        v.emphasis = None;
                        v.rows_rev += 1;
                        changed = true;
                    } else {
                        tx.wake_at(e.until);
                    }
                }
            }
            self.walk_follow(&id, tx);
            changed |= self.pan_poll(&id, now, tx);
            changed |= self.change_tree_follow(&id, tx);
        }
        self.change_save(now, tx);
        if let Some(at) = self.change_dirty
            && now >= at + CURSOR_SAVE_AFTER
        {
            self.change_dirty = None;
            self.save_ui();
        }
        changed
    }

    /// Writes the cursor and mode of the front view into `ui.change`, to be saved a moment later.
    fn change_remember(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        self.change_tree_follow(&id, tx);
        let Some(v) = self.changes.get_mut(&id) else { return };
        // Lines opened above the cursor (a bar's down button) push its row down, maybe out of the window.
        if let Some(from) = v.reveal.take() {
            v.show(from, tx);
        }
        let (mode, cursor) = (v.mode, v.anchor());
        if let Some(ui) = self.ui.change.get_mut(&id) {
            if let Some(cursor) = cursor {
                ui.cursor = Some(cursor);
            }
            ui.mode = mode;
        }
        if self.change_dirty.is_none() {
            self.change_dirty = Some(tx.clock());
            tx.wake_after(std::time::Duration::from_secs_f64(CURSOR_SAVE_AFTER));
        }
    }

    /// Writes the coverage and the notes of the views whose debounce is over, and asks to be woken when the others' is.
    fn change_save(&mut self, now: f64, tx: &mut Tx) {
        let mut failed = Vec::new();
        for v in self.changes.values_mut() {
            if let Err(e) = v.cover.save_if_due(now) {
                failed.push(("coverage", e.to_string()));
            }
            if let Err(e) = v.notes.save_if_due(now) {
                failed.push(("notes", e.to_string()));
            }
            for at in [v.cover.save_at(), v.notes.save_at()].into_iter().flatten() {
                tx.wake_at(at);
            }
        }
        for (what, message) in failed {
            self.toast(format!("Could not save {what}"), message, true, None);
        }
    }

    /// Writes coverage and notes that are not written yet, at once: of every view (`all`: the app is quitting), or of the ones
    /// that are not in front (the view was closed, or its space left).
    pub fn change_flush(&mut self, all: bool) {
        let front = self.change_front().map(str::to_owned);
        let mut failed = Vec::new();
        for (id, v) in &mut self.changes {
            if !(all || front.as_deref() != Some(id.as_str())) {
                continue;
            }
            if let Err(e) = v.cover.flush() {
                failed.push(("coverage", e.to_string()));
            }
            if let Err(e) = v.notes.flush() {
                failed.push(("notes", e.to_string()));
            }
        }
        for (what, message) in failed {
            self.toast(format!("Could not save {what}"), message, true, None);
        }
    }

    /// A key for the front view: the sequences first, then the keymap. Whether it was used.
    pub fn change_key(&mut self, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        let used = self.change_key_used(ev, tx);
        // Once the view has used a key, what stays on screen is read.
        if used && let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.started = true;
        }
        used
    }

    /// The sequencer's share of a key: sequences it completes run, and whether the key was used (held as the start of one, completed
    /// one, or swallowed after `space`). The file tree feeds it too, so `space t` works from inside it.
    pub(super) fn change_sequence(&mut self, id: &str, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        if let Some(token) = keys::token_of(ev)
            && let Some(v) = self.changes.get_mut(id).filter(|v| v.ready_to_read() && v.mode == Mode::Review)
        {
            let fed = v.seq.feed(&token, tx.clock());
            if let Some(due) = v.seq.due() {
                tx.wake_at(due);
            }
            for act in fed.fired {
                self.change_act(act, tx);
            }
            return fed.taken;
        }
        false
    }

    fn change_key_used(&mut self, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        use crate::keys::{Action, Focus};
        let Some(id) = self.change_front().map(str::to_owned) else { return false };
        if self.change_sequence(&id, ev, tx) {
            return true;
        }
        // Escape in the rail gives the keys back to the diff before it closes anything.
        if matches!(ev.key, rune::Key::Escape)
            && let Some(v) = self.changes.get_mut(&id).filter(|v| v.rail.focus)
        {
            v.rail.focus = false;
            return true;
        }
        let Some(binding) = self.keymap.find(ev, tx, Focus::Change).cloned() else { return false };
        match binding.action {
            // The player's keys are the player's: in Review (`w` apart, which is how Review gets back to it) they are not bound, so
            // the arrows and letters they use are left to whoever else wants them.
            Action::Command(name, args) if name == "change.walk" => {
                let here = args.get("to").and_then(|v| v.as_str()) == Some("here");
                let player = self.changes.get(&id).is_some_and(|v| v.mode == Mode::Walkthrough);
                if !(here || player) {
                    return false;
                }
                self.run(&name, args, tx);
                true
            }
            Action::Command(name, args) => {
                self.run(&name, args, tx);
                true
            }
            _ => false,
        }
    }

    /// Runs one motion or action on the front view.
    pub fn change_act(&mut self, act: Act, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        match self.changes.get(&id).map(|v| (v.ready_to_read(), v.mode)) {
            Some((true, Mode::Review)) => {}
            // In the player the same keys mean what the player's do (see `playback::WalkAct::of`).
            Some((true, Mode::Walkthrough)) => {
                if let Some(walk) = playback::WalkAct::of(act) {
                    self.walk_act(&id, walk, tx.clock(), tx);
                }
                return;
            }
            _ => return,
        }
        // The panels, the notes, the file buffer and a selection take their own keys first.
        if self.change_layer_act(&id, act, tx) {
            self.change_remember(tx);
            return;
        }
        let mut toast: Option<(&str, String)> = None;
        let mut want = None;
        {
            let Some(v) = self.changes.get_mut(&id) else { return };
            match act {
                Act::SearchBegin => {
                    v.search_begin();
                    self.change_edit = TextEdit::new(v.search.query.clone());
                    self.change_edit.anchor = 0;
                    self.change_edit.focused = true;
                }
                Act::SearchNext | Act::SearchPrev => toast = v.search_step(act == Act::SearchNext, tx).map(|m| ("Search", m)),
                Act::FoldFile => v.toggle_file(tx),
                Act::MarkHunk | Act::MarkFile => {
                    if let Err(message) = v.mark(act == Act::MarkFile, tx.clock()) {
                        toast = Some(("Coverage", message));
                    }
                }
                Act::Rail => {
                    v.toggle_rail();
                    // The keys of the rail are the window's: the file tree gives its own back.
                    if v.rail.focus {
                        tx.blur();
                    }
                }
                Act::Down | Act::Up if v.rail.focus => v.rail_move(act == Act::Down, tx),
                Act::Activate if v.rail.focus => {
                    let n = v.rail.cursor;
                    v.show_step(n, tx);
                }
                Act::Open | Act::Activate => {
                    let on_file = matches!(v.row(v.cursor), Some(Row::File(f)) if !v.diff.collapsed(f as usize));
                    if act == Act::Activate && on_file {
                        v.toggle_file(tx);
                    } else if let Err(w) = v.open_at_cursor(tx) {
                        want = Some(w);
                    }
                }
                Act::OpenUp | Act::OpenDown => {
                    if let Err(w) = v.open_chunk_at_cursor(if act == Act::OpenUp { Open::Up } else { Open::Down }) {
                        want = Some(w);
                    }
                }
                motion => {
                    if let Some(to) = v.motion(motion) {
                        v.move_to(to, tx);
                    }
                }
            }
        }
        if let Some(w) = want {
            self.fetch_texts(&id, w, tx);
        }
        if let Some(v) = self.changes.get_mut(&id) {
            v.watch_offer();
        }
        if let Some((title, message)) = toast {
            self.toast(title, message, false, None);
        }
        self.change_remember(tx);
    }

    /// A press on row `i`: the cursor goes there, and a bar or a hunk's header opens.
    pub fn change_press(&mut self, i: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let mut want = None;
        {
            let Some(v) = self.changes.get_mut(&id) else { return };
            if i >= v.rows.len() {
                return;
            }
            if matches!(v.rows[i], Row::Compose { .. }) {
                return;
            }
            v.rail.focus = false;
            if matches!(v.rows[i], Row::Bar { .. } | Row::Hunk { .. }) {
                // What opens changes the rows: the row pressed is under the pointer, so nothing is scrolled to it first.
                v.cursor = i;
                if let Err(w) = v.open_at_cursor(tx) {
                    want = Some(w);
                }
            } else {
                v.move_to(i, tx);
            }
        }
        if let Some(w) = want {
            self.fetch_texts(&id, w, tx);
        }
        self.change_remember(tx);
    }

    /// A press on one of a bar's buttons: the cursor goes to the bar, and a chunk of its lines opens up or down, or all of them.
    pub fn change_open_bar(&mut self, f: usize, gap: usize, how: Open, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        let Some(i) = v.rows.iter().position(|r| *r == (Row::Bar { f: f as u32, gap: gap as u32 })) else { return };
        // The button is under the pointer: the cursor goes to its bar without scrolling to it, since the rows are about to change.
        v.cursor = i;
        v.rail.focus = false;
        if let Err(w) = v.open(Want { file: f, gap, how }) {
            self.fetch_texts(&id, w, tx);
        }
        self.change_remember(tx);
    }

    /// A press on a file header's chevron: fold or unfold that file.
    pub fn change_fold(&mut self, f: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        if let Some(i) = rows::file_row(&v.rows, f) {
            v.move_to(i, tx);
            v.toggle_file(tx);
        }
        self.change_remember(tx);
    }

    /// A press on a step of the rail: the cursor goes to the first line of its excerpt.
    pub fn change_step(&mut self, n: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if self.changes.get(&id).is_some_and(|v| v.mode == Mode::Walkthrough) {
            return self.walk_goto(n, tx);
        }
        let Some(v) = self.changes.get_mut(&id) else { return };
        let shown = v.show_step(n, tx);
        let step = v.steps().get(n).map(|s| s.title.clone()).unwrap_or_default();
        if !shown {
            self.toast("Step", format!("\u{201c}{step}\u{201d} is not in this diff."), true, None);
        }
        self.change_remember(tx);
    }

    /// Reads the two texts of the file `want` names: at once from a fixture, else off the UI thread.
    fn fetch_texts(&mut self, id: &str, want: Want, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id) else { return };
        if v.fetching.iter().any(|w| w.file == want.file) {
            return;
        }
        let (Some(blobs), Some(file)) = (v.blobs.clone(), v.diff.files().get(want.file)) else { return };
        let (old_path, path) = (file.old_path.clone().or_else(|| file.new_path.clone()).unwrap_or_default(), file.path().to_owned());
        if blobs.instant() {
            let texts = blobs.texts(&old_path, &path);
            self.texts_arrived(id, want, texts, tx);
            return;
        }
        v.fetching.push(want);
        let (space, load_id) = (id.to_owned(), v.load_id);
        self.host.spawn("rundr-change-blob", move |host: Host| {
            let texts = blobs.texts(&old_path, &path);
            host.post(move |s: &mut Rundr, tx: &mut Tx| {
                if s.changes.get(&space).is_some_and(|v| v.load_id == load_id) {
                    s.texts_arrived(&space, want, texts, tx);
                }
            });
        });
    }

    fn texts_arrived(&mut self, id: &str, want: Want, texts: Result<(String, String), String>, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id) else { return };
        let path = v.diff.files().get(want.file).map(|f| f.path().to_owned()).unwrap_or_default();
        match v.texts_arrived(want, texts) {
            Ok(()) => {
                if self.change_front() == Some(id) {
                    self.change_remember(tx);
                }
            }
            Err(message) => {
                v.fetching.retain(|w| w.file != want.file);
                self.toast(format!("Could not open {path}"), message, true, None);
            }
        }
    }

    /// `change.mode`: Walkthrough or Review.
    pub fn change_mode(&mut self, mode: Mode, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        self.change_picker.close();
        if let Some(v) = self.changes.get_mut(&id) {
            v.mode = mode;
            v.seq.reset();
            v.search.open = false;
            v.reset_layers();
            v.unwatch();
            v.walk.pause(tx.clock());
            v.walk.unwatch();
            v.pan.forget();
        }
        self.change_remember(tx);
    }

    /// A key typed in the search input changed its text.
    pub fn change_search_edited(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let text = self.change_edit.text.clone();
        if let Some(v) = self.changes.get_mut(&id) {
            v.search_preview(&text, tx);
        }
    }

    /// Enter in the search input.
    pub fn change_search_commit(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let text = self.change_edit.text.clone();
        let said = self.changes.get_mut(&id).and_then(|v| v.search_commit(&text, tx));
        if let Some(said) = said {
            self.toast("Search", said, false, None);
        }
        self.change_remember(tx);
    }

    /// Escape in the search input.
    pub fn change_search_cancel(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(v) = self.changes.get_mut(&id) {
            v.search_cancel(tx);
        }
        self.change_remember(tx);
    }

    /// The scroll viewport's rows, as the list reports them.
    pub fn change_visible(&mut self, space: &str, rows: Range<usize>) -> bool {
        match self.changes.get_mut(space) {
            // The sticky file header and the dwell both read it: the view runs again when it moves.
            Some(v) if v.visible != rows => {
                v.visible = rows;
                true
            }
            _ => false,
        }
    }
}

/// Seconds the cursor waits before it is written to ui.json.
const CURSOR_SAVE_AFTER: f64 = 0.5;
