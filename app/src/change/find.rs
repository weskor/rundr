//! Find in the Changes view diff: the code view's own find (`DiffDocState::find_*`: the lines it shows, once each, searched as OpenCode's Review does, the
//! matches lit in place) behind the floating bar it draws, top right inside the diff. The keys are the view's: `/` opens the bar, Enter in it and `n`
//! go to the next match, Shift Enter and `N` to the one before, Escape closes it. The text typed is the window's `change_edit` and the bar being open is
//! the model's `search.open`, so everything that waits for a search to be over (the keys, the dwell) already does.

use super::ext::*;
use super::ChangeView;
use crate::state::Rundr;
use opencode_code_view::find_bar::{FindBar, find_bar};
use opencode_ui::palette::Pal;
use rune::{El, TextEdit, Tx};

/// The key of the bar: a script finds it by it, and its field and buttons are `find-prev`, `find-next` and `find-close` inside it.
pub const BAR: &str = "find-bar";

fn edit<'a>(s: &'a mut Rundr, _space: &str) -> &'a mut TextEdit {
    &mut s.changes.search_edit
}

fn changed(s: &mut Rundr, space: &str, tx: &mut Tx) {
    s.find_bar_changed(space, tx);
}

fn step(s: &mut Rundr, space: &str, forward: bool, tx: &mut Tx) {
    s.find_bar_step(space, forward, tx);
}

fn close(s: &mut Rundr, space: &str, tx: &mut Tx) {
    s.find_bar_close(space, tx);
}

/// The bar, while it is open.
pub fn bar(s: &Rundr, v: &ChangeView, space: &str, p: &Pal) -> Option<El> {
    if !v.nav.search.open {
        return None;
    }
    // The whole-file buffer is searched by the code view's own find over its document (the same bar, the same keys).
    let (count, index) = if v.browse.buffer.is_some() { (v.views.code.file.match_count(), v.views.code.file.active_match_index()) } else { (v.views.code.doc.find_count(), v.views.code.doc.find_index()) };
    // OpenCode's own place for it (`plugin_host/native/diff.rs`: `top: HEADER_H - 4.0`): the bar's top is 4 up from the sticky file header's bottom edge, so it
    // floats over the code at the diff's top right, 8 in from the right (the bar's own pin), without covering the header's controls. Over the buffer, which has
    // no sticky header, it is 8 under the head.
    let top = if v.browse.buffer.is_some() { 8.0 } else { opencode_code_view::HEADER_H - 4.0 };
    let bar = FindBar { key: BAR, top, edit, changed, step, close, target: space.to_owned() };
    Some(find_bar(p, &s.changes.search_edit, count, index, false, bar))
}

impl Rundr {
    /// `/`: the bar opens, its field takes the keys, and what was searched last is searched again.
    pub fn find_bar_open(&mut self, tx: &mut Tx) -> bool {
        let Some(id) = self.change_front().map(str::to_owned) else { return false };
        let query = match self.changes.get(&id) {
            Some(v) => v.nav.search.query.clone(),
            None => return false,
        };
        self.changes.search_edit = TextEdit::new(query);
        self.changes.search_edit.anchor = 0;
        self.changes.search_edit.focused = true;
        let edit = self.changes.search_edit.clone();
        if let Some(v) = self.changes.get_mut(&id) {
            v.nav.search.open = true;
            if v.browse.buffer.is_some() {
                v.views.code.file.set_find_open(true);
                v.views.code.file.find_input = edit;
                v.views.code.file.sync_find_query();
            } else {
                v.views.code.doc.set_find_open(true);
                v.views.code.doc.find.input = edit;
                v.views.code.doc.sync_find_query();
            }
        }
        tx.focus("find-input", false);
        true
    }

