//! The Files pane's keys: the Changes view's grammar (`rundr_settings::grammar`, the place [`Place::Files`]) over the pane. One key means one thing across the two:
//! `j` and `k` move, `gg` and `G` go to the ends, `ctrl-d` and `ctrl-u` go half a page, `Enter` opens what has the cursor, `/` searches (the open file, or the
//! tree's filter while the keys are in the tree), `n` and `N` step the matches, `]` and `[` are the next and the previous file (here, tab), `space f` and
//! `ctrl-p` jump to a file, `space t` shows or hides the tree and `space o` moves the keys into it and back, `space l` wraps lines, `a` asks the agent,
//! `V` selects lines, `z R` and `z M` open and close every folder, `q` steps back and `Escape` steps back without ever closing the tab, `?` shows the keys.
//! The sequences are the Changes view's ([`rundr_settings::seq::Sequencer`], the table in force), and the single keys are the `change` section of the
//! keymap (so a person's own `keys.json` rebinds them here too).
//!
//! **Where the keys are** is [`Focus`]: in the tree (a press of a row, `space o`) or in the file (a press in it, `Enter` on a file). The kit's tree has its
//! own focus, and when it has it its `on_key` is [`Rundr::files_key`] with `from_tree` set.
//!
//! The commands behind the keys are the Changes view's (`change.move`, `change.search`, …) where the pane is in front, and the pane's own (`files.*`:
//! open, close, preview, reload, reopen a closed tab, copy a path, show ignored files …), every one in the palette and the shortcut editor.

use super::kind::Mode;
use super::Focus;
use rundr_settings::grammar::{self, Place};
use rundr_settings::seq::{self as seq, Act};
use crate::*;
use crate::view::files_toggle_tree;
use opencode_code_view::DefaultKeys;
use rune::{Key, KeyEvent, Tx};

/// Rows the tree's half page moves, and lines the file's.
const HALF_TREE: usize = 10;
const HALF_LINES: u32 = 12;
/// How far a step of `j` scrolls a preview, in points.
const STEP: f32 = 48.0;

/// A key for the pane: its sequences first, then the keymap's `change` keys. Whether it was used. `from_tree`: the kit's tree has the keyboard.
pub fn files_key(s: &mut dyn FilesHost, ev: &KeyEvent, tx: &mut Tx, from_tree: bool) -> bool {
    use rundr_settings::keys::{Action, Focus as KeyFocus};
    let Some(space) = files_front(s).map(str::to_owned) else { return false };
    let Some(pane) = s.files().panes.get(&space) else { return false };
    // The list of agents holds every key while it is open.
    if super::ask::picking(pane) {
        return files_ask_key(s, &space, ev, tx);
    }
    let in_tree = from_tree || tx.focused() == Some(super::tree::KEY) || (tx.focused().is_none() && pane.focus == Focus::Tree);
    if let Some(pane) = s.files_mut().panes.get_mut(&space) {
        pane.focus = if in_tree { Focus::Tree } else { Focus::Viewer };
    }
    // The code view's own keys for its file: find (mod+f), copy (mod+c), Escape for its find and its selection.
    if !in_tree && files_doc_key(s, &space, ev, tx) {
        return true;
    }
    if files_sequence(s, &space, ev, tx) {
        return true;
    }
    let Some(binding) = s.keymap().find(ev, tx, KeyFocus::Change).cloned() else { return false };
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
                files_tree_side(s, &space, right, tx);
                return true;
            }
            s.run_command(&name, args, tx);
            true
        }
        _ => false,
    }
}

/// The keys of the list of agents: `j` `k` and the arrows move, Enter chooses, Escape cancels; every other key is the list's and does nothing.
pub fn files_ask_key(s: &mut dyn FilesHost, space: &str, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let plain = !(ev.mods.ctrl || ev.mods.alt || ev.mods.logo);
    match &ev.key {
        Key::Escape => files_ask_dismiss(s),
        Key::Enter => {
            files_ask_pick_key(s, space, None, true, tx);
        }
        Key::Down => {
            files_ask_pick_key(s, space, Some(true), false, tx);
        }
        Key::Up => {
            files_ask_pick_key(s, space, Some(false), false, tx);
        }
        Key::Text(t) if plain && t == "j" => {
            files_ask_pick_key(s, space, Some(true), false, tx);
        }
        Key::Text(t) if plain && t == "k" => {
            files_ask_pick_key(s, space, Some(false), false, tx);
        }
        _ => {}
    }
    true
}

