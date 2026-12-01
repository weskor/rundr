//! The space folder as a tree, one folder at a time: what is listed, which folders are open, and the kit's [`TreeModel`] the rows are drawn from.
//!
//! - **Lazy.** The model holds the entries of the folders that are open and have been read, and a closed or unread folder is a branch with no children.
//!   Opening a folder asks for its entries (`files::load`, on a worker) and the rows appear when they land; nothing reads the repository as a whole, and a
//!   folder of ten thousand names is ten thousand model nodes of which the kit's virtual list builds the dozens in view.
//! - **Rebuilt, not edited.** The kit's model has no removal, so a change to what is listed or what is open makes the model again from the listings
//!   ([`TreeState::rebuild`]), keeping the cursor on the same path. That costs the visible nodes and happens when a listing lands or a folder opens.
//! - **Filtered** (`/` or the filter field): the files the filter's index and the open folders hold, scored by name as the Changes view's file jump scores
//!   them, at most [`FILTER_SHOWN`], laid out as folders and files. The index is read once, when the filter is first used, off the UI thread.

use super::list::{self, Entry, Kind as EntryKind, Link, Listing};
use rune_kit::{FileNode, FileTree, TreeModel};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// The most files a filter shows.
pub const FILTER_SHOWN: usize = 300;
/// What "Expand all" opens in one press: folders, and the entries they hold in all. Past either it stops, and says so.
pub const EXPAND_FOLDERS: usize = 400;
pub const EXPAND_ENTRIES: usize = 6_000;

/// What a row carries besides its name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub ignored: bool,
    pub link: Option<Link>,
    /// Not a file or a folder: a socket, a device, a pipe.
    pub special: Option<&'static str>,
}

pub type Node = FileNode<Meta>;
pub type Model = TreeModel<Node>;

/// A folder's entries, or what is happening to them.
#[derive(Debug)]
pub enum Dir {
    /// Asked for; the number of the ask, so an old answer is dropped.
    Loading(u64),
    Ready(Listing),
    Failed(String),
}

/// The list of files the filter searches.
#[derive(Clone, Debug, Default)]
pub enum Index {
    #[default]
    None,
    Loading(u64),
    Ready(Arc<Vec<String>>),
}

pub struct TreeState {
    pub dirs: HashMap<String, Dir>,
    pub expanded: BTreeSet<String>,
    pub model: Model,
    /// The filter as typed.
    pub query: String,
    pub index: Index,
    pub show_hidden: bool,
    pub show_ignored: bool,
    /// The path the pane has open (the one the tree marks), whatever the cursor is on.
    pub shown: Option<String>,
    /// What an "Expand all" may still open (entries), while one is going.
    pub budget: usize,
    /// The numbers of asks made so far.
    asks: u64,
}

impl Default for TreeState {
    fn default() -> Self {
        TreeState { dirs: HashMap::new(), expanded: BTreeSet::new(), model: new_model(), query: String::new(), index: Index::None, show_hidden: false, show_ignored: false, shown: None, budget: 0, asks: 0 }
    }
}

/// The element key of the tree (its rows are keyed by path inside it).
pub const KEY: &str = "files-tree";

fn new_model() -> Model {
    TreeModel::new().key(KEY)
}

fn node(dir: &str, e: &Entry) -> Node {
    let meta = Meta {
        ignored: e.ignored,
        link: match &e.kind {
            EntryKind::Link(l) => Some(l.clone()),
            _ => None,
        },
        special: match e.kind {
            EntryKind::Special(what) => Some(what),
            _ => None,
        },
    };
    FileNode { name: e.name.clone(), path: list::join(dir, &e.name), dir: e.is_dir(), data: Some(meta) }
}

impl TreeState {
    pub fn new(show_hidden: bool, show_ignored: bool) -> TreeState {
        TreeState { show_hidden, show_ignored, ..Default::default() }
    }

    /// A number for a new ask of the disk.
    pub fn ask(&mut self) -> u64 {
        self.asks += 1;
        self.asks
    }

    pub fn filtering(&self) -> bool {
        !self.query.trim().is_empty()
    }

    /// Whether the folder `rel` still has to be read to be shown: it is not read and not being read.
    pub fn wants(&self, rel: &str) -> bool {
        !self.dirs.contains_key(rel)
    }

    pub fn set_open(&mut self, rel: &str, open: bool) {
        if open {
            self.expanded.insert(rel.to_owned());
        } else {
            self.expanded.remove(rel);
        }
        self.model.set_expanded(rel, open);
    }

