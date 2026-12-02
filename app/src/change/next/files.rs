//! The file jump (`space f`, `ctrl-p`, the command `change.files`) of the `next` view, in OpenCode's quick open's language (the palette of `search-list`): a LIST
//! popover (12 pt surface on `layer1`, the floating elevation) centred under the window's top, 560 wide and never more than the window less 64 high, a search
//! row of 36 over its hairline and rows of 32: the file's name 13/440, its folder muted after it, and for a file this change touches its `+N −M` at the right.
//! The lit row is `row_active`, lit by the pointer or the keys.
//!
//! What is listed, how it is scored (the source picker's), what the keys do and what choosing does are the classic picker's: it is open exactly while
//! `Rundr.change_picker` is, `change_open_files` opens it and a file chosen opens in the whole-file buffer (`Rundr::change_open_file`). Only the field's text and the
//! lit row are the `next` view's own (`Rundr.next_files`), since the kit's combobox that holds the classic ones is not drawn here.

use super::super::commitpick::score;
use super::super::files::Files;
use super::super::ChangeView;
use crate::state::Rundr;
use opencode_code_view::file::CodeDocState;
use opencode_ui::palette::Pal;
use opencode_ui::popover::{self, LIST, List, Opt};
use opencode_ui::style::UI;
use rune::{Color, El, Key, KeyEvent, TextEdit, TextStyle, Tx, col, row, text};
use rune_kit::ComboboxOption;

/// The palette's width, the rows it lists at most (a repository has thousands: typing narrows them) and the room it keeps from the window's edges.
pub const WIDTH: f32 = 560.0;
const MAX_ROWS: usize = 200;
pub(crate) const EDGE: f32 = 32.0;
/// The search row's height: the field's 28 and the inset on each side.
pub(crate) const SEARCH_ROW: f32 = 36.0;
/// The most height the rows take before they scroll.
pub(crate) const LIST_MAX: f32 = 440.0;

/// `+N` and `−M`: 11/440 in the colours of what they count.
const COUNT: TextStyle = TextStyle::new(11.0, 440.0).lh(16.0).tracking(0.05);

/// What the `next` view keeps for these pieces, on the window: the file jump's field and lit row, and a code document for the whole-file buffer of a space
/// with no view (a handler that outlives the view has something to read).
#[derive(Default)]
pub struct Next {
    pub search: TextEdit,
    pub highlight: Option<String>,
    pub none: CodeDocState,
}

impl Next {
    /// The jump opens: an empty field that has the keys, no lit row.
    pub fn open(&mut self) {
        self.search = TextEdit::new("");
        self.search.focused = true;
        self.highlight = None;
    }
}

/// The key of a row, by the file's path.
pub fn row_key(path: &str) -> String {
    format!("next-files-option-{path}")
}

/// The rows the filter keeps, best match first (the list's own order for an empty filter), at most [`MAX_ROWS`].
pub fn filtered(options: &[ComboboxOption], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return (0..options.len().min(MAX_ROWS)).collect();
    }
    let mut hits: Vec<(usize, i32)> = options.iter().enumerate().filter_map(|(i, o)| score(&query, &o.label).map(|s| (i, s))).collect();
    hits.sort_by_key(|(i, s)| (std::cmp::Reverse(*s), *i));
    hits.into_iter().take(MAX_ROWS).map(|(i, _)| i).collect()
}