    /// The field's text changed: the matches are found again and the first of them is shown.
    pub fn find_bar_changed(&mut self, space: &str, tx: &mut Tx) {
        let text = self.changes.search_edit.clone();
        let Some(v) = self.changes.get_mut(space) else { return };
        if v.browse.buffer.is_some() {
            v.views.code.file.find_input = text;
            if v.views.code.file.sync_find_query() {
                v.find_follow(tx, true);
            }
            return;
        }
        v.views.code.doc.find.input = text;
        if v.views.code.doc.sync_find_query() {
            v.find_follow(tx, true);
        }
    }

    /// Enter, the arrows of the bar, `n` and `N`: the next match (the one before) is lit, shown, and the cursor goes to its line.
    pub fn find_bar_step(&mut self, space: &str, forward: bool, tx: &mut Tx) {
        let text = self.changes.search_edit.clone();
        let Some(v) = self.changes.get_mut(space) else { return };
        if v.browse.buffer.is_some() {
            v.views.code.file.find_input = text;
            v.views.code.file.sync_find_query();
            v.views.code.file.step_match(super::buffer::SCROLL_KEY, forward, tx);
            v.find_follow(tx, false);
            return;
        }
        v.views.code.doc.find.input = text;
        v.views.code.doc.sync_find_query();
        v.views.code.doc.step_find(forward, tx);
        v.find_follow(tx, false);
    }

    /// Escape or the bar's close button: the bar goes, the matches stop being lit, and the keys are the view's again.
    pub fn find_bar_close(&mut self, space: &str, tx: &mut Tx) {
        if let Some(v) = self.changes.views.get_mut(space) {
            v.nav.search.query = self.changes.search_edit.text.clone();
            v.nav.search.open = false;
            v.views.code.doc.set_find_open(false);
            v.views.code.file.set_find_open(false);
        }
        tx.blur();
    }

    /// What the search keys do in the Changes view: `/`, `n` and `N`. False when the front view is not one.
    pub fn search_act(&mut self, act: rundr_settings::seq::Act, tx: &mut Tx) -> bool {
        use rundr_settings::seq::Act;
        let Some(id) = self.change_front().map(str::to_owned) else { return false };
        match act {
            Act::SearchBegin => self.find_bar_open(tx),
            Act::SearchNext | Act::SearchPrev => {
                if self.changes.get(&id).is_some_and(|v| if v.browse.buffer.is_some() { v.views.code.file.find_open() && v.views.code.file.match_count() > 0 } else { v.views.code.doc.find_open() && v.views.code.doc.find_count() > 0 }) {
                    self.find_bar_step(&id, act == Act::SearchNext, tx);
                }
                true
            }
            _ => false,
        }
    }
}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait FindExt {
    /// The cursor goes to the line of the lit match; with `first`, the match is also shown (the bar's own stepping does that).
    fn find_follow(&mut self, tx: &mut Tx, first: bool);
}

impl FindExt for ChangeView {
    /// The cursor goes to the line of the lit match; with `first`, the match is also shown (the bar's own stepping does that).
    fn find_follow(&mut self, tx: &mut Tx, first: bool) {
        if self.browse.buffer.is_some() {
            // The cursor is the lit match's line; the code view scrolls to it as it does to the cursor's.
            if let Some(line) = self.views.code.file.active_match_line() {
                self.nav.cursor = (line as usize - 1).min(self.body.rows.len().saturating_sub(1));
                self.lesson.rail.focus = false;
                if first {
                    self.views.code.file.reveal_line(line, tx);
                }
            }
            return;
        }
        let Some((f, side, n)) = self.views.code.doc.find_active() else { return };
        if first && let Some(r) = self.views.code.doc.row_of_line(f, side, n) {
            self.views.code.doc.reveal_row(r, tx);
        }
        if let Some((h, i)) = self.code_line_at(f, side, n)
            && let Some(at) = self.line_row(f as u32, h, i)
        {
            self.nav.cursor = at;
            self.lesson.rail.focus = false;
        }
    }
}
