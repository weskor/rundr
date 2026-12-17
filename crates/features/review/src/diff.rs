//! The diff: `opencode_code_view::diff::DiffViewer` over the code view's copy of the files ([`super::State`]), hosted by the model. The
//! code view draws and virtualises: the rows (24 pt, one number column), the word changes, the syntax colours, the separators with their expand
//! buttons, the sticky file header, wrapping, the split layout, the gutter's `+` and the selection by the line numbers. Everything that means
//! something to the review goes back to the model through a hook: opening unchanged lines (`on_gap`), folding a file (`on_file_press`), the notes
//! and threads under a line ([`Notes`]), the rows in view (`on_rows`: what the dwell reads), and the cursor and the lines seen, which the model
//! tells the code view in [`ChangeView::code_sync`].

use crate::OpenSpot;
use rundr_ui::tokens::ty;
use crate::prelude::*;
use rundr_change::rows::Row;
use rundr_change::Open;
use rundr_change::codeview::DIFF_KEY;
use crate::cards;
use opencode_code_view::diff::DiffViewer;
use opencode_code_view::fold::Reveal;
use opencode_code_view::notes::{Handoff, LineNotes, LineRange};
use opencode_ui::palette::Pal;
use rune::{Color, El, Tx, col, el, icon, row, text};
use rundr_ui::tokens::border::line_bottom;
use rune_kit::diff::{Expand, FileStatus, Side};
use rune_theme_opencode::{icons as ic, tree_icons};
use rundr_explain::coverage::Tick;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

/// The status letters 11/530, the counts 11/440.
const LETTER: rune::TextStyle = ty::COUNT;
const COUNT: rune::TextStyle = ty::SMALL;
const FILE_NAME: rune::TextStyle = ty::UI_MED;
const FILE_PATH: rune::TextStyle = ty::UI;

/// The code view's state of the view of `space`; for a space with no view, a state that is empty.
fn doc<'a, H: ReviewHost>(s: &'a H, space: &str) -> &'a opencode_code_view::diff::DiffDocState {
    s.view(space).map_or(&s.review().code_none, |v| &v.views.review().doc)
}

fn doc_mut<'a, H: ReviewHost>(s: &'a mut H, space: &str) -> &'a mut opencode_code_view::diff::DiffDocState {
    if s.view(space).is_none() {
        return &mut s.review_mut().code_none;
    }
    &mut s.view_mut(space).expect("the view is there: checked above").views.review_mut().doc
}

