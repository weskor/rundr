//! The fields of a [`Change`](crate::Change), by concern: each struct holds what one part of the view reads and writes, so a feature that draws one part borrows that part.

use crate::blobs::Blobs;
use crate::cover::Cover;
use crate::dwell::Dwell;
use crate::files::{Buffer, FileList, GrepState};
use crate::layers::Panel;
use crate::note::Compose;
use crate::notes::Notes;
use crate::rows::{Reveals, Row};
use crate::select::Selection;
use crate::split::Mates;
use crate::{Back, Load, Rail, ScrollSeen, Search, Want, reveal, walk};
use rundr_explain::kinds::{Kind, KindRule};
use rundr_git::model::{DiffIndex, ResolvedChange};
use rundr_explain::model::Walkthrough;
use rundr_git::whitespace::Ws;
use rundr_settings::seq::Sequencer;
use rune_kit::diff::{DiffState, Expand};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

/// What the view is of: the change it pinned, the diff index and the texts behind it, the source it shows (the range, a commit, the uncommitted changes, a snapshot), the commits of the range, the working tree, and how the range stands with the repository.
pub struct Subject {
    /// Which load this view waits for: an answer for an older one is dropped.
    pub load_id: u64,
    pub load: Load,
    pub change: Option<ResolvedChange>,
    pub index: Option<DiffIndex>,
    pub blobs: Option<Blobs>,
    /// What this view shows: the range, or one commit of it (see [`commits`]).
    pub source: crate::commits::Source,
    /// The range's commits, their sessions and where their lines come from; on the view of the range.
    pub commits: crate::commits::Commits,
    /// What is known of the working tree, on the range's view: the last look at it and how fresh the uncommitted changes shown are (see `uncommitted`).
    pub worktree: crate::uncommitted::State,
    /// Where the pinned range stands with the repository: a newer one known, a look or a refresh going on (see `refresh`).
    pub range: crate::refresh::drift::State,
    /// Files shown as a row that says why their lines are not (a binary file, one over 2 MB, a nested repository), by path: the uncommitted changes' own.
    pub notices: BTreeMap<String, String>,
}

impl Default for Subject {
    fn default() -> Subject {
        Subject::new(0)
    }
}

impl Subject {
    /// For the view that waits for load `load_id`.
    pub fn new(load_id: u64) -> Subject {
        Subject {
            load_id,
            load: Load::Loading,
            change: None,
            index: None,
            blobs: None,
            source: crate::commits::Source::default(),
            commits: crate::commits::Commits::default(),
            worktree: crate::uncommitted::State::default(),
            range: crate::refresh::drift::State::default(),
            notices: BTreeMap::new(),
        }
    }
}

/// What kind each changed file is, by the person's own rules and git's attributes, and whether the test files are hidden.
pub struct Kinds {
    /// The person's own rules for what kind a file is (`settings.json`'s `change_kinds`), the files git marks `linguist-generated`, and the kind of each
    /// changed file by path (see `kinds`).
    pub kind_rules: Rc<Vec<KindRule>>,
    pub generated: BTreeSet<String>,
    pub kind_map: HashMap<String, Kind>,
    /// "Hide test files" is on (`settings.json`'s `change_hide_tests`, set by the window like [`Change::hide_ws`]): the files of kind tests are not rows and not in the
    /// tree, and a bar at the end says how many (see `kinds`). They stay in every total.
    pub hide_tests: bool,
    /// The one hidden test file that is shown for this visit, because a jump went to it: it hides again when the cursor leaves it.
    pub visit: Option<String>,
}

impl Default for Kinds {
    fn default() -> Kinds {
        Kinds {
            kind_rules: Rc::new(Vec::new()),
            generated: BTreeSet::new(),
            kind_map: HashMap::new(),
            hide_tests: false,
            visit: None,
        }
    }
}