    /// Opens every folder above `path`, so its row shows: the ones that are not read yet are returned, to be asked for.
    pub fn reveal(&mut self, path: &str) -> Vec<String> {
        let mut need = Vec::new();
        let mut up = list::parent(path);
        let mut chain = Vec::new();
        while !up.is_empty() {
            chain.push(up.to_owned());
            up = list::parent(up);
        }
        for dir in chain.into_iter().rev() {
            self.expanded.insert(dir.clone());
            if self.wants(&dir) {
                need.push(dir);
            }
        }
        self.rebuild();
        need
    }

    /// Every folder the listings know of is open. The ones not read yet are returned (at most [`EXPAND_FOLDERS`]); each that lands opens its own, until
    /// the entries it brought in all pass [`EXPAND_ENTRIES`].
    pub fn expand_all(&mut self) -> Vec<String> {
        self.budget = EXPAND_ENTRIES;
        let mut need = Vec::new();
        let known: Vec<String> = self
            .dirs
            .iter()
            .filter_map(|(dir, state)| match state {
                Dir::Ready(l) => Some(l.entries.iter().filter(|e| e.is_dir()).map(|e| list::join(dir, &e.name)).collect::<Vec<_>>()),
                _ => None,
            })
            .flatten()
            .collect();
        for dir in known {
            self.expanded.insert(dir.clone());
            if self.wants(&dir) && need.len() < EXPAND_FOLDERS {
                need.push(dir);
            }
        }
        self.rebuild();
        need
    }

    pub fn collapse_all(&mut self) {
        self.expanded.clear();
        self.budget = 0;
        self.rebuild();
    }

    /// A folder's listing landed. While an "Expand all" is going its folders open too, and the ones that are not read are returned.
    pub fn landed(&mut self, rel: &str, listing: Listing) -> Vec<String> {
        let mut need = Vec::new();
        if self.budget > 0 && self.expanded.contains(rel) {
            self.budget = self.budget.saturating_sub(listing.entries.len());
            for e in listing.entries.iter().filter(|e| e.is_dir()) {
                let child = list::join(rel, &e.name);
                if self.budget > 0 && need.len() < EXPAND_FOLDERS {
                    self.expanded.insert(child.clone());
                    need.push(child);
                }
            }
        }
        self.dirs.insert(rel.to_owned(), Dir::Ready(listing));
        self.rebuild();
        need
    }

    /// The model again, from the listings and what is open (or from the filter's matches): the cursor stays on its path where that is still a row.
    pub fn rebuild(&mut self) {
        let cursor = self.model.cursor().map(str::to_owned);
        self.model = if self.filtering() { self.filtered() } else { self.lazy() };
        if let Some(c) = cursor.filter(|c| self.model.contains(c)) {
            self.model.select(&c);
        } else if let Some(shown) = self.shown.clone().filter(|p| self.model.contains(p)) {
            self.model.select(&shown);
        }
    }

    fn lazy(&self) -> Model {
        let mut model = new_model();
        self.emit(&mut model, None, "");
        model
    }

    fn emit(&self, model: &mut Model, parent: Option<&str>, rel: &str) {
        let Some(Dir::Ready(listing)) = self.dirs.get(rel) else { return };
        for e in &listing.entries {
            let n = node(rel, e);
            let path = n.path.clone();
            if e.is_dir() {
                model.insert_branch(parent, path.clone(), n);
                if self.expanded.contains(&path) {
                    model.set_expanded(&path, true);
                    self.emit(model, Some(&path), &path);
                }
            } else {
                model.insert(parent, path, n);
            }
        }
    }

    /// The files the filter matches: the index's and those of the folders that are read, by score, best first.
    pub fn matches(&self) -> (Vec<String>, usize) {
        let query = self.query.trim().to_lowercase();
        let mut files: Vec<&str> = Vec::new();
        if let Index::Ready(all) = &self.index {
            files.extend(all.iter().map(String::as_str));
        }
        let loaded: Vec<String> = self
            .dirs
            .iter()
            .filter_map(|(dir, d)| match d {
                Dir::Ready(l) => Some(l.entries.iter().filter(|e| !e.is_dir()).map(|e| list::join(dir, &e.name)).collect::<Vec<_>>()),
                _ => None,
            })
            .flatten()
            .collect();
        files.extend(loaded.iter().map(String::as_str));
        files.sort_unstable();
        files.dedup();
        let mut hits: Vec<(i32, &str)> = files.into_iter().filter_map(|p| crate::change::commitpick::score(&query, p).map(|s| (s, p))).collect();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        let total = hits.len();
        (hits.into_iter().take(FILTER_SHOWN).map(|(_, p)| p.to_owned()).collect(), total)
    }

    fn filtered(&self) -> Model {
        let (found, _) = self.matches();
        let mut model = FileTree::new().key(KEY).compact_folders(false).build(found.into_iter().map(|p| (p, Meta::default())));
        model.expand_all();
        model
    }

