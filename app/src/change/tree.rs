//! The file tree on the right of Review's diff: a side panel that follows the diff, built from the change's files (or every
//! file at the head) on the kit's `TreeModel`. This module is what it knows and does: the model built from a
//! [`DiffIndex`](rundr_explain::model::DiffIndex), the filter, the rule for what it follows, its width and when it hides itself, and
//! the keys and presses that jump the diff to a file. [`super::treeview`] draws it.
//!
//! Ideas taken from Pierre's `@pierre/trees` (and the file tree beside `@pierre/diffs` on its pages), not code: a path-first model
//! (a path is a row's identity), empty folders flattened into one row, a git status per path with folders that reflect what changed
//! beneath them, a filter that hides what does not match, and a highlighted row that follows the file being read.
//!
//! The tree never marks anything as read: selecting a file is a jump (`ChangeView::goto_file`, or the whole-file buffer for a file
//! the change does not touch), and what lands in view counts after the usual dwell, only once a key has been pressed in the view.

use super::keys::Act;
use super::rows::{self, Row};
use super::layout::{PANEL_W, space};
use super::{ChangeView, Mode};
use crate::state::Rundr;
use rune::{Key, KeyEvent, TextEdit, Tx};
use rune_kit::{FileNode, FileTree, TreeKey, TreeModel};
use rundr_explain::kinds::Kind;
use rundr_explain::model::{DiffFile, DiffIndex, FileStatus};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// The key of the tree's element: what its rows are scrolled in, and what a script finds it by.
pub const KEY: &str = "change-tree";
/// The key of the filter field: what focus goes to when `/` is pressed in the tree.
pub const FILTER: &str = "change-tree-filter";

/// The panel's width before the person drags it (the one width of every side panel), and the range a drag keeps it in.
pub const DEFAULT_W: f32 = PANEL_W;
pub const MIN_W: f32 = 200.0;
pub const MAX_W: f32 = 420.0;
/// A Change view narrower than this hides the tree (unless it was opened by hand).
pub const SHOW_FROM: f32 = 900.0;
/// The diff is never squeezed below this by the tree.
pub const DIFF_MIN: f32 = 480.0;

/// What the tree lists: the files of this change, or every file at the head of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Changed,
    All,
}

impl Scope {
    pub fn index(self) -> usize {
        match self {
            Scope::Changed => 0,
            Scope::All => 1,
        }
    }
}

/// Whether the person has said anything about showing the tree in a space: `Auto` shows it when there is room, `Shown` also when the
/// view is narrow (as long as the diff keeps its minimum), `Hidden` never.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pref {
    #[default]
    Auto,
    Shown,
    Hidden,
}

impl Pref {
    pub fn is_auto(&self) -> bool {
        *self == Pref::Auto
    }
}

/// The saved width held to its range.
pub fn clamp_width(w: f32) -> f32 {
    w.clamp(MIN_W, MAX_W)
}

/// The width the tree is drawn at, or `None` when it is not: `card` is the width of the Change view (0 until it has been laid out, when
/// there is room as far as anyone knows), `rail` the width of the steps' rail beside the diff (0 without one) and `saved` the width the
/// person dragged it to. It hides itself in a view narrower than [`SHOW_FROM`] unless it was opened by hand, and is never drawn where
/// the diff would be left with less than [`DIFF_MIN`]: it gives up width down to [`MIN_W`] first, then hides.
pub fn width(card: f32, rail: f32, saved: f32, pref: Pref) -> Option<f32> {
    if pref == Pref::Hidden {
        return None;
    }
    let card = if card > 0.0 { card } else { f32::INFINITY };
    if pref == Pref::Auto && card < SHOW_FROM {
        return None;
    }
    let room = card - rail - DIFF_MIN;
    (room >= MIN_W).then(|| clamp_width(saved).min(room))
}

/// A window at least this wide shows the tree beside the steps' rail by default; narrower, the tree stays away while the rail is there (the person can
/// still show it: `space t`, and then the rail folds into its dropdown). The window is the card plus the sidebar and the card's own 8 pt margin.
pub const WIDE_WINDOW: f32 = 1440.0;
/// The code column's least width where the rail and the tree both stand beside it: with less room, the rail folds into the strip's dropdown.
pub const CODE_MIN: f32 = 720.0;

/// What stands beside Review's diff: the tree at this width (if any) and whether the steps' rail is drawn (a rail folded into the strip's dropdown
/// is not).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub tree: Option<f32>,
    pub rail: bool,
}

/// What Review draws beside the diff, for a card `card` points wide in a window `window` wide (0 for both before the first layout: there is room as
/// far as anyone knows), the tree's `saved` width, the person's `pref` and whether the view has steps (`has_rail`).
/// - While the rail shows and the window is under [`WIDE_WINDOW`], an `Auto` tree stays away. `Shown` and `Hidden` are the person's word and win.
/// - The rail and the tree never leave the code under [`CODE_MIN`]: where both are wanted and do not fit, the rail folds into its dropdown and the
///   tree keeps its place (the tree is what was asked for; the steps are one press away).
pub fn layout(card: f32, window: f32, saved: f32, pref: Pref, has_rail: bool) -> Layout {
    let rail_fits = has_rail && !super::read::rail_folded(card);
    let pref = if pref == Pref::Auto && rail_fits && window > 0.0 && window < WIDE_WINDOW { Pref::Hidden } else { pref };
    if rail_fits {
        let beside = width(card, super::view::RAIL_W + (CODE_MIN - DIFF_MIN), saved, pref);
        if beside.is_some() || pref == Pref::Hidden {
            return Layout { tree: beside, rail: true };
        }
    }
    Layout { tree: width(card, 0.0, saved, pref), rail: false }
}

