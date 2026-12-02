//! The Files pane's menus: a tab's (right press), a tree row's, a line of the code's. Each is `opencode-ui`'s drawn popup menu (`Rundr::context_menu`) and
//! each has what OpenCode's file menus have: copy the path, open in the editor (the Changes view's own rows, `open_in::menu`), and what is specific to
//! what was pressed. Nothing here writes to the disk: every row opens, shows or copies.

use super::tabs::Tab;
use crate::open_in::menu::{Place, add, pick};
use crate::state::Rundr;
use opencode_ui::popup::{Item, Menu};
use rune::Tx;
use rune_theme_opencode::icons as ic;
use std::path::Path;

/// The place a file of the pane is, for the open-in rows: the file at `line` in the working tree, and, in the pane, itself (no "Open in rundr": it is there).
fn place(s: &Rundr, space: &str, path: &str, line: Option<u32>) -> Option<Place> {
    let pane = s.files.panes.get(space)?;
    let real = pane.tabs.find(path).and_then(|i| pane.tabs.list[i].real.clone()).unwrap_or_else(|| pane.root.join(path));
    Some(Place::file(&real.to_string_lossy(), line, None))
}

fn full_path(s: &Rundr, space: &str, path: &str) -> Option<String> {
    let pane = s.files.panes.get(space)?;
    Some(pane.root.join(path).to_string_lossy().into_owned())
}

/// A right press on a tab.
pub fn tab(s: &mut Rundr, space: &str, path: &str, at: [f32; 2], tx: &mut Tx) {
    let Some(pane) = s.files.panes.get(space) else { return };
    let Some(i) = pane.tabs.find(path) else { return };
    let (pinned, only, can_reopen) = (pane.tabs.list[i].pinned, pane.tabs.list.len() == 1, pane.tabs.can_reopen());
    let mut menu = Menu::new("Tab").min_width(260.0);
    if !pinned {
        menu = menu.item(Item::new("pin", "Keep open"));
    }
    menu = menu
        .item(Item::new("close", "Close"))
        .item(Item::new("others", "Close others").enabled(!only))
        .item(Item::new("reopen", "Reopen closed tab").enabled(can_reopen))
        .separator()
        .item(Item::new("copy-path", "Copy path").icon(&ic::COPY))
        .item(Item::new("copy-full", "Copy full path"));
    if let Some(p) = place(s, space, path, None) {
        menu = add(s, menu.separator(), &p);
    }
    let (space, path) = (space.to_owned(), path.to_owned());
    let open = place(s, &space, &path, None);
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        let Some(id) = picked else { return };
        if let Some(p) = &open
            && pick(s, id, p, tx)
        {
            return;
        }
        match id {
            "pin" => s.files_pin_tab(&space, &path, tx),
            "close" => s.files_close_tab(&space, &path, tx),
            "others" => s.files_close_others(&space, &path, tx),
            "reopen" => s.files_reopen(&space, tx),
            "copy-path" => s.files_copy_path(&space, &path, false, tx),
            "copy-full" => {
                if let Some(full) = full_path(s, &space, &path) {
                    tx.copy(full);
                }
            }
            _ => {}
        }
    });
}

