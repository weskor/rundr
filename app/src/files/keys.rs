//! The Files pane's keys: the Changes view's grammar (`change::grammar`, the place [`Place::Files`]) over the pane. One key means one thing across the two:
//! `j` and `k` move, `gg` and `G` go to the ends, `ctrl-d` and `ctrl-u` go half a page, `Enter` opens what has the cursor, `/` searches (the open file, or the
//! tree's filter while the keys are in the tree), `n` and `N` step the matches, `]` and `[` are the next and the previous file (here, tab), `space f` and
//! `ctrl-p` jump to a file, `space t` shows or hides the tree and `space o` moves the keys into it and back, `space l` wraps lines, `a` asks the agent,
//! `V` selects lines, `z R` and `z M` open and close every folder, `q` steps back and `Escape` steps back without ever closing the tab, `?` shows the keys.
//! The sequences are the Changes view's ([`crate::change::keys::Sequencer`], the table in force), and the single keys are the `change` section of the
//! keymap (so a person's own `keys.json` rebinds them here too).
//!
//! **Where the keys are** is [`Focus`]: in the tree (a press of a row, `space o`) or in the file (a press in it, `Enter` on a file). The kit's tree has its
//! own focus, and when it has it its `on_key` is [`Rundr::files_key`] with `from_tree` set.
//!
//! The commands behind the keys are the Changes view's (`change.move`, `change.search`, …) where the pane is in front, and the pane's own (`files.*`:
//! open, close, preview, reload, reopen a closed tab, copy a path, show ignored files …), every one in the palette and the shortcut editor.

use super::kind::Mode;
use super::Focus;
use crate::change::grammar::{self, Place};
use crate::change::keys::{self as seq, Act};
use crate::state::Rundr;
use opencode_code_view::DefaultKeys;
use rune::{Key, KeyEvent, Tx};

/// Rows the tree's half page moves, and lines the file's.
const HALF_TREE: usize = 10;
const HALF_LINES: u32 = 12;
/// How far a step of `j` scrolls a preview, in points.
const STEP: f32 = 48.0;

impl Rundr {
    /// A key for the pane: its sequences first, then the keymap's `change` keys. Whether it was used. `from_tree`: the kit's tree has the keyboard.
    pub fn files_key(&mut self, ev: &KeyEvent, tx: &mut Tx, from_tree: bool) -> bool {
        use crate::keys::{Action, Focus as KeyFocus};
        let Some(space) = self.files_front().map(str::to_owned) else { return false };
        let Some(pane) = self.files.panes.get(&space) else { return false };
        // The list of agents holds every key while it is open.
        if super::ask::picking(pane) {
            return self.files_ask_key(&space, ev, tx);
        }
        let in_tree = from_tree || tx.focused() == Some(super::tree::KEY) || (tx.focused().is_none() && pane.focus == Focus::Tree);
        if let Some(pane) = self.files.panes.get_mut(&space) {
            pane.focus = if in_tree { Focus::Tree } else { Focus::Viewer };
        }
        // The code view's own keys for its file: find (mod+f), copy (mod+c), Escape for its find and its selection.
        if !in_tree && self.files_doc_key(&space, ev, tx) {
            return true;
        }
        if self.files_sequence(&space, ev, tx) {
            return true;
        }
        let Some(binding) = self.keymap.find(ev, tx, KeyFocus::Change).cloned() else { return false };
        match binding.action {
            Action::Command(name, args) => {
                // A key that means nothing in the pane is left to the window's keys (`1` `2` `3` are the Changes view's modes).
                if grammar::single(Place::Files, &binding.text).is_none() {
                    return false;
                }
                // `h` and `l` (and the arrows) are the tree's: close and open; elsewhere in the pane they are nothing.
                if name == "change.walk" {
                    if !in_tree {
                        return false;
                    }
                    let right = args.get("to").and_then(|v| v.as_str()) == Some("next");
                    self.files_tree_side(&space, right, tx);
                    return true;
                }
                self.run(&name, args, tx);
                true
            }
            _ => false,
        }
    }

