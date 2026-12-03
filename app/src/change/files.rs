//! Reading the repository from inside the Change view, at the change's head: the fuzzy file jump (`space f`, `ctrl-p`), the
//! whole-file buffer it opens, and the repository grep (`space g`). The file list, a file's text and the grep come through
//! [`Blobs`](rundr_change::blobs::Blobs), off the UI thread (a fixture answers at once); nothing here counts toward coverage.
use super::ext::*;
use rundr_change::files::{Buffer, FileList, Files, Parked};

use rundr_change::blobs::FileText;
use rundr_settings::seq::Act;
use rundr_change::layers::Panel;
use rundr_change::rows::Row;
use super::ChangeView;
use rundr_change::line_offsets;
use rundr_change::ids;
use crate::state::{Host, Rundr};
use rune::{Key, KeyEvent, TextEdit, Tx};
use rune_kit::diff::LineKind;
use rune_kit::ComboboxEvent;
use rundr_explain::find::GrepResult;
use std::collections::HashMap;
use std::sync::Arc;
// ---- grep --------------------------------------------------------------------------------------------------------------

// ---- the window's side -------------------------------------------------------------------------------------------------

impl Rundr {
    /// `space f`, `ctrl-p`: the file picker. The file list is read the first time.
    pub(super) fn change_open_files(&mut self, id: &str) -> bool {
        let ask = match self.changes.get_mut(id) {
            Some(v) => {
                v.compose_cancel();
                v.writing.panel = Panel::None;
                matches!(v.browse.files.state, Files::NotAsked | Files::Failed(_))
            }
            None => return true,
        };
        if ask {
            self.change_load_files(id);
        }
        if !self.changes.picker.is_open() {
            self.changes.picker.step(ComboboxEvent::Toggle { current: None });
            // The Changes view's palette has a field of its own, empty each time it opens.
            self.changes.file_jump.open();
        }
        true
    }

    /// Reads the file list at the head: at once from a fixture, else on a worker.
    pub(super) fn change_load_files(&mut self, id: &str) {
        let Some(v) = self.changes.get_mut(id) else { return };
        let Some(blobs) = v.subject.blobs.clone() else { return };
        v.browse.files.state = Files::Loading;
        let load_id = v.subject.load_id;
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
        let Some(v) = self.changes.get_mut(id).filter(|v| v.subject.load_id == load_id) else { return };
        match result {
            Ok(paths) => v.set_files(&paths),
            Err(message) => {
                v.browse.files = FileList { state: Files::Failed(message), options: Vec::new(), paths: Vec::new() };
                if v.browse.tree.scope == rundr_change::tree::Scope::All {
                    v.tree_rebuild();
                }
            }
        }
    }

    /// Opens `path` as a whole-file buffer (the picker's Enter, a grep result's), on `line` when there is one.
    pub fn change_open_file(&mut self, path: &str, line: Option<u32>, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        let Some(blobs) = v.subject.blobs.clone() else { return };
        v.compose_cancel();
        v.writing.panel = Panel::None;
        let (path, load_id) = (path.to_owned(), v.subject.load_id);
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
        let Some(v) = self.changes.get_mut(id).filter(|v| v.subject.load_id == load_id) else { return };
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
                let on = v.nav.cursor as u32 + 1;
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
        self.changes.picker.close();
        self.changes.commits_pick.close();
        if let Some(v) = self.changes.get_mut(id) {
            v.compose_cancel();
            v.writing.panel = Panel::Grep;
            self.changes.grep_edit = TextEdit::new(v.browse.grep.query.clone());
            self.changes.grep_edit.focused = true;
            tx.focus(ids::GREP_INPUT, false);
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
        let len = v.browse.grep.len();
        if len > 0 {
            v.browse.grep.active = (v.browse.grep.active as isize + step).rem_euclid(len as isize) as usize;
            tx.scroll_into_view(ids::grep_row_key(v.browse.grep.row_of(v.browse.grep.active)));
        }
        true
    }

    /// The grep input's text changed.
    pub fn change_grep_edited(&mut self) {
        let text = self.changes.grep_edit.text.clone();
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.browse.grep.query = text;
        }
    }