/// A right press on a tree row.
pub fn tree_row(s: &mut Rundr, path: &str, at: [f32; 2], tx: &mut Tx) {
    let Some(space) = s.files_front().map(str::to_owned) else { return };
    let Some(pane) = s.files.panes.get(&space) else { return };
    let Some(node) = pane.tree.model.get(path) else { return };
    let dir = node.dir;
    let mut menu = Menu::new("File").min_width(260.0);
    if dir {
        let open = pane.tree.expanded.contains(path);
        menu = menu.item(Item::new("toggle", if open { "Collapse" } else { "Expand" }));
    } else {
        menu = menu.item(Item::new("open", "Open")).item(Item::new("keep", "Open and keep"));
    }
    menu = menu.separator().item(Item::new("copy-path", "Copy path").icon(&ic::COPY)).item(Item::new("copy-full", "Copy full path"));
    let target = if dir {
        let full = pane.root.join(path).to_string_lossy().into_owned();
        Some(Place::folder(&full))
    } else {
        place(s, &space, path, None)
    };
    if let Some(p) = &target {
        menu = add(s, menu.separator(), p);
    }
    let path = path.to_owned();
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        let Some(id) = picked else { return };
        if let Some(p) = &target
            && pick(s, id, p, tx)
        {
            return;
        }
        match id {
            "toggle" => {
                if let Some(pane) = s.files.panes.get(&space) {
                    let open = !pane.tree.expanded.contains(&path);
                    s.files_tree_toggled(&path, open, tx);
                }
            }
            "open" => s.files_tree_select(&path, tx),
            "keep" => s.files_tree_open(&path, tx),
            "copy-path" => s.files_copy_path(&space, &path, false, tx),
            "copy-full" => {
                if let Some(full) = full_path(s, &space, &path) {
                    tx.copy(full);
                }
            }
            _ => {}
        }
    });
}

/// A right press on the code: the menu of the line under it (by the key of the row the code view gave it: `cl<n>`), else the marked line's.
pub fn at_pointer(at: [f32; 2], tx: &mut Tx) {
    tx.element_at(at[0], at[1], move |s: &mut Rundr, picked: Option<rune::Picked>, tx: &mut Tx| {
        let under = picked.as_ref().and_then(|p| line_in(p.path()));
        let Some(space) = s.files_front().map(str::to_owned) else { return };
        let line = under.or_else(|| s.files.panes.get(&space).and_then(|p| p.tabs.shown()).and_then(|t| t.doc.mark()));
        code_line(s, &space, line, at, tx);
    });
}

/// The line a row's element path goes through: `cl<n>`.
fn line_in(path: &str) -> Option<u32> {
    path.split('/').rev().find_map(|segment| segment.strip_prefix("cl").and_then(|n| n.parse::<u32>().ok()).filter(|n| *n > 0))
}

pub fn code_line(s: &mut Rundr, space: &str, line: Option<u32>, at: [f32; 2], tx: &mut Tx) {
    let Some(tab) = s.files.panes.get(space).and_then(|p| p.tabs.shown()) else { return };
    let path = tab.path.clone();
    let selected = tab.doc.selection().is_some();
    let mut menu = Menu::new("Line").min_width(260.0);
    if let Some(line) = line {
        menu = menu.group(format!("{}:{line}", path.rsplit('/').next().unwrap_or(&path)));
    }
    menu = menu.item(Item::new("copy-selection", "Copy").enabled(selected)).item(Item::new("ask", "Ask the agent about this").icon(&ic::TERMINAL));
    menu = menu.separator().item(Item::new("copy-path", "Copy path").icon(&ic::COPY));
    if line.is_some() {
        menu = menu.item(Item::new("copy-line", "Copy path:line"));
    }
    let target = place(s, space, &path, line);
    if let Some(p) = &target {
        menu = add(s, menu.separator(), p);
    }
    let space = space.to_owned();
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        let Some(id) = picked else { return };
        if let Some(p) = &target
            && pick(s, id, p, tx)
        {
            return;
        }
        match id {
            "copy-selection" => {
                if let Some(text) = s.files.panes.get(&space).and_then(|p| p.tabs.shown()).and_then(|t| t.doc.selected_text()) {
                    tx.copy(text);
                }
            }
            "ask" => s.files_ask_open(&space, tx),
            "copy-path" => s.files_copy_path(&space, &path, false, tx),
            "copy-line" => s.files_copy_path(&space, &path, true, tx),
            _ => {}
        }
    });
}

/// The relative path of an absolute one inside `root`, if it is.
pub fn relative(root: &Path, abs: &Path) -> Option<String> {
    let real_root = root.canonicalize().ok()?;
    let rel = abs.strip_prefix(root).or_else(|_| abs.strip_prefix(&real_root)).ok().map(Path::to_path_buf).or_else(|| abs.canonicalize().ok()?.strip_prefix(&real_root).ok().map(Path::to_path_buf))?;
    let text = rel.to_string_lossy().replace('\\', "/");
    (!text.is_empty()).then_some(text)
}

