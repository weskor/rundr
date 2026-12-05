//! The file jump (`space f`, `ctrl-p`, the command `change.files`) of the Changes view, in OpenCode's quick open's language (the palette of `search-list`): a LIST
//! popover (12 pt surface on `layer1`, the floating elevation) centred under the window's top, 560 wide and never more than the window less 64 high, a search
//! row of 36 over its hairline and rows of 32: the file's name 13/440, its folder muted after it, and for a file this change touches its `+N −M` at the right.
//! The lit row is `row_active`, lit by the pointer or the keys.
//!
//! What is listed, how it is scored (the source picker's), what the keys do and what choosing does are the source picker's: it is open exactly while
//! `Rundr.change_picker` is, `change_open_files` opens it and a file chosen opens in the whole-file buffer (`Rundr::change_open_file`). Only the field's text and the
//! lit row are the file jump's own (`Rundr.file_jump`).

use crate::prelude::*;
use rundr_ui::tokens::ty;
use rundr_ui::quick_open::{EDGE, LIST_MAX, SEARCH_ROW, WIDTH, filtered, place, row_key};
use rundr_change::files::Files;
use opencode_code_view::file::CodeDocState;
use opencode_ui::palette::Pal;
use opencode_ui::popover::{self, LIST, List, Opt};
use opencode_ui::style::UI;
use rune::{Color, El, Key, KeyEvent, TextEdit, TextStyle, Tx, col, row, text};
use rune_kit::ComboboxOption;

/// `+N` and `−M`: 11/440 in the colours of what they count.
const COUNT: TextStyle = ty::SMALL;

/// What the Changes view keeps for these pieces, on the window: the file jump's field and lit row, and a code document for the whole-file buffer of a space
/// with no view (a handler that outlives the view has something to read).
#[derive(Default)]
pub struct FileJump {
    pub search: TextEdit,
    pub highlight: Option<String>,
    pub none: CodeDocState,
}

impl FileJump {
    /// The jump opens: an empty field that has the keys, no lit row.
    pub fn open(&mut self) {
        self.search = TextEdit::new("");
        self.search.focused = true;
        self.highlight = None;
    }
}

/// The words of the empty line, as the source picker says them.
pub fn empty_words<V: ReviewViews>(v: &Change<V>) -> String {
    match &v.browse.files.state {
        Files::NotAsked | Files::Loading => "Reading the files\u{2026}".to_owned(),
        Files::Failed(message) => message.clone(),
        Files::Ready => "No file matches".to_owned(),
    }
}

/// The row the keys are on: the lit one when the filter still lists it, else the first.
fn active(highlight: &Option<String>, options: &[ComboboxOption], shown: &[usize]) -> Option<usize> {
    highlight.as_ref().and_then(|id| shown.iter().position(|&i| &options[i].id == id)).or((!shown.is_empty()).then_some(0))
}

/// One row: the name, the folder after it, `+N −M` at the right where this change touches the file.
fn entry<H: ReviewHost>(p: &Pal, o: &ComboboxOption, lit: bool) -> El {
    let path = o.id.clone();
    let (dir, name) = path.rsplit_once('/').map_or(("", path.as_str()), |(d, n)| (&path[..d.len() + 1], n));
    // The file's badge before its name, in colour (Material Icon Theme's artwork) while "Coloured file icons" is on: OpenCode's lists are coloured and its trees grey.
    let mut opt = Opt::new(row_key(&path), name.to_owned()).role("option").active(lit).lead(rundr_ui::icons::badge(&path, 16.0, p.icon_muted).key("file-icon").a11y_hidden());
    if !dir.is_empty() {
        opt = opt.after(text(dir.to_owned()).key("dir").font(UI).color(p.muted).shrink().min_w(0.0).truncate_head());
    }
    if let Some((adds, dels)) = o.detail.split_once(' ') {
        opt = opt.trailing(
            row()
                .key("delta")
                .gap(8.0)
                .center_y()
                .child(text(adds.to_owned()).key("adds").font(COUNT).color(rundr_ui::tokens::colors(p.dark).success_text).single_line())
                .child(text(dels.to_owned()).key("dels").font(COUNT).color(rundr_ui::tokens::colors(p.dark).danger_text).single_line()),
        );
    }
    let (hover, choose) = (path.clone(), path.clone());
    popover::option_tx::<H>(
        p,
        LIST,
        opt,
        move |s: &mut H, _tx: &mut Tx| s.review_mut().file_jump.highlight = Some(hover.clone()),
        move |s: &mut H, tx: &mut Tx| s.file_jump_choose(&choose, tx),
    )
    .label(path)
    .fill(if lit { p.row_active } else { Color::TRANSPARENT })
}

