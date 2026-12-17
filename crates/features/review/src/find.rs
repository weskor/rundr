//! Find in the Changes view diff: the code view's own find (`DiffDocState::find_*`: the lines it shows, once each, searched as OpenCode's Review does, the
//! matches lit in place) behind the floating bar it draws, top right inside the diff. The keys are the view's: `/` opens the bar, Enter in it and `n`
//! go to the next match, Shift Enter and `N` to the one before, Escape closes it. The text typed is the window's `change_edit` and the bar being open is
//! the model's `search.open`, so everything that waits for a search to be over (the keys, the dwell) already does.

use crate::prelude::*;
use opencode_code_view::find_bar::{FindBar, find_bar};
use opencode_ui::palette::Pal;
use rune::{El, TextEdit, Tx};

/// The key of the bar: a script finds it by it, and its field and buttons are `find-prev`, `find-next` and `find-close` inside it.
pub const BAR: &str = "find-bar";

fn edit<'a, H: ReviewHost>(s: &'a mut H, _space: &str) -> &'a mut TextEdit {
    &mut s.review_mut().search_edit
}

fn changed<H: ReviewHost>(s: &mut H, space: &str, tx: &mut Tx) {
    s.find_bar_changed(space, tx);
}

fn step<H: ReviewHost>(s: &mut H, space: &str, forward: bool, tx: &mut Tx) {
    s.find_bar_step(space, forward, tx);
}

fn close<H: ReviewHost>(s: &mut H, space: &str, tx: &mut Tx) {
    s.find_bar_close(space, tx);
}

/// The bar, while it is open.
pub fn bar<H: ReviewHost>(s: &H, v: &CV<H>, space: &str, p: &Pal) -> Option<El> {
    if !v.nav.search.open {
        return None;
    }
    // The whole-file buffer is searched by the code view's own find over its document (the same bar, the same keys).
    let (count, index) = if v.browse.buffer.is_some() {
        (v.views.review().file.match_count(), v.views.review().file.active_match_index())
    } else if v.views.review().kit.is_some() {
        crate::kit::find::counts(v)
    } else {
        (v.views.review().doc.find_count(), v.views.review().doc.find_index())
    };
    // OpenCode's own place for it (`plugin_host/native/diff.rs`: `top: HEADER_H - 4.0`): the bar's top is 4 up from the sticky file header's bottom edge, so it
    // floats over the code at the diff's top right, 8 in from the right (the bar's own pin), without covering the header's controls. Over the buffer, which has
    // no sticky header, it is 8 under the head.
    let top = if v.browse.buffer.is_some() { 8.0 } else { opencode_code_view::HEADER_H - 4.0 };
    let bar = FindBar::<H> { key: BAR, top, edit, changed, step, close, target: space.to_owned() };
    Some(find_bar(p, &s.review().search_edit, count, index, false, bar))
}

pub trait FindActs: ReviewHost {
    /// `/`: the bar opens, its field takes the keys, and what was searched last is searched again.
    fn find_bar_open(&mut self, tx: &mut Tx) -> bool {
        let Some(id) = self.change_front().map(str::to_owned) else { return false };
        let query = match self.view(&id) {
            Some(v) => v.nav.search.query.clone(),
            None => return false,
        };
        self.review_mut().search_edit = TextEdit::new(query);
        self.review_mut().search_edit.anchor = 0;
        self.review_mut().search_edit.focused = true;
        let edit = self.review_mut().search_edit.clone();
        if let Some(v) = self.view_mut(&id) {
            v.nav.search.open = true;
            if v.browse.buffer.is_some() {
                v.views.review_mut().file.set_find_open(true);
                v.views.review_mut().file.find_input = edit;
                v.views.review_mut().file.sync_find_query();
            } else if v.views.review().kit.is_some() {
                crate::kit::find::open(v, &edit.text);
            } else {
                v.views.review_mut().doc.set_find_open(true);
                v.views.review_mut().doc.find.input = edit;
                v.views.review_mut().doc.sync_find_query();
            }
        }
        tx.focus("find-input", false);
        true
    }

    /// The field's text changed: the matches are found again and the first of them is shown.
    fn find_bar_changed(&mut self, space: &str, tx: &mut Tx) {
        let text = self.review_mut().search_edit.clone();
        let Some(v) = self.view_mut(space) else { return };
        if v.browse.buffer.is_some() {
            v.views.review_mut().file.find_input = text;
            if v.views.review_mut().file.sync_find_query() {
                v.find_follow(tx, true);
            }
            return;
        }
        if v.views.review().kit.is_some() {
            if crate::kit::find::query(v, &text.text) {
                v.find_follow(tx, true);
            }
            return;
        }
        v.views.review_mut().doc.find.input = text;
        if v.views.review_mut().doc.sync_find_query() {
            v.find_follow(tx, true);
        }
    }