/// What the code view does with a key of its own for the shown file (find, copy the selection, Escape): whether it was used.
pub fn files_doc_key(s: &mut dyn FilesHost, space: &str, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(tab) = s.files_mut().panes.get_mut(space).and_then(|p| p.tabs.shown_mut()).filter(|t| t.is_source()) else { return false };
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
pub fn files_sequence(s: &mut dyn FilesHost, space: &str, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(token) = seq::token_of(ev) else { return false };
    let Some(pane) = s.files_mut().panes.get_mut(space) else { return false };
    if !grammar::feeds(Place::Files, &token, !pane.seq.pending().is_empty()) {
        return false;
    }
    let fed = pane.seq.feed(&token, tx.clock());
    if let Some(due) = pane.seq.due() {
        tx.wake_at(due);
    }
    for act in fed.fired {
        files_act(s, act, tx);
    }
    fed.taken
}

/// One motion or action on the pane.
pub fn files_act(s: &mut dyn FilesHost, act: Act, tx: &mut Tx) {
    let Some(space) = files_front(s).map(str::to_owned) else { return };
    if !grammar::honours(Place::Files, act) {
        return;
    }
    let Some(pane) = s.files().panes.get(&space) else { return };
    let tree = pane.focus == Focus::Tree;
    match act {
        Act::Down | Act::Up => {
            if tree {
                files_tree_move(s, &space, if act == Act::Down { 1 } else { -1 }, tx);
            } else {
                files_viewer_move(s, &space, if act == Act::Down { 1 } else { -1 }, tx);
            }
        }
        Act::HalfDown | Act::HalfUp => {
            let sign = if act == Act::HalfDown { 1 } else { -1 };
            if tree {
                files_tree_move(s, &space, sign * HALF_TREE as isize, tx);
            } else {
                files_viewer_move(s, &space, sign * HALF_LINES as isize, tx);
            }
        }
        Act::Top | Act::Bottom => {
            let end = act == Act::Bottom;
            if tree {
                files_tree_move(s, &space, if end { isize::MAX } else { isize::MIN }, tx);
            } else {
                files_viewer_move(s, &space, if end { isize::MAX } else { isize::MIN }, tx);
            }
        }
        Act::Activate => files_activate(s, &space, tx),
        Act::NextFile | Act::PrevFile => files_step_tab(s, &space, if act == Act::NextFile { 1 } else { -1 }, tx),
        Act::SearchBegin => {
            if tree {
                tx.focus(super::treeview::FILTER, true);
            } else {
                files_find_open(s, &space, tx);
            }
        }
        Act::SearchNext | Act::SearchPrev => {
            let open = s.files().panes.get(&space).and_then(|p| p.tabs.shown()).is_some_and(|t| t.is_source() && t.doc.find_open() && t.doc.match_count() > 0);
            if open {
                files_find_step(s, &space, act == Act::SearchNext, tx);
            }
        }
        Act::OpenFiles => files_jump_open(s, &space, tx),
        Act::TreeToggle => files_toggle_tree(s, &space, tx),
        Act::TreeFocus => files_toggle_focus(s, &space, tx),
        Act::ToggleWrap => files_toggle_wrap(s, &space, tx),
        Act::Ask => files_ask_open(s, &space, tx),
        Act::ExpandAll => files_expand_all(s, &space, tx),
        Act::CollapseAll => files_collapse_all(s, &space, tx),
        Act::SelectStart => files_select_start(s, &space),
        _ => {}
    }
}

/// `space o`: the keys go into the tree, or back to the file.
pub fn files_toggle_focus(s: &mut dyn FilesHost, space: &str, tx: &mut Tx) {
    let hidden = s.ui_files().get(space).is_some_and(|u| u.tree_hidden);
    let Some(pane) = s.files_mut().panes.get_mut(space) else { return };
    if pane.focus == Focus::Tree && !pane.tabs.list.is_empty() {
        pane.focus = Focus::Viewer;
        tx.blur();
        return;
    }
    pane.focus = Focus::Tree;
    if hidden && let Some(ui) = s.ui_files_mut().get_mut(space) {
        ui.tree_hidden = false;
    }
    tx.focus(super::tree::KEY, true);
}

/// The tree's cursor moves by `by` rows (`isize::MIN` and `MAX`: the first and the last), and is shown.
pub fn files_tree_move(s: &mut dyn FilesHost, space: &str, by: isize, tx: &mut Tx) {
    let Some(pane) = s.files_mut().panes.get_mut(space) else { return };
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
pub fn files_viewer_move(s: &mut dyn FilesHost, space: &str, by: isize, tx: &mut Tx) {
    let Some(tab) = s.files_mut().panes.get_mut(space).and_then(|p| p.tabs.shown_mut()) else { return };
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
pub fn files_select_start(s: &mut dyn FilesHost, space: &str) {
    let Some(tab) = s.files_mut().panes.get_mut(space).and_then(|p| p.tabs.shown_mut()).filter(|t| t.is_source()) else { return };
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
pub fn files_activate(s: &mut dyn FilesHost, space: &str, tx: &mut Tx) {
    let Some(pane) = s.files().panes.get(space) else { return };
    if pane.focus != Focus::Tree {
        return;
    }
    let Some(cursor) = pane.tree.model.cursor().map(str::to_owned) else { return };
    let Some(node) = pane.tree.model.get(&cursor) else { return };
    if node.dir {
        let open = !pane.tree.expanded.contains(&cursor);
        files_tree_toggled(s, &cursor, open, tx);
        return;
    }
    files_tree_select(s, &cursor, tx);
    if let Some(pane) = s.files_mut().panes.get_mut(space)
        && pane.tabs.shown().is_some_and(|t| t.path == cursor)
    {
        pane.focus = Focus::Viewer;
        tx.blur();
    }
}

/// `h` and `l` (or the arrows) in the tree: close the folder (else go to its parent), open the folder (else open the file).
pub fn files_tree_side(s: &mut dyn FilesHost, space: &str, right: bool, tx: &mut Tx) {
    let Some(pane) = s.files().panes.get(space) else { return };
    let Some(cursor) = pane.tree.model.cursor().map(str::to_owned) else { return };
    let Some(node) = pane.tree.model.get(&cursor) else { return };
    let (dir, open) = (node.dir, pane.tree.expanded.contains(&cursor));
    match (right, dir, open) {
        (true, true, false) => files_tree_toggled(s, &cursor, true, tx),
        (true, true, true) => {
            let first = pane.tree.model.children(Some(&cursor)).next().map(str::to_owned);
            if let (Some(first), Some(pane)) = (first, s.files_mut().panes.get_mut(space)) {
                pane.tree.model.select(&first);
                tx.scroll_into_view_in(super::tree::KEY, first);
            }
        }
        (true, false, _) => files_activate(s, space, tx),
        (false, true, true) => files_tree_toggled(s, &cursor, false, tx),
        (false, _, _) => {
            let parent = pane.tree.model.parent(&cursor).map(str::to_owned);
            if let (Some(parent), Some(pane)) = (parent, s.files_mut().panes.get_mut(space)) {
                pane.tree.model.select(&parent);
                tx.scroll_into_view_in(super::tree::KEY, parent);
            }
        }
    }
}

/// `]` and `[`: the next and the previous tab, round.
pub fn files_step_tab(s: &mut dyn FilesHost, space: &str, by: isize, tx: &mut Tx) {
    let Some(pane) = s.files_mut().panes.get_mut(space) else { return };
    pane.tabs.step(by);
    if let Some(path) = pane.tabs.shown().map(|t| t.path.clone()) {
        files_show_tab(s, space, &path, tx);
    }
}

/// `q` and Escape: step back, one thing at a time: the filter, the find bar, the go-to-line bar, the selection, and, for `q` only, the panel itself. Whether anything was taken off (a `q`
/// always does: with nothing left it closes the panel): Escape that took off nothing is the panel giving the keyboard back to the terminals.
pub fn files_back(s: &mut dyn FilesHost, close: bool, tx: &mut Tx) -> bool {
    let Some(space) = files_front(s).map(str::to_owned) else { return false };
    let Some(pane) = s.files_mut().panes.get_mut(&space) else { return false };
    if pane.goto_open {
        files_goto_close(s, &space, tx);
        return true;
    }
    if pane.jump.is_some() {
        files_jump_close(s, &space);
        return true;
    }
    if let Some(tab) = pane.tabs.shown_mut() {
        if tab.doc.find_open() {
            tab.doc.set_find_open(false);
            return true;
        }
        if tab.doc.selection().is_some() {
            tab.doc.set_selection(None);
            return true;
        }
    }
    if pane.tree.filtering() {
        files_filter_clear(s, &space, tx);
        return true;
    }
    if close {
        close_files(s, tx);
    }
    close
}

/// The head's Source | Preview.
pub fn files_set_mode(s: &mut dyn FilesHost, space: &str, mode: Mode, _tx: &mut Tx) {
    let Some(tab) = s.files_mut().panes.get_mut(space).and_then(|p| p.tabs.shown_mut()) else { return };
    if tab.kind.has_preview() && tab.mode != mode {
        tab.mode = mode;
        tab.pinned = true;
    }
}

/// The command `files.preview`: the other look of the shown file.
pub fn files_toggle_mode(s: &mut dyn FilesHost, tx: &mut Tx) -> Result<(), String> {
    let space = files_front(s).map(str::to_owned).ok_or("no Files pane is shown")?;
    let tab = s.files().panes.get(&space).and_then(|p| p.tabs.shown()).ok_or("no file is open")?;
    if !tab.kind.has_preview() {
        return Err(format!("{} has one look only", tab.name()));
    }
    let to = tab.mode.other();
    files_set_mode(s, &space, to, tx);
    Ok(())
}

