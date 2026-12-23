//! The Changes view's model: what a change is, what has been read of it, the notes and threads on it, the sources it is read from, the walkthrough's state and the machines
//! over them (layer `model` of `docs/architecture.md`). Headless: nothing here draws or starts anything (the one thing it takes from the kit is the parsed diff, and the one item of `rune` it names is `Tx`, in the signatures of [`host::ChangeHost`]).
//!
//! The window (`app/src/change/`) holds one [`ChangeView`] per space and drives it; the features (`crates/features/*`) draw what they are given of it.

#![forbid(unsafe_code)]

pub mod bar;
pub mod blobs;
pub mod caveat;
pub mod splitview;
pub mod read;
pub mod playback;
pub mod overview;
pub mod diff;
pub mod diff_line;
pub mod codeview;
pub mod ask;
pub mod change;
pub mod commitpick;
pub mod commits;
pub mod count;
pub mod discuss;
pub mod files;
pub mod gate;
pub mod host;
pub mod instructions;
pub mod kinds;
pub mod layout;
pub mod layers;
pub mod note;
pub mod options;
pub mod rest;
pub mod safe;
pub mod sends;
pub mod since;
pub mod tellnotes;
pub mod tree;
pub mod cover;
pub mod dwell;
pub mod fixture;
pub mod fixture_commits;
pub mod fixture_caveats;
pub mod fixture_discuss;
pub mod fixture_mermaid;
pub mod fixture_overview;
pub mod fixture_rich;
pub mod fixture_split;
#[cfg(any(test, feature = "test-support"))]
pub mod fixture_stress;
pub mod fixture_ws;
pub mod generate;
pub mod ids;
pub mod notes;
pub mod notices;
pub mod parts;
pub mod place;
pub mod plan;
pub mod refresh;
pub mod request;
pub mod watcher;
pub mod reveal;
pub mod rows;
pub mod select;
pub mod shared;
pub mod split;
pub mod steps;
pub mod uncommitted;
pub mod walk;
pub mod words;

pub use change::{Change, Views};

use blobs::Blobs;
use cover::Cover;
use notes::Notes;
use rundr_explain::coverage::Tally;
use rundr_explain::model::{DiffFile, DiffIndex, Hunk, ResolvedChange};
use rundr_explain::{paths, store};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What the view shows besides the diff.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The request (its description, reviewers and checks) and the commits of the change on one page (see `overview`, `overview_view`): for
    /// every change, with a request or without one.
    Overview,
    /// The walkthrough player (see `walk`, `playback`, `player`): a lesson over the change's steps; a card instead where it has none.
    Walkthrough,
    #[default]
    Review,
}