impl Rundr {
    /// The path of `abs` relative to the space's folder, for a file that is in it (the pane's "Open in rundr" and a terminal link's).
    pub fn files_rel_of(&self, space: &str, abs: &Path) -> Option<String> {
        relative(&self.files_folder(space).ok()?, abs)
    }

    pub fn files_show_tab(&mut self, space: &str, path: &str, tx: &mut Tx) {
        if let Some(pane) = self.files.panes.get_mut(space)
            && let Some(i) = pane.tabs.find(path)
        {
            pane.tabs.active = Some(i);
            pane.tree.shown = Some(path.to_owned());
            pane.tree.model.select(path);
            // A tab that was left keeps what it had; a file that changed while it was away is looked at again.
            super::pass::step(&mut pane.refresh, super::pass::Event::Soon);
        }
        let _ = tx;
    }

    pub fn files_pin_tab(&mut self, space: &str, path: &str, _tx: &mut Tx) {
        if let Some(pane) = self.files.panes.get_mut(space)
            && let Some(i) = pane.tabs.find(path)
        {
            pane.tabs.pin(i);
        }
    }

    pub fn files_close_tab(&mut self, space: &str, path: &str, _tx: &mut Tx) {
        if let Some(pane) = self.files.panes.get_mut(space)
            && let Some(i) = pane.tabs.find(path)
        {
            pane.tabs.close(i);
            pane.tree.shown = pane.tabs.shown().map(|t| t.path.clone());
        }
    }

    pub fn files_close_others(&mut self, space: &str, path: &str, _tx: &mut Tx) {
        if let Some(pane) = self.files.panes.get_mut(space)
            && let Some(i) = pane.tabs.find(path)
        {
            pane.tabs.close_others(i);
            pane.tree.shown = pane.tabs.shown().map(|t| t.path.clone());
        }
    }

    /// "Reopen closed tab": the one closed last is open again (pinned, in the look it had).
    pub fn files_reopen(&mut self, space: &str, tx: &mut Tx) {
        let Some(closed) = self.files.panes.get_mut(space).and_then(|p| p.tabs.reopen()) else {
            self.toast("Files", "No closed tab to reopen.", false, None);
            return;
        };
        if let Err(why) = self.files_open_path(space, &closed.path, None, true, closed.real.is_some(), tx) {
            self.toast("Files", why, false, None);
            return;
        }
        if let Some(tab) = self.files.panes.get_mut(space).and_then(|p| p.tabs.shown_mut()).filter(|t| t.path == closed.path && t.kind.has_preview()) {
            tab.mode = closed.mode;
        }
    }

    /// Copies the file's path (relative to the space's folder), with the line the file is at when `line`.
    pub fn files_copy_path(&mut self, space: &str, path: &str, line: bool, tx: &mut Tx) {
        let mut text = path.to_owned();
        if line && let Some(n) = self.files.panes.get(space).and_then(|p| p.tabs.find(path).map(|i| &p.tabs.list[i])).and_then(cursor_line) {
            text = format!("{path}:{n}");
        }
        tx.copy(text.clone());
        self.toast("Path copied", text, false, None);
    }

    /// The head's "Open in editor": the file at the line the reader is on.
    pub fn files_open_in_editor(&mut self, space: &str, tx: &mut Tx) {
        let Some((path, line)) = self.files.panes.get(space).and_then(|p| p.tabs.shown()).map(|t| (t.path.clone(), cursor_line(t))) else { return };
        let Some(place) = place(self, space, &path, line) else { return };
        if let Some(why) = &place.off {
            self.toast("Open in editor", why.clone(), false, None);
            return;
        }
        let (_, choice, _) = crate::open_in::menu::state(self);
        self.open_in_run(choice, &place.target);
        let _ = tx;
    }
}

/// The line the reader is on: the first selected line, else the marked one.
pub fn cursor_line(tab: &Tab) -> Option<u32> {
    if !tab.is_source() {
        return None;
    }
    tab.doc.selection().map(|s| s.ordered().0).or_else(|| tab.doc.mark())
}
