//! Reading the repository from inside the Change view, at the change's head: the fuzzy file jump (`space f`, `ctrl-p`), the
//! whole-file buffer it opens, and the repository grep (`space g`). The file list, a file's text and the grep come through
//! [`Blobs`](super::blobs::Blobs), off the UI thread (a fixture answers at once); nothing here counts toward coverage.

use super::blobs::FileText;
use super::keys::Act;
use super::layers::Panel;
use super::rows::Row;
use super::select::Selection;
use super::{ChangeView, Search, columns, line_offsets, slice, view};
use crate::state::{Host, Rundr};
use rune::{Key, KeyEvent, TextEdit, Tx};
use rune_kit::diff::LineKind;
use rune_kit::syntax::Highlight;
use rune_kit::{ComboboxEvent, ComboboxOption};
use rundr_explain::search::{GrepMatch, GrepResult};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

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
struct Parked {
    rows: Vec<Row>,
    cursor: usize,
    search: Search,
    visible: Range<usize>,
    selection: Option<Selection>,
}

/// A whole file at the head, drawn in place of the diff while it is open: its lines are the rows (`Row::Code`).
#[derive(Debug)]
pub struct Buffer {
    pub path: String,
    pub truncated: bool,
    text: String,
    lines: Vec<(u32, u32)>,
    marks: Vec<Highlight>,
    /// The lines this change added, by line number: where each is in the diff (the kit's file, hunk, and line of the hunk).
    changed: HashMap<u32, (u32, u32, u32)>,
    /// Most digits a line number takes, and the widest line in columns.
    pub digits: u32,
    pub columns: u32,
    parked: Parked,
    /// Which buffer this is: a new one (even of the same file) is a new number, so what draws it knows to take its text again.
    pub serial: u64,
    /// The diff's rows changed while the buffer was open: they are laid out again when it closes.
    stale: bool,
}

impl Buffer {
    fn line(&self, no: u32) -> &str {
        match self.lines.get((no as usize).wrapping_sub(1)) {
            Some(&(a, b)) => self.text.get(a as usize..b as usize).unwrap_or(""),
            None => "",
        }
    }

