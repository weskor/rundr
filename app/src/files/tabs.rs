//! The files open in the pane, as tabs: which are open, which one is shown, and the rules of a **preview tab** (OpenCode's file panel's, and an editor's): a
//! file opened by one press of a tree row (or a link, or the file jump) lands in the one preview tab, which the next such open replaces; a double press (of
//! the row or of the tab), or doing something to the file (switching its look, finding in it, selecting lines in it, asking about it, keeping its find
//! open) pins it, and a pinned tab stays until it is closed. Closing keeps the last twenty so "Reopen closed tab" can bring one back.

use super::kind::{self, Kind, Mode};
use opencode_code_view::CodeDocState;
use opencode_code_view::data::Table;
use rune::Image;
use rune_kit::StageZoom;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

/// How many closed tabs `Reopen closed tab` can bring back.
pub const CLOSED_KEPT: usize = 20;

/// A picture as the pane draws it: the decoded image, its size on disk, whether it is an SVG (which grows to fill its stage).
pub struct Pic {
    pub image: Image,
    pub bytes: u64,
    pub svg: bool,
}

/// What a tab holds of its file.
pub enum Body {
    /// The read is out.
    Loading,
    /// Text: the lines are in the tab's code document (which a Markdown, SVG or table file's Source shows).
    Text,
    Picture(Pic),
    /// A CSV or TSV file as a table (its text is in the document, for Source).
    Table(Arc<Table>),
    /// A file with a NUL in it: its size.
    Binary(u64),
    /// Over the read cap: its size.
    TooLarge(u64),
    Missing,
    /// A socket, a device, a named pipe, or something under a system folder: why it is not opened.
    Refused(String),
    Failed(String),
}

/// What the disk had when the tab was read: to see whether it changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub len: u64,
    pub modified: Option<SystemTime>,
}

/// What is true of a tab's file that the person may want to act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The file changed on disk and the view was not brought up to date (the person had scrolled): "Changed on disk · Reload".
    Changed,
    /// The file is gone from the disk: what is shown is what was read.
    Gone,
}

pub struct Tab {
    /// A number of its own, for the keys of what it draws: a tab's code view and scroll are not another's.
    pub id: u64,
    /// Relative to the space's folder, `/`-separated.
    pub path: String,
    /// Where the file really is when it is outside the folder (a link the person confirmed): it is read from here.
    pub real: Option<PathBuf>,
    pub kind: Kind,
    /// Kept: not replaced by the next preview open.
    pub pinned: bool,
    pub mode: Mode,
    pub body: Body,
    pub doc: CodeDocState,
    pub stamp: Option<Stamp>,
    pub notice: Option<Notice>,
    /// The number of the read this tab is waiting for; an answer with another number is dropped.
    pub serial: u64,
    /// A line to scroll to and mark once the text is there and drawn (`path:line`).
    pub goto: Option<u32>,
    /// Where the file's scroll area is scrolled to, and how far it can be: the code view reports it as it moves (`opencode-code-view`'s `on_scroll`), a
    /// preview's scroll area does. What decides whether a changed file is read again under its reader.
    pub scroll: Rc<Cell<[f32; 2]>>,
    /// The scroll area has been laid out (the view built it): a scroll can be asked for.
    pub laid: Rc<Cell<bool>>,
    pub zoom: StageZoom,
    /// The zoom of each diagram of the Markdown preview.
    pub diagrams: crate::change::mermaid_view::Panes,
}

impl Tab {
    pub fn new(path: &str, real: Option<PathBuf>, default_preview: bool) -> Tab {
        let kind = kind::of(path);
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Tab {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            path: path.to_owned(),
            real,
            kind,
            pinned: false,
            // A file with a second look opens on it where the setting says so, a picture is only its picture.
            mode: if kind.has_preview() && default_preview { Mode::Preview } else { Mode::Source },
            body: Body::Loading,
            doc: CodeDocState::loading(path),
            stamp: None,
            notice: None,
            serial: 0,
            goto: None,
            scroll: Default::default(),
            laid: Default::default(),
            zoom: StageZoom::default(),
            diagrams: Default::default(),
        }
    }

    /// The key of this tab's code view; its scroll area is `<key>-scroll`.
    pub fn key(&self) -> String {
        format!("files-code-{}", self.id)
    }

    /// The key of the scroll area of whatever the tab shows (the code view's, a preview's).
    pub fn scroll_key(&self) -> String {
        format!("files-scroll-{}", self.id)
    }