/// A file's git status, as the tree marks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Added,
    Modified,
    Deleted,
    Renamed,
    TypeChanged,
}

impl Mark {
    pub fn of(file: &DiffFile) -> Mark {
        if file.typechange {
            return Mark::TypeChanged;
        }
        match file.status {
            FileStatus::Added => Mark::Added,
            FileStatus::Modified => Mark::Modified,
            FileStatus::Deleted => Mark::Deleted,
            FileStatus::Renamed => Mark::Renamed,
        }
    }

    pub fn letter(self) -> &'static str {
        match self {
            Mark::Added => "A",
            Mark::Modified => "M",
            Mark::Deleted => "D",
            Mark::Renamed => "R",
            Mark::TypeChanged => "T",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Mark::Added => "Added",
            Mark::Modified => "Modified",
            Mark::Deleted => "Deleted",
            Mark::Renamed => "Renamed",
            Mark::TypeChanged => "Type changed",
        }
    }
}

/// What a row knows of its path. A file the change touches has a `mark`; a folder has how many such files lie beneath it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub mark: Option<Mark>,
    pub added: u32,
    pub removed: u32,
    /// A lock file, a deleted or binary file, one whose type changed, or any generated file: dimmed (the first are outside the totals; a generated file
    /// that is not a lockfile still counts toward them).
    pub dimmed: bool,
    /// Folders: the changed files beneath it, however deep.
    pub changed_files: u32,
}

impl Entry {
    fn of(file: &DiffFile, kind: Kind) -> Entry {
        let dimmed = !rundr_explain::coverage::is_countable(file) || kind == Kind::Generated;
        Entry { mark: Some(Mark::of(file)), added: file.additions, removed: file.deletions, dimmed, changed_files: 0 }
    }
}

pub type Node = FileNode<Entry>;
pub type Model = TreeModel<Node>;

/// The tree for `scope`: the files of the change, or those and every other file of `all` (the repository at the head). Folders come
/// before files and names sort as people read them (case aside, numbers by value); a chain of folders with nothing else in them is one
/// row (`crates/rundr-explain/src`); each folder carries how many changed files lie beneath it. The changed files' folders start open,
/// and an `All` tree starts closed (`ChangeView::tree_follow` opens what it needs).
pub fn model(index: Option<&DiffIndex>, scope: Scope, all: &[String], kinds: &HashMap<String, Kind>, hide_tests: bool) -> Model {
    let kind = |file: &DiffFile| kinds.get(&file.path).copied().unwrap_or(Kind::Source);
    // Hidden test files are left out of the files of the change; the `All` tree lists the repository, so it lists them (they are what a jump to a file asks for).
    let hidden = |file: &DiffFile| hide_tests && scope == Scope::Changed && kind(file) == Kind::Tests;
    let mut items: Vec<(String, Entry)> = index.map(|i| i.files.iter().filter(|f| !hidden(f)).map(|f| (f.path.clone(), Entry::of(f, kind(f)))).collect()).unwrap_or_default();
    if scope == Scope::All {
        let changed: HashSet<&str> = index.map(|i| i.files.iter().map(|f| f.path.as_str()).collect()).unwrap_or_default();
        items.extend(all.iter().filter(|p| !changed.contains(p.as_str())).map(|p| (p.clone(), Entry::default())));
    }
    let mut model = FileTree::new().key(KEY).build(items);
    let roots: Vec<String> = model.children(None).map(str::to_owned).collect();
    for id in roots {
        count_changed(&mut model, &id);
    }
    if scope == Scope::Changed {
        model.expand_all();
    }
    model
}

/// Sets the folder counts beneath `id`; returns the changed files in it (1 for a changed file).
fn count_changed(model: &mut Model, id: &str) -> u32 {
    let kids: Vec<String> = model.children(Some(id)).map(str::to_owned).collect();
    if kids.is_empty() && !model.get(id).is_some_and(|n| n.dir) {
        return u32::from(model.get(id).and_then(|n| n.data.as_ref()).is_some_and(|e| e.mark.is_some()));
    }
    let n = kids.iter().map(|k| count_changed(model, k)).sum();
    if let Some(node) = model.get_mut(id) {
        node.data = Some(Entry { changed_files: n, ..Entry::default() });
    }
    n
}

/// Whether `path` matches what was typed in the filter: every word of it (split at spaces) is somewhere in the path, case aside.
pub fn matches(path: &str, query: &str) -> bool {
    let path = path.to_lowercase();
    query.split_whitespace().all(|word| path.contains(&word.to_lowercase()))
}