    /// How many matches the filter has, and how many it shows.
    pub fn counts(&self) -> (usize, usize) {
        if !self.filtering() {
            return (0, 0);
        }
        let (shown, total) = self.matches();
        (shown.len(), total)
    }

    /// The paths in the order the rows show them.
    #[cfg(test)]
    pub fn rows(&self) -> Vec<String> {
        (0..self.model.visible_len()).filter_map(|i| self.model.visible_id(i).map(str::to_owned)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::list::{Entry, Kind};

    fn entry(name: &str, dir: bool) -> Entry {
        Entry { name: name.to_owned(), kind: if dir { Kind::Dir } else { Kind::File }, ignored: false }
    }

    fn listing(entries: Vec<Entry>) -> Listing {
        Listing { entries, stamp: None, cut: None }
    }

    #[test]
    fn a_folder_that_is_open_and_read_shows_its_entries_and_a_closed_or_unread_one_shows_none() {
        let mut t = TreeState::default();
        t.landed("", listing(vec![entry("src", true), entry("docs", true), entry("README.md", false)]));
        assert_eq!(t.rows(), ["src", "docs", "README.md"]);
        t.landed("src", listing(vec![entry("main.rs", false)]));
        assert_eq!(t.rows(), ["src", "docs", "README.md"], "read but closed");
        t.set_open("src", true);
        t.rebuild();
        assert_eq!(t.rows(), ["src", "src/main.rs", "docs", "README.md"]);
        assert!(t.wants("docs") && !t.wants("src"));
        // Open and not read yet: a branch that shows nothing under it, and is asked for.
        t.set_open("docs", true);
        t.rebuild();
        assert_eq!(t.rows(), ["src", "src/main.rs", "docs", "README.md"]);
        assert!(t.wants("docs"));
        t.landed("docs", listing(vec![entry("guide.md", false)]));
        assert_eq!(t.rows(), ["src", "src/main.rs", "docs", "docs/guide.md", "README.md"]);
        t.collapse_all();
        assert_eq!(t.rows(), ["src", "docs", "README.md"]);
    }

    #[test]
    fn the_cursor_stays_on_its_path_when_the_model_is_made_again() {
        let mut t = TreeState::default();
        t.landed("", listing(vec![entry("a", true), entry("b.txt", false), entry("c.txt", false)]));
        t.model.select("c.txt");
        t.landed("a", listing(vec![entry("x", false)]));
        t.set_open("a", true);
        t.rebuild();
        assert_eq!(t.model.cursor(), Some("c.txt"));
        assert_eq!(t.rows(), ["a", "a/x", "b.txt", "c.txt"]);
    }

    #[test]
    fn expand_all_opens_what_is_known_and_the_folders_it_reads_open_theirs_until_the_budget_is_spent() {
        let mut t = TreeState::default();
        t.landed("", listing(vec![entry("a", true), entry("b", true)]));
        let need = t.expand_all();
        assert_eq!(need, ["a", "b"], "the unread ones are asked for");
        let more = t.landed("a", listing(vec![entry("a1", true), entry("f.txt", false)]));
        assert_eq!(more, ["a/a1"], "a folder that lands while one is going opens its own");
        t.budget = 1;
        let more = t.landed("b", listing(vec![entry("b1", true), entry("b2", true)]));
        assert!(more.is_empty(), "the budget is spent");
        assert!(t.expanded.contains("b") && !t.expanded.contains("b/b1"));
    }

    #[test]
    fn revealing_a_path_opens_the_folders_above_it_and_says_which_are_unread() {
        let mut t = TreeState::default();
        t.landed("", listing(vec![entry("a", true)]));
        let need = t.reveal("a/b/c.txt");
        assert_eq!(need, ["a", "a/b"]);
        assert!(t.expanded.contains("a") && t.expanded.contains("a/b"));
    }

    #[test]
    fn the_filter_shows_the_matching_files_with_the_folders_that_lead_to_them() {
        let mut t = TreeState::default();
        t.landed("", listing(vec![entry("src", true), entry("notes.txt", false)]));
        t.landed("src", listing(vec![entry("parser.rs", false), entry("lexer.rs", false)]));
        t.index = Index::Ready(Arc::new(vec!["src/parser.rs".into(), "src/lexer.rs".into(), "docs/parser-notes.md".into(), "notes.txt".into()]));
        t.query = "parse".into();
        t.rebuild();
        assert_eq!(t.rows(), ["docs", "docs/parser-notes.md", "src", "src/parser.rs"], "from the index too, folders opened");
        assert_eq!(t.counts(), (2, 2));
        t.query = String::new();
        t.rebuild();
        assert_eq!(t.rows(), ["src", "notes.txt"]);
        assert_eq!(t.counts(), (0, 0));
    }
}
