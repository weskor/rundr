//! The diff: `opencode_code_view::diff::DiffViewer` over the code view's copy of the files ([`super::State`]), hosted by the model. The
//! code view draws and virtualises: the rows (24 pt, one number column), the word changes, the syntax colours, the separators with their expand
//! buttons, the sticky file header, wrapping, the split layout, the gutter's `+` and the selection by the line numbers. Everything that means
//! something to the review goes back to the model through a hook: opening unchanged lines (`on_gap`), folding a file (`on_file_press`), the notes
//! and threads under a line ([`Notes`]), the rows in view (`on_rows`: what the dwell reads), and the cursor and the lines seen, which the model
//! tells the code view in [`ChangeView::code_sync`].

use super::rows::Row;
use super::{ChangeView, Open};
use super::codeview::DIFF_KEY;
use super::cards;
use crate::state::Rundr;
use opencode_code_view::diff::DiffViewer;
use opencode_code_view::fold::Reveal;
use opencode_code_view::notes::{Handoff, LineNotes, LineRange};
use opencode_ui::palette::Pal;
use opencode_ui::style::INSTANT;
use rune::{Color, El, Tx, col, el, icon, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::diff::{Expand, FileStatus, Side};
use rune_theme_opencode::{icons as ic, tree_icons};
use rundr_explain::coverage::Tick;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

/// The status letters 11/530, the counts 11/440.
const LETTER: rune::TextStyle = rune::TextStyle::new(11.0, 530.0).lh(11.0).tracking(-0.04);
const COUNT: rune::TextStyle = rune::TextStyle::new(11.0, 440.0).lh(11.0).tracking(0.05);
const FILE_NAME: rune::TextStyle = rune::TextStyle::new(13.0, 530.0).lh(16.0).tracking(-0.04);
const FILE_PATH: rune::TextStyle = rune::TextStyle::new(13.0, 440.0).lh(16.0).tracking(-0.04);

/// The code view's state of the view of `space`; for a space with no view, a state that is empty.
fn doc<'a>(s: &'a Rundr, space: &str) -> &'a opencode_code_view::diff::DiffDocState {
    s.changes.get(space).map_or(&s.code_none, |v| &v.code.doc)
}

fn doc_mut<'a>(s: &'a mut Rundr, space: &str) -> &'a mut opencode_code_view::diff::DiffDocState {
    match s.changes.get_mut(space) {
        Some(v) => &mut v.code.doc,
        None => &mut s.code_none,
    }
}

/// The diff of the view of `space`, as the column of the code: the code view and the find bar floating over it.
pub fn column(s: &Rundr, v: &ChangeView, space: &str, p: &'static Pal) -> El {
    // A whole file open (`ChangeView.buffer`) takes the diff's place.
    if v.buffer.is_some() {
        return super::buffer::column(s, v, space, p);
    }
    let sp = space.to_owned();
    let viewer = DiffViewer::<Rundr>::new(
        DIFF_KEY,
        {
            let sp = sp.clone();
            move |s: &Rundr| doc(s, &sp)
        },
        {
            let sp = sp.clone();
            move |s: &mut Rundr| doc_mut(s, &sp)
        },
    )
    .notes(Rc::new(Notes { space: sp.clone() }))
    .header_for({
        let sp = sp.clone();
        move |s: &Rundr, p: &Pal, f: usize, sticky: bool| file_header(s, &sp, p, f, sticky)
    })
    .on_file_press({
        let sp = sp.clone();
        move |s: &mut Rundr, f: usize, tx: &mut Tx| {
            if s.changes.contains_key(&sp) {
                s.change_fold(f, tx);
            }
        }
    })
    .gap_hint({
        let sp = sp.clone();
        move |s: &Rundr, f: usize, gap: usize| s.changes.get(&sp).and_then(|v| v.fold_section(f, gap))
    })
    .on_gap(|s: &mut Rundr, f: usize, gap: usize, how: Reveal, tx: &mut Tx| s.open_gap(f, gap, how, tx))
    .on_fold(|s: &mut Rundr, f: usize, h: usize, tx: &mut Tx| s.change_open_ws(f, h, tx))
    .note_for({
        let sp = sp.clone();
        move |s: &Rundr, f: usize| {
            let v = s.changes.get(&sp)?;
            v.notices.get(v.diff.files().get(f)?.path()).cloned()
        }
    })
    .on_rows({
        let sp = sp.clone();
        move |s: &mut Rundr, rows: std::ops::Range<usize>| s.rows_visible(&sp, rows)
    });
    // Where the scroll margin is measured (see `ChangeView::show`): the code view's scroll area, as the last frame laid it out.
    let area = format!("{DIFF_KEY}/scroll-scroll-area/scroll");
    if let Some(r) = rune::memo::layout(&area) {
        v.scroll_box.set([r[2], r[3]]);
        if let Some(rows) = rune::memo::layout(&format!("{area}/rows")) {
            let [at, _] = v.scrolled_x.get();
            v.scrolled_x.set([at, (rows[2] - r[2]).max(0.0)]);
        }
    }
    let content = viewer.build(s, p);
    let find = super::find::bar(s, v, space, p);
    // A right-click on the code opens "Open in" for the file and line it is on (a file's header has its own, for its file).
    col().key("chg-diff-col").w_full().grow(1.0).min_w(0.0).min_h(0.0).child(opencode_code_view::find_bar::over(content, find)).on_secondary_press(|_: &mut Rundr, press, tx: &mut Tx| crate::hosts::open_in::at_pointer([press.x, press.y], tx))
}