/// The word of `query` that marks a file's name in its row: the first one that is in it.
pub fn mark_in<'q>(name: &str, query: &'q str) -> Option<&'q str> {
    let name = name.to_lowercase();
    query.split_whitespace().find(|word| name.contains(&word.to_lowercase()))
}

/// The file being read, as the kit's state numbers files: the one under the cursor while the cursor is in view, else the one the
/// first row in view belongs to (the one pinned in the sticky header). With nothing known to be in view, the cursor's.
pub fn followed(rows: &[Row], cursor: usize, visible: &Range<usize>) -> Option<usize> {
    let row = if visible.is_empty() || visible.contains(&cursor) { rows.get(cursor) } else { rows.get(visible.start) };
    row.map(|r| r.file()).filter(|f| *f != usize::MAX)
}

/// What the tree keeps in a [`ChangeView`].
pub struct Pane {
    pub model: Model,
    pub scope: Scope,
    /// What the filter field holds.
    pub query: String,
    /// The kind the chips at the head of the tree narrowed it to (`None`: all of them): only the changed files have a kind, so it applies to the
    /// `Changed` scope.
    pub kind: Option<Kind>,
    /// The file the tree last followed: it follows again when the file being read is another one, never while it is the same (so a row
    /// the person moved to in the tree stays where it is until the diff goes to another file).
    pub followed: Option<String>,
    /// The Change view's width as it was last laid out; 0 until it has been.
    pub card_w: f32,
}

impl Default for Pane {
    fn default() -> Pane {
        Pane { model: TreeModel::new().key(KEY), scope: Scope::Changed, query: String::new(), kind: None, followed: None, card_w: 0.0 }
    }
}

impl ChangeView {
    /// The tree built again for the index, the scope and the files at the head, with the filter applied. It follows the diff again
    /// the next time the view is polled.
    pub fn tree_rebuild(&mut self) {
        self.tree.model = model(self.index.as_ref(), self.tree.scope, &self.files.paths, &self.kind_map, self.hide_tests);
        self.tree.followed = None;
        self.tree_filter();
    }

    /// Narrows the tree to the files the filter matches and, in the `Changed` scope, to the kind the chips chose (folders of matches stay), or shows
    /// it all again. The kind narrows the tree only, never the diff.
    pub fn tree_filter(&mut self) {
        let query = self.tree.query.clone();
        let kind = self.tree.kind.filter(|_| self.tree.scope == Scope::Changed);
        if query.trim().is_empty() && kind.is_none() {
            self.tree.model.clear_filter();
        } else {
            let kinds = &self.kind_map;
            self.tree.model.filter(|n| !n.dir && matches(&n.path, &query) && kind.is_none_or(|k| kinds.get(&n.path) == Some(&k)));
        }
    }

    /// How many files the filter leaves.
    pub fn tree_matches(&self) -> usize {
        (0..self.tree.model.visible_len()).filter_map(|r| self.tree.model.visible_id(r)).filter(|id| self.tree.model.get(id).is_some_and(|n| !n.dir)).count()
    }

    /// The path of the file being read: the open file buffer's, else the diff's file under the cursor or pinned in the sticky header
    /// ([`followed`]).
    pub fn followed_path(&self) -> Option<String> {
        if let Some(buffer) = &self.buffer {
            return Some(buffer.path.clone());
        }
        let f = followed(&self.rows, self.cursor, &self.visible)?;
        self.diff.files().get(f).map(|file| file.path().to_owned())
    }

    /// Moves the cursor to the header of file `f` (as the kit numbers files), unfolding it, leaving the file buffer if one is open, and
    /// scrolls it to the top of the view. False when the file is not in the rows.
    pub fn goto_file(&mut self, f: usize, tx: &mut Tx) -> bool {
        if self.buffer.is_some() {
            self.leave_buffer();
        }
        if self.diff.files().get(f).is_none() {
            return false;
        }
        // A jump to a test file that is hidden shows it for this visit.
        self.show_hidden(f);
        if self.diff.collapsed(f) {
            self.diff.set_collapsed(f, false);
            self.rebuild_rows();
        }
        let Some(at) = rows::file_row(&self.rows, f) else { return false };
        self.rail.focus = false;
        self.cursor = at;
        let key = self.next.on.then(|| self.next_key_of(at)).flatten().unwrap_or_else(|| super::view::row_key(self.rows[at]));
        // Reveal first (the row may not be built), then hold it at the top of the view.
        tx.scroll_into_view(key.clone());
        tx.scroll_key_to(key, 0.0);
        true
    }
}

// ---- the window's side -----------------------------------------------------------------------------------------------

impl Rundr {
    /// The width of the tree beside the diff of `v` (the view of space `space`), or `None` when it is not drawn: Walkthrough mode,
    /// no diff yet, hidden by the person, or no room (see [`layout`]).
    pub fn change_tree_width(&self, v: &ChangeView, space: &str) -> Option<f32> {
        if v.mode != Mode::Review || !v.ready_to_read() {
            return None;
        }
        self.change_layout(v, space).tree
    }

