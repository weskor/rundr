//! The file jump of the Files pane (`space f`, `ctrl-p`, the command `files.jump`): OpenCode's quick open, drawn by the Changes view's own pieces (the LIST
//! popover, its search row, its 32 pt rows: `change::next::files`), over the files the filter's index holds (what git lists of the folder: tracked and
//! untracked, not ignored) and the files of the folders that are open. Choosing a file opens it in the preview tab, as a press of a tree row does.
//!
//! The index is read once, on a worker, the first time the jump or the filter wants it; until it lands the list is the open folders' files.

use super::list;
use super::tree::{Dir, Index};
use crate::change::next::files::{EDGE, LIST_MAX, SEARCH_ROW, WIDTH, filtered, place, row_key};
use crate::state::Rundr;
use opencode_ui::palette::Pal;
use opencode_ui::popover::{self, LIST, List, Opt};
use opencode_ui::style::UI;
use rune::{Color, El, Key, KeyEvent, TextEdit, Tx, col, row, text};
use rune_kit::ComboboxOption;
use std::sync::Arc;

/// The jump while it is open.
pub struct Jump {
    pub edit: TextEdit,
    /// The row the keys are on (its path); none until a key or the pointer lights one, then the first row is lit.
    pub highlight: Option<String>,
    pub options: Vec<ComboboxOption>,
}

/// The files the jump lists: the index's and the open folders'.
pub fn options(pane: &super::FilesPane) -> Vec<ComboboxOption> {
    let mut paths: Vec<&str> = Vec::new();
    if let Index::Ready(all) = &pane.tree.index {
        paths.extend(all.iter().map(String::as_str));
    }
    let loaded: Vec<String> = pane
        .tree
        .dirs
        .iter()
        .filter_map(|(dir, d)| match d {
            Dir::Ready(l) => Some(l.entries.iter().filter(|e| !e.is_dir()).map(|e| list::join(dir, &e.name)).collect::<Vec<_>>()),
            _ => None,
        })
        .flatten()
        .collect();
    paths.extend(loaded.iter().map(String::as_str));
    paths.sort_unstable();
    paths.dedup();
    paths.into_iter().map(|p| ComboboxOption::new(p, p)).collect()
}

fn active(highlight: &Option<String>, options: &[ComboboxOption], shown: &[usize]) -> Option<usize> {
    highlight.as_ref().and_then(|id| shown.iter().position(|&i| &options[i].id == id)).or((!shown.is_empty()).then_some(0))
}

/// One row: the file's badge, its name, and its folder muted after it, with the status letter's ink where the file has changed.
fn entry(p: &Pal, o: &ComboboxOption, lit: bool, space: &str) -> El {
    let path = o.id.clone();
    let (dir, name) = path.rsplit_once('/').map_or(("", path.as_str()), |(d, n)| (&path[..d.len() + 1], n));
    let mut opt = Opt::new(row_key(&path), name.to_owned()).role("option").active(lit).lead(crate::icons::badge(&path, 16.0, p.icon_muted).key("file-icon").a11y_hidden());
    if !dir.is_empty() {
        opt = opt.after(text(dir.to_owned()).key("dir").font(UI).color(p.muted).shrink().min_w(0.0).truncate_head());
    }
    let (hover, choose, sp_hover, sp_choose) = (path.clone(), path.clone(), space.to_owned(), space.to_owned());
    popover::option_tx::<Rundr>(
        p,
        LIST,
        opt,
        move |s: &mut Rundr, _tx: &mut Tx| {
            if let Some(j) = s.files.panes.get_mut(&sp_hover).and_then(|p| p.jump.as_mut()) {
                j.highlight = Some(hover.clone());
            }
        },
        move |s: &mut Rundr, tx: &mut Tx| s.files_jump_choose(&sp_choose, &choose, tx),
    )
    .label(path)
    .fill(if lit { p.row_active } else { Color::TRANSPARENT })
}

/// The palette over the window while the jump is open: the scrim that closes it and the surface under the window's top.
pub fn palette(s: &Rundr, space: &str, p: &'static Pal, win: [f32; 2], layer: &mut Vec<El>) {
    let Some(jump) = s.files.panes.get(space).and_then(|pane| pane.jump.as_ref()) else { return };
    let shown = filtered(&jump.options, &jump.edit.text);
    let at = active(&jump.highlight, &jump.options, &shown);
    let ids: Vec<String> = shown.iter().map(|&i| jump.options[i].id.clone()).collect();
    let (sp_edit, sp_change, sp_key) = (space.to_owned(), space.to_owned(), space.to_owned());
    let field = popover::search_field(p, "search", &jump.edit, "Go to file\u{2026}")
        .label("Go to file")
        .on_edit(move |s: &mut Rundr| match s.files.panes.get_mut(&sp_edit).and_then(|pane| pane.jump.as_mut()) {
            Some(j) => &mut j.edit,
            None => &mut s.files.none_edit,
        })
        .on_input_change(move |s: &mut Rundr, _tx: &mut Tx| {
            if let Some(j) = s.files.panes.get_mut(&sp_change).and_then(|pane| pane.jump.as_mut()) {
                j.highlight = None;
            }
        })
        .on_input_key(move |s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.files_jump_key(&sp_key, ev, &ids, at, tx));
    let mut list = List::new("files-jump-rows", LIST);
    for (pos, &i) in shown.iter().enumerate() {
        list.row(entry(p, &jump.options[i], at == Some(pos), space));
    }
    if shown.is_empty() {
        let words = match s.files.panes.get(space).map(|pane| &pane.tree.index) {
            Some(Index::Loading(_)) => "Reading the files\u{2026}",
            _ => "No file matches",
        };
        list.other(row().key("empty").h(LIST.row_h).px(LIST.pad_l).center_y().child(text(words).font(UI).color(p.muted).key("empty-text")), LIST.row_h);
    }
    let (top, max_h) = place(win);
    let close_space = space.to_owned();
    let content = col()
        .key("files-jump")
        .w_full()
        .shrink()
        .min_h(0.0)
        .child(popover::search_row(p, "files-jump-search", field, Vec::new()))
        .child(crate::scrolls::bar(p, list.build("files-jump-list", (max_h - SEARCH_ROW).clamp(LIST.row_h, LIST_MAX))));
    let surface = popover::surface::<Rundr>(p, LIST, "files-jump-surface", "Go to file")
        .role("dialog")
        .w((win[0] - 2.0 * EDGE).clamp(0.0, WIDTH))
        .max_h(max_h)
        .shrink()
        .clip_rounded(LIST.radius())
        .modal(true, move |s: &mut Rundr| s.files_jump_close(&close_space))
        .child(content);
    layer.extend(opencode_ui::widgets::modal("files-jump", p, surface, Some(top)));
}