/// The palette over the window, while the picker is open: the scrim that closes it (a press outside, Escape) and the surface under the window's top.
pub fn palette<H: ReviewHost>(s: &H, v: &CV<H>, p: &'static Pal, win: [f32; 2], layer: &mut Vec<El>) {
    let options = &v.browse.files.options;
    let shown = filtered(options, &s.review().file_jump.search.text);
    let at = active(&s.review().file_jump.highlight, options, &shown);
    let ids: Vec<String> = shown.iter().map(|&i| options[i].id.clone()).collect();
    let field = popover::search_field(p, "search", &s.review().file_jump.search, "Go to file\u{2026}")
        .label("Go to file")
        .on_edit(|s: &mut H| &mut s.review_mut().file_jump.search)
        .on_input_change(|s: &mut H, _tx: &mut Tx| s.review_mut().file_jump.highlight = None)
        .on_input_key(move |s: &mut H, ev: &KeyEvent, tx: &mut Tx| s.file_jump_key(ev, &ids, at, tx));
    let mut list = List::new("next-files-rows", LIST);
    for (pos, &i) in shown.iter().enumerate() {
        list.row(entry::<H>(p, &options[i], at == Some(pos)));
    }
    if shown.is_empty() {
        list.other(row().key("empty").h(LIST.row_h).px(LIST.pad_l).center_y().child(text(empty_words(v)).font(UI).color(p.muted).key("empty-text")), LIST.row_h);
    }
    let (top, max_h) = place(win);
    let content = col()
        .key("change-files")
        .w_full()
        .shrink()
        .min_h(0.0)
        .child(popover::search_row(p, "next-files-search", field, Vec::new()))
        .child(rundr_ui::scrolls::bar(p, list.build("next-files-list", (max_h - SEARCH_ROW).clamp(LIST.row_h, LIST_MAX))));
    let surface = popover::surface::<H>(p, LIST, "next-files-surface", "Go to file")
        .role("dialog")
        .w((win[0] - 2.0 * EDGE).clamp(0.0, WIDTH))
        .max_h(max_h)
        .shrink()
        .clip_rounded(LIST.radius())
        .modal(true, H::file_jump_close)
        .child(content);
    layer.extend(opencode_ui::widgets::modal("change-files", p, surface, Some(top)));
}

pub trait FilejumpActs: ReviewHost {
    /// Escape, or a press outside the palette: it closes and the keys are the view's again (nothing holds the keyboard).
    fn file_jump_close(&mut self) {
        self.review_mut().picker.close();
        self.review_mut().file_jump.highlight = None;
    }

    /// A file was chosen (a press, or Enter): the palette closes and the file opens in the whole-file buffer.
    fn file_jump_choose(&mut self, path: &str, tx: &mut Tx) {
        self.file_jump_close();
        tx.blur();
        self.change_open_file(path, None, tx);
    }

    /// A key typed in the field: Escape closes, Enter chooses the lit row, the arrows (and ctrl-n and ctrl-p) move it, wrapping, and PageUp, PageDown, Home and
    /// End (with an empty field) jump, as the source picker's do. `ids` are the rows listed and `at` the one the lit row is on. Whether it was taken.
    fn file_jump_key(&mut self, ev: &KeyEvent, ids: &[String], at: Option<usize>, tx: &mut Tx) -> bool {
        if self.review_mut().file_jump.search.is_composing() {
            return false;
        }
        if ev.key == Key::Escape {
            if !tx.key_repeat() {
                self.file_jump_close();
                tx.blur();
            }
            return true;
        }
        if ev.mods.alt || ev.mods.logo {
            return false;
        }
        if ev.key == Key::Enter {
            if !tx.key_repeat() && let Some(id) = at.and_then(|i| ids.get(i)).cloned() {
                self.file_jump_choose(&id, tx);
            }
            return true;
        }
        let control = ev.mods.ctrl && !ev.mods.shift;
        let page = (LIST_MAX / LIST.row_h) as isize - 1;
        let empty = self.review_mut().file_jump.search.text.is_empty();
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
        // The arrows loop; the jumps stop at the ends.
        let to = if step.unsigned_abs() == 1 { (now + step).rem_euclid(ids.len() as isize) } else { now.saturating_add(step).clamp(0, ids.len() as isize - 1) } as usize;
        self.review_mut().file_jump.highlight = Some(ids[to].clone());
        tx.scroll_into_view(row_key(&ids[to]));
        true
    }
}
impl<H: ReviewHost> FilejumpActs for H {}
