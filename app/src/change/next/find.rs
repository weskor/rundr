//! Find in the `next` diff: the code view's own find (`DiffDocState::find_*`: the lines it shows, once each, searched as OpenCode's Review does, the
//! matches lit in place) behind the floating bar it draws, top right inside the diff. The keys are the view's: `/` opens the bar, Enter in it and `n`
//! go to the next match, Shift Enter and `N` to the one before, Escape closes it. The text typed is the window's `change_edit` and the bar being open is
//! the model's `search.open`, so everything that waits for a search to be over (the keys, the dwell) already does.

use super::super::ChangeView;
use crate::state::Rundr;
use opencode_code_view::find_bar::{FindBar, find_bar};
use opencode_ui::palette::Pal;
use rune::{El, TextEdit, Tx};

/// The key of the bar: a script finds it by it, and its field and buttons are `find-prev`, `find-next` and `find-close` inside it.
pub const BAR: &str = "find-bar";

fn edit<'a>(s: &'a mut Rundr, _space: &str) -> &'a mut TextEdit {
    &mut s.change_edit
}

fn changed(s: &mut Rundr, space: &str, tx: &mut Tx) {
    s.next_find_changed(space, tx);
}

fn step(s: &mut Rundr, space: &str, forward: bool, tx: &mut Tx) {
    s.next_find_step(space, forward, tx);
}

fn close(s: &mut Rundr, space: &str, tx: &mut Tx) {
    s.next_find_close(space, tx);
}

/// The bar, while it is open.
pub fn bar(s: &Rundr, v: &ChangeView, space: &str, p: &Pal) -> Option<El> {
    if !v.next.on || !v.search.open {
        return None;
    }
    // The whole-file buffer is searched by the code view's own find over its document (the same bar, the same keys).
    let (count, index) = if v.buffer.is_some() { (v.next.file.match_count(), v.next.file.active_match_index()) } else { (v.next.doc.find_count(), v.next.doc.find_index()) };
    // OpenCode's own place for it (`plugin_host/native/diff.rs`: `top: HEADER_H - 4.0`): the bar's top is 4 up from the sticky file header's bottom edge, so it
    // floats over the code at the diff's top right, 8 in from the right (the bar's own pin), without covering the header's controls. Over the buffer, which has
    // no sticky header, it is 8 under the head.
    let top = if v.buffer.is_some() { 8.0 } else { opencode_code_view::HEADER_H - 4.0 };
    let bar = FindBar { key: BAR, top, edit, changed, step, close, target: space.to_owned() };
    Some(find_bar(p, &s.change_edit, count, index, false, bar))
}

impl Rundr {
    /// `/`: the bar opens, its field takes the keys, and what was searched last is searched again.
    pub fn next_find_open(&mut self, tx: &mut Tx) -> bool {
        let Some(id) = self.change_front().map(str::to_owned) else { return false };
        let query = match self.changes.get(&id) {
            Some(v) if v.next.on => v.search.query.clone(),
            _ => return false,
        };
        self.change_edit = TextEdit::new(query);
        self.change_edit.anchor = 0;
        self.change_edit.focused = true;
        let edit = self.change_edit.clone();
        if let Some(v) = self.changes.get_mut(&id) {
            v.search.open = true;
            if v.buffer.is_some() {
                v.next.file.set_find_open(true);
                v.next.file.find_input = edit;
                v.next.file.sync_find_query();
            } else {
                v.next.doc.set_find_open(true);
                v.next.doc.find.input = edit;
                v.next.doc.sync_find_query();
            }
        }
        tx.focus("find-input", false);
        true
    }

    /// The field's text changed: the matches are found again and the first of them is shown.
    pub fn next_find_changed(&mut self, space: &str, tx: &mut Tx) {
        let text = self.change_edit.clone();
        let Some(v) = self.changes.get_mut(space) else { return };
        if v.buffer.is_some() {
            v.next.file.find_input = text;
            if v.next.file.sync_find_query() {
                v.next_find_follow(tx, true);
            }
            return;
        }
        v.next.doc.find.input = text;
        if v.next.doc.sync_find_query() {
            v.next_find_follow(tx, true);
        }
    }

    /// Enter, the arrows of the bar, `n` and `N`: the next match (the one before) is lit, shown, and the cursor goes to its line.
    pub fn next_find_step(&mut self, space: &str, forward: bool, tx: &mut Tx) {
        let text = self.change_edit.clone();
        let Some(v) = self.changes.get_mut(space) else { return };
        if v.buffer.is_some() {
            v.next.file.find_input = text;
            v.next.file.sync_find_query();
            v.next.file.step_match(super::buffer::SCROLL_KEY, forward, tx);
            v.next_find_follow(tx, false);
            return;
        }
        v.next.doc.find.input = text;
        v.next.doc.sync_find_query();
        v.next.doc.step_find(forward, tx);
        v.next_find_follow(tx, false);
    }

    /// Escape or the bar's close button: the bar goes, the matches stop being lit, and the keys are the view's again.
    pub fn next_find_close(&mut self, space: &str, tx: &mut Tx) {
        if let Some(v) = self.changes.get_mut(space) {
            v.search.query = self.change_edit.text.clone();
            v.search.open = false;
            v.next.doc.set_find_open(false);
            v.next.file.set_find_open(false);
        }
        tx.blur();
    }

    /// What the search keys do in the `next` view: `/`, `n` and `N`. False when the front view is not one.
    pub fn next_search_act(&mut self, act: super::super::keys::Act, tx: &mut Tx) -> bool {
        use super::super::keys::Act;
        let Some(id) = self.change_front().map(str::to_owned) else { return false };
        if !self.changes.get(&id).is_some_and(|v| v.next.on) {
            return false;
        }
        match act {
            Act::SearchBegin => self.next_find_open(tx),
            Act::SearchNext | Act::SearchPrev => {
                if self.changes.get(&id).is_some_and(|v| if v.buffer.is_some() { v.next.file.find_open() && v.next.file.match_count() > 0 } else { v.next.doc.find_open() && v.next.doc.find_count() > 0 }) {
                    self.next_find_step(&id, act == Act::SearchNext, tx);
                }
                true
            }
            _ => false,
        }
    }
}

impl ChangeView {
    /// The cursor goes to the line of the lit match; with `first`, the match is also shown (the bar's own stepping does that).
    pub fn next_find_follow(&mut self, tx: &mut Tx, first: bool) {
        if self.buffer.is_some() {
            // The cursor is the lit match's line; the code view scrolls to it as it does to the cursor's.
            if let Some(line) = self.next.file.active_match_line() {
                self.cursor = (line as usize - 1).min(self.rows.len().saturating_sub(1));
                self.rail.focus = false;
                if first {
                    self.next.file.reveal_line(line, tx);
                }
            }
            return;
        }
        let Some((f, side, n)) = self.next.doc.find_active() else { return };
        if first && let Some(r) = self.next.doc.row_of_line(f, side, n) {
            self.next.doc.reveal_row(r, tx);
        }
        if let Some((h, i)) = self.next_line_at(f, side, n)
            && let Some(at) = self.line_row(f as u32, h, i)
        {
            self.cursor = at;
            self.rail.focus = false;
        }
    }
}