    /// Enter, the arrows of the bar, `n` and `N`: the next match (the one before) is lit, shown, and the cursor goes to its line.
    fn find_bar_step(&mut self, space: &str, forward: bool, tx: &mut Tx) {
        let text = self.review_mut().search_edit.clone();
        let Some(v) = self.view_mut(space) else { return };
        if v.browse.buffer.is_some() {
            v.views.review_mut().file.find_input = text;
            v.views.review_mut().file.sync_find_query();
            v.views.review_mut().file.step_match(crate::buffer::SCROLL_KEY, forward, tx);
            v.find_follow(tx, false);
            return;
        }
        if v.views.review().kit.is_some() {
            crate::kit::find::query(v, &text.text);
            crate::kit::find::step(v, forward);
            v.find_follow(tx, false);
            return;
        }
        v.views.review_mut().doc.find.input = text;
        v.views.review_mut().doc.sync_find_query();
        v.views.review_mut().doc.step_find(forward, tx);
        v.find_follow(tx, false);
    }

    /// Escape or the bar's close button: the bar goes, the matches stop being lit, and the keys are the view's again.
    fn find_bar_close(&mut self, space: &str, tx: &mut Tx) {
        let query = self.review().search_edit.text.clone();
        if let Some(v) = self.view_mut(space) {
            v.nav.search.query = query;
            v.nav.search.open = false;
            v.views.review_mut().doc.set_find_open(false);
            v.views.review_mut().file.set_find_open(false);
            crate::kit::find::close(v);
        }
        tx.blur();
    }

    /// What the search keys do in the Changes view: `/`, `n` and `N`. False when the front view is not one.
    fn search_act(&mut self, act: rundr_settings::seq::Act, tx: &mut Tx) -> bool {
        use rundr_settings::seq::Act;
        let Some(id) = self.change_front().map(str::to_owned) else { return false };
        match act {
            Act::SearchBegin => self.find_bar_open(tx),
            Act::SearchNext | Act::SearchPrev => {
                if self.view(&id).is_some_and(|v| if v.browse.buffer.is_some() { v.views.review().file.find_open() && v.views.review().file.match_count() > 0 } else if v.views.review().kit.is_some() { crate::kit::find::has_match(v) } else { v.views.review().doc.find_open() && v.views.review().doc.find_count() > 0 }) {
                    self.find_bar_step(&id, act == Act::SearchNext, tx);
                }
                true
            }
            _ => false,
        }
    }
}
impl<H: ReviewHost> FindActs for H {}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait FindExt {
    /// The cursor goes to the line of the lit match; with `first`, the match is also shown (the bar's own stepping does that).
    fn find_follow(&mut self, tx: &mut Tx, first: bool);
}

impl<V: ReviewViews> FindExt for Change<V> {
    /// The cursor goes to the line of the lit match; with `first`, the match is also shown (the bar's own stepping does that).
    fn find_follow(&mut self, tx: &mut Tx, first: bool) {
        if self.browse.buffer.is_some() {
            // The cursor is the lit match's line; the code view scrolls to it as it does to the cursor's.
            if let Some(line) = self.views.review_mut().file.active_match_line() {
                self.nav.cursor = (line as usize - 1).min(self.body.rows.len().saturating_sub(1));
                self.lesson.rail.focus = false;
                if first {
                    self.views.review_mut().file.reveal_line(line, tx);
                }
            }
            return;
        }
        let kit = self.views.review().kit.is_some();
        let Some((f, side, n)) = (if kit { crate::kit::find::active(self) } else { self.views.review_mut().doc.find_active() }) else { return };
        // The kit's list is scrolled to the lit match here, whichever way it was lit; the vendored viewer's own stepping scrolled it already.
        if kit {
            crate::kit::find::reveal(self, tx);
        } else if first && let Some(r) = self.views.review_mut().doc.row_of_line(f, side, n) {
            self.views.review_mut().doc.reveal_row(r, tx);
        }
        if let Some((h, i)) = self.code_line_at(f, side, n)
            && let Some(at) = self.line_row(f as u32, h, i)
        {
            self.nav.cursor = at;
            self.lesson.rail.focus = false;
        }
    }
}