impl ChangeView {
    /// What git found above the hunk under separator `gap` of file `f`, in words: the function or type it is in. Nothing for a hunk it found nothing for.
    pub fn fold_section(&self, f: usize, gap: usize) -> Option<String> {
        let file = self.diff.files().get(f)?;
        let hunk = file.hunks.get(gap)?;
        let section = self.index.as_ref().and_then(|i| i.files.iter().find(|x| x.path == file.path())).filter(|x| x.hunks.len() == file.hunks.len()).map_or(hunk.section.as_str(), |x| x.hunks[gap].section.as_str());
        let section = section.trim();
        (!section.is_empty()).then(|| section.to_owned())
    }
}

impl Rundr {
    /// A press on a separator's button or words: what opens is the model's (`reveals`, which the code view is then told: see `code_sync`), as it is for a bar.
    pub fn open_gap(&mut self, f: usize, gap: usize, how: Reveal, tx: &mut Tx) {
        match how {
            Reveal::Step(Expand::Up) => self.change_open_bar(f, gap, Open::Up, tx),
            Reveal::Step(Expand::Down) => self.change_open_bar(f, gap, Open::Down, tx),
            Reveal::Step(Expand::All) => self.change_open_bar(f, gap, Open::All, tx),
            // The words open twenty lines at each end of the range.
            Reveal::Around => {
                self.change_open_bar(f, gap, Open::Down, tx);
                self.change_open_bar(f, gap, Open::Up, tx);
            }
        }
    }

    /// The code view's rows in view, as the model's: what the dwell, the tree and the sticky header read. True when what is drawn changes.
    pub fn rows_visible(&mut self, space: &str, rows: std::ops::Range<usize>) -> bool {
        let Some(v) = self.changes.get_mut(space) else { return false };
        // The wheel is known by the first row in view moving (`ChangeView::watch_scroll`).
        v.scroll_y.set(rows.start as f32);
        let mapped = v.rows_in_view(rows);
        self.change_visible(space, mapped)
    }
}

