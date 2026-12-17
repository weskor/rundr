//! The file tree on the right of Review's diff: a side panel that follows the diff, built from the change's files (or every
//! file at the head) on the kit's `TreeModel`. This module is what it knows and does: the model built from a
//! [`DiffIndex`](rundr_explain::model::DiffIndex), the filter, the rule for what it follows, its width and when it hides itself, and
//! the keys and presses that jump the diff to a file. [`crate::treeview`] draws it.
//!
//! Ideas taken from Pierre's `@pierre/trees` (and the file tree beside `@pierre/diffs` on its pages), not code: a path-first model
//! (a path is a row's identity), empty folders flattened into one row, a git status per path with folders that reflect what changed
//! beneath them, a filter that hides what does not match, and a highlighted row that follows the file being read.
//!
//! The tree never marks anything as read: selecting a file is a jump (`ChangeView::goto_file`, or the whole-file buffer for a file
//! the change does not touch), and what lands in view counts after the usual dwell, only once a key has been pressed in the view.
use crate::prelude::*;
use rundr_change::tree::{FILTER, KEY, Node, Pref, Scope, layout};

use rundr_settings::seq::Act;
use rundr_change::rows::{self};
use rundr_change::Mode;
use rune::{Key, KeyEvent, TextEdit, Tx};
use rune_kit::TreeKey;
use rundr_explain::kinds::Kind;
// ---- the window's side -----------------------------------------------------------------------------------------------

pub trait TreeActs: ReviewHost {
    /// The width of the tree beside the diff of `v` (the view of space `space`), or `None` when it is not drawn: Walkthrough mode,
    /// no diff yet, hidden by the person, or no room (see [`layout`]).
    fn change_tree_width(&self, v: &CV<Self>, space: &str) -> Option<f32> {
        if v.mode != Mode::Review || !v.ready_to_read() {
            return None;
        }
        let pref = self.change_ui(space).map_or(Pref::Auto, |c| c.tree);
        let saved = self.change_ui(space).and_then(|c| c.tree_width).unwrap_or(self.around().tree_width);
        layout(v.browse.tree.card_w, saved, pref)
    }

    /// The Change view's width, as laid out.
    fn change_card_laid_out(&mut self, space: &str, w: f32, tx: &mut Tx) {
        match self.view_mut(space) {
            Some(v) if (v.browse.tree.card_w - w).abs() > 0.5 => v.browse.tree.card_w = w,
            _ => return tx.live_only(),
        }
        // The diff column is the card less the tree: measured here, where the card is, so what the layout switch says of Split is true in the frame the card lands in.
        let diff_w = self.change_diff_width(space);
        if let Some(v) = self.view_mut(space) {
            v.body.diff_w = diff_w;
        }
    }

    /// `space t`: shows the tree or hides it. Where there is no room for it the person is told.
    fn change_tree_toggle(&mut self, id: &str, tx: &mut Tx) -> bool {
        // In a narrow window the tree is a sheet over the diff, which this opens and closes; there is always room for that.
        let sheet_view = self.view(id).is_some_and(|v| crate::review::narrow(self, v));
        let shown = self.view(id).is_some_and(|v| if sheet_view { crate::review::sheet_open(self, v, id) } else { self.change_tree_width(v, id).is_some() });
        let pref = if shown { Pref::Hidden } else { Pref::Shown };
        self.change_ui_mut(id).tree = pref;
        self.save_ui();
        if shown {
            tx.blur();
        }
        if let Some(v) = self.view_mut(id) {
            v.browse.tree.followed = None;
        }
        if !shown && !sheet_view && self.view(id).is_some_and(|v| self.change_tree_width(v, id).is_none()) {
            self.toast("File tree", "There is not enough room beside the diff. Make the window wider.", false);
        }
        true
    }

    /// `space o`: the keys go into the tree (showing it first when it is hidden), or back to the diff.
    fn change_tree_focus(&mut self, id: &str, tx: &mut Tx) -> bool {
        if tx.focused() == Some(KEY) {
            tx.blur();
            return true;
        }
        let shown = self.view(id).is_some_and(|v| self.change_tree_width(v, id).is_some());
        if !shown {
            self.change_tree_toggle(id, tx);
        }
        if let Some(v) = self.view_mut(id) {
            v.lesson.rail.focus = false;
        }
        tx.focus(KEY, true);
        true
    }

    /// What the tree follows, after the diff moved: the file being read becomes the highlighted row and its folders open. It acts when the file is another one than last time (and never while a filter
    /// narrows the tree). True when it did. The tree's scroll is not asked for here (that takes a `Tx`, which the code view's report of the rows in view does not give): the view mounts a mark that asks
    /// for it (`treeview::follow_mark`, read from `follows`, once per follow), in the commit this change makes, so the file crossing is one commit, and no frame has to follow it.
    fn change_tree_follow(&mut self, id: &str) -> bool {
        // The tree is drawn beside the diff, or as the sheet over it where the card is narrow.
        let shown = self.view(id).is_some_and(|v| self.change_tree_width(v, id).is_some() || crate::review::sheet_open(self, v, id));
        let Some(v) = self.view_mut(id) else { return false };
        if !shown || v.browse.tree.model.is_filtering() {
            return false;
        }
        let Some(path) = v.followed_path() else { return false };
        if v.browse.tree.followed.as_deref() == Some(path.as_str()) {
            return false;
        }
        v.browse.tree.model.expand_to(&path);
        v.browse.tree.model.select(&path);
        v.browse.tree.followed = Some(path);
        v.browse.tree.follows = v.browse.tree.follows.wrapping_add(1);
        true
    }