    /// The keys of the list of agents: `j` `k` and the arrows move, Enter chooses, Escape cancels; every other key is the list's and does nothing.
    fn files_ask_key(&mut self, space: &str, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let plain = !(ev.mods.ctrl || ev.mods.alt || ev.mods.logo);
        match &ev.key {
            Key::Escape => self.files_ask_dismiss(),
            Key::Enter => {
                self.files_ask_pick_key(space, None, true, tx);
            }
            Key::Down => {
                self.files_ask_pick_key(space, Some(true), false, tx);
            }
            Key::Up => {
                self.files_ask_pick_key(space, Some(false), false, tx);
            }
            Key::Text(t) if plain && t == "j" => {
                self.files_ask_pick_key(space, Some(true), false, tx);
            }
            Key::Text(t) if plain && t == "k" => {
                self.files_ask_pick_key(space, Some(false), false, tx);
            }
            _ => {}
        }
        true
    }

    /// What the code view does with a key of its own for the shown file (find, copy the selection, Escape): whether it was used.
    fn files_doc_key(&mut self, space: &str, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(tab) = self.files.panes.get_mut(space).and_then(|p| p.tabs.shown_mut()).filter(|t| t.is_source()) else { return false };
        let key = format!("{}-scroll", tab.key());
        let was = tab.doc.find_open();
        let used = tab.doc.handle_key(&key, ev, tx, &DefaultKeys);
        if used && tab.doc.find_open() && !was {
            tab.pinned = true;
            tx.focus("find-input", false);
        }
        used
    }

    /// The sequencer's share of a key: the sequences it completes run, and whether the key was used (held as the start of one, completed one, or swallowed
    /// after `space`).
    fn files_sequence(&mut self, space: &str, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(token) = seq::token_of(ev) else { return false };
        let Some(pane) = self.files.panes.get_mut(space) else { return false };
        if !grammar::feeds(Place::Files, &token, !pane.seq.pending().is_empty()) {
            return false;
        }
        let fed = pane.seq.feed(&token, tx.clock());
        if let Some(due) = pane.seq.due() {
            tx.wake_at(due);
        }
        for act in fed.fired {
            self.files_act(act, tx);
        }
        fed.taken
    }

    /// One motion or action on the pane.
    pub fn files_act(&mut self, act: Act, tx: &mut Tx) {
        let Some(space) = self.files_front().map(str::to_owned) else { return };
        if !grammar::honours(Place::Files, act) {
            return;
        }
        let Some(pane) = self.files.panes.get(&space) else { return };
        let tree = pane.focus == Focus::Tree;
        match act {
            Act::Down | Act::Up => {
                if tree {
                    self.files_tree_move(&space, if act == Act::Down { 1 } else { -1 }, tx);
                } else {
                    self.files_viewer_move(&space, if act == Act::Down { 1 } else { -1 }, tx);
                }
            }
            Act::HalfDown | Act::HalfUp => {
                let sign = if act == Act::HalfDown { 1 } else { -1 };
                if tree {
                    self.files_tree_move(&space, sign * HALF_TREE as isize, tx);
                } else {
                    self.files_viewer_move(&space, sign * HALF_LINES as isize, tx);
                }
            }
            Act::Top | Act::Bottom => {
                let end = act == Act::Bottom;
                if tree {
                    self.files_tree_move(&space, if end { isize::MAX } else { isize::MIN }, tx);
                } else {
                    self.files_viewer_move(&space, if end { isize::MAX } else { isize::MIN }, tx);
                }
            }
            Act::Activate => self.files_activate(&space, tx),
            Act::NextFile | Act::PrevFile => self.files_step_tab(&space, if act == Act::NextFile { 1 } else { -1 }, tx),
            Act::SearchBegin => {
                if tree {
                    tx.focus(super::treeview::FILTER, true);
                } else {
                    self.files_find_open(&space, tx);
                }
            }
            Act::SearchNext | Act::SearchPrev => {
                let open = self.files.panes.get(&space).and_then(|p| p.tabs.shown()).is_some_and(|t| t.is_source() && t.doc.find_open() && t.doc.match_count() > 0);
                if open {
                    self.files_find_step(&space, act == Act::SearchNext, tx);
                }
            }
            Act::OpenFiles => self.files_jump_open(&space, tx),
            Act::TreeToggle => self.files_toggle_tree(&space, tx),
            Act::TreeFocus => self.files_toggle_focus(&space, tx),
            Act::ToggleWrap => self.files_toggle_wrap(&space, tx),
            Act::Ask => self.files_ask_open(&space, tx),
            Act::ExpandAll => self.files_expand_all(&space, tx),
            Act::CollapseAll => self.files_collapse_all(&space, tx),
            Act::SelectStart => self.files_select_start(&space),
            _ => {}
        }
    }