/// The words of the empty line, as the classic picker says them.
pub fn empty_words(v: &ChangeView) -> String {
    match &v.files.state {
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
fn entry(p: &Pal, o: &ComboboxOption, lit: bool) -> El {
    let path = o.id.clone();
    let (dir, name) = path.rsplit_once('/').map_or(("", path.as_str()), |(d, n)| (&path[..d.len() + 1], n));
    // The file's badge before its name, in colour (Material Icon Theme's artwork) while "Coloured file icons" is on: OpenCode's lists are coloured and its trees grey.
    let mut opt = Opt::new(row_key(&path), name.to_owned()).role("option").active(lit).lead(crate::icons::badge(&path, 16.0, p.icon_muted).key("file-icon").a11y_hidden());
    if !dir.is_empty() {
        opt = opt.after(text(dir.to_owned()).key("dir").font(UI).color(p.muted).shrink().min_w(0.0).truncate_head());
    }
    if let Some((adds, dels)) = o.detail.split_once(' ') {
        opt = opt.trailing(
            row()
                .key("delta")
                .gap(8.0)
                .center_y()
                .child(text(adds.to_owned()).key("adds").font(COUNT).color(p.success).single_line())
                .child(text(dels.to_owned()).key("dels").font(COUNT).color(p.danger).single_line()),
        );
    }
    let (hover, choose) = (path.clone(), path.clone());
    popover::option_tx::<Rundr>(
        p,
        LIST,
        opt,
        move |s: &mut Rundr, _tx: &mut Tx| s.next_files.highlight = Some(hover.clone()),
        move |s: &mut Rundr, tx: &mut Tx| s.next_files_choose(&choose, tx),
    )
    .label(path)
    .fill(if lit { p.row_active } else { Color::TRANSPARENT })
}

/// Where a palette sits in a window `win` big: its top, a little under a seventh of the window from it as OpenCode's does (never lower than leaves 32 pt under it,
/// and never higher than the window less 64), and the most height it has.
pub(crate) fn place(win: [f32; 2]) -> (f32, f32) {
    let top = (win[1] * 0.14).clamp(EDGE, 120.0).min((win[1] - 2.0 * EDGE - SEARCH_ROW - LIST.row_h).max(EDGE));
    (top, (win[1] - 2.0 * EDGE).min(win[1] - top - EDGE).max(0.0))
}

/// The palette over the window, while the picker is open: the scrim that closes it (a press outside, Escape) and the surface under the window's top.
pub fn palette(s: &Rundr, v: &ChangeView, p: &'static Pal, win: [f32; 2], layer: &mut Vec<El>) {
    let options = &v.files.options;
    let shown = filtered(options, &s.next_files.search.text);
    let at = active(&s.next_files.highlight, options, &shown);
    let ids: Vec<String> = shown.iter().map(|&i| options[i].id.clone()).collect();
    let field = popover::search_field(p, "search", &s.next_files.search, "Go to file\u{2026}")
        .label("Go to file")
        .on_edit(|s: &mut Rundr| &mut s.next_files.search)
        .on_input_change(|s: &mut Rundr, _tx: &mut Tx| s.next_files.highlight = None)
        .on_input_key(move |s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.next_files_key(ev, &ids, at, tx));
    let mut list = List::new("next-files-rows", LIST);
    for (pos, &i) in shown.iter().enumerate() {
        list.row(entry(p, &options[i], at == Some(pos)));
    }
    if shown.is_empty() {
        list.other(row().key("empty").h(LIST.row_h).px(LIST.pad_l).center_y().child(text(empty_words(v)).font(UI).color(p.muted).key("empty-text")), LIST.row_h);
    }
    let (top, max_h) = place(win);
    let content = col()
        .key("next-files")
        .w_full()
        .shrink()
        .min_h(0.0)
        .child(popover::search_row(p, "next-files-search", field, Vec::new()))
        .child(crate::scrolls::bar(p, list.build("next-files-list", (max_h - SEARCH_ROW).clamp(LIST.row_h, LIST_MAX))));
    let surface = popover::surface::<Rundr>(p, LIST, "next-files-surface", "Go to file")
        .role("dialog")
        .w((win[0] - 2.0 * EDGE).clamp(0.0, WIDTH))
        .max_h(max_h)
        .shrink()
        .clip_rounded(LIST.radius())
        .modal(true, Rundr::next_files_close)
        .child(content);
    layer.extend(opencode_ui::widgets::modal("next-files", p, surface, Some(top)));
}

impl Rundr {
    /// Escape, or a press outside the palette: it closes and the keys are the view's again (nothing holds the keyboard).
    pub fn next_files_close(&mut self) {
        self.change_picker.close();
        self.next_files.highlight = None;
    }

    /// A file was chosen (a press, or Enter): the palette closes and the file opens in the whole-file buffer.
    pub fn next_files_choose(&mut self, path: &str, tx: &mut Tx) {
        self.next_files_close();
        tx.blur();
        self.change_open_file(path, None, tx);
    }

    /// A key typed in the field: Escape closes, Enter chooses the lit row, the arrows (and ctrl-n and ctrl-p) move it, wrapping, and PageUp, PageDown, Home and
    /// End (with an empty field) jump, as the source picker's do. `ids` are the rows listed and `at` the one the lit row is on. Whether it was taken.
    fn next_files_key(&mut self, ev: &KeyEvent, ids: &[String], at: Option<usize>, tx: &mut Tx) -> bool {
        if self.next_files.search.is_composing() {
            return false;
        }
        if ev.key == Key::Escape {
            if !tx.key_repeat() {
                self.next_files_close();
                tx.blur();
            }
            return true;
        }
        if ev.mods.alt || ev.mods.logo {
            return false;
        }
        if ev.key == Key::Enter {
            if !tx.key_repeat() && let Some(id) = at.and_then(|i| ids.get(i)).cloned() {
                self.next_files_choose(&id, tx);
            }
            return true;
        }
        let control = ev.mods.ctrl && !ev.mods.shift;
        let page = (LIST_MAX / LIST.row_h) as isize - 1;
        let empty = self.next_files.search.text.is_empty();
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
        self.next_files.highlight = Some(ids[to].clone());
        tx.scroll_into_view(row_key(&ids[to]));
        true
    }
}
