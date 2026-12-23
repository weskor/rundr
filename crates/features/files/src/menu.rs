//! The Files pane's menus: a tab's (right press), a tree row's, a line of the code's. Each is `opencode-ui`'s drawn popup menu (`Rundr::context_menu`) and
//! each has what OpenCode's file menus have: copy the path, open in the editor (the Changes view's own rows, `open_in::menu`), and what is specific to
//! what was pressed. Nothing here writes to the disk: every row opens, shows or copies.

use super::tabs::Tab;
use crate::*;
use opencode_ui::popup::{Align, Item, Menu};
use rune::Tx;
use rundr_ui::icons;
use rune_theme_opencode::icons as ic;
use std::path::Path;

/// The place a file of the pane is, for the open-in rows: the file at `line` in the working tree, and, in the pane, itself (no "Open in rundr": it is there).
fn place(s: &dyn FilesHost, space: &str, path: &str, line: Option<u32>) -> Option<OpenTarget> {
    let pane = s.files().panes.get(space)?;
    let real = pane.tabs.find(path).and_then(|i| pane.tabs.list[i].real.clone()).unwrap_or_else(|| pane.root.join(path));
    Some(OpenTarget::File { path: real.to_string_lossy().into_owned(), line })
}

fn full_path(s: &dyn FilesHost, space: &str, path: &str) -> Option<String> {
    let pane = s.files().panes.get(space)?;
    Some(pane.root.join(path).to_string_lossy().into_owned())
}

/// A right press on a tab.
pub fn tab(s: &mut dyn FilesHost, space: &str, path: &str, at: [f32; 2], tx: &mut Tx) {
    let Some(pane) = s.files().panes.get(space) else { return };
    let Some(i) = pane.tabs.find(path) else { return };
    let (pinned, only, can_reopen) = (pane.tabs.list[i].pinned, pane.tabs.list.len() == 1, pane.tabs.can_reopen());
    let mut menu = Menu::new("Tab").min_width(260.0);
    if !pinned {
        menu = menu.item(Item::new("pin", "Keep open").icon(&icons::PIN));
    }
    menu = menu.item(Item::new("reopen", "Reopen closed tab").icon(&ic::OUTLINE_UNDO).enabled(can_reopen)).separator();
    menu = menu.item(Item::new("copy-path", "Copy path").icon(&ic::FILETREE)).item(Item::new("copy-full", "Copy full path").icon(&ic::LINK));
    if let Some(p) = place(s, space, path, None) {
        menu = s.open_in_rows(menu.separator(), &p);
    }
    menu = menu.separator().item(Item::new("others", "Close other tabs").icon(&icons::CLOSE_OTHERS).enabled(!only)).item(Item::new("close", "Close tab").icon(&ic::XMARK_SMALL));
    let (space, path) = (space.to_owned(), path.to_owned());
    let open = place(s, &space, &path, None);
    s.context_menu(menu, at, tx, Box::new(move |s: &mut dyn FilesHost, picked: Option<&str>, tx: &mut Tx| {
        let Some(id) = picked else { return };
        if let Some(p) = &open
            && s.open_in_pick(id, p, tx)
        {
            return;
        }
        match id {
            "pin" => files_pin_tab(s, &space, &path, tx),
            "close" => files_close_tab(s, &space, &path, tx),
            "others" => files_close_others(s, &space, &path, tx),
            "reopen" => files_reopen(s, &space, tx),
            "copy-path" => files_copy_path(s, &space, &path, false, tx),
            "copy-full" => {
                if let Some(full) = full_path(s, &space, &path) {
                    tx.copy(full);
                }
            }
            _ => {}
        }
    }));
}

/// A right press on a tree row.
pub fn tree_row(s: &mut dyn FilesHost, path: &str, at: [f32; 2], tx: &mut Tx) {
    let Some(space) = files_front(s).map(str::to_owned) else { return };
    let Some(pane) = s.files().panes.get(&space) else { return };
    let Some(node) = pane.tree.model.get(path) else { return };
    let dir = node.dir;
    let mut menu = Menu::new("File").min_width(260.0);
    if dir {
        let open = pane.tree.expanded.contains(path);
        menu = menu.item(Item::new("toggle", if open { "Collapse" } else { "Expand" }).icon(if open { &ic::CHEVRON_DOWN } else { &ic::CHEVRON_RIGHT }));
    } else {
        menu = menu.item(Item::new("keep", "Open").icon(&ic::FILE_DOCUMENT)).item(Item::new("open", "Open as preview").icon(&ic::EYE));
    }
    menu = menu.separator().item(Item::new("copy-path", "Copy path").icon(&ic::FILETREE)).item(Item::new("copy-full", "Copy full path").icon(&ic::LINK));
    let target = if dir {
        let full = pane.root.join(path).to_string_lossy().into_owned();
        Some(OpenTarget::Folder { path: full })
    } else {
        place(s, &space, path, None)
    };
    if let Some(p) = &target {
        menu = s.open_in_rows(menu.separator(), p);
    }
    let path = path.to_owned();
    s.context_menu(menu, at, tx, Box::new(move |s: &mut dyn FilesHost, picked: Option<&str>, tx: &mut Tx| {
        let Some(id) = picked else { return };
        if let Some(p) = &target
            && s.open_in_pick(id, p, tx)
        {
            return;
        }
        match id {
            "toggle" => {
                if let Some(pane) = s.files().panes.get(&space) {
                    let open = !pane.tree.expanded.contains(&path);
                    files_tree_toggled(s, &path, open, tx);
                }
            }
            "open" => files_tree_select(s, &path, tx),
            "keep" => files_tree_open(s, &path, tx),
            "copy-path" => files_copy_path(s, &space, &path, false, tx),
            "copy-full" => {
                if let Some(full) = full_path(s, &space, &path) {
                    tx.copy(full);
                }
            }
            _ => {}
        }
    }));
}