    /// `space o`: the keys go into the tree, or back to the file.
    pub fn files_toggle_focus(&mut self, space: &str, tx: &mut Tx) {
        let hidden = self.ui.files.get(space).is_some_and(|u| u.tree_hidden);
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        if pane.focus == Focus::Tree && !pane.tabs.list.is_empty() {
            pane.focus = Focus::Viewer;
            tx.blur();
            return;
        }
        pane.focus = Focus::Tree;
        if hidden && let Some(ui) = self.ui.files.get_mut(space) {
            ui.tree_hidden = false;
        }
        tx.focus(super::tree::KEY, true);
    }

    /// The tree's cursor moves by `by` rows (`isize::MIN` and `MAX`: the first and the last), and is shown.
    fn files_tree_move(&mut self, space: &str, by: isize, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        let n = pane.tree.model.visible_len() as isize;
        if n == 0 {
            return;
        }
        let at = pane.tree.model.cursor().and_then(|c| pane.tree.model.visible_row(c)).map_or(-1, |r| r as isize);
        let to = match by {
            isize::MIN => 0,
            isize::MAX => n - 1,
            _ => (at.max(if by > 0 { -1 } else { 0 }) + by).clamp(0, n - 1),
        };
        if let Some(id) = pane.tree.model.visible_id(to as usize).map(str::to_owned) {
            pane.tree.model.select(&id);
            tx.scroll_into_view_in(super::tree::KEY, id);
        }
    }

    /// The file's reader moves by `by` lines of a source (the marked line; a selection started with `V` is stretched with it), or scrolls a preview.
    fn files_viewer_move(&mut self, space: &str, by: isize, tx: &mut Tx) {
        let Some(tab) = self.files.panes.get_mut(space).and_then(|p| p.tabs.shown_mut()) else { return };
        if tab.is_source() {
            let last = tab.doc.line_count().max(1) as isize;
            let from = tab.doc.mark().map_or(0, |m| m as isize);
            let to = match by {
                isize::MIN => 1,
                isize::MAX => last,
                _ => (from + by).clamp(1, last),
            } as u32;
            let stretch = tab.doc.selection().is_some() && by.unsigned_abs() < 100;
            tab.doc.set_mark(Some(to));
            if stretch && let Some(sel) = tab.doc.selection() {
                let anchor = sel.start;
                tab.doc.set_selection(Some(opencode_code_view::FileLineSelection { start: anchor, end: to }));
            }
            let margin = 3;
            tab.doc.reveal_line(if by >= 0 { to + margin } else { to.saturating_sub(margin).max(1) }, tx);
        } else {
            let [off, max] = tab.scroll.get();
            let to = match by {
                isize::MIN => 0.0,
                isize::MAX => max,
                _ => (off + by as f32 * STEP).clamp(0.0, max),
            };
            tx.scroll_to_y(tab.scroll_key(), to);
        }
    }

    /// `V`: a selection of the marked line, stretched by `j` and `k`; again, it is let go.
    fn files_select_start(&mut self, space: &str) {
        let Some(tab) = self.files.panes.get_mut(space).and_then(|p| p.tabs.shown_mut()).filter(|t| t.is_source()) else { return };
        if tab.doc.selection().is_some() {
            tab.doc.set_selection(None);
            return;
        }
        let line = tab.doc.mark().unwrap_or(1);
        tab.doc.set_mark(Some(line));
        tab.doc.set_selection(Some(opencode_code_view::FileLineSelection { start: line, end: line }));
        tab.pinned = true;
    }