/// The diff of the view of `space`, as the column of the code: the code view and the find bar floating over it.
pub fn column<H: ReviewHost>(s: &H, v: &CV<H>, space: &str, p: &'static Pal) -> El {
    // A whole file open (`CV<H>.buffer`) takes the diff's place.
    if v.browse.buffer.is_some() {
        return crate::buffer::column(s, v, space, p);
    }
    if v.views.review().kit.is_some() {
        return crate::kitdiff::column(s, space, p);
    }
    let sp = space.to_owned();
    let viewer = DiffViewer::<H>::new(
        DIFF_KEY,
        {
            let sp = sp.clone();
            move |s: &H| doc(s, &sp)
        },
        {
            let sp = sp.clone();
            move |s: &mut H| doc_mut(s, &sp)
        },
    )
    .notes(Rc::new(Notes { space: sp.clone() }))
    .header_for({
        let sp = sp.clone();
        move |s: &H, p: &Pal, f: usize, sticky: bool| file_header(s, &sp, p, f, sticky)
    })
    .on_file_press({
        let sp = sp.clone();
        move |s: &mut H, f: usize, tx: &mut Tx| {
            if s.views_map().contains_key(&sp) {
                s.change_fold(f, tx);
            }
        }
    })
    .gap_hint({
        let sp = sp.clone();
        move |s: &H, f: usize, gap: usize| s.view(&sp).and_then(|v| v.fold_section(f, gap))
    })
    .on_gap(|s: &mut H, f: usize, gap: usize, how: Reveal, tx: &mut Tx| s.open_gap(f, gap, how, tx))
    .on_fold(|s: &mut H, f: usize, h: usize, tx: &mut Tx| s.change_open_ws(f, h, tx))
    .note_for({
        let sp = sp.clone();
        move |s: &H, f: usize| {
            let v = s.view(&sp)?;
            v.subject.notices.get(v.body.diff.files().get(f)?.path()).cloned()
        }
    })
    .on_rows({
        let sp = sp.clone();
        move |s: &mut H, rows: std::ops::Range<usize>| s.rows_visible(&sp, rows)
    });
    // Where the scroll margin is measured (see `Change::show`): the code view's scroll area, as the last frame laid it out. Only its size and the width of its rows are read, so the view runs again when
    // those change and not at every step of a scroll (the rows' box moves up the page with the offset).
    let area = format!("{DIFF_KEY}/scroll-scroll-area/scroll");
    if let Some([width, height]) = rune::memo::layout_size(&area) {
        v.nav.scroll_box.set([width, height]);
        if let Some(rows_width) = rune::memo::layout_with(&format!("{area}/rows"), |r| r[2]) {
            let [at, _] = v.nav.scrolled_x.get();
            v.nav.scrolled_x.set([at, (rows_width - width).max(0.0)]);
        }
    }
    let content = viewer.build(s, p);
    let find = crate::find::bar(s, v, space, p);
    // A right-click on the code opens "Open in" for the file and line it is on (a file's header has its own, for its file).
    col().key("chg-diff-col").w_full().grow(1.0).min_w(0.0).min_h(0.0).child(opencode_code_view::find_bar::over(content, find)).on_secondary_press(|s: &mut H, press, tx: &mut Tx| s.open_in_menu(OpenSpot::Pointer, [press.x, press.y], tx))
}
pub trait DiffActs: ReviewHost {
    /// A press on a separator's button or words: what opens is the model's (`reveals`, which the code view is then told: see `code_sync`), as it is for a bar.
    fn open_gap(&mut self, f: usize, gap: usize, how: Reveal, tx: &mut Tx) {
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
    fn rows_visible(&mut self, space: &str, rows: std::ops::Range<usize>) -> bool {
        let Some(v) = self.view_mut(space) else { return false };
        // The wheel is known by the first row in view moving (`Change::watch_scroll`).
        v.nav.scroll_y.set(rows.start as f32);
        let mapped = v.rows_in_view(rows);
        self.change_visible(space, mapped)
    }

    /// The kit's rows in view (the spike): what `rows_visible` is for the vendored viewer's.
    fn kit_rows_visible(&mut self, space: &str, rows: std::ops::Range<usize>) -> bool {
        let Some(v) = self.view_mut(space) else { return false };
        v.nav.scroll_y.set(rows.start as f32);
        let mapped = crate::kitdiff::rows_in_view(v, rows);
        self.change_visible(space, mapped)
    }
}
impl<H: ReviewHost> DiffActs for H {}

/// A file's header, OpenCode's: the status letter (only for a file added, deleted or renamed), the file's icon, its name in the medium weight and its folder
/// in the muted ink, the counts at the right, and on hover the viewed toggle and the fold chevron. A viewed file's name is muted and its check stays.
pub fn file_header<H: ReviewHost>(s: &H, space: &str, p: &Pal, f: usize, sticky: bool) -> El {
    let Some(v) = s.view(space) else { return row() };
    let Some(file) = v.body.diff.files().get(f) else { return row() };
    let path = file.path().to_owned();
    let (adds, dels) = (file.additions(), file.deletions());
    let viewed = v.tick(f) == Some(Tick::Viewed);
    let collapsed = v.body.diff.collapsed(f);
    let here = v.row(v.nav.cursor) == Some(Row::File(f as u32));
    let (dir, name) = path.rsplit_once('/').map_or(("", path.as_str()), |(d, n)| (&path[..d.len() + 1], n));
    let c = rundr_ui::tokens::colors(p.dark);
    let (letter, ink) = match file.status {
        FileStatus::Added => (Some("A"), c.success_text),
        FileStatus::Deleted => (Some("D"), c.danger_text),
        FileStatus::Renamed | FileStatus::Copied => (Some("R"), p.muted),
        _ => (None, p.muted),
    };
    let mut title = row().key("title").grow(1.0).shrink().min_w(0.0).gap(6.0).center_y();
    // The grey badge of the file's type, the tree's: no coloured file logo anywhere in the view.
    title = title.child(icon(tree_icons::file(&path).icon(), 16.0).key("file-icon").color(if viewed { p.faint } else { p.icon_muted }));
    title = title.child(text(name.to_owned()).key("name").font(FILE_NAME).color(if viewed { p.muted } else { p.text }));
    // The status letter stands after the name, as the tree's does (before the badge it read as a second badge: "R ® fold.rs").
    if let Some(letter) = letter {
        title = title.child(el().key("status").size(16.0, 16.0).center().child(text(letter).font(LETTER).color(ink)));
    }
    if !dir.is_empty() {
        title = title.child(text(dir.to_owned()).key("dir").font(FILE_PATH).color(p.muted).shrink().min_w(0.0).truncate_fade());
    }
    // Viewed once and pushed to since: not viewed, and it says so (the one place a warning hue is for).
    if v.tick(f) == Some(Tick::Changed) {
        title = title.child(text("Updated").key("updated").font(COUNT).color(c.warning_text).single_line().help("Updated: pushed to since you viewed it"));
    }
    let counts = row()
        .key("counts")
        .gap(8.0)
        .center_y()
        // A side that is 0 is left out: zero is not a change.
        .children((adds > 0).then(|| text(format!("+{adds}")).dir(rune::Direction::Ltr).key("adds").font(COUNT).color(c.success_text)))
        .children((dels > 0).then(|| text(format!("\u{2212}{dels}")).dir(rune::Direction::Ltr).key("dels").font(COUNT).color(c.danger_text)));
    // The viewed toggle: shown on hover, and kept once the file is viewed. A file that does not count has none.
    let counts_here = v.subject.index.as_ref().is_some_and(|_| v.tick_allowed(f));
    let toggle = counts_here.then(|| {
        // The box is 20 pt drawn and 24 pt to hit (`hit_box`).
        let drawn = el()
            .size(20.0, 20.0).radius(rundr_ui::tokens::radius::SMALL)
            .center()
            .fill(if viewed { p.layer2 } else { Color::TRANSPARENT })
            // The file being read has its box at rest, outlined (it is the one act of the view); the others show theirs on hover.
            .box_shadow(rundr_ui::tokens::elevation::ring_out(if here && !viewed { p.q.border_strong } else { Color::TRANSPARENT }))
            .child(icon(&ic::CHECK, 14.0).color(if viewed { p.accent } else { p.icon_muted }));
        let b = rundr_ui::widgets::hit_box(drawn, Some(20.0), 20.0, if viewed { p.layer2 } else { p.hover }, p.pressed, rundr_ui::tokens::radius::SMALL)
            .key("viewed")
            .role("checkbox")
            .checked(viewed)
            .label(if viewed { "Viewed" } else { "Mark as viewed" })
            .help(if viewed { "Viewed (M)" } else { "Mark as viewed (M)" })
            .on_press(move |s: &mut H, tx: &mut Tx| s.change_tick(f, tx));
        let b = rundr_ui::buttons::leaves_keys(b);
        if viewed || here { b } else { rundr_ui::tokens::motion::reveal(b) }
    });
    let chevron = rundr_ui::tokens::motion::reveal(icon(if collapsed { &ic::CHEVRON_RIGHT } else { &ic::CHEVRON_DOWN }, 16.0).key("fold").color(p.icon_muted));
    let mut bar = line_bottom(
        row()
            .key("file-header")
            .w_full()
            // 16 at the left, and at the right the chevron's glyph is on the toolbar's viewed toggle's: its 36 pt button ends 12 from the pane's edge.
            .pl(16.0)
            .pr(22.0)
            .h(opencode_code_view::HEADER_H)
            .gap(8.0)
            .center_y()
            .fill(p.bg_base),
        p.border,
    )
    .hover_group()
        .child(title)
        .child(counts)
        .children(toggle)
        .child(chevron);
    if here {
        bar = bar.child(el().key("cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(p.accent).a11y_hidden());
    }
    let _ = sticky;
    bar.on_secondary_press(move |s: &mut H, press, tx: &mut Tx| s.open_in_menu(OpenSpot::File(f), [press.x, press.y], tx))
}
/// The host of the code view's line notes: which lines carry a note, what hangs under a line, and what a gesture on the line numbers means.
pub struct Notes {
    pub space: String,
}

impl Notes {
    fn view<'a, H: ReviewHost>(&self, s: &'a H) -> Option<&'a CV<H>> {
        s.view(&self.space)
    }
}

impl<H: ReviewHost> LineNotes<H> for Notes {
    fn text_selection(&self, _s: &mut H, _viewer: &str, _dragging: bool, _selected: Option<(&str, LineRange, bool)>, _tx: &mut Tx) {}

