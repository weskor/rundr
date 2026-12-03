use rune_kit::ComboboxOption;
use rundr_explain::find::GrepResult;
use crate::{Change, Views};
use crate::rows::Row;
use crate::select::Selection;
use crate::Search;
use rundr_explain::find::{GrepMatch};
use std::collections::HashMap;
use std::ops::Range;

/// The repository's files at the head: asked for the first time the file jump opens, once per change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Files {
    #[default]
    NotAsked,
    Loading,
    Ready,
    Failed(String),
}

/// The picker's rows: every file at the head, the ones this change touches first, each marked with its `+N −M`.
#[derive(Debug, Default)]
pub struct FileList {
    pub state: Files,
    pub options: Vec<ComboboxOption>,
    /// The same files as plain paths, for the file tree's `All` scope.
    pub paths: Vec<String>,
}

/// What the diff was in when a file buffer took its place: the rows, the cursor and the search.
#[derive(Debug)]
pub struct Parked {
    pub rows: Vec<Row>,
    pub cursor: usize,
    pub search: Search,
    pub visible: Range<usize>,
    pub selection: Option<Selection>,
}

/// A whole file at the head, drawn in place of the diff while it is open: its lines are the rows (`Row::Code`).
#[derive(Debug)]
pub struct Buffer {
    pub path: String,
    pub truncated: bool,
    pub text: String,
    pub lines: Vec<(u32, u32)>,
    /// The lines this change added, by line number: where each is in the diff (the kit's file, hunk, and line of the hunk).
    pub changed: HashMap<u32, (u32, u32, u32)>,
    /// Most digits a line number takes.
    pub digits: u32,
    pub parked: Parked,
    /// Which buffer this is: a new one (even of the same file) is a new number, so what draws it knows to take its text again.
    pub serial: u64,
    /// The diff's rows changed while the buffer was open: they are laid out again when it closes.
    pub stale: bool,
}

impl Buffer {
    pub fn line(&self, no: u32) -> &str {
        match self.lines.get((no as usize).wrapping_sub(1)) {
            Some(&(a, b)) => self.text.get(a as usize..b as usize).unwrap_or(""),
            None => "",
        }
    }

    /// The number of lines.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Whether the file has no lines.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The whole text of the file.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The lines (from 1) this change added.
    pub fn added(&self) -> std::collections::HashSet<u32> {
        self.changed.keys().copied().collect()
    }
}

/// The repository search: what was typed, the answer to the last Enter, and the row the keys are on.
#[derive(Debug, Default)]
pub struct GrepState {
    /// What was typed last (it comes back when the panel opens again).
    pub query: String,
    /// What the answer is for: Enter on the same text opens a result, on other text searches again.
    pub ran: String,
    pub found: Option<GrepResult>,
    pub error: Option<String>,
    pub busy: bool,
    /// The match the keys are on, an index into `found`'s matches.
    pub active: usize,
    /// Which search the next answer is for: an older one is dropped.
    pub seq: u64,
}

/// A row of the results: a file with its count of matches, or one match (an index into the answer's matches).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GrepRow {
    Head { path: String, count: usize },
    Hit(usize),
}

impl GrepState {
    /// The results grouped by file in the order git found them.
    pub fn rows(&self) -> Vec<GrepRow> {
        let Some(found) = &self.found else { return Vec::new() };
        let mut rows = Vec::new();
        let mut at = 0;
        while at < found.matches.len() {
            let path = &found.matches[at].path;
            let count = found.matches[at..].iter().take_while(|m| &m.path == path).count();
            rows.push(GrepRow::Head { path: path.clone(), count });
            rows.extend((at..at + count).map(GrepRow::Hit));
            at += count;
        }
        rows
    }

    /// What the panel says about the search in words: it is running, it failed, what it found, or that it stopped at its limit.
    pub fn status(&self) -> String {
        if self.busy {
            return "Searching\u{2026}".to_owned();
        }
        if let Some(error) = &self.error {
            return error.clone();
        }
        let Some(found) = &self.found else { return "Enter searches the whole repository at the head of the change.".to_owned() };
        let files = self.rows().iter().filter(|r| matches!(r, GrepRow::Head { .. })).count();
        let n = found.matches.len();
        match (n, found.truncated) {
            (0, _) => "No match".to_owned(),
            (_, true) => format!("The first {n} matches, in {files} {}: the search stopped there. Narrow the query.", if files == 1 { "file" } else { "files" }),
            (1, false) => "1 match in 1 file".to_owned(),
            (_, false) => format!("{n} matches in {files} {}", if files == 1 { "file" } else { "files" }),
        }
    }

    pub fn hit(&self, n: usize) -> Option<&GrepMatch> {
        self.found.as_ref()?.matches.get(n)
    }

    /// The index in [`GrepState::rows`] of match `n`.
    pub fn row_of(&self, n: usize) -> usize {
        self.rows().iter().position(|r| *r == GrepRow::Hit(n)).unwrap_or(0)
    }