    /// A press on a file of the tree, or Enter on it: a file the change touches takes the cursor to its header (unfolded, at the top
    /// of the view); any other file opens as a whole-file buffer. A folder is not selected: it opened or closed.
    fn change_tree_select(&mut self, path: &str, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.view_mut(&id) else { return };
        if v.browse.tree.model.get(path).is_none_or(|n| n.dir) {
            return;
        }
        match v.body.diff.file_index(path) {
            Some(f) => {
                v.goto_file(f, tx);
                self.change_remember(tx);
                // The tree of a narrow window is a sheet over the diff: a file chosen in it closes it.
                if self.view(&id).is_some_and(|v| crate::review::sheet_open(self, v, &id)) {
                    self.close_sheet(tx);
                }
            }
            None => self.change_open_file(path, None, tx),
        }
    }

    /// The scope switch: the files of the change, or every file at the head (read once, off the UI thread).
    fn change_tree_scope(&mut self, to: Scope, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let ask = {
            let Some(v) = self.view_mut(&id) else { return };
            if v.browse.tree.scope == to {
                return;
            }
            v.browse.tree.scope = to;
            v.tree_rebuild();
            to == Scope::All && matches!(v.browse.files.state, rundr_change::files::Files::NotAsked | rundr_change::files::Files::Failed(_))
        };
        if ask {
            self.change_load_files(&id);
        }
        tx.blur();
    }

    /// A chip at the head of the tree: it narrows the tree to the files of one kind (`None`: every kind). Only the tree: the diff keeps every file.
    fn change_tree_kind(&mut self, to: Option<Kind>, tx: &mut Tx) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.view_mut(&id)) {
            v.browse.tree.kind = to;
            v.tree_filter();
            v.browse.tree.followed = None;
        }
        tx.blur();
    }

    /// A key typed in the filter field.
    fn change_tree_filter_edited(&mut self) {
        let text = self.review_mut().tree_edit.text.clone();
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.view_mut(&id)) {
            v.browse.tree.query = text;
            v.tree_filter();
            v.browse.tree.followed = None;
        }
    }

    /// Escape in the filter field: what was typed goes, the whole tree is back, and the keys go to the diff.
    fn change_tree_filter_clear(&mut self, tx: &mut Tx) {
        self.review_mut().tree_edit = TextEdit::new(String::new());
        self.change_tree_filter_edited();
        tx.blur();
    }

    /// `/` in the tree: the filter field takes the keys, with what it held selected.
    fn change_tree_filter_open(&mut self, tx: &mut Tx) {
        let query = self.change_front().and_then(|id| self.view(id)).map(|v| v.browse.tree.query.clone()).unwrap_or_default();
        self.review_mut().tree_edit = TextEdit::new(query);
        self.review_mut().tree_edit.anchor = 0;
        self.review_mut().tree_edit.focused = true;
        tx.focus(FILTER, false);
    }

    /// A key while the tree has the keyboard: the leader sequences first (`space t`, `space o`, `]`, ...), then the tree's own keys: the
    /// kit's (arrows, Home, End, Page Up and Down, Enter) and `j` `k` `h` `l`, `/` for the filter, Escape to give the keys back. Any
    /// other key goes on to the diff's keys. Typing to find a row and Space opening one are the kit's too, but here Space is the
    /// leader and letters are the diff's keys (`m`, `n`, `q`), so neither is used.
    fn change_tree_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let used = self.change_tree_key_used(ev, tx);
        if used && let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.view_mut(&id)) {
            v.reading.started = true;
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
        let Some(v) = self.view_mut(&id) else { return false };
        match v.browse.tree.model.handle_key(&KeyEvent { key, mods: m }, Node::label, tx) {
            TreeKey::Ignored => false,
            TreeKey::Handled => true,
            TreeKey::Open(path) => {
                self.change_tree_select(&path, tx);
                true
            }
        }
    }

    /// The acts of the keys `space t` and `space o`.
    fn change_tree_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        match act {
            Act::TreeToggle => self.change_tree_toggle(id, tx),
            Act::TreeFocus => self.change_tree_focus(id, tx),
            _ => false,
        }
    }
}
impl<H: ReviewHost> TreeActs for H {}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait TreeExt {
    /// Moves the cursor to the header of file `f` (as the kit numbers files), unfolding it, leaving the file buffer if one is open, and
    /// scrolls it to the top of the view. False when the file is not in the rows.
    fn goto_file(&mut self, f: usize, tx: &mut Tx) -> bool;
}

impl<V: ReviewViews> TreeExt for Change<V> {
    /// Moves the cursor to the header of file `f` (as the kit numbers files), unfolding it, leaving the file buffer if one is open, and
    /// scrolls it to the top of the view. False when the file is not in the rows.
    fn goto_file(&mut self, f: usize, tx: &mut Tx) -> bool {
        if self.browse.buffer.is_some() {
            self.leave_buffer();
        }
        if self.body.diff.files().get(f).is_none() {
            return false;
        }
        // A jump to a test file that is hidden shows it for this visit.
        self.show_hidden(f);
        if self.body.diff.collapsed(f) {
            self.body.diff.set_collapsed(f, false);
            self.rebuild_rows();
        }
        let Some(at) = rows::file_row(&self.body.rows, f) else { return false };
        self.lesson.rail.focus = false;
        self.nav.cursor = at;
        // Reveal first (the row may not be built), then hold it at the top of the view.
        self.scroll_to_row(at, true, tx);
        true
    }
}