    /// The number of lines.
    pub fn len(&self) -> usize {
        self.lines.len()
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

impl ChangeView {
    /// Fills the picker from the file list that arrived: this change's files first (as the diff has them), then the rest.
    pub fn set_files(&mut self, paths: &[String]) {
        let mut touched: HashMap<&str, (usize, usize)> = HashMap::new();
        let mut order: Vec<&str> = Vec::new();
        if let Some(index) = &self.index {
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
        self.files = FileList { state: Files::Ready, options, paths: paths.to_vec() };
        if self.tree.scope == super::tree::Scope::All {
            self.tree_rebuild();
        }
    }

    /// Opens `file` as a whole-file buffer, the cursor on `at` (a line number from 1) or the first line. The diff's rows, cursor and
    /// search wait until the buffer closes; opening another file while one is open keeps those.
    pub fn open_buffer(&mut self, path: &str, file: FileText, at: Option<u32>, tx: &mut Tx) {
        let lines = line_offsets(&file.text);
        let marks = self.highlighter.highlight(rune_kit::syntax::lang_for_path(path), &file.text).to_vec();
        let mut changed = HashMap::new();
        if let Some(f) = self.diff.file_index(path) {
            for (h, hunk) in self.diff.files()[f].hunks.iter().enumerate() {
                for (i, line) in hunk.lines.iter().enumerate() {
                    if let (LineKind::Added, Some(no)) = (line.kind, line.new) {
                        changed.insert(no, (f as u32, h as u32, i as u32));
                    }
                }
            }
        }
        let digits = ((lines.len() as u32).max(1).ilog10() + 1).max(3);
        let widest = file.text.lines().map(columns).max().unwrap_or(0);
        let parked = match self.buffer.take() {
            Some(open) => open.parked,
            None => Parked { rows: std::mem::take(&mut self.rows), cursor: self.cursor, search: std::mem::take(&mut self.search), visible: std::mem::take(&mut self.visible), selection: self.selection.take() },
        };
        static SERIALS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let serial = SERIALS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.buffer = Some(Buffer { path: path.to_owned(), truncated: file.truncated, text: file.text, lines, marks, changed, digits, columns: widest, parked, serial, stale: false });
        self.rows = (1..=self.buffer.as_ref().map_or(0, |b| b.len() as u32)).map(|no| Row::Code { no }).collect();
        self.rows_rev += 1;
        self.rail.focus = false;
        self.dwell.clear();
        self.cursor = at.map_or(0, |n| (n as usize).saturating_sub(1)).min(self.rows.len().saturating_sub(1));
        if let Some(row) = self.rows.get(self.cursor) {
            tx.scroll_into_view(view::row_key(*row));
        }
    }

    /// `q` and Escape in the buffer: the diff is back, the cursor where it was.
    pub fn leave_buffer(&mut self) {
        let Some(buffer) = self.buffer.take() else { return };
        let Buffer { parked, stale, .. } = buffer;
        self.rows = parked.rows;
        self.cursor = parked.cursor;
        self.search = parked.search;
        self.visible = parked.visible;
        self.selection = parked.selection;
        self.dwell.clear();
        self.rows_rev += 1;
        if stale {
            self.rebuild_rows();
        }
    }

    /// Records that the diff's rows changed while the buffer is open. True when it was open (so nothing was laid out).
    pub(super) fn defer_rows(&mut self) -> bool {
        match &mut self.buffer {
            Some(b) => {
                b.stale = true;
                true
            }
            None => false,
        }
    }

    /// The most digits a line number has in what is drawn: the diff's, or the open buffer's.
    pub fn gutter_digits(&self) -> u32 {
        self.buffer.as_ref().map_or(self.digits, |b| b.digits)
    }

    /// The widest line in columns of what is drawn.
    pub fn content_columns(&self) -> u32 {
        self.buffer.as_ref().map_or(self.columns, |b| b.columns)
    }

    /// Line `no` of the open buffer.
    pub fn buffer_text(&self, no: u32) -> &str {
        self.buffer.as_ref().map_or("", |b| b.line(no))
    }

    /// Syntax colours of line `no` of the open buffer, relative to the line.
    pub fn buffer_colours(&self, no: u32) -> Vec<Highlight> {
        let Some(b) = &self.buffer else { return Vec::new() };
        match b.lines.get((no as usize).wrapping_sub(1)) {
            Some(&(a, z)) => slice(&b.marks, a as usize..z as usize),
            None => Vec::new(),
        }
    }

    /// Whether line `no` of the open buffer is one this change added (marked in its gutter).
    pub fn buffer_changed(&self, no: u32) -> bool {
        self.buffer.as_ref().is_some_and(|b| b.changed.contains_key(&no))
    }

    /// Where line `no` of the open buffer is in the diff, when this change added it: the kit's file, hunk and line.
    pub fn buffer_in_diff(&self, no: u32) -> Option<(usize, usize, u32)> {
        self.buffer.as_ref()?.changed.get(&no).map(|&(f, h, i)| (f as usize, h as usize, i))
    }

    /// The first line of the next (or previous) run of added lines.
    fn buffer_run(&self, next: bool) -> Option<usize> {
        let b = self.buffer.as_ref()?;
        let here = self.cursor as u32 + 1;
        let starts = |n: u32| b.changed.contains_key(&n) && !b.changed.contains_key(&(n.wrapping_sub(1)));
        let last = b.len() as u32;
        let found = if next { (here + 1..=last).find(|n| starts(*n)) } else { (1..here).rev().find(|n| starts(*n)) };
        found.map(|n| n as usize - 1)
    }

    /// What the footer says of the cursor in the buffer: `path · line 12 of 40`.
    pub fn buffer_position(&self) -> String {
        match &self.buffer {
            Some(b) => format!("{} \u{b7} line {} of {}", b.path, self.cursor + 1, b.len()),
            None => String::new(),
        }
    }
}

// ---- grep --------------------------------------------------------------------------------------------------------------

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
    seq: u64,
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
}

// ---- the window's side -------------------------------------------------------------------------------------------------

impl Rundr {
    /// `space f`, `ctrl-p`: the file picker. The file list is read the first time.
    pub(super) fn change_open_files(&mut self, id: &str) -> bool {
        let ask = match self.changes.get_mut(id) {
            Some(v) => {
                v.compose_cancel();
                v.panel = Panel::None;
                matches!(v.files.state, Files::NotAsked | Files::Failed(_))
            }
            None => return true,
        };
        if ask {
            self.change_load_files(id);
        }
        if !self.change_picker.is_open() {
            self.change_picker.step(ComboboxEvent::Toggle { current: None });
            // The `next` view's palette has a field of its own, empty each time it opens.
            self.next_files.open();
        }
        true
    }

    /// Reads the file list at the head: at once from a fixture, else on a worker.
    pub(super) fn change_load_files(&mut self, id: &str) {
        let Some(v) = self.changes.get_mut(id) else { return };
        let Some(blobs) = v.blobs.clone() else { return };
        v.files.state = Files::Loading;
        let load_id = v.load_id;
        if blobs.instant() {
            let result = blobs.list_files();
            return self.change_files_arrived(id, load_id, result);
        }
        let space = id.to_owned();
        self.host.spawn("rundr-change-files", move |host: Host| {
            let result = blobs.list_files();
            host.post(move |s: &mut Rundr, _tx: &mut Tx| s.change_files_arrived(&space, load_id, result));
        });
    }

    fn change_files_arrived(&mut self, id: &str, load_id: u64, result: Result<Arc<Vec<String>>, String>) {
        let Some(v) = self.changes.get_mut(id).filter(|v| v.load_id == load_id) else { return };
        match result {
            Ok(paths) => v.set_files(&paths),
            Err(message) => {
                v.files = FileList { state: Files::Failed(message), options: Vec::new(), paths: Vec::new() };
                if v.tree.scope == super::tree::Scope::All {
                    v.tree_rebuild();
                }
            }
        }
    }

    /// Opens `path` as a whole-file buffer (the picker's Enter, a grep result's), on `line` when there is one.
    pub fn change_open_file(&mut self, path: &str, line: Option<u32>, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        let Some(blobs) = v.blobs.clone() else { return };
        v.compose_cancel();
        v.panel = Panel::None;
        let (path, load_id) = (path.to_owned(), v.load_id);
        if blobs.instant() {
            let result = blobs.read_file(&path);
            return self.change_buffer_arrived(&id, load_id, &path, line, result, tx);
        }
        self.host.spawn("rundr-change-file", move |host: Host| {
            let result = blobs.read_file(&path);
            host.post(move |s: &mut Rundr, tx: &mut Tx| s.change_buffer_arrived(&id, load_id, &path, line, result, tx));
        });
    }

    fn change_buffer_arrived(&mut self, id: &str, load_id: u64, path: &str, line: Option<u32>, result: Result<FileText, String>, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id).filter(|v| v.load_id == load_id) else { return };
        match result {
            Ok(file) => {
                let truncated = file.truncated;
                v.open_buffer(path, file, line, tx);
                if truncated {
                    self.toast(format!("{path} is long"), "Only the start of it is shown.", false, None);
                }
            }
            Err(message) => self.toast(format!("Could not open {path}"), message, true, None),
        }
        if self.change_front() == Some(id) {
            self.change_remember(tx);
        }
    }

    /// What the buffer does with the keys the diff would take differently. `false`: the shared motions and search handle it.
    pub(super) fn change_buffer_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        let Some(v) = self.changes.get_mut(id) else { return true };
        match act {
            Act::Down | Act::Up | Act::Top | Act::Bottom | Act::HalfDown | Act::HalfUp | Act::SearchBegin | Act::SearchNext | Act::SearchPrev => false,
            // `] c` and `[ c`: the next and the previous run of lines this change added.
            Act::NextHunk | Act::PrevHunk => {
                if let Some(to) = v.buffer_run(act == Act::NextHunk) {
                    v.move_to(to, tx);
                }
                true
            }
            Act::Activate => {
                let on = v.cursor as u32 + 1;
                match v.buffer_in_diff(on) {
                    Some((f, h, i)) => {
                        v.goto(f, h, Some(i), tx);
                        self.change_remember(tx);
                    }
                    None => self.toast("File buffer", "Enter jumps to the diff from a line this change added. q goes back.", false, None),
                }
                true
            }
            _ => true,
        }
    }