impl Mode {
    pub fn parse(name: &str) -> Option<Mode> {
        match name {
            "overview" => Some(Mode::Overview),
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
    /// What else the load found out: see [`Extra`].
    pub extra: Extra,
}

/// What a load brings besides the diff and its session.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    /// Files shown as a row that says why their lines are not: a binary file, one over 2 MB, a nested repository (by path; only the uncommitted
    /// changes have any, see `rundr_explain::worktree`).
    pub notices: BTreeMap<String, String>,
    /// The files git marks `linguist-generated` (`rundr_explain::kinds::generated_by_attrs`).
    pub generated: BTreeSet<String>,
    /// The fingerprint of the working tree just before it was read (the uncommitted changes only): what a later look is compared with.
    pub print: Option<u64>,
}

/// Reads the change of the worktree at `folder` (runs git) and opens its session under `root`.
pub fn load(folder: &Path, root: &Path) -> Result<Loaded, String> {
    let change = rundr_explain::change::for_space(folder).map_err(|e| e.message().to_owned())?;
    let repo = Path::new(&change.repo_root);
    let (patch, index) = rundr_explain::diff::load(repo, &change.base, &change.head).map_err(|e| e.message)?;
    let blobs = Blobs::Git { repo: repo.to_owned(), base: change.base.clone(), head: change.head.clone() };
    // A range with no walkthrough of its own gets the lineage's latest one, re-fitted to this diff and marked stale where its lines moved or went. Best
    // effort: a copy that cannot be written leaves the range with none, as it was before.
    let _ = rundr_explain::lineage::carry(root, &change, &index);
    let (session, warning) = match store::open_session(root, &change, &index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    // The files git says are generated (`linguist-generated`): one `git check-attr`, which reads and writes nothing.
    let paths: Vec<&str> = index.files.iter().map(|f| f.path.as_str()).collect();
    let extra = Extra { generated: rundr_explain::kinds::generated_by_attrs(repo, &paths), ..Extra::default() };
    Ok(Loaded { change, patch, index, blobs, session, warning, extra })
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
/// review costs), not a repository, or git could not say. With `hide_ws` the figure leaves out the whitespace-only lines, as the view's does.
pub fn probe_session(folder: &Path, root: &Path, hide_ws: bool) -> Option<Probe> {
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
        .map(|((_, index), coverage)| {
            let excluded = if hide_ws { rundr_explain::coverage::excluded_lines(&index) } else { Default::default() };
            rundr_explain::coverage::summarize(&index, &coverage, &excluded).total
        })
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

/// How a press on a separator opens lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// The whole range of unchanged lines (a bar).
    All,
    /// A chunk of [`EXPAND_STEP`] lines of a range, the ones next to the hunk below it (a bar's up button). The range
    /// after the last hunk has no hunk below: it grows only downward.
    Up,
    /// A chunk of the lines next to the hunk above a range (a bar's down button).
    Down,
    /// Every range of unchanged lines of a file, whatever `gap` is (the Changes view's expand all).
    Every,
}

/// Opening lines of a file that has no texts yet: what to fetch, and what to do with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Want {
    pub file: usize,
    pub gap: usize,
    pub how: Open,
}

/// What `ui.json` keeps of a space's Change view.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangeUi {
    pub mode: Mode,
    pub cursor: Option<Anchor>,
    /// Whether the file tree beside the diff was shown or hidden by hand (see `tree`); by default it shows where there is room.
    #[serde(skip_serializing_if = "crate::tree::Pref::is_auto")]
    pub tree: crate::tree::Pref,
    /// The width the person dragged the tree's edge to (`tree::clamp_width`); none: the default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree_width: Option<f32>,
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
    pub origin: Option<Origin>,
}

/// The cursor, the query and the match the cursor was on when `/` was pressed.
type Origin = (usize, String, Option<(usize, usize)>);

/// What the poll last saw of the diff's scroll area (see [`gate`]): its offset, the rows' revision, the viewport's size and the cursor's row.
pub type ScrollSeen = (f32, u64, [f32; 2], usize);

/// Where each line of `text` starts and ends (bytes), as the kit splits lines.
pub fn line_offsets(text: &str) -> Vec<(u32, u32)> {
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

/// Columns a line takes with tabs stopping every four.
pub fn columns(line: &str) -> u32 {
    line.chars().fold(0, |col, c| if c == '\t' { col + 4 - col % 4 } else { col + 1 })
}

/// Where Review was opened from (see [`ChangeView::back`]): a step of the walkthrough, or the page of the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    Step(usize),
    Rest,
}

/// The rail of steps and the rest: whether it has the keys, the row its cursor is on (an index into [`ChangeView::rail_items`]: the steps come
/// first, so for a step it is the step's number) and which groups of the rest are open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rail {
    pub focus: bool,
    pub cursor: usize,
    pub open: BTreeSet<usize>,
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
pub fn index_file<'a>(index: &'a Option<DiffIndex>, map: &[Option<usize>], f: usize) -> Option<&'a DiffFile> {
    index.as_ref()?.files.get((*map.get(f)?)?)
}

/// The index's hunk for hunk `h` of the kit's file `f`.
pub fn index_hunk<'a>(index: &'a Option<DiffIndex>, map: &[Option<usize>], f: usize, h: usize) -> Option<(&'a DiffFile, &'a Hunk)> {
    let file = index_file(index, map, f)?;
    Some((file, file.hunks.get(h)?))
}
