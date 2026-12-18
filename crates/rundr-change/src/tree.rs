use crate::{Change, Views};
use crate::rows::Row;
use crate::layout::PANEL_W;
use rundr_explain::kinds::Kind;
use rundr_explain::model::{DiffFile, DiffIndex, FileStatus};
use rune_kit::{FileNode, FileTree, TreeModel};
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

/// What Review draws beside the diff, for a card `card` points wide (0 before the first layout: there is room as far as anyone knows), the tree's `saved` width
/// and the person's `pref`: the tree's width, or `None` when it is not drawn. `Shown` and `Hidden` are the person's word and win; `Auto` draws it where the code
/// keeps its [`CODE_MIN`].
pub fn layout(card: f32, saved: f32, pref: Pref) -> Option<f32> {
    width(card, 0.0, saved, pref)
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
    query.split_whitespace().all(|word| contains_caseless(path, word))
}

/// Whether `word` is in `text`, case aside. The filter asks this of every file at every key (5,000 files in a large change), and paths are nearly always ASCII: those are compared in place;
/// anything else takes the lowercased copies, which say the same for ASCII.
fn contains_caseless(text: &str, word: &str) -> bool {
    if text.is_ascii() && word.is_ascii() && !word.is_empty() {
        return text.as_bytes().windows(word.len()).any(|at| at.eq_ignore_ascii_case(word.as_bytes()));
    }
    text.to_lowercase().contains(&word.to_lowercase())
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

/// Whether the rows in view moving from `before` to `after` change the file [`followed`]: what the page draws of the rows in view, so the only thing that asks for the view to run again.
pub fn follow_moves(rows: &[Row], cursor: usize, before: &Range<usize>, after: &Range<usize>) -> bool {
    followed(rows, cursor, before) != followed(rows, cursor, after)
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
    /// How many times the tree followed: the view mounts a mark keyed by it, which asks for the tree's scroll to `followed` (a follow of the same file again, after the tree was rebuilt, scrolls again).
    pub follows: u32,
    /// The follow (a value of `follows`) whose scroll was last asked for. The mark mounts again whenever the tree's column does (the Walkthrough and back, another view and back, a resize past the
    /// breakpoint, the files landing after a skeleton), and the person may have wheeled the tree elsewhere since: it asks only for a follow it has not asked for ([`Pane::take_scroll`]). Not a phase:
    /// it is an identity compared with `follows` (equal: asked), has no states of its own and no order of events to get wrong; it is written in the mount handler, which says `live_only` because the view reads it nowhere.
    pub scrolled: u32,
    /// The Change view's width as it was last laid out; 0 until it has been.
    pub card_w: f32,
}

impl Default for Pane {
    fn default() -> Pane {
        Pane { model: TreeModel::new().key(KEY), scope: Scope::Changed, query: String::new(), kind: None, followed: None, follows: 0, scrolled: 0, card_w: 0.0 }
    }
}

impl Pane {
    /// Whether the scroll to the file of follow `follow` is still to be asked, and from now on it is not: true once per follow however many times the mark of it mounts.
    pub fn take_scroll(&mut self, follow: u32) -> bool {
        std::mem::replace(&mut self.scrolled, follow) != follow
    }
}

impl<V: Views> Change<V> {
    /// The tree built again for the index, the scope and the files at the head, with the filter applied. It follows the diff again
    /// the next time the view is polled.
    pub fn tree_rebuild(&mut self) {
        self.browse.tree.model = model(self.subject.index.as_ref(), self.browse.tree.scope, &self.browse.files.paths, &self.kinds.kind_map, self.kinds.hide_tests);
        self.browse.tree.followed = None;
        self.tree_filter();
    }
    /// Narrows the tree to the files the filter matches and, in the `Changed` scope, to the kind the chips chose (folders of matches stay), or shows
    /// it all again. The kind narrows the tree only, never the diff.
    pub fn tree_filter(&mut self) {
        let query = self.browse.tree.query.clone();
        let kind = self.browse.tree.kind.filter(|_| self.browse.tree.scope == Scope::Changed);
        if query.trim().is_empty() && kind.is_none() {
            self.browse.tree.model.clear_filter();
        } else {
            let kinds = &self.kinds.kind_map;
            self.browse.tree.model.filter(|n| !n.dir && matches(&n.path, &query) && kind.is_none_or(|k| kinds.get(&n.path) == Some(&k)));
        }
    }
    /// The path of the file being read: the open file buffer's, else the diff's file under the cursor or pinned in the sticky header
    /// ([`followed`]).
    pub fn followed_path(&self) -> Option<String> {
        if let Some(buffer) = &self.browse.buffer {
            return Some(buffer.path.clone());
        }
        let f = followed(&self.body.rows, self.nav.cursor, &self.nav.visible)?;
        self.body.diff.files().get(f).map(|file| file.path().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use rundr_explain::model::{DiffFile, FileStatus};

    fn file(path: &str, status: FileStatus, adds: u32, dels: u32) -> DiffFile {
        DiffFile { path: path.to_owned(), old_path: None, status, binary: false, is_lock: false, typechange: false, additions: adds, deletions: dels, hunks: Vec::new() }
    }

    /// The visible rows top to bottom: `name` for a file, `name/` for a folder, indented by depth.
    fn outline(m: &Model) -> Vec<String> {
        (0..m.visible_len())
            .filter_map(|r| m.visible_id(r).map(|id| (id.to_owned(), m.get(id).unwrap(), m.depth(id).unwrap())))
            .map(|(_, n, depth)| format!("{}{}{}", " ".repeat(depth as usize), n.name, if n.dir { "/" } else { "" }))
            .collect()
    }

    /// The harm: a file the filter hides that it should show. The in-place comparison of ASCII and the lowercased copies it stands in for say the same, at both ends of the path and across the
    /// two kinds of text.
    #[test]
    fn the_filter_matches_as_the_lowercased_copies_do() {
        let slow = |path: &str, query: &str| query.split_whitespace().all(|w| path.to_lowercase().contains(&w.to_lowercase()));
        let paths = ["src/Review/Parse.RS", "Cargo.lock", "a", "docs/Übersicht.md", "src/\u{212a}elvin.rs", ""];
        let queries = ["parse", "SRC rs", "review/parse.rs", "src/review/parse.rsx", "lock cargo", "a", "ab", "übersicht", "ÜBER", "k", "\u{212a}", "s  r", "", " "];
        for path in paths {
            for query in queries {
                assert_eq!(matches(path, query), slow(path, query), "{path:?} against {query:?}");
            }
        }
        assert!(matches("src/Review/Parse.RS", "review PARSE") && !matches("src/Review/Parse.RS", "review fold"));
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
    fn every_kind_of_file_has_its_mark_and_a_type_change_is_not_a_modification() {
        let mut typed = file("link", FileStatus::Modified, 1, 1);
        typed.typechange = true;
        let kinds = [
            (file("a", FileStatus::Added, 1, 0), Mark::Added, false),
            (file("m", FileStatus::Modified, 1, 0), Mark::Modified, false),
            (file("d", FileStatus::Deleted, 0, 4), Mark::Deleted, true),
            (file("r", FileStatus::Renamed, 0, 0), Mark::Renamed, false),
            (typed, Mark::TypeChanged, true),
        ];
        for (file, mark, dimmed) in kinds {
            let entry = Entry::of(&file, Kind::Source);
            assert_eq!((entry.mark, entry.dimmed), (Some(mark), dimmed), "{}", file.path);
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

    /// The page draws the visible rows only as the file it follows (the bar's `3/200`, the tree's highlight), so it is built again when scrolling moves that and not before: a bar that is not
    /// built again would say the file that was in view a moment ago.
    /// The tree's column goes away and comes back (Walkthrough and back, a resize under the breakpoint and back, the files landing): its mark mounts again for the same follow, and the person's wheel in the tree stays where it is.
    #[test]
    fn a_mark_that_mounts_again_for_the_same_follow_asks_no_scroll() {
        let mut pane = Pane { follows: 1, ..Pane::default() };
        assert!(pane.take_scroll(1), "the follow asks once");
        assert!(!pane.take_scroll(1), "the column came back: the same follow is not asked again");
        assert!(!pane.take_scroll(1));
        pane.follows = 2;
        assert!(pane.take_scroll(2), "the diff went to another file: asked");
        assert!(!pane.take_scroll(2));
    }

    #[test]
    fn scrolling_asks_for_the_view_only_when_the_file_that_is_followed_changes() {
        // Rows 0 to 3 are file 0 (its header and three lines), 4 to 7 file 1, 8 to 11 file 2.
        let rows: Vec<Row> = (0..3u32).flat_map(|f| std::iter::once(Row::File(f)).chain((0..3).map(move |i| Row::Line { f, h: 0, i }))).collect();
        // The cursor is out of view (row 11, file 2): the file of the first row in view is the one followed.
        assert!(!follow_moves(&rows, 11, &(0..3), &(1..4)), "the first row in view is file 0's still");
        assert!(!follow_moves(&rows, 11, &(0..3), &(0..3)), "nothing moved");
        assert!(follow_moves(&rows, 11, &(3..6), &(4..7)), "row 3 is file 0's, row 4 file 1's");
        // The cursor in view (row 5, file 1) is the file, wherever the rest of the view goes.
        assert!(!follow_moves(&rows, 5, &(3..8), &(4..9)));
        // The cursor left the view: the first row in view is the file again, the same one or another.
        assert!(!follow_moves(&rows, 5, &(3..8), &(6..10)), "row 6 is file 1's, the cursor's file");
        assert!(follow_moves(&rows, 5, &(3..8), &(8..12)), "row 8 is file 2's");
        // With nothing known to be in view the cursor's file is followed (file 0); a view that holds another file's first row follows that.
        assert!(follow_moves(&rows, 1, &(0..0), &(8..11)));
    }

}
