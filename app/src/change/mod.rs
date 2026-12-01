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
//! - One commit at a time: the view shows All changes or one commit of the range ([`commits`]: the sources, their sessions, the credit that adds up
//!   between them; [`commitpick`]: the picker and the card Walkthrough mode shows in a commit's view).
//!
//! Why the app draws the rows itself: the kit's `DiffView` names a hunk by its `@@` numbers, draws no header at all where
//! no lines are folded above a hunk, folds unchanged lines into a bar that cannot be re-worded, has no cursor and
//! tints no search hits, and its rows are private to it. The kit still holds everything else: the parsed files, which are
//! collapsed, how many lines of each unchanged range are hidden and the expansion of them (`DiffState::expand`).

pub mod blobs;
pub mod caveat;
pub mod commitpick;
pub mod commits;
pub mod cover;
pub mod discuss;
pub mod discussview;
pub mod ask;
pub mod askview;
pub mod diagram;
pub mod dwell;
pub mod fence;
pub mod files;
pub mod gate;
pub mod header;
pub mod instructions;
pub mod fixture_caveats;
pub mod fixture;
pub mod fixture_discuss;
pub mod fixture_commits;
pub mod fixture_mermaid;
pub mod fixture_split;
pub mod fixture_ws;
pub mod generate;
pub mod genview;
pub mod grammar;
pub mod keys;
pub mod layers;
pub mod layout;
pub mod note;
pub mod notes;
pub mod pan;
pub mod mermaid;
pub mod mermaid_view;
pub mod panels;
pub mod plan;
pub mod playback;
pub mod player;
pub mod read;
pub mod readview;
pub mod reveal;
pub mod rest;
pub mod restview;
pub mod refresh;
pub mod stale;
pub mod notices;
pub mod request;
pub mod options;
pub mod overview;
pub mod fixture_overview;
pub mod overview_view;
pub mod next;
pub mod rows;
pub mod select;
pub mod send;
pub mod sendview;
pub mod split;
pub mod splitrow;
pub mod splitview;
pub mod stack;
pub mod shared;
pub mod sizing;
pub mod steps;
pub mod tree;
pub mod treeview;
pub mod uncommitted;
pub mod kinds;
pub mod view;
pub mod walk;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tab_tests;
#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod ws_jump_tests;
#[cfg(test)]
mod split_tests;
#[cfg(test)]
pub(crate) mod entry_tests;
#[cfg(test)]
mod rest_tests;
#[cfg(test)]
mod stack_tests;
#[cfg(test)]
mod read_tests;
#[cfg(test)]
mod commits_tests;
#[cfg(test)]
mod ticks_tests;
#[cfg(test)]
mod overview_tests;
#[cfg(test)]
mod mermaid_tests;
#[cfg(test)]
mod instructions_tests;
#[cfg(test)]
mod uncommitted_tests;
#[cfg(test)]
mod notices_tests;
#[cfg(test)]
mod kinds_tests;
#[cfg(test)]
mod ask_tests;
#[cfg(test)]
mod discuss_tests;
#[cfg(test)]
mod send_tests;
#[cfg(test)]
mod grammar_tests;
#[cfg(test)]
mod gate_tests;

use crate::state::{Host, Rundr};
use blobs::Blobs;
use files::{Buffer, FileList, GrepState};
use keys::{Act, Sequencer};
pub use layers::Panel;
use note::Compose;
use notes::Notes;
use rows::{Quiet, Reveals, Row};
use select::Selection;
use split::Mates;
use cover::Cover;
use dwell::Dwell;
use rundr_explain::coverage::{HunkTally, Tally, Tick, is_countable};
use rundr_explain::whitespace::Ws;
use rundr_explain::kinds::{Kind, KindRule};
use rundr_explain::model::{CoverageFile, DiffFile, DiffIndex, Hunk, NotesFile, ResolvedChange, Step, Walkthrough};
use rundr_explain::{paths, store};
use steps::Check;
use rune::{TextEdit, Tx};
use rune_kit::diff::{DiffState, Expand, FileDiff, Side};
use rune_kit::syntax::{Highlight, Highlighter};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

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
    /// Every range of unchanged lines of a file, whatever `gap` is (the `next` view's expand all).
    Every,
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