    /// Enter in the grep input: on the text the results are for, the active result opens in the file buffer; on other text
    /// the search runs again.
    fn change_grep_enter(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let typed = self.changes.grep_edit.text.clone();
        let Some(v) = self.changes.get_mut(&id) else { return };
        v.browse.grep.query.clone_from(&typed);
        if v.browse.grep.ran == typed && let Some(hit) = v.browse.grep.hit(v.browse.grep.active).cloned() {
            return self.change_open_file(&hit.path, Some(hit.line), tx);
        }
        let Some(blobs) = v.subject.blobs.clone() else { return };
        v.browse.grep.seq += 1;
        let (seq, load_id) = (v.browse.grep.seq, v.subject.load_id);
        v.browse.grep.busy = true;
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
        let Some(v) = self.changes.get_mut(id).filter(|v| v.subject.load_id == load_id && v.browse.grep.seq == seq) else { return };
        v.browse.grep.busy = false;
        v.browse.grep.ran = query.to_owned();
        v.browse.grep.active = 0;
        match result {
            Ok(found) => (v.browse.grep.found, v.browse.grep.error) = (Some(found), None),
            Err(message) => (v.browse.grep.found, v.browse.grep.error) = (None, Some(message)),
        }
    }

    /// A press on a result: it opens in the file buffer.
    pub fn change_grep_open(&mut self, n: usize, tx: &mut Tx) {
        let Some(hit) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get(&id)).and_then(|v| v.browse.grep.hit(n).cloned()) else { return };
        self.change_open_file(&hit.path, Some(hit.line), tx);
    }
}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait FilesExt {
    /// Opens `file` as a whole-file buffer, the cursor on `at` (a line number from 1) or the first line. The diff's rows, cursor and
    /// search wait until the buffer closes; opening another file while one is open keeps those.
    fn open_buffer(&mut self, path: &str, file: FileText, at: Option<u32>, tx: &mut Tx);
}

impl FilesExt for ChangeView {
    /// Opens `file` as a whole-file buffer, the cursor on `at` (a line number from 1) or the first line. The diff's rows, cursor and
    /// search wait until the buffer closes; opening another file while one is open keeps those.
    fn open_buffer(&mut self, path: &str, file: FileText, at: Option<u32>, tx: &mut Tx) {
        let lines = line_offsets(&file.text);
        let mut changed = HashMap::new();
        if let Some(f) = self.body.diff.file_index(path) {
            for (h, hunk) in self.body.diff.files()[f].hunks.iter().enumerate() {
                for (i, line) in hunk.lines.iter().enumerate() {
                    if let (LineKind::Added, Some(no)) = (line.kind, line.new) {
                        changed.insert(no, (f as u32, h as u32, i as u32));
                    }
                }
            }
        }
        let digits = ((lines.len() as u32).max(1).ilog10() + 1).max(3);
        let parked = match self.browse.buffer.take() {
            Some(open) => open.parked,
            None => Parked { rows: std::mem::take(&mut self.body.rows), cursor: self.nav.cursor, search: std::mem::take(&mut self.nav.search), visible: std::mem::take(&mut self.nav.visible), selection: self.writing.selection.take() },
        };
        static SERIALS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let serial = SERIALS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.browse.buffer = Some(Buffer { path: path.to_owned(), truncated: file.truncated, text: file.text, lines, changed, digits, parked, serial, stale: false });
        self.body.rows = (1..=self.browse.buffer.as_ref().map_or(0, |b| b.len() as u32)).map(|no| Row::Code { no }).collect();
        self.body.rows_rev += 1;
        self.lesson.rail.focus = false;
        self.reading.dwell.clear();
        self.nav.cursor = at.map_or(0, |n| (n as usize).saturating_sub(1)).min(self.body.rows.len().saturating_sub(1));
        if let Some(row) = self.body.rows.get(self.nav.cursor) {
            tx.scroll_into_view(ids::row_key(*row));
        }
    }
}