/// The key of the `⋯` of the strip, and so of the anchor its menu opens under.
pub const MORE: &str = "files-more";

/// The `⋯` of the strip: what is done to the file on show, in words, under the button. The wrap row is a toggle that shows its state, and a row that does not apply to this kind of file is not there.
pub fn file_under(s: &mut dyn FilesHost, space: &str, tx: &mut Tx) {
    let Some(tab) = s.files().panes.get(space).and_then(|p| p.tabs.shown()) else { return };
    let (source, wrap, path) = (tab.is_source(), tab.doc.wrap(), tab.path.clone());
    let mut menu = Menu::new("File").align(Align::End).min_width(260.0);
    // What the file holds, at the head: nothing else on screen says its size.
    let meta = super::view::meta_of(tab);
    if !meta.is_empty() {
        menu = menu.group(meta.join(" \u{b7} "));
    }
    if source {
        menu = menu.item(rundr_ui::menu::toggle_among_icons("wrap", "Wrap long lines", wrap)).item(Item::new("goto", "Go to line\u{2026}").icon(&ic::ARROW_DOWN_TO_LINE));
    }
    menu = menu.item(Item::new("copy-path", "Copy path").icon(&ic::FILETREE)).item(Item::new("open", "Open in editor").icon(&ic::OUTLINE_SQUARE_ARROW));
    if source {
        menu = menu.item(Item::new("ask", "Ask the agent about the selection\u{2026}").icon(&ic::COMMENT));
    }
    let space = space.to_owned();
    s.show_menu(menu, MORE, tx, Box::new(move |s: &mut dyn FilesHost, picked: Option<&str>, tx: &mut Tx| match picked {
        Some("wrap") => files_toggle_wrap(s, &space, tx),
        Some("goto") => files_goto_open(s, &space, tx),
        Some("copy-path") => files_copy_path(s, &space, &path, false, tx),
        Some("open") => files_open_in_editor(s, &space, tx),
        Some("ask") => files_ask_open(s, &space, tx),
        _ => {}
    }));
}

/// A right press on the code: the menu of the line under it (by the key of the row the code view gave it: `cl<n>`), else the marked line's.
pub fn at_pointer<H: FilesView>(at: [f32; 2], tx: &mut Tx) {
    tx.element_at(at[0], at[1], move |s: &mut H, picked: Option<rune::Picked>, tx: &mut Tx| {
        let under = picked.as_ref().and_then(|p| line_in(p.path()));
        let Some(space) = files_front(s).map(str::to_owned) else { return };
        let line = under.or_else(|| s.files().panes.get(&space).and_then(|p| p.tabs.shown()).and_then(|t| t.doc.mark()));
        code_line(s, &space, line, at, tx);
    });
}

/// The line a row's element path goes through: `cl<n>`.
fn line_in(path: &str) -> Option<u32> {
    path.split('/').rev().find_map(|segment| segment.strip_prefix("cl").and_then(|n| n.parse::<u32>().ok()).filter(|n| *n > 0))
}

pub fn code_line(s: &mut dyn FilesHost, space: &str, line: Option<u32>, at: [f32; 2], tx: &mut Tx) {
    let Some(tab) = s.files().panes.get(space).and_then(|p| p.tabs.shown()) else { return };
    let path = tab.path.clone();
    let selected = tab.doc.selection().is_some();
    let mut menu = Menu::new("Line").min_width(260.0);
    if let Some(line) = line {
        menu = menu.group(format!("{}:{line}", path.rsplit('/').next().unwrap_or(&path)));
    }
    menu = menu.item(Item::new("copy-selection", "Copy").icon(&ic::COPY).enabled(selected)).item(Item::new("ask", "Ask the agent about this").icon(&ic::COMMENT));
    menu = menu.separator().item(Item::new("copy-path", "Copy path").icon(&ic::FILETREE));
    if line.is_some() {
        menu = menu.item(Item::new("copy-line", "Copy path:line").icon(&ic::CODE_LINES));
    }
    let target = place(s, space, &path, line);
    if let Some(p) = &target {
        menu = s.open_in_rows(menu.separator(), p);
    }
    let space = space.to_owned();
    s.context_menu(menu, at, tx, Box::new(move |s: &mut dyn FilesHost, picked: Option<&str>, tx: &mut Tx| {
        let Some(id) = picked else { return };
        if let Some(p) = &target
            && s.open_in_pick(id, p, tx)
        {
            return;
        }
        match id {
            "copy-selection" => {
                if let Some(text) = s.files().panes.get(&space).and_then(|p| p.tabs.shown()).and_then(|t| t.doc.selected_text()) {
                    tx.copy(text);
                }
            }
            "ask" => files_ask_open(s, &space, tx),
            "copy-path" => files_copy_path(s, &space, &path, false, tx),
            "copy-line" => files_copy_path(s, &space, &path, true, tx),
            _ => {}
        }
    }));
}