    /// What stands beside Review's diff for the view of `space`: the tree and the steps' rail (see [`layout`]). The window is the card, the sidebar
    /// and the card's 8 pt margins either side; before the first layout it is 0 (unknown, so wide).
    pub fn change_layout(&self, v: &ChangeView, space: &str) -> Layout {
        let pref = self.ui.change.get(space).map_or(Pref::Auto, |c| c.tree);
        let window = if v.tree.card_w > 0.0 { v.tree.card_w + 2.0 * space::SM + self.sidebar_taken() } else { 0.0 };
        // The `next` view draws no rail of steps in Review, so none is made room for.
        layout(v.tree.card_w, window, self.ui.tree_width, pref, v.has_rail() && !v.next.on)
    }

    /// Whether Review draws the steps' rail beside the diff of `v`: it has steps, the card has room for the rail, and the tree, if it is shown, leaves
    /// the code its 720 pt.
    pub fn change_rail_shown(&self, v: &ChangeView, space: &str) -> bool {
        v.has_rail() && self.change_layout(v, space).rail
    }

    /// Whether the steps are the strip's dropdown rather than a rail, in the mode `v` is in: in Review the tree takes part in the choice, in Walkthrough
    /// only the card's width does.
    pub fn change_rail_folded(&self, v: &ChangeView, space: &str) -> bool {
        if v.mode == Mode::Review { v.has_rail() && !self.change_layout(v, space).rail } else { super::read::rail_folded(v.tree.card_w) }
    }

    /// The Change view's width, as laid out.
    pub fn change_card_laid_out(&mut self, space: &str, w: f32, tx: &mut Tx) {
        match self.changes.get_mut(space) {
            Some(v) if (v.tree.card_w - w).abs() > 0.5 => v.tree.card_w = w,
            _ => tx.live_only(),
        }
    }

    /// `space t`: shows the tree or hides it. Where there is no room for it the person is told.
    pub(super) fn change_tree_toggle(&mut self, id: &str, tx: &mut Tx) -> bool {
        // In the `next` view of a narrow window the tree is a sheet over the diff, which this opens and closes; there is always room for that.
        let sheet_view = self.changes.get(id).is_some_and(|v| v.next.on && super::next::review::narrow(self, v));
        let shown = self.changes.get(id).is_some_and(|v| if sheet_view { super::next::review::sheet_open(self, v, id) } else { self.change_tree_width(v, id).is_some() });
        let pref = if shown { Pref::Hidden } else { Pref::Shown };
        self.ui.change.entry(id.to_owned()).or_default().tree = pref;
        self.save_ui();
        if shown {
            tx.blur();
        }
        if let Some(v) = self.changes.get_mut(id) {
            v.tree.followed = None;
        }
        if !shown && !sheet_view && self.changes.get(id).is_some_and(|v| self.change_tree_width(v, id).is_none()) {
            self.toast("File tree", "There is not enough room beside the diff. Make the window wider.", false, None);
        }
        true
    }

    /// `space o`: the keys go into the tree (showing it first when it is hidden), or back to the diff.
    pub(super) fn change_tree_focus(&mut self, id: &str, tx: &mut Tx) -> bool {
        if tx.focused() == Some(KEY) {
            tx.blur();
            return true;
        }
        let shown = self.changes.get(id).is_some_and(|v| self.change_tree_width(v, id).is_some());
        if !shown {
            self.change_tree_toggle(id, tx);
        }
        if let Some(v) = self.changes.get_mut(id) {
            v.rail.focus = false;
        }
        tx.focus(KEY, true);
        true
    }

    /// What the tree follows, after the diff moved: the file being read becomes the highlighted row, its folders opened and scrolled
    /// into view. It acts when the file is another one than last time (and never while a filter narrows the tree). True when it did.
    pub fn change_tree_follow(&mut self, id: &str, tx: &mut Tx) -> bool {
        let shown = self.changes.get(id).is_some_and(|v| self.change_tree_width(v, id).is_some());
        let Some(v) = self.changes.get_mut(id) else { return false };
        if !shown || v.tree.model.is_filtering() {
            return false;
        }
        let Some(path) = v.followed_path() else { return false };
        if v.tree.followed.as_deref() == Some(path.as_str()) {
            return false;
        }
        v.tree.model.reveal(&path, tx);
        v.tree.followed = Some(path);
        true
    }

    /// A press on a file of the tree, or Enter on it: a file the change touches takes the cursor to its header (unfolded, at the top
    /// of the view); any other file opens as a whole-file buffer. A folder is not selected: it opened or closed.
    pub fn change_tree_select(&mut self, path: &str, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        if v.tree.model.get(path).is_none_or(|n| n.dir) {
            return;
        }
        match v.diff.file_index(path) {
            Some(f) => {
                v.goto_file(f, tx);
                self.change_remember(tx);
                // The tree of a narrow window is a sheet over the diff: a file chosen in it closes it.
                if self.changes.get(&id).is_some_and(|v| v.next.on && super::next::review::sheet_open(self, v, &id)) {
                    self.next_close_sheet(tx);
                }
            }
            None => self.change_open_file(path, None, tx),
        }
    }