    /// Changes whenever anything the cards under this file's lines show changes: the rows (a note was added, edited or deleted, the composer opened), what is
    /// typed in the composer, which card the cursor is on, and the state of the threads.
    fn version(&self, s: &H, path: &str) -> u64 {
        let Some(v) = self.view(s) else { return 0 };
        let mut h = DefaultHasher::new();
        v.body.rows_rev.hash(&mut h);
        path.hash(&mut h);
        if v.writing.compose.is_some() {
            (&s.review().note_edit.text, s.review().note_edit.focused, s.review().note_edit.anchor, s.review().note_edit.focus).hash(&mut h);
        }
        if let Some(r @ (Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. })) = v.row(v.nav.cursor) {
            r.hash(&mut h);
        }
        for t in 0..v.discuss.list.len() {
            (v.discuss.folded(t), v.discuss.replies_open(t), v.discuss.whole_open(t)).hash(&mut h);
        }
        h.finish()
    }

    fn commented(&self, s: &H, path: &str, side: Side, line: u32) -> bool {
        let Some(v) = self.view(s) else { return false };
        let Some(f) = v.body.diff.file_index(path) else { return false };
        v.code_line_at(f, side, line).is_some_and(|(h, i)| v.has_note(f, h as usize, i))
    }

    fn annotations(&self, s: &H, p: &Pal, path: &str, side: Side, line: u32) -> Vec<El> {
        let Some(v) = self.view(s) else { return Vec::new() };
        let Some(f) = v.body.diff.file_index(path) else { return Vec::new() };
        let Some((h, i)) = v.code_line_at(f, side, line) else { return Vec::new() };
        // A line that is on both sides (a split row of unchanged code) has its cards once, under the side the model draws them on.
        if side != v.card_side(f as u32, h, i) {
            return Vec::new();
        }
        let Some(rows) = v.views.review().under.get(&(f as u32, h, i)) else { return Vec::new() };
        rows.iter().map(|&r| cards::card(s, v, p, r)).collect()
    }