/// A file's header, OpenCode's: the status letter (only for a file added, deleted or renamed), the file's icon, its name in the medium weight and its folder
/// in the muted ink, the counts at the right, and on hover the viewed toggle and the fold chevron. A viewed file's name is muted and its check stays.
pub(crate) fn file_header(s: &Rundr, space: &str, p: &Pal, f: usize, sticky: bool) -> El {
    let Some(v) = s.changes.get(space) else { return row() };
    let Some(file) = v.diff.files().get(f) else { return row() };
    let path = file.path().to_owned();
    let (adds, dels) = (file.additions(), file.deletions());
    let viewed = v.tick(f) == Some(Tick::Viewed);
    let collapsed = v.diff.collapsed(f);
    let here = v.row(v.cursor) == Some(Row::File(f as u32));
    let (dir, name) = path.rsplit_once('/').map_or(("", path.as_str()), |(d, n)| (&path[..d.len() + 1], n));
    let (letter, ink) = match file.status {
        FileStatus::Added => (Some("A"), p.success),
        FileStatus::Deleted => (Some("D"), p.danger),
        FileStatus::Renamed | FileStatus::Copied => (Some("R"), p.muted),
        _ => (None, p.muted),
    };
    let mut title = row().key("title").grow(1.0).shrink().min_w(0.0).gap(6.0).center_y();
    if let Some(letter) = letter {
        title = title.child(el().key("status").size(16.0, 16.0).center().child(text(letter).font(LETTER).color(ink)));
    }
    // The grey badge of the file's type, the tree's: no coloured file logo anywhere in the view.
    title = title.child(icon(tree_icons::file(&path).icon(), 16.0).key("file-icon").color(if viewed { p.faint } else { p.icon_muted }));
    title = title.child(text(name.to_owned()).key("name").font(FILE_NAME).color(if viewed { p.muted } else { p.text }));
    if !dir.is_empty() {
        title = title.child(text(dir.to_owned()).key("dir").font(FILE_PATH).color(p.muted).shrink().min_w(0.0).truncate_fade());
    }
    // Viewed once and pushed to since: not viewed, and it says so (the one place a warning hue is for).
    if v.tick(f) == Some(Tick::Changed) {
        title = title.child(text("Updated").key("updated").font(COUNT).color(p.warning).single_line().help("Updated: pushed to since you viewed it"));
    }
    let counts = row()
        .key("counts")
        .gap(8.0)
        .center_y()
        .children((adds + dels > 0).then(|| text(format!("+{adds}")).dir(rune::Direction::Ltr).key("adds").font(COUNT).color(p.success)))
        .children((adds + dels > 0).then(|| text(format!("\u{2212}{dels}")).dir(rune::Direction::Ltr).key("dels").font(COUNT).color(p.danger)));
    // The viewed toggle: shown on hover, and kept once the file is viewed. A file that does not count has none.
    let counts_here = v.index.as_ref().is_some_and(|_| v.tick_allowed(f));
    let toggle = counts_here.then(|| {
        let b = el()
            .key("viewed")
            .size(20.0, 20.0).radius(rundr_ui::tokens::radius::SMALL)
            .center()
            .fill(if viewed { p.success.alpha(0.18) } else { Color::TRANSPARENT })
            .hover(if viewed { p.success.alpha(0.28) } else { p.hover })
            .hover_motion(INSTANT, INSTANT)
            .role("checkbox")
            .checked(viewed)
            .label(if viewed { "Viewed" } else { "Mark as viewed" })
            .help(if viewed { "Viewed (M)" } else { "Mark as viewed (M)" })
            .child(icon(&ic::CHECK, 14.0).color(if viewed { p.success } else { p.icon_muted }))
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_tick(f, tx));
        let b = rundr_ui::buttons::leaves_keys(b);
        if viewed { b } else { rundr_ui::tokens::motion::reveal(b) }
    });
    let chevron = rundr_ui::tokens::motion::reveal(icon(if collapsed { &ic::CHEVRON_RIGHT } else { &ic::CHEVRON_DOWN }, 16.0).key("fold").color(p.icon_muted));
    let mut bar = row()
        .key("file-header")
        .w_full()
        // 16 at the left, and at the right the chevron's glyph is on the toolbar's viewed toggle's: its 36 pt button ends 12 from the pane's edge.
        .pl(16.0)
        .pr(22.0)
        .h(opencode_code_view::HEADER_H)
        .gap(8.0)
        .center_y()
        .fill(p.bg_base)
        .rule_bottom(p.border_muted)
        .border_layout()
        .hover_group()
        .child(title)
        .child(counts)
        .children(toggle)
        .child(chevron);
    if here {
        bar = bar.child(el().key("cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(p.accent).a11y_hidden());
    }
    let _ = sticky;
    bar.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| crate::hosts::open_in::changes(s, crate::hosts::open_in::Spot::File(f), [press.x, press.y], tx))
}

impl ChangeView {
    /// Whether file `f` can be ticked as viewed: it counts toward coverage.
    pub fn tick_allowed(&self, f: usize) -> bool {
        super::index_file(&self.index, &self.file_map, f).is_some_and(rundr_explain::coverage::is_countable)
    }
}

/// The host of the code view's line notes: which lines carry a note, what hangs under a line, and what a gesture on the line numbers means.
pub struct Notes {
    space: String,
}

impl Notes {
    fn view<'a>(&self, s: &'a Rundr) -> Option<&'a ChangeView> {
        s.changes.get(&self.space)
    }
}

impl LineNotes<Rundr> for Notes {
    fn text_selection(&self, _s: &mut Rundr, _viewer: &str, _dragging: bool, _selected: Option<(&str, LineRange, bool)>, _tx: &mut Tx) {}