    /// The scope switch: the files of the change, or every file at the head (read once, off the UI thread).
    pub fn change_tree_scope(&mut self, to: Scope, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let ask = {
            let Some(v) = self.changes.get_mut(&id) else { return };
            if v.tree.scope == to {
                return;
            }
            v.tree.scope = to;
            v.tree_rebuild();
            to == Scope::All && matches!(v.files.state, super::files::Files::NotAsked | super::files::Files::Failed(_))
        };
        if ask {
            self.change_load_files(&id);
        }
        tx.blur();
    }

    /// A chip at the head of the tree: it narrows the tree to the files of one kind (`None`: every kind). Only the tree: the diff keeps every file.
    pub fn change_tree_kind(&mut self, to: Option<Kind>, tx: &mut Tx) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.tree.kind = to;
            v.tree_filter();
            v.tree.followed = None;
        }
        tx.blur();
    }

    /// A key typed in the filter field.
    pub fn change_tree_filter_edited(&mut self) {
        let text = self.change_tree_edit.text.clone();
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.tree.query = text;
            v.tree_filter();
            v.tree.followed = None;
        }
    }

    /// Escape in the filter field: what was typed goes, the whole tree is back, and the keys go to the diff.
    pub fn change_tree_filter_clear(&mut self, tx: &mut Tx) {
        self.change_tree_edit = TextEdit::new(String::new());
        self.change_tree_filter_edited();
        tx.blur();
    }

    /// `/` in the tree: the filter field takes the keys, with what it held selected.
    fn change_tree_filter_open(&mut self, tx: &mut Tx) {
        let query = self.change_front().and_then(|id| self.changes.get(id)).map(|v| v.tree.query.clone()).unwrap_or_default();
        self.change_tree_edit = TextEdit::new(query);
        self.change_tree_edit.anchor = 0;
        self.change_tree_edit.focused = true;
        tx.focus(FILTER, false);
    }

    /// A key while the tree has the keyboard: the leader sequences first (`space t`, `space o`, `]`, ...), then the tree's own keys: the
    /// kit's (arrows, Home, End, Page Up and Down, Enter) and `j` `k` `h` `l`, `/` for the filter, Escape to give the keys back. Any
    /// other key goes on to the diff's keys. Typing to find a row and Space opening one are the kit's too, but here Space is the
    /// leader and letters are the diff's keys (`m`, `n`, `q`), so neither is used.
    pub fn change_tree_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let used = self.change_tree_key_used(ev, tx);
        if used && let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.started = true;
        }
        used
    }

    fn change_tree_key_used(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(id) = self.change_front().map(str::to_owned) else { return false };
        if self.change_sequence(&id, ev, tx) {
            return true;
        }
        let m = ev.mods;
        if m.ctrl || m.alt || m.logo || m.cmd {
            return false;
        }
        let key = match &ev.key {
            Key::Escape => {
                tx.blur();
                return true;
            }
            Key::Text(t) => match t.as_str() {
                "j" => Key::Down,
                "k" => Key::Up,
                "h" => Key::Left,
                "l" => Key::Right,
                "/" => {
                    self.change_tree_filter_open(tx);
                    return true;
                }
                _ => return false,
            },
            Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End | Key::PageUp | Key::PageDown | Key::Enter => ev.key.clone(),
            _ => return false,
        };
        let Some(v) = self.changes.get_mut(&id) else { return false };
        match v.tree.model.handle_key(&KeyEvent { key, mods: m }, Node::label, tx) {
            TreeKey::Ignored => false,
            TreeKey::Handled => true,
            TreeKey::Open(path) => {
                self.change_tree_select(&path, tx);
                true
            }
        }
    }

    /// The tree's width while its hairline is dragged: the pointer moved `dx` since the press, to the left makes it wider.
    pub fn change_tree_drag(&mut self, from: f32, dx: f32) {
        self.ui.tree_width = clamp_width(from - dx);
    }

    /// The drag ended: the width is kept.
    pub fn change_tree_drag_done(&mut self) {
        self.save_ui();
    }

    /// The acts of the keys `space t` and `space o`.
    pub(super) fn change_tree_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        match act {
            Act::TreeToggle => self.change_tree_toggle(id, tx),
            Act::TreeFocus => self.change_tree_focus(id, tx),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::fixture;
    use rundr_explain::model::{DiffFile, DiffIndex, FileStatus};

    fn file(path: &str, status: FileStatus, adds: u32, dels: u32) -> DiffFile {
        DiffFile { path: path.to_owned(), old_path: None, status, binary: false, is_lock: false, typechange: false, additions: adds, deletions: dels, hunks: Vec::new() }
    }

    fn index(files: Vec<DiffFile>) -> DiffIndex {
        DiffIndex { base: fixture::BASE.to_owned(), head: fixture::HEAD.to_owned(), files }
    }

    /// The visible rows top to bottom: `name` for a file, `name/` for a folder, indented by depth.
    fn outline(m: &Model) -> Vec<String> {
        (0..m.visible_len())
            .filter_map(|r| m.visible_id(r).map(|id| (id.to_owned(), m.get(id).unwrap(), m.depth(id).unwrap())))
            .map(|(_, n, depth)| format!("{}{}{}", " ".repeat(depth as usize), n.name, if n.dir { "/" } else { "" }))
            .collect()
    }

    #[test]
    fn the_fixture_change_is_a_tree_of_two_levels_with_each_file_s_status_and_counts() {
        let m = model(Some(&fixture::index()), Scope::Changed, &[], &HashMap::new(), false);
        // `src/review` is the only folder under `src`, so the two are one row; folders first, then files, case aside.
        assert_eq!(outline(&m), ["src/review/", " fold.rs", " legacy.rs", " parse.rs", "Cargo.lock"]);
        let at = |p: &str| m.get(p).and_then(|n| n.data.clone()).unwrap_or_else(|| panic!("{p}"));
        assert_eq!((at(fixture::PARSE).mark, at(fixture::PARSE).added, at(fixture::PARSE).removed), (Some(Mark::Modified), 4, 3));
        assert_eq!(at(fixture::FOLD).mark, Some(Mark::Renamed));
        assert_eq!(at(fixture::LEGACY).mark, Some(Mark::Deleted));
        assert!(at(fixture::LEGACY).dimmed && at(fixture::LOCK).dimmed, "deleted and lock files are outside the totals");
        assert!(!at(fixture::PARSE).dimmed && !at(fixture::FOLD).dimmed);
        // The folder says how many changed files are beneath it.
        assert_eq!(at("src/review").changed_files, 3);
    }

    #[test]
    fn single_child_folders_are_one_row_and_a_folder_with_files_or_two_folders_is_not_flattened() {
        let index = index(vec![
            file("crates/rundr-explain/src/cli.rs", FileStatus::Modified, 1, 0),
            file("crates/rundr-explain/src/gen/omp.rs", FileStatus::Added, 9, 0),
            file("crates/rundr-explain/tests/cli.rs", FileStatus::Modified, 2, 1),
            file("README.md", FileStatus::Modified, 1, 1),
        ]);
        let m = model(Some(&index), Scope::Changed, &[], &HashMap::new(), false);
        assert_eq!(
            outline(&m),
            ["crates/rundr-explain/", " src/", "  gen/", "   omp.rs", "  cli.rs", " tests/", "  cli.rs", "README.md"],
            "crates and rundr-explain are one row; src holds a folder and a file, so it stays one"
        );
        assert_eq!(m.get("crates/rundr-explain").and_then(|n| n.data.as_ref()).map(|e| e.changed_files), Some(3));
        assert_eq!(m.get("crates/rundr-explain/src").and_then(|n| n.data.as_ref()).map(|e| e.changed_files), Some(2));
    }

    #[test]
    fn folders_come_first_and_names_sort_without_regard_to_case_and_by_the_value_of_their_numbers() {
        let index = index(vec![
            file("b.rs", FileStatus::Modified, 1, 0),
            file("Zed.rs", FileStatus::Modified, 1, 0),
            file("a10.rs", FileStatus::Modified, 1, 0),
            file("a2.rs", FileStatus::Modified, 1, 0),
            file("lib/x.rs", FileStatus::Modified, 1, 0),
            file("Alpha/y.rs", FileStatus::Modified, 1, 0),
        ]);
        let m = model(Some(&index), Scope::Changed, &[], &HashMap::new(), false);
        assert_eq!(outline(&m), ["Alpha/", " y.rs", "lib/", " x.rs", "a2.rs", "a10.rs", "b.rs", "Zed.rs"]);
    }

    #[test]
    fn every_kind_of_file_has_its_letter_and_a_type_change_is_not_a_modification() {
        let mut typed = file("link", FileStatus::Modified, 1, 1);
        typed.typechange = true;
        let kinds = [
            (file("a", FileStatus::Added, 1, 0), Mark::Added, "A", false),
            (file("m", FileStatus::Modified, 1, 0), Mark::Modified, "M", false),
            (file("d", FileStatus::Deleted, 0, 4), Mark::Deleted, "D", true),
            (file("r", FileStatus::Renamed, 0, 0), Mark::Renamed, "R", false),
            (typed, Mark::TypeChanged, "T", true),
        ];
        for (file, mark, letter, dimmed) in kinds {
            let entry = Entry::of(&file, Kind::Source);
            assert_eq!((entry.mark, entry.mark.map(Mark::letter), entry.dimmed), (Some(mark), Some(letter), dimmed), "{}", file.path);
        }
        let mut lock = file("Cargo.lock", FileStatus::Modified, 3, 3);
        lock.is_lock = true;
        let mut binary = file("logo.png", FileStatus::Added, 0, 0);
        binary.binary = true;
        assert!(Entry::of(&lock, Kind::Source).dimmed && Entry::of(&binary, Kind::Source).dimmed);
        // A generated file that is not a lockfile still counts toward the totals, and is drawn dimmed like one.
        let generated = file("dist/app.min.js", FileStatus::Added, 4, 0);
        assert!(Entry::of(&generated, Kind::Generated).dimmed && !Entry::of(&generated, Kind::Source).dimmed);
    }

    #[test]
    fn the_all_scope_adds_every_file_at_the_head_and_the_changed_ones_keep_their_marks() {
        let head: Vec<String> = ["Cargo.lock", "README.md", "src/review/parse.rs", "src/review/mod.rs", "src/lib.rs"].map(str::to_owned).to_vec();
        let m = model(Some(&fixture::index()), Scope::All, &head, &HashMap::new(), false);
        assert!(m.contains("README.md") && m.contains("src/lib.rs") && m.contains("src/review/mod.rs"));
        assert_eq!(m.get("src/review/parse.rs").and_then(|n| n.data.as_ref()).and_then(|e| e.mark), Some(Mark::Modified));
        assert_eq!(m.get("README.md").and_then(|n| n.data.as_ref()).map(|e| e.mark), Some(None), "an unchanged file has no mark");
        // The deleted file is not at the head, and still shows in the tree.
        assert!(m.contains(fixture::LEGACY));
        // Folder counts count changed files only.
        assert_eq!(m.get("src/review").and_then(|n| n.data.as_ref()).map(|e| e.changed_files), Some(3));
        assert_eq!(m.get("src").and_then(|n| n.data.as_ref()).map(|e| e.changed_files), Some(3));
        // It starts closed.
        assert_eq!(outline(&m), ["src/", "Cargo.lock", "README.md"]);
    }

    #[test]
    fn the_filter_keeps_the_files_whose_path_has_every_word_and_the_folders_that_lead_to_them() {
        let mut m = model(Some(&fixture::index()), Scope::Changed, &[], &HashMap::new(), false);
        m.filter(|n| !n.dir && matches(&n.path, "REVIEW pa"));
        assert_eq!(outline(&m), ["src/review/", " parse.rs"]);
        m.filter(|n| !n.dir && matches(&n.path, "lock"));
        assert_eq!(outline(&m), ["Cargo.lock"]);
        m.clear_filter();
        assert_eq!(m.visible_len(), 5);
        assert!(matches("src/review/parse.rs", "") && !matches("src/review/parse.rs", "zzz"));
        assert_eq!(mark_in("parse.rs", "review pars"), Some("pars"));
        assert_eq!(mark_in("parse.rs", "review"), None);
    }

    fn rows_of_two_files() -> Vec<Row> {
        vec![Row::File(0), Row::Hunk { f: 0, h: 0 }, Row::Line { f: 0, h: 0, i: 0 }, Row::File(1), Row::Hunk { f: 1, h: 0 }, Row::Line { f: 1, h: 0, i: 0 }]
    }

    #[test]
    fn the_tree_follows_the_file_under_the_cursor_while_it_is_in_view_else_the_one_pinned_in_the_header() {
        let rows = rows_of_two_files();
        // The cursor is in view: its file.
        assert_eq!(followed(&rows, 2, &(0..6)), Some(0));
        assert_eq!(followed(&rows, 5, &(0..6)), Some(1));
        // The cursor scrolled out of view above: the file of the first row in view, which is the one the sticky header names.
        assert_eq!(followed(&rows, 0, &(4..6)), Some(1));
        // Nothing known to be in view yet: the cursor's file.
        assert_eq!(followed(&rows, 4, &(0..0)), Some(1));
        assert_eq!(followed(&[], 0, &(0..0)), None);
        // A line of the file buffer is no file of the diff.
        assert_eq!(followed(&[Row::Code { no: 1 }], 0, &(0..1)), None);
    }

    #[test]
    fn the_tree_hides_in_a_narrow_view_unless_opened_and_never_squeezes_the_diff_below_480() {
        // Wide enough: the saved width, held to 200..420.
        assert_eq!(width(1000.0, 0.0, DEFAULT_W, Pref::Auto), Some(DEFAULT_W));
        assert_eq!(width(1000.0, 0.0, 100.0, Pref::Auto), Some(MIN_W));
        assert_eq!(width(1400.0, 0.0, 900.0, Pref::Auto), Some(MAX_W));
        // Narrower than 900 it hides by itself, and the person can open it by hand...
        assert_eq!(width(899.0, 0.0, DEFAULT_W, Pref::Auto), None);
        assert_eq!(width(900.0, 0.0, DEFAULT_W, Pref::Auto), Some(DEFAULT_W));
        assert_eq!(width(724.0, 0.0, DEFAULT_W, Pref::Shown), Some(244.0), "...but the diff keeps its 480");
        assert_eq!(width(724.0, 0.0, DEFAULT_W, Pref::Shown).map(|w| 724.0 - w), Some(480.0));
        // No room even for the narrowest tree: it stays away whatever was asked.
        assert_eq!(width(600.0, 0.0, DEFAULT_W, Pref::Shown), None);
        // The steps' rail takes its 280 first.
        assert_eq!(width(1004.0, RAIL_W_FOR_TESTS, DEFAULT_W, Pref::Auto), Some(244.0));
        assert_eq!(width(900.0, RAIL_W_FOR_TESTS, DEFAULT_W, Pref::Auto), None, "200 of 140 left");
        // Hidden by hand, never; a view that has not been laid out yet has room as far as anyone knows.
        assert_eq!(width(1600.0, 0.0, DEFAULT_W, Pref::Hidden), None);
        assert_eq!(width(0.0, 0.0, DEFAULT_W, Pref::Auto), Some(DEFAULT_W));
        for card in [300.0_f32, 700.0, 899.0, 900.0, 1000.0, 1280.0, 2000.0] {
            for rail in [0.0, 280.0] {
                for pref in [Pref::Auto, Pref::Shown] {
                    if let Some(w) = width(card, rail, 420.0, pref) {
                        assert!(card - rail - w >= DIFF_MIN && (MIN_W..=MAX_W).contains(&w), "{card} {rail} {pref:?} {w}");
                    }
                }
            }
        }
    }

    /// The window is the card plus the sidebar's 268 and the card's 8 pt margin.
    fn window_of(card: f32) -> f32 {
        card + 268.0 + space::SM
    }

    #[test]
    fn under_1440_pt_of_window_the_tree_starts_hidden_while_the_rail_shows_and_the_person_s_word_wins() {
        // 1280 x 800: the card is 1004. Nobody said anything: the rail has the room and the tree stays away.
        assert_eq!(layout(1004.0, window_of(1004.0), DEFAULT_W, Pref::Auto, true), Layout { tree: None, rail: true });
        // `space t` shows it by hand: the rail folds into its dropdown instead, so the code keeps its width.
        let by_hand = layout(1004.0, window_of(1004.0), DEFAULT_W, Pref::Shown, true);
        assert_eq!(by_hand, Layout { tree: Some(DEFAULT_W), rail: false });
        assert!(1004.0 - by_hand.tree.unwrap() >= CODE_MIN, "the code is not squeezed under 720");
        // Hidden by hand: never, and the rail shows.
        assert_eq!(layout(1004.0, window_of(1004.0), DEFAULT_W, Pref::Hidden, true), Layout { tree: None, rail: true });
        // Without a rail (no walkthrough) the tree is where it always was.
        assert_eq!(layout(1004.0, window_of(1004.0), DEFAULT_W, Pref::Auto, false), Layout { tree: Some(DEFAULT_W), rail: false });
        // The window at 1440: the tree shows by default, and where the rail beside it would leave the code under 720 the rail folds.
        assert_eq!(layout(1164.0, 1440.0, DEFAULT_W, Pref::Auto, true), Layout { tree: Some(DEFAULT_W), rail: false });
        // Wide enough for both: both, and the code keeps 720.
        let wide = layout(1324.0, window_of(1324.0), DEFAULT_W, Pref::Auto, true);
        assert_eq!(wide, Layout { tree: Some(DEFAULT_W), rail: true });
        assert!(1324.0 - RAIL_W_FOR_TESTS - wide.tree.unwrap() >= CODE_MIN);
        // 1439 is under, 1440 is not: the rule is on the window.
        assert_eq!(layout(1163.0, 1439.0, DEFAULT_W, Pref::Auto, true).tree, None);
        assert!(layout(1164.0, 1440.0, DEFAULT_W, Pref::Auto, true).tree.is_some());
        // Before the first layout there is room as far as anyone knows, and a card under 900 has no rail, so the tree rule is the old one.
        assert_eq!(layout(0.0, 0.0, DEFAULT_W, Pref::Auto, true), Layout { tree: Some(DEFAULT_W), rail: true });
        assert_eq!(layout(800.0, window_of(800.0), DEFAULT_W, Pref::Auto, true), Layout { tree: None, rail: false });
        assert!(!layout(800.0, window_of(800.0), DEFAULT_W, Pref::Shown, true).rail);
    }

    const RAIL_W_FOR_TESTS: f32 = super::super::view::RAIL_W;

    #[test]
    fn the_rail_and_the_tree_never_leave_the_code_under_720_whatever_the_card_the_choice_and_the_saved_width() {
        for card in [500.0_f32, 724.0, 899.0, 900.0, 1004.0, 1164.0, 1200.0, 1266.0, 1324.0, 1600.0, 2400.0] {
            for pref in [Pref::Auto, Pref::Shown, Pref::Hidden] {
                for saved in [MIN_W, DEFAULT_W, MAX_W] {
                    let l = layout(card, window_of(card), saved, pref, true);
                    if let (true, Some(w)) = (l.rail, l.tree) {
                        assert!(card - RAIL_W_FOR_TESTS - w >= CODE_MIN, "{card} {pref:?} {saved}: {l:?}");
                    }
                    if let Some(w) = l.tree {
                        assert!(card - w >= DIFF_MIN - 0.01 && (MIN_W..=MAX_W).contains(&w), "{card} {pref:?} {saved}: {l:?}");
                    }
                    assert_eq!(l.rail, !super::super::read::rail_folded(card) && (l.tree.is_none() || card - RAIL_W_FOR_TESTS - l.tree.unwrap() >= CODE_MIN), "{card} {pref:?} {saved}: {l:?}");
                }
            }
        }
    }

    #[test]
    fn a_dragged_width_is_held_between_200_and_420() {
        assert_eq!((clamp_width(0.0), clamp_width(300.0), clamp_width(9000.0)), (200.0, 300.0, 420.0));
    }
}
