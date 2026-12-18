//! The diff: the column of the code (the kit's `DiffView`, drawn by [`crate::kit`], or the whole-file buffer), what measures its scroll area, the rows it reports in view, a file's header and
//! the model's selection of lines the kit's gestures make.

use crate::OpenSpot;
use rundr_ui::tokens::ty;
use crate::prelude::*;
use rundr_change::rows::Row;
use rundr_change::codeview::DIFF_KEY;
use opencode_code_view::notes::LineRange;
use opencode_ui::palette::Pal;
use rune::{Color, El, Tx, el, icon, row, text};
use rundr_ui::tokens::border::line_bottom;
use rune_kit::diff::{FileStatus, Side};
use rune_theme_opencode::{icons as ic, tree_icons};
use rundr_explain::coverage::Tick;

/// The status letters 11/530, the counts 11/440.
const LETTER: rune::TextStyle = ty::COUNT;
const COUNT: rune::TextStyle = ty::SMALL;
const FILE_NAME: rune::TextStyle = ty::UI_MED;
const FILE_PATH: rune::TextStyle = ty::UI;

/// The diff of the view of `space`, as the column of the code: the kit's diff view and the find bar floating over it.
pub fn column<H: ReviewHost>(s: &H, v: &CV<H>, space: &str, p: &'static Pal) -> El {
    // A whole file open (`CV<H>.buffer`) takes the diff's place.
    if v.browse.buffer.is_some() {
        return crate::buffer::column(s, v, space, p);
    }
    measure::<H>(v);
    crate::kit::column(s, v, space, p)
}

/// Where the scroll margin is measured (see `Change::show`): the code view's scroll area, as the last frame laid it out (the kit's view has the same keys). Only its size and the width of its rows are read, so the view runs again when
/// those change and not at every step of a scroll (the rows' box moves up the page with the offset).
fn measure<H: ReviewHost>(v: &CV<H>) {
    let area = format!("{DIFF_KEY}/scroll-scroll-area/scroll");
    if let Some([width, height]) = rune::memo::layout_size(&area) {
        v.nav.scroll_box.set([width, height]);
        if let Some(rows_width) = rune::memo::layout_with(&format!("{area}/rows"), |r| r[2]) {
            let [at, _] = v.nav.scrolled_x.get();
            v.nav.scrolled_x.set([at, (rows_width - width).max(0.0)]);
        }
    }
}

pub trait DiffActs: ReviewHost {
    /// The code view's rows in view, as the model's: what the dwell, the tree and the sticky header read. True when what is drawn changes.
    fn rows_visible(&mut self, space: &str, rows: std::ops::Range<usize>) -> bool {
        let Some(v) = self.view_mut(space) else { return false };
        // The wheel is known by the first row in view moving (`Change::watch_scroll`).
        v.nav.scroll_y.set(rows.start as f32);
        let mapped = v.rows_in_view(rows.clone());
        let flipped = crate::kit::reported(v, &mapped, &rows);
        self.change_visible(space, mapped) || flipped
    }

}
impl<H: ReviewHost> DiffActs for H {}

/// A file's header, OpenCode's: the status letter (only for a file added, deleted or renamed), the file's icon, its name in the medium weight and its folder
/// in the muted ink, the counts at the right, and on hover the viewed toggle and the fold chevron. A viewed file's name is muted and its check stays.
pub fn file_header<H: ReviewHost>(s: &H, space: &str, p: &Pal, f: usize) -> El {
    file_header_beside(s, space, p, f, 0.0)
}

/// [`file_header`] for a header with something `beside` it, at its right end, of the pane's own width (the hunk rail's strip): the header ends that much earlier and keeps its controls where they were, on the
/// toolbar's viewed toggle above.
pub fn file_header_beside<H: ReviewHost>(s: &H, space: &str, p: &Pal, f: usize, beside: f32) -> El {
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
            .pr(22.0 - beside)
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
    bar.on_secondary_press(move |s: &mut H, press, tx: &mut Tx| s.open_in_menu(OpenSpot::File(f), [press.x, press.y], tx))
}

/// Whether the selection is in file `f` and holds line `n` of `side`.
pub(crate) fn selection_holds<V: ReviewViews>(v: &Change<V>, f: usize, side: Side, n: u32) -> bool {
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