    /// What the tab is called: the file's name.
    pub fn name(&self) -> &str {
        super::list::name_of(&self.path)
    }

    /// Whether the tab shows the file's second look now: a rendered Markdown file, a table, a picture (a picture file is only that; an SVG is it in Preview).
    pub fn previewing(&self) -> bool {
        match &self.body {
            Body::Picture(_) => self.kind == Kind::Image || self.mode == Mode::Preview,
            Body::Table(_) => self.mode == Mode::Preview,
            Body::Text => self.kind == Kind::Markdown && self.mode == Mode::Preview,
            _ => false,
        }
    }

    /// Whether the file has lines the code view shows (and Find, wrap and a line selection act on): text shown as its source.
    pub fn is_source(&self) -> bool {
        matches!(self.body, Body::Text | Body::Table(_) | Body::Picture(Pic { svg: true, .. })) && !self.previewing()
    }
}

/// A tab that was closed, enough to bring it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Closed {
    pub path: String,
    pub real: Option<PathBuf>,
    pub mode: Mode,
}

#[derive(Default)]
pub struct Tabs {
    pub list: Vec<Tab>,
    pub active: Option<usize>,
    closed: Vec<Closed>,
}

impl Tabs {
    pub fn find(&self, path: &str) -> Option<usize> {
        self.list.iter().position(|t| t.path == path)
    }

    pub fn shown(&self) -> Option<&Tab> {
        self.active.and_then(|i| self.list.get(i))
    }

    pub fn shown_mut(&mut self) -> Option<&mut Tab> {
        self.active.and_then(|i| self.list.get_mut(i))
    }

    /// Opens `path`: its tab if it has one (shown, and pinned when `pin`), else a new tab: the preview tab's place if there is an unpinned one and this is
    /// not a pin, else after the shown tab. Returns the index and whether a tab was made (its file is to be read).
    pub fn open(&mut self, path: &str, real: Option<PathBuf>, pin: bool, default_preview: bool) -> (usize, bool) {
        if let Some(i) = self.find(path) {
            self.list[i].pinned |= pin;
            self.active = Some(i);
            return (i, false);
        }
        let mut tab = Tab::new(path, real, default_preview);
        tab.pinned = pin;
        let at = if !pin && let Some(p) = self.list.iter().position(|t| !t.pinned) {
            // The preview tab is replaced where it stands.
            self.list[p] = tab;
            p
        } else {
            let at = self.active.map_or(self.list.len(), |a| a + 1).min(self.list.len());
            self.list.insert(at, tab);
            at
        };
        self.active = Some(at);
        (at, true)
    }

    pub fn pin(&mut self, i: usize) {
        if let Some(t) = self.list.get_mut(i) {
            t.pinned = true;
        }
    }

    fn remember(&mut self, tab: &Tab) {
        self.closed.push(Closed { path: tab.path.clone(), real: tab.real.clone(), mode: tab.mode });
        if self.closed.len() > CLOSED_KEPT {
            self.closed.remove(0);
        }
    }

    /// Closes tab `i`; the tab that takes its place is shown if it was the shown one (the one to its right, else the one to its left).
    pub fn close(&mut self, i: usize) {
        if i >= self.list.len() {
            return;
        }
        let tab = self.list.remove(i);
        self.remember(&tab);
        self.active = match self.active {
            _ if self.list.is_empty() => None,
            Some(a) if a == i => Some(i.min(self.list.len() - 1)),
            Some(a) if a > i => Some(a - 1),
            other => other,
        };
    }

    /// Closes every tab but `keep`, which is shown.
    pub fn close_others(&mut self, keep: usize) {
        if keep >= self.list.len() {
            return;
        }
        let kept = self.list.remove(keep);
        for tab in std::mem::take(&mut self.list) {
            self.remember(&tab);
        }
        self.list.push(kept);
        self.active = Some(0);
    }

    /// The tab closed last, to open again.
    pub fn reopen(&mut self) -> Option<Closed> {
        self.closed.pop()
    }

    pub fn can_reopen(&self) -> bool {
        !self.closed.is_empty()
    }

