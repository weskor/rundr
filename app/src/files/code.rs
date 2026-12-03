//! What a file looks like in the pane's body: its source in `opencode-code-view`'s file view (syntax highlighting, 24 pt virtual rows, a line selection by the
//! numbers, copy, wrapping, find), or, in Preview, one of [`super::preview`]'s looks, with the find bar and the "go to line" bar floating over its top right
//! the way OpenCode's and the Changes view's find bar float over the diff.
//!
//! - **Find** is the code view's own (`CodeDocState::find_*`): the bar of `opencode_code_view::find_bar`, `/` or the head's magnifier opens it, `n` and `N` and
//!   Enter and Shift Enter step, Escape closes it. The text typed is the document's `find_input`.
//! - **Go to line** is a small field of its own under the find bar's place: a number and Enter, the line scrolls into view and is marked.

use super::tabs::Tab;
use super::FilesPane;
use crate::state::Rundr;
use opencode_code_view::file::{CodeDocState, CodeViewer};
use opencode_code_view::find_bar::{FindBar, find_bar, over};
use opencode_ui::palette::{Elevate as _, Pal};
use opencode_ui::style::{INSTANT, UI};
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, icon, row, text};
use rune_kit::TextInput;
use rune_theme_opencode::icons as ic;

/// The key of the find bar (shared with the Changes view's: one is on screen at a time), and of the go-to-line bar and its field.
pub const FIND: &str = "find-bar";
pub const GOTO: &str = "files-goto-bar";
pub const GOTO_INPUT: &str = "files-goto-input";

fn doc_of<'a>(s: &'a Rundr, space: &str, id: u64) -> &'a CodeDocState {
    s.files.panes.get(space).and_then(|p| p.tabs.list.iter().find(|t| t.id == id)).map_or(&s.files.none, |t| &t.doc)
}

fn doc_mut<'a>(s: &'a mut Rundr, space: &str, id: u64) -> &'a mut CodeDocState {
    let found = s.files.panes.get(space).is_some_and(|p| p.tabs.list.iter().any(|t| t.id == id));
    if !found {
        return &mut s.files.none;
    }
    match s.files.panes.get_mut(space).and_then(|p| p.tabs.list.iter_mut().find(|t| t.id == id)) {
        Some(t) => &mut t.doc,
        None => &mut s.files.none,
    }
}

/// The body of a tab that has lines or a preview: the file, and over it the find bar and the go-to-line bar while they are open.
pub fn content(s: &Rundr, pane: &FilesPane, p: &'static Pal, space: &str, tab: &Tab) -> El {
    let main = if tab.previewing() { super::preview::build(s, pane, p, space, tab) } else { source(s, p, space, tab) };
    let mut top = 8.0;
    let find = (tab.is_source() && tab.doc.find_open()).then(|| {
        let bar = FindBar { key: FIND, top, edit: find_edit, changed: find_changed, step: find_step, close: find_close, target: space.to_owned() };
        top += 40.0;
        find_bar(p, &tab.doc.find_input, tab.doc.match_count(), tab.doc.active_match_index(), false, bar)
    });
    let host = over(main, find);
    match goto_bar(pane, p, space, top) {
        Some(bar) => col().key("files-code-host").w_full().grow(1.0).min_h(0.0).child(host).child(bar),
        None => host,
    }
}

/// The code view of a tab: the file's own, reporting where it is scrolled to.
fn source(s: &Rundr, p: &'static Pal, space: &str, tab: &Tab) -> El {
    let key = tab.key();
    // The scroll area is laid out once it has been built: a scroll to a line can be asked for from then on.
    if rune::memo::layout(&format!("{key}-scroll")).is_some() {
        tab.laid.set(true);
    }
    let (get_space, mut_space, id) = (space.to_owned(), space.to_owned(), tab.id);
    let cell = tab.scroll.clone();
    let viewer = CodeViewer::<Rundr>::new(key, move |s: &Rundr| doc_of(s, &get_space, id), move |s: &mut Rundr| doc_mut(s, &mut_space, id)).on_scroll(move |pos| cell.set([pos.offset[1], pos.max[1]]));
    let content = viewer.build(s, p);
    // A right press on a line opens the menu of the file at that line.
    col().key("files-source").w_full().grow(1.0).min_h(0.0).child(content).on_secondary_press(|_s: &mut Rundr, press, tx: &mut Tx| super::menu::at_pointer([press.x, press.y], tx))
}

fn find_edit<'a>(s: &'a mut Rundr, space: &str) -> &'a mut TextEdit {
    let found = s.files.panes.get(space).and_then(|p| p.tabs.shown()).is_some();
    if !found {
        return &mut s.files.none_edit;
    }
    match s.files.panes.get_mut(space).and_then(|p| p.tabs.shown_mut()) {
        Some(t) => &mut t.doc.find_input,
        None => &mut s.files.none_edit,
    }
}

fn find_changed(s: &mut Rundr, space: &str, tx: &mut Tx) {
    s.files_find_changed(space, tx);
}

fn find_step(s: &mut Rundr, space: &str, forward: bool, tx: &mut Tx) {
    s.files_find_step(space, forward, tx);
}

fn find_close(s: &mut Rundr, space: &str, tx: &mut Tx) {
    s.files_find_close(space, tx);
}