/// The diff as the kit parsed it, the rows over it (what Review lists), the layout they are in and the texts that are being fetched for the unchanged lines between hunks.
pub struct Body {
    /// The kit's state over the same patch text.
    pub diff: DiffState,
    /// How many `DiffState`s the view has had: a new one starts its own revisions again, so those alone cannot tell it from the one it replaced.
    pub diffs: u64,
    pub reveals: Reveals,
    /// The expansions that did something, in order: replayed when a file gains its texts (the kit resets them all).
    pub history: Vec<(usize, usize, Expand)>,
    pub rows: Vec<Row>,
    /// Bumped whenever the rows change, so the list re-reads its keys.
    pub rows_rev: u64,
    /// For each file of the kit's state, its file in the index: the same patch, found by path.
    pub file_map: Vec<Option<usize>>,
    /// Per expanded file, where each line of its new text starts and ends.
    pub new_lines: HashMap<usize, Vec<(u32, u32)>>,
    /// Files whose texts are being fetched.
    pub fetching: Vec<Want>,
    /// The widest line of any file, in columns (tabs counted to four), and the most digits a line number takes.
    pub columns: u32,
    pub digits: u32,
    /// What each line of each hunk is under that option (see [`rows::classify_kit`]), by the kit's file and hunk numbers.
    pub ws: Vec<Vec<Vec<Ws>>>,
    /// The hunks of whitespace-only changes that were opened by hand from their bar (by the kit's file and hunk numbers).
    pub ws_open: HashSet<(u32, u32)>,
    /// Which lines share a row in the split layout, while it is on (see [`split`]).
    pub mates: Mates,
    /// The most characters the `+N −M` of any file takes: what the block of figures on a file's header is as wide as.
    pub delta_chars: usize,
    /// "Hide whitespace changes" is on (`settings.json`'s `change_hide_whitespace`, set by the window: see `options`). A display filter over
    /// the rows and the figures; the diff, the hunk ids, the notes and the stored coverage are the same either way.
    pub hide_ws: bool,
    /// Long lines wrap inside the text column (`settings.json`'s `change_wrap`, set by the window like [`Change::hide_ws`]): rows are as
    /// tall as their text and nothing scrolls sideways.
    pub wrap: bool,
    /// The diff is drawn in the split layout: `settings.json`'s `change_layout` says split and the diff column has room for two halves (see
    /// [`Change::fit_layout`]). The stored choice is the window's; this is what it comes to at the width there is.
    pub split: bool,
    /// The width of the diff column as it was last measured (0 while unknown): what the Split switch's reason says when there is no room for it.
    pub diff_w: f32,
}

impl Default for Body {
    fn default() -> Body {
        Body {
            diff: DiffState::default(),
            diffs: 0,
            reveals: Reveals::default(),
            history: Vec::new(),
            rows: Vec::new(),
            rows_rev: 0,
            file_map: Vec::new(),
            new_lines: HashMap::new(),
            fetching: Vec::new(),
            columns: 0,
            digits: 3,
            ws: Vec::new(),
            ws_open: HashSet::new(),
            mates: Mates::default(),
            delta_chars: 0,
            hide_ws: false,
            wrap: false,
            split: false,
            diff_w: 0.0,
        }
    }
}

/// Where the person is in the rows: the cursor, the rows in view, the search, the keys typed so far, and what the last frame said of the scroll.
pub struct Nav {
    pub cursor: usize,
    /// The rows in the scroll viewport, as the list last reported.
    pub visible: Range<usize>,
    pub search: Search,
    pub seq: Sequencer,
    /// Lines opened above the cursor's row pushed it toward the window's bottom edge: the row it was on, to scroll from by the
    /// next `change_remember` (the margin of a move down).
    pub reveal: Option<usize>,
    /// Where the diff's scroll area is scrolled to, as the last frame reported it, and where the poll last saw it: a change of it that no key, press or
    /// rebuild of the rows explains is the wheel or a trackpad, which is movement.
    pub scroll_y: Rc<Cell<f32>>,
    pub scroll_seen: Cell<Option<ScrollSeen>>,
    /// Until when (the window's clock) a change of the scroll is taken to be this view's own doing: a key was handled or a row was pressed, and the
    /// view scrolls to the cursor, with a spring.
    pub scroll_ours: Cell<f64>,
    /// The diff's scroll viewport, width and height, as the last build of Review saw it: what the scroll margin and wrapped lines are counted in.
    pub scroll_box: Cell<[f32; 2]>,
    /// Where `z l` and `z h` last put the code sideways and how far it can go; a wheel moves it without telling, so the keys count from where they left it.
    pub scrolled_x: Cell<[f32; 2]>,
}