    /// The next (`1`) or previous (`-1`) tab, round the strip.
    pub fn step(&mut self, by: isize) {
        let n = self.list.len() as isize;
        if let (Some(a), true) = (self.active, n > 0) {
            self.active = Some((a as isize + by).rem_euclid(n) as usize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(t: &Tabs) -> Vec<&str> {
        t.list.iter().map(|t| t.path.as_str()).collect()
    }

    #[test]
    fn a_plain_open_lands_in_the_one_preview_tab_and_replaces_it_until_it_is_pinned() {
        let mut t = Tabs::default();
        assert_eq!(t.open("a.rs", None, false, true), (0, true));
        assert_eq!(t.open("b.rs", None, false, true), (0, true), "the preview tab is where the next file goes");
        assert_eq!(paths(&t), ["b.rs"]);
        t.pin(0);
        assert_eq!(t.open("c.rs", None, false, true), (1, true), "a pinned tab stays and the next preview is after it");
        assert_eq!(t.open("d.rs", None, false, true), (1, true));
        assert_eq!(paths(&t), ["b.rs", "d.rs"]);
        // Opening a file that is open shows it, and a pin (a double press) keeps it.
        assert_eq!(t.open("d.rs", None, true, true), (1, false));
        assert!(t.list[1].pinned);
        assert_eq!(t.open("e.rs", None, false, true), (2, true), "no preview tab is left to replace");
        assert_eq!(paths(&t), ["b.rs", "d.rs", "e.rs"]);
        // A new tab opens after the shown one.
        t.active = Some(0);
        assert_eq!(t.open("f.rs", None, true, true), (1, true));
        assert_eq!(paths(&t), ["b.rs", "f.rs", "d.rs", "e.rs"]);
    }

    #[test]
    fn closing_shows_the_neighbour_and_reopening_brings_the_last_closed_back() {
        let mut t = Tabs::default();
        for p in ["a", "b", "c", "d"] {
            t.open(p, None, true, true);
        }
        t.active = Some(1);
        t.close(1);
        assert_eq!((paths(&t), t.active), (vec!["a", "c", "d"], Some(1)), "the one to its right");
        t.close(2);
        assert_eq!((paths(&t), t.active), (vec!["a", "c"], Some(1)), "the last: the one to its left");
        t.active = Some(1);
        t.close(0);
        assert_eq!(t.active, Some(0), "a tab before the shown one closed: the shown one is the same tab");
        assert_eq!(t.shown().map(|t| t.path.as_str()), Some("c"));
        assert_eq!(t.reopen().map(|c| c.path), Some("a".to_owned()), "the most recently closed first");
        assert_eq!(t.reopen().map(|c| c.path), Some("d".to_owned()));
        assert_eq!(t.reopen().map(|c| c.path), Some("b".to_owned()));
        assert_eq!(t.reopen(), None);
        t.close(0);
        assert_eq!((t.list.len(), t.active), (0, None));
    }

    #[test]
    fn close_others_keeps_one_and_remembers_the_rest_and_the_strip_wraps_both_ways() {
        let mut t = Tabs::default();
        for p in ["a", "b", "c"] {
            t.open(p, None, true, true);
        }
        t.close_others(1);
        assert_eq!((paths(&t), t.active), (vec!["b"], Some(0)));
        assert!(t.can_reopen());
        let mut back = Vec::new();
        while let Some(c) = t.reopen() {
            back.push(c.path);
        }
        assert_eq!(back, ["c", "a"].map(str::to_owned), "every other tab was kept for reopening");
        for p in ["x", "y"] {
            t.open(p, None, true, true);
        }
        t.active = Some(0);
        t.step(-1);
        assert_eq!(t.active, Some(2), "before the first is the last");
        t.step(1);
        assert_eq!(t.active, Some(0));
    }

    #[test]
    fn only_the_last_twenty_closed_tabs_are_kept() {
        let mut t = Tabs::default();
        for i in 0..30 {
            t.open(&format!("f{i}"), None, true, true);
        }
        for _ in 0..30 {
            t.close(0);
        }
        let mut n = 0;
        while t.reopen().is_some() {
            n += 1;
        }
        assert_eq!(n, CLOSED_KEPT);
    }

    #[test]
    fn a_file_with_a_second_look_opens_on_it_where_the_setting_says_so() {
        assert_eq!(Tab::new("a.md", None, true).mode, Mode::Preview);
        assert_eq!(Tab::new("a.md", None, false).mode, Mode::Source);
        assert_eq!(Tab::new("a.rs", None, true).mode, Mode::Source, "nothing to preview");
        assert_eq!(Tab::new("a.png", None, true).mode, Mode::Source, "a picture has one look, which is not a mode");
    }
}