    /// `space g`: the repository search, with the last query in its input.
    pub(super) fn change_open_grep(&mut self, id: &str, tx: &mut Tx) -> bool {
        self.change_picker.close();
        self.change_commits.close();
        if let Some(v) = self.changes.get_mut(id) {
            v.compose_cancel();
            v.panel = Panel::Grep;
            self.change_grep_edit = TextEdit::new(v.grep.query.clone());
            self.change_grep_edit.focused = true;
            tx.focus(view::GREP_INPUT, false);
        }
        true
    }

    /// A key typed in the grep input: Escape closes, Enter searches or opens, the arrows and `ctrl-n` / `ctrl-p` move.
    pub fn change_grep_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let control = ev.mods.ctrl && !ev.mods.shift && !ev.mods.alt;
        let step = match &ev.key {
            Key::Down => 1,
            Key::Up => -1,
            Key::Text(c) if control && c == "n" => 1,
            Key::Text(c) if control && c == "p" => -1,
            Key::Command('n') if control => 1,
            Key::Command('p') if control => -1,
            Key::Escape => {
                self.change_peel(tx);
                return true;
            }
            Key::Enter if !ev.mods.cmd && !ev.mods.shift => {
                self.change_grep_enter(tx);
                return true;
            }
            _ => return false,
        };
        let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) else { return true };
        let len = v.grep.len();
        if len > 0 {
            v.grep.active = (v.grep.active as isize + step).rem_euclid(len as isize) as usize;
            tx.scroll_into_view(view::grep_row_key(v.grep.row_of(v.grep.active)));
        }
        true
    }

    /// The grep input's text changed.
    pub fn change_grep_edited(&mut self) {
        let text = self.change_grep_edit.text.clone();
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.grep.query = text;
        }
    }

    /// Enter in the grep input: on the text the results are for, the active result opens in the file buffer; on other text
    /// the search runs again.
    fn change_grep_enter(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let typed = self.change_grep_edit.text.clone();
        let Some(v) = self.changes.get_mut(&id) else { return };
        v.grep.query.clone_from(&typed);
        if v.grep.ran == typed && let Some(hit) = v.grep.hit(v.grep.active).cloned() {
            return self.change_open_file(&hit.path, Some(hit.line), tx);
        }
        let Some(blobs) = v.blobs.clone() else { return };
        v.grep.seq += 1;
        let (seq, load_id) = (v.grep.seq, v.load_id);
        v.grep.busy = true;
        if blobs.instant() {
            let result = blobs.grep(&typed);
            return self.change_grep_arrived(&id, load_id, seq, &typed, result);
        }
        self.host.spawn("rundr-change-grep", move |host: Host| {
            let result = blobs.grep(&typed);
            host.post(move |s: &mut Rundr, _tx: &mut Tx| s.change_grep_arrived(&id, load_id, seq, &typed, result));
        });
    }

    fn change_grep_arrived(&mut self, id: &str, load_id: u64, seq: u64, query: &str, result: Result<GrepResult, String>) {
        let Some(v) = self.changes.get_mut(id).filter(|v| v.load_id == load_id && v.grep.seq == seq) else { return };
        v.grep.busy = false;
        v.grep.ran = query.to_owned();
        v.grep.active = 0;
        match result {
            Ok(found) => (v.grep.found, v.grep.error) = (Some(found), None),
            Err(message) => (v.grep.found, v.grep.error) = (None, Some(message)),
        }
    }

    /// A press on a result: it opens in the file buffer.
    pub fn change_grep_open(&mut self, n: usize, tx: &mut Tx) {
        let Some(hit) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get(&id)).and_then(|v| v.grep.hit(n).cloned()) else { return };
        self.change_open_file(&hit.path, Some(hit.line), tx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(hits: &[(&str, u32)]) -> GrepState {
        let matches = hits.iter().map(|(p, l)| GrepMatch { path: (*p).to_owned(), line: *l, col: 1, text: String::new() }).collect();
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

    #[test]
    fn the_panel_says_what_the_search_is_doing_what_it_found_and_that_it_stopped_at_its_limit() {
        let mut g = GrepState::default();
        assert!(g.status().starts_with("Enter searches"));
        g.busy = true;
        assert_eq!(g.status(), "Searching\u{2026}");
        g.busy = false;
        g.error = Some("fatal: command line, 'a(': Unmatched ( or \\(".into());
        assert_eq!(g.status(), "fatal: command line, 'a(': Unmatched ( or \\(", "git's own words");
        g.error = None;
        assert_eq!(found(&[]).status(), "No match");
        assert_eq!(found(&[("a.rs", 3)]).status(), "1 match in 1 file");
        assert_eq!(found(&[("a.rs", 3), ("a.rs", 9), ("b.rs", 1)]).status(), "3 matches in 2 files");
        let mut cut = found(&[("a.rs", 3), ("a.rs", 9), ("b.rs", 1)]);
        if let Some(f) = cut.found.as_mut() {
            f.truncated = true;
        }
        assert_eq!(cut.status(), "The first 3 matches, in 2 files: the search stopped there. Narrow the query.", "a truncated answer says so");
    }
}