/// "Go to line": a pill at the top right, under the find bar where that is open: a number, Enter, Escape.
fn goto_bar(pane: &FilesPane, p: &Pal, space: &str, top: f32) -> Option<El> {
    if !pane.goto_open {
        return None;
    }
    let (key_sp, enter_sp) = (space.to_owned(), space.to_owned());
    let input = TextInput::new(&pane.goto)
        .plain()
        .placeholder("Line number")
        .label("Go to line")
        .width(Some(120.0))
        .on_edit(|s: &mut Rundr| match s.files_front().map(str::to_owned).and_then(|id| s.files.panes.contains_key(&id).then_some(id)) {
            Some(id) => &mut s.files.panes.get_mut(&id).expect("checked").goto,
            None => &mut s.files.none_edit,
        })
        .on_key(move |s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape => {
                s.files_goto_close(&key_sp, tx);
                true
            }
            Key::Enter => {
                s.files_goto_go(&enter_sp, tx);
                true
            }
            _ => false,
        })
        .build(crate::theme::kit(p.dark))
        .key(GOTO_INPUT)
        .autofocus();
    Some(
        row()
            .key(GOTO)
            .pin(None, Some(top), Some(8.0), None)
            .h(32.0)
            .px(12.0)
            .gap(8.0)
            .center_y().radius(crate::tokens::radius::CONTROL)
            .fill(p.layer1)
            .elevate(p.raised)
            .hover_motion(INSTANT, INSTANT)
            .child(icon(&ic::ARROW_DOWN_TO_LINE, 14.0).color(p.icon_muted))
            .child(input)
            .child(text("Enter goes").font(UI.lh(16.0)).color(p.faint).key("files-goto-hint")),
    )
}

impl Rundr {
    /// The shown tab's document, when it has lines to find in.
    fn files_doc(&mut self, space: &str) -> Option<&mut super::tabs::Tab> {
        self.files.panes.get_mut(space).and_then(|p| p.tabs.shown_mut()).filter(|t| t.is_source())
    }

    /// `/`: the bar opens, its field takes the keys, and what was found last is found again. A file in Preview shows its source first.
    pub fn files_find_open(&mut self, space: &str, tx: &mut Tx) {
        let previewing = self.files.panes.get(space).and_then(|p| p.tabs.shown()).is_some_and(|t| t.previewing() && t.kind.is_text() && !matches!(t.body, super::tabs::Body::Picture(_) if t.kind == super::kind::Kind::Image));
        if previewing {
            self.files_set_mode(space, super::kind::Mode::Source, tx);
        }
        let Some(tab) = self.files_doc(space) else { return };
        let query = tab.doc.find_query().unwrap_or_default();
        let mut edit = TextEdit::new(query);
        edit.anchor = 0;
        edit.focused = true;
        tab.doc.set_find_open(true);
        tab.doc.find_input = edit;
        tab.doc.sync_find_query();
        tab.pinned = true;
        tx.focus("find-input", false);
    }

    /// The field's text changed: the matches are found again and the first of them is shown.
    pub fn files_find_changed(&mut self, space: &str, tx: &mut Tx) {
        let Some(tab) = self.files_doc(space) else { return };
        if tab.doc.sync_find_query() {
            let key = format!("{}-scroll", tab.key());
            if let Some(line) = tab.doc.active_match_line() {
                tab.doc.scroll_to_line(&key, line, false, tx);
            }
        }
    }

    /// Enter, the bar's arrows, `n` and `N`: the next match (the one before) is lit and shown.
    pub fn files_find_step(&mut self, space: &str, forward: bool, tx: &mut Tx) {
        let Some(tab) = self.files_doc(space) else { return };
        tab.doc.sync_find_query();
        let key = format!("{}-scroll", tab.key());
        tab.doc.step_match(&key, forward, tx);
    }

    /// Escape or the bar's close button: the bar goes, the matches stop being lit, and the keys are the pane's again.
    pub fn files_find_close(&mut self, space: &str, tx: &mut Tx) {
        if let Some(tab) = self.files_doc(space) {
            tab.doc.set_find_open(false);
        }
        tx.blur();
    }

    pub fn files_goto_open(&mut self, space: &str, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        if !pane.tabs.shown().is_some_and(|t| t.is_source()) {
            return;
        }
        pane.goto = TextEdit::new("");
        pane.goto.focused = true;
        pane.goto_open = true;
        tx.focus(GOTO_INPUT, false);
    }

    pub fn files_goto_close(&mut self, space: &str, tx: &mut Tx) {
        if let Some(pane) = self.files.panes.get_mut(space) {
            pane.goto_open = false;
        }
        tx.blur();
    }

    /// Enter in the field: the line scrolls into view and is marked; a word that is not a number says so and stays.
    pub fn files_goto_go(&mut self, space: &str, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        let Ok(line) = pane.goto.text.trim().parse::<u32>() else {
            self.toast("Go to line", "Type a line number.", false, None);
            return;
        };
        pane.goto_open = false;
        if let Some(tab) = pane.tabs.shown_mut().filter(|t| t.is_source()) {
            let line = line.clamp(1, (tab.doc.line_count() as u32).max(1));
            let key = format!("{}-scroll", tab.key());
            tab.doc.set_mark(Some(line));
            tab.doc.scroll_to_line(&key, line, true, tx);
            tab.pinned = true;
        }
        tx.blur();
    }

    /// Wrap long lines or scroll them sideways (the code view's own; the setting is what a file opens with).
    pub fn files_toggle_wrap(&mut self, space: &str, _tx: &mut Tx) {
        if let Some(tab) = self.files_doc(space) {
            let wrap = !tab.doc.wrap();
            tab.doc.set_wrap(wrap);
        }
    }
}