    /// Enter: in the tree a folder opens or closes and a file is opened (in the preview tab) with the keys in it; in the file nothing.
    fn files_activate(&mut self, space: &str, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get(space) else { return };
        if pane.focus != Focus::Tree {
            return;
        }
        let Some(cursor) = pane.tree.model.cursor().map(str::to_owned) else { return };
        let Some(node) = pane.tree.model.get(&cursor) else { return };
        if node.dir {
            let open = !pane.tree.expanded.contains(&cursor);
            self.files_tree_toggled(&cursor, open, tx);
            return;
        }
        self.files_tree_select(&cursor, tx);
        if let Some(pane) = self.files.panes.get_mut(space)
            && pane.tabs.shown().is_some_and(|t| t.path == cursor)
        {
            pane.focus = Focus::Viewer;
            tx.blur();
        }
    }

    /// `h` and `l` (or the arrows) in the tree: close the folder (else go to its parent), open the folder (else open the file).
    pub fn files_tree_side(&mut self, space: &str, right: bool, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get(space) else { return };
        let Some(cursor) = pane.tree.model.cursor().map(str::to_owned) else { return };
        let Some(node) = pane.tree.model.get(&cursor) else { return };
        let (dir, open) = (node.dir, pane.tree.expanded.contains(&cursor));
        match (right, dir, open) {
            (true, true, false) => self.files_tree_toggled(&cursor, true, tx),
            (true, true, true) => {
                let first = pane.tree.model.children(Some(&cursor)).next().map(str::to_owned);
                if let (Some(first), Some(pane)) = (first, self.files.panes.get_mut(space)) {
                    pane.tree.model.select(&first);
                    tx.scroll_into_view_in(super::tree::KEY, first);
                }
            }
            (true, false, _) => self.files_activate(space, tx),
            (false, true, true) => self.files_tree_toggled(&cursor, false, tx),
            (false, _, _) => {
                let parent = pane.tree.model.parent(&cursor).map(str::to_owned);
                if let (Some(parent), Some(pane)) = (parent, self.files.panes.get_mut(space)) {
                    pane.tree.model.select(&parent);
                    tx.scroll_into_view_in(super::tree::KEY, parent);
                }
            }
        }
    }

    /// `]` and `[`: the next and the previous tab, round.
    pub fn files_step_tab(&mut self, space: &str, by: isize, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        pane.tabs.step(by);
        if let Some(path) = pane.tabs.shown().map(|t| t.path.clone()) {
            self.files_show_tab(space, &path, tx);
        }
    }

    /// `q` and Escape: step back, one thing at a time: the filter, the find bar, the go-to-line bar, the selection, and, for `q` only, the tab itself.
    pub fn files_back(&mut self, close: bool, tx: &mut Tx) {
        let Some(space) = self.files_front().map(str::to_owned) else { return };
        let Some(pane) = self.files.panes.get_mut(&space) else { return };
        if pane.goto_open {
            self.files_goto_close(&space, tx);
            return;
        }
        if pane.jump.is_some() {
            self.files_jump_close(&space);
            return;
        }
        if let Some(tab) = pane.tabs.shown_mut() {
            if tab.doc.find_open() {
                tab.doc.set_find_open(false);
                return;
            }
            if tab.doc.selection().is_some() {
                tab.doc.set_selection(None);
                return;
            }
        }
        if pane.tree.filtering() {
            self.files_filter_clear(&space, tx);
            return;
        }
        if close {
            self.close_files(tx);
        }
    }

    /// The head's Source | Preview.
    pub fn files_set_mode(&mut self, space: &str, mode: Mode, _tx: &mut Tx) {
        let Some(tab) = self.files.panes.get_mut(space).and_then(|p| p.tabs.shown_mut()) else { return };
        if tab.kind.has_preview() && tab.mode != mode {
            tab.mode = mode;
            tab.pinned = true;
        }
    }

    /// The command `files.preview`: the other look of the shown file.
    pub fn files_toggle_mode(&mut self, tx: &mut Tx) -> Result<(), String> {
        let space = self.files_front().map(str::to_owned).ok_or("no Files pane is shown")?;
        let tab = self.files.panes.get(&space).and_then(|p| p.tabs.shown()).ok_or("no file is open")?;
        if !tab.kind.has_preview() {
            return Err(format!("{} has one look only", tab.name()));
        }
        let to = tab.mode.other();
        self.files_set_mode(&space, to, tx);
        Ok(())
    }
}