impl Rundr {
    /// `space f`: the jump opens with an empty field that has the keys.
    pub fn files_jump_open(&mut self, space: &str, tx: &mut Tx) {
        self.files_ensure_index(space, tx);
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        let mut edit = TextEdit::new("");
        edit.focused = true;
        let options = options(pane);
        pane.jump = Some(Jump { edit, highlight: None, options });
        tx.focus("search", false);
    }

    /// Escape, a press outside the palette: it closes and the keys are the pane's again.
    pub fn files_jump_close(&mut self, space: &str) {
        if let Some(pane) = self.files.panes.get_mut(space) {
            pane.jump = None;
        }
    }

    /// A file was chosen (a press, or Enter): the palette closes and the file opens.
    pub fn files_jump_choose(&mut self, space: &str, path: &str, tx: &mut Tx) {
        self.files_jump_close(space);
        tx.blur();
        if let Err(why) = self.files_open_path(space, path, None, false, false, tx) {
            self.toast("Files", why, false, None);
        }
    }

    /// A key typed in the field: Escape closes, Enter chooses the lit row, the arrows (and ctrl-n and ctrl-p) move it, wrapping, PageUp, PageDown, Home and
    /// End (with an empty field) jump, as the Changes view's file jump's do. `ids` are the rows listed and `at` the one the lit row is on.
    fn files_jump_key(&mut self, space: &str, ev: &KeyEvent, ids: &[String], at: Option<usize>, tx: &mut Tx) -> bool {
        let Some(jump) = self.files.panes.get(space).and_then(|p| p.jump.as_ref()) else { return false };
        if jump.edit.is_composing() {
            return false;
        }
        let empty = jump.edit.text.is_empty();
        if ev.key == Key::Escape {
            if !tx.key_repeat() {
                self.files_jump_close(space);
                tx.blur();
            }
            return true;
        }
        if ev.mods.alt || ev.mods.logo {
            return false;
        }
        if ev.key == Key::Enter {
            if !tx.key_repeat() && let Some(id) = at.and_then(|i| ids.get(i)).cloned() {
                self.files_jump_choose(space, &id, tx);
            }
            return true;
        }
        let control = ev.mods.ctrl && !ev.mods.shift;
        let page = (LIST_MAX / LIST.row_h) as isize - 1;
        let step: isize = match &ev.key {
            Key::PageDown | Key::PageUp | Key::Home | Key::End if ev.mods.cmd || ev.mods.ctrl || ev.mods.shift => return false,
            Key::PageDown => page,
            Key::PageUp => -page,
            Key::End if empty => isize::MAX,
            Key::Home if empty => isize::MIN,
            Key::Down if !ev.mods.cmd && !ev.mods.ctrl => 1,
            Key::Up if !ev.mods.cmd && !ev.mods.ctrl => -1,
            Key::Text(c) if control && c == "n" => 1,
            Key::Text(c) if control && c == "p" => -1,
            Key::Command('n') if control => 1,
            Key::Command('p') if control => -1,
            _ => return false,
        };
        if ids.is_empty() {
            return true;
        }
        let now = at.unwrap_or(0) as isize;
        let to = if step.unsigned_abs() == 1 { (now + step).rem_euclid(ids.len() as isize) } else { now.saturating_add(step).clamp(0, ids.len() as isize - 1) } as usize;
        if let Some(j) = self.files.panes.get_mut(space).and_then(|p| p.jump.as_mut()) {
            j.highlight = Some(ids[to].clone());
        }
        tx.scroll_into_view(row_key(&ids[to]));
        true
    }

    /// The filter's index (and the jump's): read once, off the UI thread, the first time one is wanted.
    pub fn files_ensure_index(&mut self, space: &str, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        if !matches!(pane.tree.index, Index::None) {
            return;
        }
        let n = pane.tree.ask();
        pane.tree.index = Index::Loading(n);
        let (root, hidden) = (pane.root.clone(), pane.tree.show_hidden);
        let space = space.to_owned();
        self.files_job("rundr-files-index", tx, move || {
            let found = list::index(&root, hidden);
            Box::new(move |s: &mut Rundr, _tx: &mut Tx| {
                let Some(pane) = s.files.panes.get_mut(&space) else { return };
                if !matches!(pane.tree.index, Index::Loading(m) if m == n) {
                    return;
                }
                pane.tree.index = Index::Ready(Arc::new(found));
                if pane.tree.filtering() {
                    pane.tree.rebuild();
                }
                let fresh = options(pane);
                if let Some(j) = pane.jump.as_mut() {
                    j.options = fresh;
                }
            })
        });
    }
}