/// What the poll last saw of the diff's scroll area (see [`gate`]): its offset, the rows' revision, the viewport's size and the cursor's row.
type ScrollSeen = (f32, u64, [f32; 2], usize);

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
    /// The prompt asking the agent about lines, or the list of agents it waits on ([`ask`]).
    pub ask: Option<ask::Ask>,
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
    /// Where "Open in Review" came from, while Review is where the person is: the Review step strip's "Back to step n" and the footer's `w` go
    /// back to it. Any change of mode lets go of it.
    pub back: Option<Back>,
    /// The narration's spans for a step, word and appearance: built again only when one of them changes.
    pub spans: RefCell<Option<player::Spans>>,
    /// The changed lines in view that are not seen yet, and since when.
    dwell: Dwell,
    /// A key has been handled by the view since it was opened: until then the player's dwell marks nothing.
    pub started: bool,
    /// The person has moved in the diff since Review was entered (a motion key, or the wheel): until then nothing is seen by dwell. Gone again when
    /// the mode changes, the source changes, something opens over the diff, or a header or a link is pressed (see [`ChangeView::forget_movement`]).
    pub moved: bool,
    /// Where the diff's scroll area is scrolled to, as the last frame reported it, and where the poll last saw it: a change of it that no key, press or
    /// rebuild of the rows explains is the wheel or a trackpad, which is movement.
    pub scroll_y: Rc<Cell<f32>>,
    scroll_seen: Cell<Option<ScrollSeen>>,
    /// Until when (the window's clock) a change of the scroll is taken to be this view's own doing: a key was handled or a row was pressed, and the
    /// view scrolls to the cursor, with a spring.
    scroll_ours: Cell<f64>,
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
    /// "Hide whitespace changes" is on (`settings.json`'s `change_hide_whitespace`, set by the window: see `options`). A display filter over
    /// the rows and the figures; the diff, the hunk ids, the notes and the stored coverage are the same either way.
    pub hide_ws: bool,
    /// Long lines wrap inside the text column (`settings.json`'s `change_wrap`, set by the window like [`ChangeView::hide_ws`]): rows are as
    /// tall as their text and nothing scrolls sideways.
    pub wrap: bool,
    /// The diff's scroll viewport, width and height, as the last build of Review saw it: what the scroll margin and wrapped lines are counted in.
    pub scroll_box: Cell<[f32; 2]>,
    /// The most characters the `+N −M` of any file takes: what the block of figures on a file's header is as wide as.
    pub delta_chars: usize,
    /// What each line of each hunk is under that option (see [`rows::classify_kit`]), by the kit's file and hunk numbers.
    ws: Vec<Vec<Vec<Ws>>>,
    /// The hunks of whitespace-only changes that were opened by hand from their bar (by the kit's file and hunk numbers).
    ws_open: HashSet<(u32, u32)>,
    /// The diff is drawn in the split layout: `settings.json`'s `change_layout` says split and the diff column has room for two halves (see
    /// [`ChangeView::fit_layout`]). The stored choice is the window's; this is what it comes to at the width there is.
    pub split: bool,
    /// Which lines share a row in the split layout, while it is on (see [`split`]).
    mates: Mates,
    /// How far the code is scrolled sideways by `z l` and `z h`, in points (the wheel moves the same viewport; this is where the keys left it).
    pub xscroll: f32,
    /// What this view shows: the range, or one commit of it (see [`commits`]).
    pub source: commits::Source,
    /// While a commit is shown, the range's own view, parked here (see [`commits`]).
    pub parked: Option<Box<ChangeView>>,
    /// The range's commits, their sessions and where their lines come from; on the view of the range.
    pub commits: commits::Commits,
    /// The Overview page: the row with the cursor, the section the keys went to and where the last frame drew the page (see [`overview`]).
    pub overview: overview::State,
    /// The Read layout of Walkthrough mode: the page's cursor, what is lit, what is unfolded and where the last frame drew it (see `read`).
    pub read: read::State,
    /// The zoom of each diagram drawn from a fence of a step's narration or the description (see `mermaid_view`).
    pub mermaid: mermaid_view::Panes,
    /// The stale excerpts whose old text is shown, by (step, excerpt): see `stale`.
    pub stale_open: BTreeSet<(usize, usize)>,
    /// What is known of the working tree, on the range's view: the last look at it and how fresh the uncommitted changes shown are (see `uncommitted`).
    pub worktree: uncommitted::State,
    /// Files shown as a row that says why their lines are not (a binary file, one over 2 MB, a nested repository), by path: the uncommitted changes' own.
    pub notices: BTreeMap<String, String>,
    /// The person's own rules for what kind a file is (`settings.json`'s `change_kinds`), the files git marks `linguist-generated`, and the kind of each
    /// changed file by path (see `kinds`).
    pub kind_rules: Rc<Vec<KindRule>>,
    generated: BTreeSet<String>,
    kind_map: HashMap<String, Kind>,
    /// "Hide test files" is on (`settings.json`'s `change_hide_tests`, set by the window like [`ChangeView::hide_ws`]): the files of kind tests are not rows and not in the
    /// tree, and a bar at the end says how many (see `kinds`). They stay in every total.
    pub hide_tests: bool,
    /// The one hidden test file that is shown for this visit, because a jump went to it: it hides again when the cursor leaves it.
    visit: Option<String>,
    /// The request's existing discussion on this view's diff: its threads, where they sit among the rows and which are unfolded (see `discuss`).
    pub discuss: discuss::Threads,
    /// The `next` view's state: the code view's own copy of the diff and what it is brought up to date with (see `next`).
    pub next: next::State,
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
            ask: None,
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
            back: None,
            spans: RefCell::new(None),
            dwell: Dwell::default(),
            started: false,
            moved: false,
            scroll_y: Rc::new(Cell::new(0.0)),
            scroll_seen: Cell::new(None),
            scroll_ours: Cell::new(f64::NEG_INFINITY),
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
            hide_ws: false,
            wrap: false,
            scroll_box: Cell::new([0.0; 2]),
            delta_chars: 0,
            ws: Vec::new(),
            ws_open: HashSet::new(),
            split: false,
            mates: Mates::default(),
            xscroll: 0.0,
            source: commits::Source::default(),
            parked: None,
            commits: commits::Commits::default(),
            overview: overview::State::default(),
            read: read::State::default(),
            mermaid: mermaid_view::Panes::default(),
            stale_open: BTreeSet::new(),
            worktree: uncommitted::State::default(),
            notices: BTreeMap::new(),
            kind_rules: Rc::new(Vec::new()),
            generated: BTreeSet::new(),
            kind_map: HashMap::new(),
            hide_tests: false,
            visit: None,
            discuss: discuss::Threads::default(),
            next: next::State::default(),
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
        let Loaded { change, patch, index, blobs, session, extra, .. } = loaded;
        // Where threads sit is by the old range's numbers: they are placed again for the new one (`requests::discussion`).
        self.discuss_forget_places();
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
        self.ws = files.iter().map(|f| f.hunks.iter().map(rows::classify_kit).collect()).collect();
        self.ws_open.clear();
        self.diff = DiffState::new(files);
        self.delta_chars = self
            .diff
            .files()
            .iter()
            .map(|f| {
                let (adds, dels) = (f.additions(), f.deletions());
                let part = |n: usize| if n > 0 { 1 + n.to_string().len() } else { 0 };
                part(adds) + part(dels) + usize::from(adds > 0 && dels > 0)
            })
            .max()
            .unwrap_or(0);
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
        self.cover.set_excluded(&index, if self.hide_ws { rundr_explain::coverage::excluded_lines(&index) } else { Default::default() });
        if let Some(left) = &left {
            self.cover.absorb(&index, left.cover, left.now);
            self.notes.absorb(left.notes, left.now);
            // Which files were viewed: the same hunks, still viewed; other hunks, "Changed" (the digest the person saw stays in the coverage).
            if let Some(old) = self.index.as_ref() {
                self.cover.carry_files(old, left.cover, &index, left.now);
            }
        }
        // A file that is viewed (every hunk marked: the box, `M`, or `m` on each hunk) starts collapsed, as it was when it was ticked. A file read through by
        // dwell alone is not viewed and starts open.
        for f in 0..self.diff.files().len() {
            let file = &self.diff.files()[f];
            if self.cover.summary().ticks.get(file.path()) == Some(&Tick::Viewed) {
                self.diff.set_collapsed(f, true);
            }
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
        self.moved = false;
        self.scroll_seen.set(None);
        self.load = if index.files.is_empty() { Load::Empty } else { Load::Ready };
        self.change = Some(change);
        self.index = Some(index);
        self.blobs = Some(blobs);
        self.notices = extra.notices;
        self.generated = extra.generated;
        self.visit = None;
        self.recompute_kinds();
        self.tree_rebuild();
        if let Some((compose, place)) = put_back {
            self.compose = self.compose_placed(compose, &place);
        }
        self.rebuild_rows();
        self.cursor = anchor.and_then(|a| self.locate(a)).unwrap_or(0);
        // A change that is viewed when it opens offers nothing: the offer is for the file that completes it while it is being read.
        self.was_read = Some(self.all_viewed());
        draft_saved
    }

    pub fn fail(&mut self, message: String) {
        self.load = Load::Failed(message);
    }

    /// Whether there is a diff to read.
    pub fn ready_to_read(&self) -> bool {
        self.load == Load::Ready
    }

    /// How many files the rule before "viewed is explicit" counted as viewed and this one does not: files read through by dwell alone, never ticked
    /// (see `rundr_explain::coverage::read_through_unticked`). What the session's own coverage says, so a credit from a commit is not counted.
    pub fn unticked_reads(&self) -> usize {
        match self.index.as_ref() {
            Some(index) => rundr_explain::coverage::read_through_unticked(index, &self.cover.own(), &self.cover.excluded()).len(),
            None => 0,
        }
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

    /// A file that counts whose every changed line is whitespace only, while those are hidden: it has no figure of its own then, and its header
    /// says why instead of "not counted".
    pub fn file_quiet(&self, f: usize) -> bool {
        let Some(file) = index_file(&self.index, &self.file_map, f).filter(|file| is_countable(file)) else { return false };
        let all: Vec<(usize, usize)> = file.hunks.iter().enumerate().flat_map(|(h, hunk)| hunk.lines.iter().enumerate().filter(|(_, l)| l.is_changed()).map(move |(i, _)| (h, i))).collect();
        self.hide_ws && !all.is_empty() && all.iter().all(|(h, i)| self.quiet_class(f, *h, *i) != Ws::No)
    }

    /// The change's changed lines seen and in all, and its hunks read and in all.
    pub fn total(&self) -> Tally {
        self.cover.summary().total
    }

    /// A changed line of a counted file that has not been seen yet.
    fn unseen(&self, f: u32, h: u32, i: u32) -> bool {
        index_hunk(&self.index, &self.file_map, f as usize, h as usize)
            .is_some_and(|(file, hunk)| is_countable(file) && hunk.lines.get(i as usize).is_some_and(|l| l.is_changed()) && !self.cover.is_excluded(&hunk.id, i) && !self.cover.line_seen(hunk, i))
    }

    /// Looks at what is in view at `now` (the window's clock) and marks the changed lines that have been in view for
    /// `dwell` seconds. `active`: watching is allowed (the window is active, this view is in front in Review, nothing is
    /// open over it and a key has been pressed); when it is not, what was watched is forgotten, so the time starts
    /// again. True when coverage changed.
    pub fn watch(&mut self, active: bool, now: f64, dwell: f64) -> bool {
        let end = self.visible.end.min(self.rows.len());
        let rows: Vec<Row> = if active && self.ready_to_read() { self.rows[self.visible.start.min(end)..end].to_vec() } else { Vec::new() };
        self.watch_rows(&rows, active, now, dwell)
    }

    /// [`ChangeView::watch`] for the rows `rows` (Review's are the ones in its viewport; the Read layout's, those of the also-files it unfolded in
    /// place that are in its own).
    pub fn watch_rows(&mut self, rows: &[Row], active: bool, now: f64, dwell: f64) -> bool {
        if !active || !self.ready_to_read() {
            self.dwell.clear();
            return false;
        }
        // A split row holds two lines, and both are read with it.
        let in_view: Vec<dwell::Key> = rows
            .iter()
            .flat_map(|row| match *row {
                Row::Line { f, h, i } => [Some(i), self.mate(f as usize, h as usize, i as usize)].into_iter().flatten().filter(|&line| self.unseen(f, h, line)).map(|line| (f, h, line)).collect::<Vec<_>>(),
                _ => Vec::new(),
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

    /// `m` marks the hunk under the cursor as viewed (or takes the mark off); `M`, and `m` on a file's header, tick the file (see
    /// [`ChangeView::tick_file`]). A file that is not counted says so instead.
    pub fn mark(&mut self, whole_file: bool, now: f64, tx: &mut Tx) -> Result<(), String> {
        let Some(row) = self.row(self.cursor) else { return Ok(()) };
        let Some(file) = index_file(&self.index, &self.file_map, row.file()) else { return Ok(()) };
        if !is_countable(file) {
            return Err(format!("{} is not counted toward coverage", file.path));
        }
        let hunk = match row {
            Row::Hunk { h, .. } | Row::Ws { h, .. } | Row::Line { h, .. } | Row::Saved { h, .. } | Row::Thread { h, .. } | Row::Compose { h, .. } => Some(h as usize),
            Row::Bar { gap, .. } | Row::Ctx { gap, .. } => Some(gap as usize),
            Row::File(_) | Row::Note(_) | Row::Code { .. } | Row::HiddenTests { .. } => None,
        };
        match hunk.filter(|_| !whole_file) {
            Some(h) => {
                if let Some(index) = self.index.as_ref() {
                    self.cover.toggle_marked(index, file, &[h], now);
                }
                Ok(())
            }
            None => self.tick_file(row.file(), now, tx),
        }
    }

    /// What a file's box shows: `Viewed` when every hunk of it that counts is marked (lines seen by dwell never make one), `Changed` when the file
    /// was viewed and the range now has other hunks in it, none when it is not viewed or does not count.
    pub fn tick(&self, f: usize) -> Option<Tick> {
        let path = self.diff.files().get(f)?.path();
        self.cover.summary().ticks.get(path).copied()
    }

    /// The box of a file's header, or `M`: a file that is not viewed gets every hunk marked and is collapsed to its header (what is viewed is out of the
    /// way). A file that is viewed is unticked: the marks come off, the lines that were seen stay seen, and it is expanded. Not for a file that is
    /// not counted.
    pub fn tick_file(&mut self, f: usize, now: f64, tx: &mut Tx) -> Result<(), String> {
        let Some(file) = index_file(&self.index, &self.file_map, f) else { return Ok(()) };
        if !is_countable(file) {
            return Err(format!("{} is not counted toward coverage", file.path));
        }
        let untick = self.tick(f) == Some(Tick::Viewed);
        if let Some(index) = self.index.as_ref() {
            self.cover.set_file_viewed(index, file, !untick, now);
        }
        self.diff.set_collapsed(f, !untick);
        self.rebuild_rows();
        if let Some(i) = rows::file_row(&self.rows, f) {
            self.move_to(i, tx);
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
            (Some(step), Some(index)) => steps::check(step, index, &self.cover.file(), &self.cover.excluded()),
            _ => Check::Open,
        }
    }

    /// How far the walkthrough's steps are (see [`rundr_explain::coverage::steps_done`]): the steps that count and how many are done.
    pub fn steps_progress(&self) -> rundr_explain::coverage::StepsDone {
        match self.index.as_ref() {
            Some(index) => rundr_explain::coverage::steps_done(self.steps(), index, &self.cover.file(), &self.cover.excluded()),
            None => Default::default(),
        }
    }

    /// The steps that count and the ones of them that are done: "2 of 6 steps done".
    pub fn steps_done(&self) -> (usize, usize) {
        let p = self.steps_progress();
        (p.done, p.total)
    }

    /// How many steps that ask for a close look are not done yet.
    pub fn looks_left(&self) -> usize {
        self.steps_progress().looks_left
    }

    /// How many changed lines of step `n`'s excerpt are still to be read, where its hunk is in the diff.
    pub fn unread_of(&self, n: usize) -> Option<usize> {
        steps::unread(self.steps().get(n)?, self.index.as_ref()?, &self.cover.file(), &self.cover.excluded())
    }

    /// The step the cursor is in: the one the player is on (`walk.step`) when its excerpt holds the cursor's line, so Review and the
    /// player agree about the step when two overlap; else the step that owns the hunk under the cursor: the first on that hunk whose
    /// lines hold the cursor's line, else the first on the hunk; none when no step is on it (or the cursor is on a file's header).
    pub fn step_at_cursor(&self) -> Option<usize> {
        let (f, h, lines): (u32, u32, Vec<u32>) = match self.row(self.cursor)? {
            Row::Hunk { f, h } | Row::Ws { f, h } | Row::Saved { f, h, .. } | Row::Thread { f, h, .. } | Row::Compose { f, h } => (f, h, Vec::new()),
            // A row can hold two lines (a split row; a whitespace-only pair drawn as one): either may be the step's.
            Row::Line { f, h, i } => (f, h, self.row_lines(f as usize, h as usize, i)),
            Row::Bar { f, gap } | Row::Ctx { f, gap, .. } => (f, gap, Vec::new()),
            Row::File(_) | Row::Note(_) | Row::Code { .. } | Row::HiddenTests { .. } => return None,
        };
        let (_, hunk) = index_hunk(&self.index, &self.file_map, f as usize, h as usize)?;
        let holds = |s: &Step, l: &u32| steps::holds(s, &hunk.id, *l);
        if self.steps().get(self.walk.step).is_some_and(|s| lines.iter().any(|l| holds(s, l))) {
            return Some(self.walk.step);
        }
        let holding = lines.iter().find_map(|l| steps::owner(self.steps(), &hunk.id, Some(*l)).filter(|n| holds(&self.steps()[*n], l)));
        holding.or_else(|| steps::owner(self.steps(), &hunk.id, lines.first().copied()))
    }

    /// The step the strip names: [`Self::step_at_cursor`], or, with the cursor outside every step (on a file's header, in code no step quotes), the nearest
    /// step, by the rows between the cursor and where each step starts (its first live excerpt's hunk, or its file's header where the file is folded); the
    /// earlier of two as near. A walkthrough with steps always names one (the first, where none is in this diff), so the strip is never a blank band. The
    /// second is true where the step is the nearest and not the one the cursor is in.
    pub fn strip_step(&self) -> Option<(usize, bool)> {
        if let Some(n) = self.step_at_cursor() {
            return Some((n, false));
        }
        if self.steps().is_empty() {
            return None;
        }
        let mut at_hunk: std::collections::HashMap<(usize, usize), Vec<usize>> = std::collections::HashMap::new();
        let mut at_file: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
        for (n, step) in self.steps().iter().enumerate() {
            let Some(e) = step.live_excerpts().next() else { continue };
            let Some(f) = self.diff.file_index(e.path) else { continue };
            let Some(h) = index_file(&self.index, &self.file_map, f).and_then(|file| file.hunks.iter().position(|h| h.id == e.hunk_id)) else { continue };
            at_hunk.entry((f, h)).or_default().push(n);
            at_file.entry(f).or_default().push(n);
        }
        let mut best: Option<(usize, usize)> = None;
        let mut near = |steps: &[usize], row: usize| {
            let away = row.abs_diff(self.cursor);
            for &n in steps {
                if best.is_none_or(|(d, m)| away < d || (away == d && n < m)) {
                    best = Some((away, n));
                }
            }
        };
        let mut hunks_seen: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for (i, r) in self.rows.iter().enumerate() {
            if let Row::Hunk { f, h } | Row::Ws { f, h } = *r
                && let Some(steps) = at_hunk.get(&(f as usize, h as usize))
            {
                near(steps, i);
                hunks_seen.extend(steps);
            }
        }
        // A step whose file is folded has no hunk row: its file's header stands for it.
        for (i, r) in self.rows.iter().enumerate() {
            if let Row::File(f) = *r
                && let Some(steps) = at_file.get(&(f as usize))
            {
                let unseen: Vec<usize> = steps.iter().copied().filter(|n| !hunks_seen.contains(n)).collect();
                near(&unseen, i);
            }
        }
        Some((best.map_or(0, |(_, n)| n), true))
    }

    /// Moves the cursor to the row of the first line of step `n`'s excerpt (see [`ChangeView::reveal`]: its file unfolded, and, under "hide
    /// whitespace changes", the bar of a hunk of whitespace-only changes opened, so the excerpt is on screen: the person asked to see that code),
    /// the hunk's own row where the line has none. The keyboard goes back to the diff. False when the step's hunk is not in this diff.
    pub fn show_step(&mut self, n: usize, tx: &mut Tx) -> bool {
        let Some(step) = self.steps().get(n).cloned() else { return false };
        // The first excerpt that is still in the change: a stale one has no place in the diff.
        let Some(first) = step.live_excerpts().next().map(|e| (e.path.to_owned(), e.hunk_id.to_owned(), e.line_start)) else { return false };
        let Some(f) = self.diff.file_index(&first.0) else { return false };
        let Some(h) = index_file(&self.index, &self.file_map, f).and_then(|file| file.hunks.iter().position(|h| h.id == first.1)) else { return false };
        let Some(at) = self.reveal(f, h, Some(first.2)) else { return false };
        self.rail.focus = false;
        self.rail.cursor = n;
        self.move_to(at, tx);
        true
    }

    /// The row to put the cursor on for line `line` of hunk `h` of file `f` (the hunk's own row with none), after opening what hides it: a
    /// folded file unfolds, and a hunk folded to one bar of whitespace-only changes (`Row::Ws`) opens when a line of it is asked for, like a
    /// press on the bar does, so that the line is a row and is seen. A jump to a hunk itself lands on its bar. A line with no row of its own (the
    /// removed half of a whitespace-only pair, which is drawn with its added partner) is its partner's row; a line that is nowhere falls back to the
    /// hunk's row. `None` when the file or the hunk is not in the rows.
    pub(super) fn reveal(&mut self, f: usize, h: usize, line: Option<u32>) -> Option<usize> {
        self.diff.files().get(f)?;
        // A jump to a test file that is hidden shows it for this visit: the person asked for that code.
        self.show_hidden(f);
        if self.diff.collapsed(f) {
            self.diff.set_collapsed(f, false);
            self.rebuild_rows();
        }
        let (fu, hu) = (f as u32, h as u32);
        if line.is_some() && self.rows.contains(&Row::Ws { f: fu, h: hu }) {
            self.open_quiet(fu, hu);
        }
        line.and_then(|i| self.line_row(fu, hu, i)).or_else(|| self.hunk_row(fu, hu))
    }

    /// The row a hunk starts at: its header's, or, where the rows have no headers (the `next` view), the first row of its block.
    pub(super) fn hunk_row(&self, f: u32, h: u32) -> Option<usize> {
        self.rows.iter().position(|r| matches!(*r, Row::Hunk { f: rf, h: rh } | Row::Ws { f: rf, h: rh } if (rf, rh) == (f, h))).or_else(|| {
            if !self.next.on {
                return None;
            }
            self.rows.iter().position(|r| matches!(*r, Row::Line { f: rf, h: rh, .. } | Row::Saved { f: rf, h: rh, .. } | Row::Thread { f: rf, h: rh, .. } | Row::Compose { f: rf, h: rh } if (rf, rh) == (f, h)))
        })
    }

    /// `space s`: the keys go to the rail of steps, or back to the diff. Without a rail nothing moves.
    pub fn toggle_rail(&mut self) {
        if !self.has_rail() {
            return;
        }
        if !self.rail.focus {
            self.rail.cursor = self.step_at_cursor().unwrap_or(self.rail.cursor).min(self.rail_items().len().saturating_sub(1));
        }
        self.rail.focus = !self.rail.focus;
    }

    /// `j` and `k` while the rail has the keys.
    pub fn rail_move(&mut self, down: bool, tx: &mut Tx) {
        let items = self.rail_items();
        let last = items.len().saturating_sub(1);
        self.rail.cursor = if down { (self.rail.cursor + 1).min(last) } else { self.rail.cursor.saturating_sub(1) };
        if let Some(item) = items.get(self.rail.cursor) {
            tx.scroll_into_view(rest::rail_key(*item));
        }
    }

    // ---- rows ---------------------------------------------------------------------

    fn rebuild_rows(&mut self) {
        let before = self.rows.get(self.cursor).copied();
        self.rebuild_rows_keeping(before);
    }

    /// The hunks of whitespace-only changes that stay open while "hide whitespace changes" is on: the ones opened from their bar, and the one
    /// the selection is in.
    fn quiet_open(&self) -> HashSet<(u32, u32)> {
        let mut open = self.ws_open.clone();
        open.extend(self.selection.map(|s| (s.f, s.h)));
        open
    }

    /// "Hide whitespace changes" on or off for this view: the rows and the figures change, the diff and what is stored do not. True when it
    /// was another setting. Not before the change has loaded: the flag is all there is to set then, and the load reads it.
    pub fn set_hide_whitespace(&mut self, on: bool) -> bool {
        if self.hide_ws == on {
            return false;
        }
        self.hide_ws = on;
        self.ws_open.clear();
        if let Some(index) = self.index.as_ref() {
            self.cover.set_excluded(index, if on { rundr_explain::coverage::excluded_lines(index) } else { Default::default() });
            self.dwell.clear();
            self.rebuild_rows();
        }
        true
    }

    /// What line `i` of hunk `h` of file `f` is under "hide whitespace changes": [`Ws::No`] while the option is off and for a real change. A
    /// line that is not `No` is drawn as an unchanged line, is outside the totals, and, removed with a partner, has no row of its own.
    pub fn quiet_class(&self, f: usize, h: usize, i: usize) -> Ws {
        if !self.hide_ws {
            return Ws::No;
        }
        self.ws.get(f).and_then(|hunks| hunks.get(h)).and_then(|lines| lines.get(i)).copied().unwrap_or(Ws::No)
    }

    /// Whether line `i` of hunk `h` of file `f` is a removed line that is drawn together with its added partner: it has no row.
    pub fn line_hidden(&self, f: usize, h: usize, i: usize) -> bool {
        let removed = self.diff.files().get(f).and_then(|file| file.hunks.get(h)).and_then(|hunk| hunk.lines.get(i)).is_some_and(|l| l.kind == rune_kit::diff::LineKind::Removed);
        removed && matches!(self.quiet_class(f, h, i), Ws::Pair(_))
    }

    /// How many changed lines a folded hunk of whitespace-only changes holds (what its bar says).
    pub fn quiet_count(&self, f: usize, h: usize) -> usize {
        self.ws.get(f).and_then(|hunks| hunks.get(h)).map_or(0, |lines| lines.iter().filter(|w| **w != Ws::No).count())
    }

    /// The whitespace-only hunk bar `Enter`, `z o` or a press opens: its hunk shows as it is, a header and its lines.
    fn open_quiet(&mut self, f: u32, h: u32) {
        self.ws_open.insert((f, h));
        self.rebuild_rows();
    }

    /// [`ChangeView::rebuild_rows`] with the cursor kept on `before` (`None`: on its place in the list). While the file buffer
    /// is open the diff's rows are not the ones drawn: they are laid out again when it closes.
    pub(super) fn rebuild_rows_keeping(&mut self, before: Option<Row>) {
        if self.defer_rows() {
            return;
        }
        let open = self.quiet_open();
        let quiet = self.hide_ws.then_some(Quiet { classes: &self.ws, open: &open });
        self.mates = if self.split { Mates::build(self.diff.files(), self.hide_ws.then_some(self.ws.as_slice())) } else { Mates::default() };
        let hidden = self.hidden_files();
        self.rows = if self.next.on {
            rows::build_next(&self.diff, &self.reveals, &self.inserts(), quiet.as_ref(), self.split.then_some(&self.mates), &hidden)
        } else {
            rows::build_with(&self.diff, &self.reveals, &self.inserts(), quiet.as_ref(), self.split.then_some(&self.mates), &hidden)
        };
        self.rows_rev += 1;
        if let Some(row) = before {
            // A removed line whose row is its added partner's (the layout changed, or the pairs did) is that row.
            let row = match row {
                Row::Line { f, h, i } if !self.rows.contains(&row) => self.mate(f as usize, h as usize, i as usize).map_or(row, |m| Row::Line { f, h, i: m }),
                row => row,
            };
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
            Row::File(_) | Row::Note(_) | Row::Code { .. } | Row::HiddenTests { .. } => Anchor { path, hunk: None, line: None },
            Row::Hunk { h, .. } | Row::Ws { h, .. } | Row::Saved { h, .. } | Row::Thread { h, .. } | Row::Compose { h, .. } => Anchor { path, hunk: Some(h), line: None },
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
            (Some(h), Some(i)) => self.line_row(f, h, i).or_else(|| self.hunk_row(f, h)).or_else(in_file),
            (Some(h), None) => self.hunk_row(f, h).or_else(in_file),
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
            1 => "1 unchanged line".to_owned(),
            n => format!("{n} unchanged lines"),
        }
    }

    /// The words of a hunk's bar while its whitespace-only changes are hidden.
    pub fn ws_text(&self, f: usize, h: usize) -> String {
        match self.quiet_count(f, h) {
            1 => "whitespace only \u{b7} 1 line".to_owned(),
            n => format!("whitespace only \u{b7} {n} lines"),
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
            Row::Ws { f, h } => Cow::Owned(self.ws_text(f as usize, h as usize)),
            // A split row's two halves are one text for search (the old half's, a line break, the new half's): a match is on one side or the other
            // by where it is in it, and no query holds a line break.
            Row::Line { f, h, i } => {
                let lines = &files[f as usize].hunks[h as usize].lines;
                match self.mate(f as usize, h as usize, i as usize) {
                    Some(_) => {
                        let pair = self.pair_at(f as usize, h as usize, i);
                        let (old, new) = (pair.old.unwrap_or(i), pair.new.unwrap_or(i));
                        Cow::Owned(format!("{}\n{}", lines[old as usize].text, lines[new as usize].text))
                    }
                    None => Cow::Borrowed(lines[i as usize].text.as_str()),
                }
            }
            Row::Saved { n, .. } => Cow::Owned(self.notes.get(n as usize).map(|note| note.body.clone()).unwrap_or_default()),
            Row::Thread { t, .. } => Cow::Owned(self.discuss.text_of(t as usize)),
            Row::Code { no } => Cow::Borrowed(self.buffer_text(no)),
            Row::HiddenTests { n } => Cow::Owned(kinds::bar_text(n)),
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
        self.prune_visit();
        self.show(from, tx);
    }

    /// Scrolls so the cursor has [`rows::SCROLL_MARGIN`] rows to spare in the direction it moved from `from`.
    fn show(&self, from: usize, tx: &mut Tx) {
        if self.rows.is_empty() {
            return;
        }
        let (n, viewport) = (self.rows.len(), self.scroll_box.get()[1]);
        // Wrapped lines make tall rows: the margin gives way before the cursor's own row would scroll out of view.
        let at = if self.wrap && viewport > 0.0 { rows::margin_row_tall(n, from, self.cursor, viewport, |i| self.row_height(i)) } else { rows::margin_row(n, from, self.cursor) };
        // The scroll that follows is this view's own, not the wheel's (see `gate`).
        self.own_scroll(tx.clock());
        match self.next.on.then(|| self.next_key_of(at)).flatten() {
            Some(key) => tx.scroll_into_view(key),
            None => tx.scroll_into_view(view::row_key(self.rows[at])),
        }
    }

    /// How tall row `i` is, estimated: a file's header, a bar and a note are what they are drawn as, a line of code takes as many
    /// lines as its text wraps to in the text column (see [`rows::wrapped_lines`]). What is not laid out yet is only known this way.
    fn row_height(&self, i: usize) -> f32 {
        let Some(&row) = self.rows.get(i) else { return view::LINE_H };
        match row {
            Row::File(_) => view::FILE_H,
            Row::Bar { .. } | Row::Hunk { .. } | Row::Ws { .. } | Row::HiddenTests { .. } => view::BAR_H,
            Row::Note(_) => view::NOTE_H,
            Row::Saved { .. } | Row::Compose { .. } | Row::Thread { .. } => 3.0 * view::LINE_H,
            Row::Line { .. } | Row::Ctx { .. } | Row::Code { .. } => {
                let [width, _] = self.scroll_box.get();
                let bar = layout::bar_w(crate::settings::ChangeStyle::Fill);
                // A split row is as tall as the taller of its two halves, each wrapped in its own column.
                if self.drawn_split() && self.split_file(row.file()) {
                    let cols = (layout::split_text_w(view::ADV, self.gutter_digits(), bar, width) / view::ADV).floor().max(1.0) as usize;
                    let text = self.text_of(row);
                    return text.split('\n').map(|half| rows::wrapped_lines(half, cols)).max().unwrap_or(1) as f32 * view::LINE_H;
                }
                let text_w = width - layout::text_x(view::ADV, self.gutter_digits(), bar, layout::CELLS_UNIFIED) - layout::TRAIL;
                let cols = (text_w / view::ADV).floor().max(1.0) as usize;
                rows::wrapped_lines(&self.text_of(row), cols) as f32 * view::LINE_H
            }
        }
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
            Act::NextHunk if self.next.on => rows::next_hunk_start(&self.rows, self.cursor),
            Act::PrevHunk if self.next.on => rows::prev_hunk_start(&self.rows, self.cursor),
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
            Row::Ws { f, h } => {
                self.open_quiet(f, h);
                return Ok(true);
            }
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
            // Every range of the file (the next view's expand all).
            Open::Every => {
                for g in 0..=hunks {
                    did |= self.expand(f, g, Expand::All);
                }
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

    /// Where the cursor is: `file 3 of 26 · hunk 7 of 41 · line 212`, and, in the split layout, when the search's match is on a changed pair's row, the
    /// side it is on (`· match on the old side`).
    pub fn position(&self) -> String {
        let mut place = rows::position(&self.diff, &self.rows, self.cursor, self.total().hunks_total as usize);
        if let (Some(Row::Line { f, h, i }), Some((row, col))) = (self.row(self.cursor), self.search.at)
            && row == self.cursor
            && !self.search.query.is_empty()
            && let Some(side) = self.match_side(f as usize, h as usize, i, col)
        {
            place.push_str(&format!(" \u{b7} match on the {} side", if side == Side::Old { "old" } else { "new" }));
        }
        place
    }

    /// The side a search match at byte `col` of the row's text is on, for a row that holds a changed pair (its text is the old half's, a line
    /// break and the new half's; see [`ChangeView::text_of`]).
    pub fn match_side(&self, f: usize, h: usize, i: u32, col: usize) -> Option<Side> {
        self.mate(f, h, i as usize)?;
        let old = self.pair_at(f, h, i).old?;
        let len = self.diff.files().get(f)?.hunks.get(h)?.lines.get(old as usize)?.text.len();
        Some(if col <= len { Side::Old } else { Side::New })
    }

    /// The keys worth showing for what is under the cursor: at most three, the most useful first, never a key that does nothing here (the footer
    /// adds "? all keys" after them: four in all, at most). After "Open in Review" the first is the way back (`w`), until the view's mode changes.
    /// Nothing while the composer is open: its card says its own keys.
    pub fn hints(&self) -> Vec<String> {
        let mut hints: Vec<String> = self.row_hints().into_iter().map(str::to_owned).collect();
        if let (Some(back), false, false, false) = (self.back, hints.is_empty(), self.selection.is_some(), self.buffer.is_some()) {
            hints.insert(
                0,
                match back {
                    Back::Step(n) => format!("w back to step {}", n + 1),
                    Back::Rest => "w back to the rest".to_owned(),
                },
            );
            hints.truncate(3);
        }
        hints
    }

    /// What the footer says on a screen that is neither Review nor the player: the Overview's own keys (`j` and `k` move its cursor along the rows that press,
    /// `Enter` presses the row it is on), nothing on a state screen, which has none.
    pub fn band_hints(&self) -> Vec<&'static str> {
        if self.mode != Mode::Overview {
            return Vec::new();
        }
        let mut hints = vec!["j k move"];
        if self.overview.cursor.is_some() {
            hints.push("Enter opens it");
        }
        hints
    }

    fn row_hints(&self) -> Vec<&'static str> {
        if self.ask_typing() {
            return vec!["Enter types the question into the agent's terminal", "Escape cancels"];
        }
        if self.compose.is_some() {
            return Vec::new();
        }
        if self.buffer.is_some() {
            return match self.buffer_in_diff(self.cursor as u32 + 1) {
                Some(_) if self.search.query.is_empty() => vec!["Enter jumps to this line in the diff", "q back to the diff"],
                _ if !self.search.query.is_empty() => vec!["n next match", "N previous", "q back to the diff"],
                _ => vec!["j k move", "/ search", "q back to the diff"],
            };
        }
        if self.selection.is_some() {
            return vec!["j k stretch the selection", "c writes a note on it", "Escape clears it"];
        }
        // A file that is not counted (a lock file, a deleted one) has nothing for `m` and `M` to mark: the footer says so while the cursor is in it, first.
        let uncounted = self.row(self.cursor).filter(|r| !matches!(r, Row::Code { .. } | Row::HiddenTests { .. } | Row::Note(_))).is_some_and(|r| index_file(&self.index, &self.file_map, r.file()).is_some_and(|file| !is_countable(file)));
        let mut hints: Vec<&'static str> = match self.row(self.cursor) {
            Some(Row::File(f)) if self.diff.collapsed(f as usize) => vec!["Enter expands the file", "] next file"],
            Some(Row::File(_)) => vec!["Enter collapses the file", "] next file", "M marks it viewed"],
            Some(Row::Bar { .. }) => vec!["Enter shows the unchanged lines", "z k above \u{b7} z j below"],
            Some(Row::Hunk { .. }) => vec!["Enter shows the code around it", "c note on the hunk", "] c next hunk"],
            Some(Row::Ws { .. }) => vec!["Enter opens the hunk", "every change in it is whitespace only"],
            Some(Row::Saved { .. }) => vec!["e edits the note", "d d deletes it"],
            Some(Row::Thread { .. }) => vec!["Enter shows or hides the replies", "] d next thread", "[ d previous"],
            Some(Row::Line { .. }) if self.search.query.is_empty() && uncounted => vec!["c note", "V select lines", "j k move"],
            Some(Row::Line { .. }) if self.search.query.is_empty() => vec!["c note", "m marks the hunk viewed", "V select lines"],
            Some(_) if !self.search.query.is_empty() => vec!["n next match", "N previous"],
            Some(_) => vec!["j k move", "] c next hunk", "/ search"],
            None => Vec::new(),
        };
        if uncounted {
            hints.insert(0, "not counted: m and M have nothing to mark");
            hints.truncate(3);
        }
        hints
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

/// `l` and `right` are `true`, `h` and `left` are `false`, with no modifier: what opens and closes a group of the rest in the rail.
fn rail_expand_key(ev: &rune::KeyEvent) -> Option<bool> {
    let m = ev.mods;
    if m.ctrl || m.alt || m.logo || m.shift {
        return None;
    }
    match &ev.key {
        rune::Key::Right => Some(true),
        rune::Key::Left => Some(false),
        rune::Key::Text(t) if t == "l" => Some(true),
        rune::Key::Text(t) if t == "h" => Some(false),
        _ => None,
    }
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
    /// The Files tab (`files`), after the Changes one.
    Files,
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
        tabs.chain(self.change_open().then_some(Place::Changes)).chain(self.files_open().then_some(Place::Files)).collect()
    }

    /// The place the strip shows as selected: the Changes tab while the view is in front, else the space's shown tab.
    pub fn strip_selected(&self) -> Option<Place> {
        if self.change_front().is_some() {
            return Some(Place::Changes);
        }
        if self.files_front().is_some() {
            return Some(Place::Files);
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
                self.leave_files(tx);
                true
            }
            Place::Changes => self.open_change(None, tx).is_ok(),
            Place::Files => self.open_files(None, tx).is_ok(),
        }
    }

    /// Whether keys go to the view: it is in front, nothing floats over it, and no input of its own (the search, the composer,
    /// the grep, the file picker) is typing.
    pub fn change_has_keys(&self) -> bool {
        !self.page.open && self.overlays.is_empty() && !self.change_picker.is_open() && !self.change_commits.is_open() && !self.change_menu_open() && !self.change_notices_showing() && self.change_front().is_some_and(|id| self.changes.get(id).is_none_or(ChangeView::keys_free))
    }

    /// Whether a dialog, the commit or file picker, the Diff options menu or the notices popover is open over the view: the footer's keys are not the ones that work then.
    pub fn change_floating(&self) -> bool {
        !self.overlays.is_empty() || self.change_picker.is_open() || self.change_commits.is_open() || self.change_menu_open() || self.change_notices_showing()
    }

    /// Whether the front view's rows in sight are being read: the window is active, nothing floats over the view, it is in
    /// Review with no search field open and nothing over the diff (a composer, a panel, the file buffer), and the person has moved in the diff since
    /// Review was entered (opening, a mode key, a source change, an overlay and a press on a header or a link are not movement: see `gate`).
    pub fn change_reading(&self) -> bool {
        self.window_active
            && !self.page.open
            && self.overlays.is_empty()
            && !self.change_picker.is_open()
            && !self.change_commits.is_open()
            && !self.change_menu_open()
            && !self.change_notices_showing()
            && self.change_front().and_then(|id| self.changes.get(id)).is_some_and(|v| v.moved && v.mode == Mode::Review && !v.search.open && !v.covered())
    }

    /// A space whose Change view cannot load: it is on another machine.
    pub fn change_is_remote(&self, space: &str) -> bool {
        self.machine_of(space).is_some_and(|m| !m.is_empty())
    }

    /// The figure on a space's sidebar chip: its changed lines seen and the lines that count. From its Change view when
    /// that has loaded (so it moves as it is read), else what was read of its session; none where there is nothing to read.
    pub fn change_figure(&self, space: &str) -> Option<Tally> {
        match self.changes.get(space) {
            Some(v) if v.all_ref().ready_to_read() => Some(v.all_ref().total()).filter(|t| t.lines_total > 0),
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
        let hide_ws = self.settings.change_hide_whitespace;
        for (id, folder, look) in wants {
            // What was read before stays until the new reading lands, so the chip does not blink at each look.
            self.change_chips.entry(id.clone()).and_modify(|c| c.look = look).or_insert(Chip { look, session: None, figure: None });
            let root = root.clone();
            self.host.spawn("rundr-change-chip", move |host: Host| {
                let probed = probe_session(Path::new(&folder), &root, hide_ws);
                let repo = rundr_explain::change::repo_key_of(Path::new(&folder));
                host.post(move |s: &mut Rundr, _tx: &mut Tx| {
                    if let Some(chip) = s.change_chips.get_mut(&id).filter(|c| c.look == look) {
                        chip.session = probed.map(|p| p.session);
                        chip.figure = probed.and_then(|p| p.figure);
                        s.instructions_note_repo(&id, repo);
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
        // One thing is in front: the Files pane goes behind.
        if let Some(f) = self.ui.files.get_mut(&id) {
            f.front = false;
        }
        // Opening it marks nothing until a key is pressed in it.
        if !was_front && let Some(v) = self.changes.get_mut(&id) {
            v.started = false;
            v.moved = false;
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
        self.change_commits.close();
        self.change_notices_open = false;
        if let Some(v) = self.changes.get_mut(&id) {
            v.seq.reset();
            v.search.open = false;
            v.reset_layers();
            v.unwatch();
            // The model stops with the view: closing it cancels a run that is going on, and says nothing.
            v.all_mut().generation.run = None;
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
            self.change_commits.close();
            self.change_notices_open = false;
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

    /// A view waiting for the answer to load `load_id`, with the window's settings in it: whitespace hidden or not, wrapped lines, test files hidden or not,
    /// the person's own kind rules and the layout.
    pub(super) fn change_fresh_view(&self, load_id: u64) -> ChangeView {
        let mut view = ChangeView::new(load_id);
        view.next.on = self.changes_next();
        view.hide_ws = self.settings.change_hide_whitespace;
        view.wrap = if view.next.on { self.settings.change_next_wrap } else { self.settings.change_wrap };
        view.hide_tests = self.settings.change_hide_tests;
        view.discuss.shown = self.settings.change_discussion;
        view.kind_rules = Rc::new(self.settings.change_kinds.clone());
        view.fit_layout(self.settings.change_layout, 0.0);
        view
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
        let view = self.change_fresh_view(load_id);
        self.changes.insert(id.to_owned(), view);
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
        // The rule changed: a file read through by dwell alone used to count as viewed. Said once per space, when a session that has one opens.
        if ready && self.changes.get(space).is_some_and(|v| v.unticked_reads() > 0) && self.change_told_viewed.insert(space.to_owned()) {
            self.toast("Files now count as viewed only when you tick them", "The lines you scrolled over stay seen.", false, None);
        }
        // Every file at the head, for the file jump: read once per change, off the UI thread, so the picker has them when it opens.
        if ready {
            self.change_load_files(space);
            self.change_load_commits(space);
            self.change_probe_uncommitted(space);
            self.instructions_read_for(space);
            self.sync_talks();
        }
    }

    /// What the poll does for the view: loads one a restart left open, fires a held `]`, reads what stays in view, saves
    /// coverage and the cursor. True when the view changed (a held key fired, a load began, lines were read).
    pub fn poll_change(&mut self, tx: &mut Tx) -> bool {
        self.poll_change_at(tx.clock(), tx)
    }

    /// [`Rundr::poll_change`] at `now` on the window's clock.
    pub fn poll_change_at(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.probe_chips();
        let mut changed = self.next_apply();
        changed |= self.change_generate_pump(tx);
        changed |= self.poll_uncommitted(now, tx);
        let open: Vec<String> = self.model.active.iter().filter(|id| self.ui.change.get(*id).is_some_and(|c| c.open && c.front) && !self.changes.contains_key(*id)).cloned().collect();
        for id in open {
            self.ensure_change(&id);
            changed = true;
        }
        // The layout the choice and the width come to (the file tree opened, the window resized, the rail appeared): the rows are made again.
        if self.change_fit_layouts() {
            changed = true;
            if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get(&id)) {
                v.show_cursor(tx);
            }
        }
        // A view that is not in front is not being read, and when it comes back nothing is marked until a key is pressed in it.
        let front = self.change_front().map(str::to_owned);
        for v in self.changes.iter_mut().filter(|(id, _)| front.as_deref() != Some(id.as_str())).map(|(_, v)| v) {
            v.started = false;
            v.moved = false;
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
            changed |= self.overview_poll(&id, tx);
            if let Some(due) = self.changes.get(&id).and_then(|v| v.seq.due()) {
                tx.wake_at(due);
            }
            self.change_gate(&id, now);
            // What stays in view long enough is read, while the view is being read (`change_reading`).
            let reading = self.change_reading();
            let read = self.walk_is_read();
            let reading_read = self.change_reading_read();
            if let Some(v) = self.changes.get_mut(&id) {
                let dwell = dwell::line_secs();
                // The Read layout reads the rows of the also-files it unfolded in place, by the same rule; Review reads the rows in its viewport.
                if read && v.mode == Mode::Walkthrough {
                    let rows = v.read_rows_in_view();
                    changed |= v.watch_rows(&rows, reading_read, now, dwell);
                } else {
                    changed |= v.watch(reading, now, dwell);
                }
                if v.ready_to_read() {
                    v.watch_offer();
                }
                if let Some(due) = v.next_due(dwell) {
                    tx.wake_at(due);
                }
            }
            let watching = self.change_watching_walk();
            if let Some(v) = self.changes.get_mut(&id) {
                changed |= v.walk_tick(read, watching, now, tx);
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
        // What was read or noted in a commit counts in All changes and the other way round: the credits are made again when either moved.
        for v in self.changes.values_mut() {
            changed |= v.all_mut().refresh_credits();
        }
        let play = !self.walk_is_read();
        for v in self.changes.values_mut() {
            changed |= v.next_sync(play);
        }
        if let Some(id) = self.change_front().map(str::to_owned) {
            self.next_walk_follow(&id, tx);
            self.next_buffer_follow(&id, tx);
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
        // What ui.json keeps is the range's: a commit's or the uncommitted changes' view is not restored by a restart, so its cursor and mode are not written over it.
        let commit = !v.on_range();
        if let Some(ui) = self.ui.change.get_mut(&id).filter(|_| !commit) {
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
        for top in self.changes.values() {
            // The range's view is parked under a commit's: what was read in either is written.
            for v in [Some(top), top.parked.as_deref()].into_iter().flatten() {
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
        for (id, top) in &self.changes {
            // The range's view parked under a commit's is not in front: what was done in it is written whatever `all` says.
            let parked = top.parked.as_deref().into_iter();
            let shown = (all || front.as_deref() != Some(id.as_str())).then_some(top);
            for v in parked.chain(shown) {
                if let Err(e) = v.cover.flush() {
                    failed.push(("coverage", e.to_string()));
                }
                if let Err(e) = v.notes.flush() {
                    failed.push(("notes", e.to_string()));
                }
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
            v.own_scroll(tx.clock());
        }
        used
    }

    /// The sequencer's share of a key: sequences it completes run, and whether the key was used (held as the start of one, completed
    /// one, or swallowed after `space`). The file tree feeds it too, so `space t` works from inside it.
    pub(super) fn change_sequence(&mut self, id: &str, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        let read = self.walk_is_read();
        if let Some(token) = keys::token_of(ev)
            && let Some(v) = self.changes.get_mut(id).filter(|v| {
                let ready = match v.mode {
                    Mode::Review => v.ready_to_read(),
                    Mode::Walkthrough => v.walk_ready(),
                    Mode::Overview => true,
                };
                ready && grammar::feeds(grammar::Place::of(v.mode, read), &token, !v.seq.pending().is_empty())
            })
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
        // `l` and `h` (or the arrows) open and close a group of the rest while the rail has the keys: elsewhere in Review they are bound to
        // nothing (they are the player's next and previous step).
        if let Some(open) = rail_expand_key(ev)
            && let Some(v) = self.changes.get_mut(&id).filter(|v| v.rail.focus && v.mode == Mode::Review)
        {
            v.rail_expand(open, tx);
            return true;
        }
        let Some(binding) = self.keymap.find(ev, tx, Focus::Change).cloned() else { return false };
        match binding.action {
            // The player's keys are the player's: in Review (`w` apart, which is how Review gets back to it) they are not bound, so
            // the arrows and letters they use are left to whoever else wants them.
            Action::Command(name, args) if name == "change.walk" => {
                let to = args.get("to").and_then(|v| v.as_str()).unwrap_or_default().to_owned();
                let Some(mode) = self.changes.get(&id).map(|v| v.mode) else { return false };
                // Each place has the player's keys it has (`grammar::walk_key`): in the Overview `o` opens the request in the browser, as "Open
                // request in browser" does; in Review only `w` (back to the player) is bound; the rest are the Walkthrough's.
                let place = grammar::Place::of(mode, self.walk_is_read());
                if grammar::walk_key(place, &to).is_none() {
                    return false;
                }
                if place == grammar::Place::Overview {
                    self.run("request.open", serde_json::json!({ "space": id }), tx);
                    return true;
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
        if self.change_ask_act(&id, act, tx) {
            return;
        }
        if act == Act::Notices {
            return self.change_notices_open_act();
        }
        // A key that means nothing in this place does nothing in it (see `grammar::honours`).
        let Some((place, ready)) = self.changes.get(&id).map(|v| (grammar::Place::of(v.mode, self.walk_is_read()), v.ready_to_read())) else { return };
        if !grammar::honours(place, act) {
            return;
        }
        // The next view's expand-all and collapse-all pair; the classic view has no such keys.
        if grammar::NEXT_ONLY.contains(&act) {
            if ready && self.changes.get(&id).is_some_and(|v| v.next.on) {
                self.next_fold_all(act == Act::ExpandAll, tx);
            }
            return;
        }
        // The source picker is the header's: `space c` opens it in every mode.
        if act == Act::OpenCommits && place != grammar::Place::Review {
            if ready {
                self.change_open_commits(&id);
            }
            return;
        }
        match self.changes.get(&id).map(|v| (v.ready_to_read(), v.mode)) {
            Some((true, Mode::Review)) => {}
            // In the player the same keys mean what the player's do (see `playback::WalkAct::of`).
            Some((true, Mode::Walkthrough)) => {
                if self.walk_is_read() {
                    return self.read_key(&id, act, tx);
                }
                if self.walk_rail_key(&id, act, tx) {
                    return;
                }
                if let Some(walk) = playback::WalkAct::of(act) {
                    self.walk_act(&id, walk, tx.clock(), tx);
                }
                return;
            }
            // The page of the request and the commits scrolls, whether or not the change loaded (see `overview`).
            Some((_, Mode::Overview)) => return self.overview_act(&id, act, tx),
            _ => return,
        }
        // The panels, the notes, the file buffer and a selection take their own keys first.
        if self.change_layer_act(&id, act, tx) {
            self.change_remember(tx);
            return;
        }
        // The `next` view's search is the code view's find (`next::find`).
        if self.next_search_act(act, tx) {
            return;
        }
        let mut toast: Option<(&str, String)> = None;
        let mut want = None;
        let mut show_tests = false;
        {
            let Some(v) = self.changes.get_mut(&id) else { return };
            v.heard(act, tx.clock());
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
                    // `M` (or `m` on a file's header) ticks the file and folds it, and the cursor goes on to the next file's header, so a pass over the
                    // files is `M M M`. A file that is not counted has nothing to mark: nothing happens and the footer says why (`ChangeView::hint`).
                    let whole = act == Act::MarkFile || matches!(v.row(v.cursor), Some(Row::File(_)));
                    let at = v.row(v.cursor).map(|r| r.file());
                    if v.mark(act == Act::MarkFile, tx.clock(), tx).is_ok() && whole && at.is_some_and(|f| v.tick(f) == Some(Tick::Viewed)) {
                        let next = rows::next_file(&v.rows, v.cursor);
                        v.move_to(next, tx);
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
                Act::Activate if v.rail.focus => v.rail_activate(tx),
                Act::NextLook | Act::PrevLook => {
                    if let Err(message) = v.jump_look(act == Act::NextLook, tx) {
                        toast = Some(("Walkthrough", message));
                    }
                }
                Act::Open | Act::Activate if v.on_hidden_bar() => show_tests = true,
                Act::Activate if v.discuss_on_thread().is_some() => {
                    if let Some(t) = v.discuss_on_thread() {
                        v.discuss_activate(t);
                    }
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
        if show_tests {
            self.change_show_tests(tx);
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
        let mut show_tests = false;
        {
            let Some(v) = self.changes.get_mut(&id) else { return };
            if i >= v.rows.len() {
                return;
            }
            if matches!(v.rows[i], Row::Compose { .. }) {
                return;
            }
            v.rail.focus = false;
            // A press on a header, a bar or a line is the person pointing, not reading on: the dwell waits for the next movement.
            v.forget_movement();
            v.own_scroll(tx.clock());
            if matches!(v.rows[i], Row::HiddenTests { .. }) {
                // The bar is the setting's way back: a press on it lists the test files again.
                show_tests = true;
            } else if matches!(v.rows[i], Row::Bar { .. } | Row::Hunk { .. } | Row::Ws { .. }) {
                // What opens changes the rows: the row pressed is under the pointer, so nothing is scrolled to it first.
                v.cursor = i;
                if let Err(w) = v.open_at_cursor(tx) {
                    want = Some(w);
                }
            } else if let Row::Thread { t, .. } = v.rows[i] {
                // A thread's card takes a press for its cursor only (its buttons and links are its own); a resolved one folded to its line opens.
                v.move_to(i, tx);
                if v.discuss.folded(t as usize) {
                    v.discuss_activate(t as usize);
                }
            } else {
                v.move_to(i, tx);
            }
        }
        if show_tests {
            self.change_show_tests(tx);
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

    /// A press on the bar of a hunk of whitespace-only changes (its button, or the row): the hunk opens, the cursor on its header.
    pub fn change_open_ws(&mut self, f: usize, h: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        let (fu, hu) = (f as u32, h as u32);
        v.open_quiet(fu, hu);
        v.rail.focus = false;
        if let Some(i) = v.hunk_row(fu, hu) {
            v.move_to(i, tx);
        }
        self.change_remember(tx);
    }

    /// A press on a file header's box: tick the file (every hunk of it marked, and it folds) or untick it (what was read is taken back, and it unfolds).
    pub fn change_tick(&mut self, f: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        v.rail.focus = false;
        let ticked = v.tick_file(f, tx.clock(), tx);
        v.watch_offer();
        if let Err(message) = ticked {
            self.toast("Coverage", message, false, None);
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
        self.change_commits.close();
        self.change_notices_open = false;
        if let Some(v) = self.changes.get_mut(&id) {
            v.mode = mode;
            v.forget_movement();
            v.back = None;
            v.seq.reset();
            v.search.open = false;
            v.reset_layers();
            v.unwatch();
            v.walk.pause(tx.clock());
            v.walk.unwatch();
            v.pan.forget();
        }
        // The Overview is read when it is first shown (and again by its Refresh): a request's description and checks are not asked for before.
        if mode == Mode::Overview {
            self.requests.want_details(&id, false);
            self.poll_request_details();
        }
        // The request's threads are read when Review or the Overview is first shown (see `requests::discussion`).
        if matches!(mode, Mode::Review | Mode::Overview) {
            self.requests.want_talk(&id, false);
            self.poll_request_discussions();
        }
        self.change_remember(tx);
    }

    /// A key typed in the search input changed its text.
    pub fn change_search_edited(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if self.changes.get(&id).is_some_and(|v| v.next.on) {
            return self.next_find_changed(&id, tx);
        }
        let text = self.change_edit.text.clone();
        if let Some(v) = self.changes.get_mut(&id) {
            v.search_preview(&text, tx);
        }
    }

    /// Enter in the search input.
    pub fn change_search_commit(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if self.changes.get(&id).is_some_and(|v| v.next.on) {
            return self.next_find_step(&id, true, tx);
        }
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
        if self.changes.get(&id).is_some_and(|v| v.next.on) {
            return self.next_find_close(&id, tx);
        }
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