    /// Changes whenever anything the cards under this file's lines show changes: the rows (a note was added, edited or deleted, the composer opened), what is
    /// typed in the composer, which card the cursor is on, and the state of the threads.
    fn version(&self, s: &Rundr, path: &str) -> u64 {
        let Some(v) = self.view(s) else { return 0 };
        let mut h = DefaultHasher::new();
        v.rows_rev.hash(&mut h);
        path.hash(&mut h);
        if v.compose.is_some() {
            (&s.change_note_edit.text, s.change_note_edit.focused, s.change_note_edit.anchor, s.change_note_edit.focus).hash(&mut h);
        }
        if let Some(r @ (Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. })) = v.row(v.cursor) {
            r.hash(&mut h);
        }
        for t in 0..v.discuss.list.len() {
            (v.discuss.folded(t), v.discuss.replies_open(t), v.discuss.whole_open(t)).hash(&mut h);
        }
        h.finish()
    }

    fn commented(&self, s: &Rundr, path: &str, side: Side, line: u32) -> bool {
        let Some(v) = self.view(s) else { return false };
        let Some(f) = v.diff.file_index(path) else { return false };
        v.code_line_at(f, side, line).is_some_and(|(h, i)| v.has_note(f, h as usize, i))
    }

    fn annotations(&self, s: &Rundr, p: &Pal, path: &str, side: Side, line: u32) -> Vec<El> {
        let Some(v) = self.view(s) else { return Vec::new() };
        let Some(f) = v.diff.file_index(path) else { return Vec::new() };
        let Some((h, i)) = v.code_line_at(f, side, line) else { return Vec::new() };
        // A line that is on both sides (a split row of unchanged code) has its cards once, under the side the model draws them on.
        if side != v.card_side(f as u32, h, i) {
            return Vec::new();
        }
        let Some(rows) = v.code.under.get(&(f as u32, h, i)) else { return Vec::new() };
        rows.iter().map(|&r| cards::card(s, v, p, r)).collect()
    }

    fn handoff(&self, s: &mut Rundr, path: &str, h: Handoff, tx: &mut Tx) {
        let Some(v) = s.changes.get_mut(&self.space) else { return };
        let Some(f) = v.diff.file_index(path) else { return };
        match h {
            Handoff::Selected(Some(range)) => v.select_lines(f, range),
            Handoff::Selected(None) | Handoff::Unselected(_) => v.selection = None,
            // A drag across several lines ends where the note goes: the composer opens on them, as `c` does. A press on one number only selects the line.
            Handoff::Ended(Some(range)) => {
                v.select_lines(f, range);
                if range.start != range.end {
                    s.run("change.note", serde_json::json!({ "scope": "line" }), tx);
                }
            }
            Handoff::Ended(None) => {}
        }
    }

    /// The gutter's `+`: the line is selected and the composer opens on it.
    fn plus(&self, s: &mut Rundr, path: &str, side: Option<Side>, line: u32, tx: &mut Tx) {
        let Some(v) = s.changes.get_mut(&self.space) else { return };
        let Some(f) = v.diff.file_index(path) else { return };
        v.select_lines(f, LineRange::line(line, side));
        s.run("change.note", serde_json::json!({ "scope": "line" }), tx);
    }

    fn plus_quiet(&self, _s: &Rundr) -> bool {
        false
    }

    fn pointer_moved(&self, _s: &mut Rundr, _tx: &mut Tx) {}
}

impl ChangeView {
    /// A selection the code view made (a press or a drag on the numbers): the model's selection is the same lines, inside one hunk. A press that
    /// reaches into another hunk starts again at its end.
    pub fn select_lines(&mut self, f: usize, range: LineRange) {
        let side = range.side.unwrap_or(Side::New);
        let end_side = range.end_side.unwrap_or(side);
        let (Some(a), Some(b)) = (self.code_line_at(f, side, range.start), self.code_line_at(f, end_side, range.end)) else { return };
        self.selection = Some(if a.0 == b.0 { super::select::Selection { f: f as u32, h: a.0, anchor: a.1, head: b.1 } } else { super::select::Selection::at(f as u32, b.0, b.1) });
        self.rail.focus = false;
        self.forget_movement();
        if let Some(at) = self.line_row(f as u32, self.selection.map_or(0, |s| s.h), self.selection.map_or(0, |s| s.head)) {
            self.cursor = at;
        }
    }
}