    fn handoff(&self, s: &mut H, path: &str, h: Handoff, tx: &mut Tx) {
        let Some(v) = s.view_mut(&self.space) else { return };
        let Some(f) = v.body.diff.file_index(path) else { return };
        match h {
            Handoff::Selected(Some(range)) => v.select_lines(f, range),
            Handoff::Selected(None) | Handoff::Unselected(_) => v.writing.selection = None,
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

    /// The gutter's `+`: the composer opens on it. A `+` inside the selection (the last line of a range says "Note on lines a–b") keeps the selection, so the
    /// note is anchored to the range; a `+` on any other line selects that line.
    fn plus(&self, s: &mut H, path: &str, side: Option<Side>, line: u32, tx: &mut Tx) {
        let Some(v) = s.view_mut(&self.space) else { return };
        let Some(f) = v.body.diff.file_index(path) else { return };
        if !selection_holds(v, f, side.unwrap_or(Side::New), line) {
            v.select_lines(f, LineRange::line(line, side));
        }
        s.run("change.note", serde_json::json!({ "scope": "line" }), tx);
    }

    fn plus_quiet(&self, _s: &H) -> bool {
        false
    }

    fn pointer_moved(&self, _s: &mut H, _tx: &mut Tx) {}
}

/// Whether the selection is in file `f` and holds line `n` of `side`.
fn selection_holds<V: ReviewViews>(v: &Change<V>, f: usize, side: Side, n: u32) -> bool {
    let Some(sel) = v.writing.selection.filter(|s| s.f as usize == f) else { return false };
    v.code_line_at(f, side, n).is_some_and(|(h, i)| h == sel.h && (sel.range().0..=sel.range().1).contains(&i))
}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait DiffExt {
    /// A selection the code view made (a press or a drag on the numbers): the model's selection is the same lines, inside one hunk. A press that
    /// reaches into another hunk starts again at its end.
    fn select_lines(&mut self, f: usize, range: LineRange);
}

impl<V: ReviewViews> DiffExt for Change<V> {
    /// A selection the code view made (a press or a drag on the numbers): the model's selection is the same lines, inside one hunk. A press that
    /// reaches into another hunk starts again at its end.
    fn select_lines(&mut self, f: usize, range: LineRange) {
        let side = range.side.unwrap_or(Side::New);
        let end_side = range.end_side.unwrap_or(side);
        let (Some(a), Some(b)) = (self.code_line_at(f, side, range.start), self.code_line_at(f, end_side, range.end)) else { return };
        self.writing.selection = Some(if a.0 == b.0 { rundr_change::select::Selection { f: f as u32, h: a.0, anchor: a.1, head: b.1 } } else { rundr_change::select::Selection::at(f as u32, b.0, b.1) });
        self.lesson.rail.focus = false;
        self.forget_movement();
        if let Some(at) = self.line_row(f as u32, self.writing.selection.map_or(0, |s| s.h), self.writing.selection.map_or(0, |s| s.head)) {
            self.nav.cursor = at;
        }
    }
}