impl Default for Nav {
    fn default() -> Nav {
        Nav {
            cursor: 0,
            visible: 0..0,
            search: Search::default(),
            seq: Sequencer::default(),
            reveal: None,
            scroll_y: Rc::new(Cell::new(0.0)),
            scroll_seen: Cell::new(None),
            scroll_ours: Cell::new(f64::NEG_INFINITY),
            scroll_box: Cell::new([0.0; 2]),
            scrolled_x: Cell::new([0.0; 2]),
        }
    }
}

/// What has been read: the coverage and the session it is saved in, the dwell that counts lines as seen, and the gate in front of it.
#[derive(Default)]
pub struct Reading {
    /// What has been read, and the session it is saved in.
    pub cover: Cover,
    /// The changed lines in view that are not seen yet, and since when.
    pub dwell: Dwell,
    /// A key has been handled by the view since it was opened: until then the player's dwell marks nothing.
    pub started: bool,
    /// The person has moved in the diff since Review was entered (a motion key, or the wheel): until then nothing is seen by dwell. Gone again when
    /// the mode changes, the source changes, something opens over the diff, or a header or a link is pressed (see [`Change::forget_movement`]).
    pub moved: bool,
    /// The footer offers the closing summary: the last hunk that counts has just been read, and the panel has not been opened since.
    pub offer: bool,
    /// Whether every hunk that counted was read when last looked at (`None` before the first look, so a change that is already
    /// read when it opens offers nothing).
    pub was_read: Option<bool>,
}

/// What is being written on the change: the notes, the composer, the lines selected for the next note, and the panel in front of the diff.
pub struct Writing {
    /// The notes of the change, as `notes.json` has them (see `notes`).
    pub notes: Notes,
    /// The open composer (see `note`).
    pub compose: Option<Compose>,
    /// The lines a note is about to be written on, or `c` writes on (see `select`).
    pub selection: Option<Selection>,
    /// The panel in front of the diff (see `layers`).
    pub panel: Panel,
}

impl Default for Writing {
    fn default() -> Writing {
        Writing {
            notes: Notes::default(),
            compose: None,
            selection: None,
            panel: Panel::None,
        }
    }
}

/// The repository read from inside the view, at the change's head: the file list, the whole file open in place of the diff, the search, and the file tree.
#[derive(Default)]
pub struct Browse {
    /// The repository's files at the head, for the file jump (see `files`).
    pub files: FileList,
    /// The whole file open in place of the diff, if one is (see `files`).
    pub buffer: Option<Buffer>,
    /// The repository search's state (see `files`).
    pub grep: GrepState,
    /// The file tree beside the diff: its model, scope, filter and what it follows (see `tree`).
    pub tree: crate::tree::Pane,
}

/// The walkthrough: the session's steps and the rail, the player's one copy of its position, the diagram's plan, where Review was opened from, and making a walkthrough.
#[derive(Default)]
pub struct Lesson {
    /// The session's walkthrough: its steps are the rail's rows.
    pub walkthrough: Option<Walkthrough>,
    pub rail: Rail,
    /// The player: the step it is on, whether it plays, how the step was reached and where it is inside it. The one copy of all of
    /// it, which Review's "Step n of m" strip and `w` read too (see `walk`).
    pub walk: walk::Walk,
    /// What the diagram shows at each step (see `reveal`).
    pub plan: reveal::Plan,
    /// Where "Open in Review" came from, while Review is where the person is: the Review step strip's "Back to step n" and the footer's `w` go
    /// back to it. Any change of mode lets go of it.
    pub back: Option<Back>,
    /// Making a walkthrough from this window: the run that is going on and what the last one left (see `generate`).
    pub generation: crate::generate::Gen,
    /// The stale excerpts whose old text is shown, by (step, excerpt): see `stale`.
    pub stale_open: BTreeSet<(usize, usize)>,
}