/// The relative path of an absolute one inside `root`, if it is.
pub fn inside(root: &Path, abs: &Path) -> Option<String> {
    let real_root = root.canonicalize().ok()?;
    let rel = abs.strip_prefix(root).or_else(|_| abs.strip_prefix(&real_root)).ok().map(Path::to_path_buf).or_else(|| abs.canonicalize().ok()?.strip_prefix(&real_root).ok().map(Path::to_path_buf))?;
    let text = rel.to_string_lossy().replace('\\', "/");
    (!text.is_empty()).then_some(text)
}

/// The path of `abs` relative to the space's folder, for a file that is in it (the pane's "Open in rundr"; a terminal's link brings what its worker found).
pub fn files_rel_of(s: &dyn FilesHost, space: &str, abs: &Path) -> Option<String> {
    inside(&files_folder(s, space).ok()?, abs)
}

pub fn files_show_tab(s: &mut dyn FilesHost, space: &str, path: &str, tx: &mut Tx) {
    if let Some(pane) = s.files_mut().panes.get_mut(space)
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

pub fn files_pin_tab(s: &mut dyn FilesHost, space: &str, path: &str, _tx: &mut Tx) {
    if let Some(pane) = s.files_mut().panes.get_mut(space)
        && let Some(i) = pane.tabs.find(path)
    {
        pane.tabs.pin(i);
    }
}

pub fn files_close_tab(s: &mut dyn FilesHost, space: &str, path: &str, _tx: &mut Tx) {
    if let Some(pane) = s.files_mut().panes.get_mut(space)
        && let Some(i) = pane.tabs.find(path)
    {
        pane.tabs.close(i);
        pane.tree.shown = pane.tabs.shown().map(|t| t.path.clone());
    }
}

pub fn files_close_others(s: &mut dyn FilesHost, space: &str, path: &str, _tx: &mut Tx) {
    if let Some(pane) = s.files_mut().panes.get_mut(space)
        && let Some(i) = pane.tabs.find(path)
    {
        pane.tabs.close_others(i);
        pane.tree.shown = pane.tabs.shown().map(|t| t.path.clone());
    }
}

/// "Reopen closed tab": the one closed last is open again (pinned, in the look it had).
pub fn files_reopen(s: &mut dyn FilesHost, space: &str, tx: &mut Tx) {
    let Some(closed) = s.files_mut().panes.get_mut(space).and_then(|p| p.tabs.reopen()) else {
        s.toast("Files", "No closed tab to reopen.", false);
        return;
    };
    if let Err(why) = files_open_path(s, space, &closed.path, None, true, closed.real.is_some(), tx) {
        s.toast("Files", &why, false);
        return;
    }
    if let Some(tab) = s.files_mut().panes.get_mut(space).and_then(|p| p.tabs.shown_mut()).filter(|t| t.path == closed.path && t.kind.has_preview()) {
        tab.mode = closed.mode;
    }
}

/// Copies the file's path (relative to the space's folder), with the line the file is at when `line`.
pub fn files_copy_path(s: &mut dyn FilesHost, space: &str, path: &str, line: bool, tx: &mut Tx) {
    let mut text = path.to_owned();
    if line && let Some(n) = s.files().panes.get(space).and_then(|p| p.tabs.find(path).map(|i| &p.tabs.list[i])).and_then(cursor_line) {
        text = format!("{path}:{n}");
    }
    tx.copy(text.clone());
    s.toast("Path copied", &text, false);
}

/// The head's "Open in editor": the file at the line the reader is on.
pub fn files_open_in_editor(s: &mut dyn FilesHost, space: &str, _tx: &mut Tx) {
    let Some((path, line)) = s.files().panes.get(space).and_then(|p| p.tabs.shown()).map(|t| (t.path.clone(), cursor_line(t))) else { return };
    let Some(target) = place(s, space, &path, line) else { return };
    s.open_in_editor(&target);
}

/// The line the reader is on: the first selected line, else the marked one.
pub fn cursor_line(tab: &Tab) -> Option<u32> {
    if !tab.is_source() {
        return None;
    }
    tab.doc.selection().map(|s| s.ordered().0).or_else(|| tab.doc.mark())
}