    /// How many matches there are.
    pub fn len(&self) -> usize {
        self.found.as_ref().map_or(0, |f| f.matches.len())
    }

    /// Whether there are no matches.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<V: Views> Change<V> {
    /// Fills the picker from the file list that arrived: this change's files first (as the diff has them), then the rest.
    pub fn set_files(&mut self, paths: &[String]) {
        let mut touched: HashMap<&str, (usize, usize)> = HashMap::new();
        let mut order: Vec<&str> = Vec::new();
        if let Some(index) = &self.subject.index {
            for file in &index.files {
                touched.insert(file.path.as_str(), (file.additions as usize, file.deletions as usize));
                order.push(file.path.as_str());
            }
        }
        let at_head: std::collections::HashSet<&str> = paths.iter().map(String::as_str).collect();
        let mut options: Vec<ComboboxOption> = order
            .iter()
            .filter(|p| at_head.contains(*p))
            .map(|p| {
                let (adds, dels) = touched[p];
                let mut option = ComboboxOption::new(*p, *p);
                option.detail = format!("+{adds} \u{2212}{dels}");
                option
            })
            .collect();
        options.extend(paths.iter().filter(|p| !touched.contains_key(p.as_str())).map(|p| ComboboxOption::new(p.as_str(), p.as_str())));
        self.browse.files = FileList { state: Files::Ready, options, paths: paths.to_vec() };
        if self.browse.tree.scope == crate::tree::Scope::All {
            self.tree_rebuild();
        }
    }
    /// `q` and Escape in the buffer: the diff is back, the cursor where it was.
    pub fn leave_buffer(&mut self) {
        let Some(buffer) = self.browse.buffer.take() else { return };
        let Buffer { parked, stale, .. } = buffer;
        self.body.rows = parked.rows;
        self.nav.cursor = parked.cursor;
        self.nav.search = parked.search;
        self.nav.visible = parked.visible;
        self.writing.selection = parked.selection;
        self.reading.dwell.clear();
        self.body.rows_rev += 1;
        if stale {
            self.rebuild_rows();
        }
    }
    /// Records that the diff's rows changed while the buffer is open. True when it was open (so nothing was laid out).
    pub fn defer_rows(&mut self) -> bool {
        match &mut self.browse.buffer {
            Some(b) => {
                b.stale = true;
                true
            }
            None => false,
        }
    }
    /// The most digits a line number has in what is drawn: the diff's, or the open buffer's.
    pub fn gutter_digits(&self) -> u32 {
        self.browse.buffer.as_ref().map_or(self.body.digits, |b| b.digits)
    }
    /// Line `no` of the open buffer.
    pub fn buffer_text(&self, no: u32) -> &str {
        self.browse.buffer.as_ref().map_or("", |b| b.line(no))
    }
    /// Where line `no` of the open buffer is in the diff, when this change added it: the kit's file, hunk and line.
    pub fn buffer_in_diff(&self, no: u32) -> Option<(usize, usize, u32)> {
        self.browse.buffer.as_ref()?.changed.get(&no).map(|&(f, h, i)| (f as usize, h as usize, i))
    }
    /// The first line of the next (or previous) run of added lines.
    pub fn buffer_run(&self, next: bool) -> Option<usize> {
        let b = self.browse.buffer.as_ref()?;
        let here = self.nav.cursor as u32 + 1;
        let starts = |n: u32| b.changed.contains_key(&n) && !b.changed.contains_key(&(n.wrapping_sub(1)));
        let last = b.len() as u32;
        let found = if next { (here + 1..=last).find(|n| starts(*n)) } else { (1..here).rev().find(|n| starts(*n)) };
        found.map(|n| n as usize - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(hits: &[(&str, u32)]) -> GrepState {
        let matches = hits.iter().map(|(p, l)| GrepMatch { path: (*p).to_owned(), line: *l, col: 1, ..Default::default() }).collect();
        GrepState { found: Some(GrepResult { matches, truncated: false }), ..Default::default() }
    }

    #[test]
    fn results_are_grouped_by_file_in_the_order_found_with_a_count_each() {
        let g = found(&[("a.rs", 3), ("a.rs", 9), ("b.rs", 1), ("a.rs", 20)]);
        assert_eq!(
            g.rows(),
            [
                GrepRow::Head { path: "a.rs".into(), count: 2 },
                GrepRow::Hit(0),
                GrepRow::Hit(1),
                GrepRow::Head { path: "b.rs".into(), count: 1 },
                GrepRow::Hit(2),
                GrepRow::Head { path: "a.rs".into(), count: 1 },
                GrepRow::Hit(3),
            ],
            "a file that comes again later is a group of its own"
        );
        assert_eq!((g.len(), g.row_of(0), g.row_of(2), g.row_of(3)), (4, 1, 4, 6));
        assert_eq!(g.hit(1).map(|m| m.line), Some(9));
        assert!(GrepState::default().rows().is_empty());
    }

}
