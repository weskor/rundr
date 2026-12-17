//! Slice 2 of the move onto the kit's diff view: what the person writes and selects. The cards under a line (a note, a thread, the composer) are the kit's annotation rows; the gutter's plus is rundr's own
//! (the kit's is 16 pt and has no tooltip, no rest state and no room of its own), drawn over a line from `decorate_row`; a drag on the numbers is the kit's, told to the model as the vendored viewer told it.
//! All of it goes onto the builder in ONE function, [`wire`], which `view.rs` calls once before `build`.
//!
//! Which lines carry a note is shown as a wash over the row (`decorate_row`), never through the kit's `marked_line`, which would replace the red or green of a changed line with one neutral fill.

use super::map::{cursor_line, drawn};
use super::Key;
use crate::cards;
use crate::diff::{DiffExt, selection_holds};
use crate::prelude::*;
use opencode_code_view::notes::{LineRange, PlusRest, comment_bg, diff_range, plus_button};
use opencode_code_view::LINE_H;
use opencode_ui::palette::Pal;
use rundr_change::ids::row_key;
use rundr_change::rows::Row;
use rundr_ui::tokens::ty;
use rune::{El, Tx, el, row, text};
use rune_kit::Kit;
use rune_kit::diff::{Annotation, DiffLine, DiffMode, DiffRowKind, DiffRowMeta, DiffSelectEvent, DiffSelectPhase, DiffState, DiffView, FileDiff, LineRange as KitRange, LineRef, Side};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};

/// The id of the kit's annotation a card is: the card's own key (`f0.h1.n2`, `f0.h1.t0`, `f0.h1.compose`), which names it however the list changes around it, so what the kit keeps under it (the
/// composer's keyboard, a hover) stays with the same card.
pub fn card_id(row: Row) -> String {
    row_key(row)
}

/// The cards of a view as the kit's annotations: where each hangs (the line it is drawn under: a removed line by its old number, any other by its new one), and what each id is.
#[derive(Default)]
pub struct Cards {
    /// The annotations, in the order the model has them under each line.
    pub annotations: Vec<Annotation>,
    /// The id of each annotation, back to its file and the row of the model it is.
    pub by_id: HashMap<String, (usize, Row)>,
    /// The lines that have a card under them.
    pub lines: HashSet<Key>,
}

/// The cards `under` the lines (`(file, hunk, line)` to the rows hung there), for the kit's `set_annotations`. `place(file)` is the kit's number of the model's file, or `None` for a file the kit does
/// not draw: its cards hang nowhere. The annotation names the kit's file; [`Cards::by_id`] and [`Cards::lines`] the model's.
pub fn cards_of(files: &[FileDiff], under: &HashMap<(u32, u32, u32), Vec<Row>>, place: &dyn Fn(usize) -> Option<usize>) -> Cards {
    let mut keys: Vec<(u32, u32, u32)> = under.keys().copied().collect();
    keys.sort_unstable();
    let mut out = Cards::default();
    for key @ (f, h, i) in keys {
        let Some(l) = files.get(f as usize).and_then(|file| file.hunks.get(h as usize)).and_then(|hunk| hunk.lines.get(i as usize)) else { continue };
        let Some((side, n)) = drawn(l.kind, l.old, l.new) else { continue };
        let Some(shown) = place(f as usize) else { continue };
        for &r in &under[&key] {
            let id = card_id(r);
            out.annotations.push(Annotation::new(shown, LineRef::new(side, n), id.clone()));
            out.by_id.insert(id, (f as usize, r));
            out.lines.insert((f as usize, side, n));
        }
    }
    out
}

/// The kit with no focus colour: the kit draws a 1 pt outline round its cursor line in it, and rundr's cursor is a 2 pt accent bar (`decorate_row`). One copy per kit, kept.
pub fn without_outline(k: &Kit) -> Arc<Kit> {
    static KITS: Mutex<Vec<(u64, Arc<Kit>)>> = Mutex::new(Vec::new());
    let mut h = DefaultHasher::new();
    format!("{:?}", k.c).hash(&mut h);
    k.dark.hash(&mut h);
    let id = h.finish();
    let mut kits = KITS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, k)) = kits.iter().find(|(a, _)| *a == id) {
        return k.clone();
    }
    let mut quiet = k.clone();
    quiet.c.border_focus = rune::Color::TRANSPARENT;
    let quiet = Arc::new(quiet);
    kits.push((id, quiet.clone()));
    quiet
}

/// The model's side of a selection the kit made: the lines of `range` (a press, a drag, shift-press; its file is the kit's), or none (a press on the one selected line that lets go). False when the range
/// is not one the model can hold (a file it has no number for, a line of a hunk drawn as one row): the model's selection stays, and the kit is told it again.
pub(super) fn take<V: ReviewViews>(v: &mut Change<V>, range: Option<KitRange>) -> bool {
    let Some(r) = range else {
        v.writing.selection = None;
        return true;
    };
    let Some(r) = v.views.review().kit.as_deref().and_then(|kit| super::quiet::model_range(kit, r)) else { return false };
    let folded = |at: LineRef| v.code_line_at(r.file, at.side, at.line).is_some_and(|(h, _)| v.views.review().index_of(&Row::Ws { f: r.file as u32, h }).is_some());
    if folded(r.start) || folded(r.end) {
        return false;
    }
    v.select_lines(r.file, diff_range(r));
    true
}

/// The model's side of the plus: a line inside the selection keeps it, so the note is anchored to the range; any other line is selected, and the note is on it.
pub(super) fn pick<V: ReviewViews>(v: &mut Change<V>, f: usize, side: Side, line: u32) {
    if !selection_holds(v, f, side, line) {
        v.select_lines(f, LineRange::line(line, Some(side)));
    }
}

/// What the kit's drag on the numbers did, told to the model as the vendored viewer told it (`Notes::handoff`): a selection that changes is the model's selection; a press on the one selected line that
/// lets go clears it; a drag over several lines ends where the note goes, the composer opening on them as `c` does.
fn selected<H: ReviewHost>(s: &mut H, space: &str, ev: DiffSelectEvent, tx: &mut Tx) {
    let (range, ended) = match ev.phase {
        DiffSelectPhase::Active(r) => (r, false),
        DiffSelectPhase::Ended(r) => (r, true),
        DiffSelectPhase::SingleLineReclick(_) => (None, false),
    };
    let Some(v) = s.view_mut(space) else { return };
    let taken = take(v, range);
    // The kit already holds this selection: the poll does not hand it back. One the model did not take is handed back at the next poll.
    let held = v.writing.selection;
    if let Some(kit) = v.views.review_mut().kit.as_deref_mut() {
        kit.sel_seen = taken.then_some(held);
    }
    if taken && ended && range.is_some_and(|r| r.start != r.end) {
        s.run("change.note", serde_json::json!({ "scope": "line" }), tx);
    }
}

/// The gutter's plus: the composer opens on the line, or on the range the line is the last of.
fn plus<H: ReviewHost>(s: &mut H, space: &str, f: usize, side: Side, line: u32, tx: &mut Tx) {
    let Some(v) = s.view_mut(space) else { return };
    pick(v, f, side, line);
    s.run("change.note", serde_json::json!({ "scope": "line" }), tx);
}

/// The lines the plus can take a note on: a line of a hunk, by the number it has on the side. An unchanged line opened from a separator is in no hunk, and a note has no hunk to hang on there.
fn takes_note(by_new: &HashMap<(usize, u32), (u32, u32)>, by_old: &HashMap<(usize, u32), (u32, u32)>, f: usize, side: Side, n: u32) -> bool {
    match side {
        Side::New => by_new.contains_key(&(f, n)),
        Side::Old => by_old.contains_key(&(f, n)),
    }
}

/// The halves of a row that can take a note, as (side, number): one in the unified layout (the new number, else the old), up to two in the split one.
fn halves(meta: &DiffRowMeta, split: Option<Option<Side>>, ok: impl Fn(Side, u32) -> bool) -> Vec<(Side, u32)> {
    let pick = |side: Side, n: Option<u32>| n.filter(|&n| ok(side, n)).map(|n| (side, n));
    match split {
        None => pick(Side::New, meta.new_line).or_else(|| pick(Side::Old, meta.old_line)).into_iter().collect(),
        Some(Some(Side::Old)) => pick(Side::Old, meta.old_line).into_iter().collect(),
        Some(Some(Side::New)) => pick(Side::New, meta.new_line).into_iter().collect(),
        Some(None) => [pick(Side::Old, meta.old_line), pick(Side::New, meta.new_line)].into_iter().flatten().collect(),
    }
}

/// What a row's decoration reads, made once per build.
struct Wire {
    space: String,
    /// The width of the gutter of each file, by the model's number for it (the kit's, to the point); 0 for a file the kit does not draw.
    gutters: Vec<f32>,
    by_new: Rc<HashMap<(usize, u32), (u32, u32)>>,
    by_old: Rc<HashMap<(usize, u32), (u32, u32)>>,
    /// The line the model's cursor is on (by the model's file number), and the width the rows have (a split row's new half starts at half of it).
    cursor: Option<DiffLine>,
    width: f32,
}

/// Puts the cards, the plus, the selection and the marks of lines on the builder. A row of the kit names its file by the kit's number; the model's own is what the model's tables are asked with, so each
/// decoration first puts the model's number in the row (`quiet::model_meta`), and keeps the kit's for what is asked of the kit's state.
pub fn wire<H: ReviewHost>(mut dv: DiffView<H>, v: &CV<H>, space: &str, p: &'static Pal) -> DiffView<H> {
    let st = super::drawn(v);
    let sp = space.to_owned();
    let w = Rc::new(Wire {
        space: sp.clone(),
        gutters: (0..super::model(v).files().len()).map(|f| super::quiet::kit_file_of(v, f).map_or(0.0, |k| dv.annotation_gutter_w(st, k))).collect(),
        by_new: v.views.review().by_new.clone(),
        by_old: v.views.review().by_old.clone(),
        cursor: v.row(v.nav.cursor).and_then(|r| cursor_line(r, super::model(v).files())),
        width: v.nav.scroll_box.get()[0],
    });
    // The cards: the kit's annotation rows, at the width of the gutter of their file.
    dv = dv.annotation({
        let w = w.clone();
        move |s: &H, a: &Annotation| {
            let Some(v) = s.view(&w.space) else { return el() };
            let Some(&(f, at)) = v.views.review().kit.as_deref().and_then(|d| d.cards.by_id.get(&a.id)) else { return el() };
            let gutter = w.gutters.get(f).copied().unwrap_or(0.0);
            // The band the vendored viewer laid under a line's cards (a neutral lift of the code's ground), across the number column too.
            row().key(format!("kit-card-{}", a.id)).w_full().pl(gutter + 12.0).pr(12.0).py(6.0).items_stretch().fill(comment_bg(p)).child(cards::card(s, v, p, at))
        }
    });
    dv = dv.on_select_event({
        let sp = sp.clone();
        move |s: &mut H, ev: DiffSelectEvent, tx: &mut Tx| selected(s, &sp, ev, tx)
    });
    // The rest of what a row carries that the kit has no place for: the seen bar, the signature, the wash of a line with a note, the cursor's bar and the plus. A line that stands for a hunk folded to one
    // row gets that row and nothing else: no plus, no selection, no card and no seen bar.
    dv.decorate_row(move |s: &H, kit_meta: DiffRowMeta, row_el: El| {
        let Some(v) = s.view(&w.space) else { return row_el };
        let Some(doc) = v.views.review().kit.as_deref() else { return row_el };
        let meta = super::quiet::model_meta(doc, kit_meta);
        match meta.kind {
            DiffRowKind::Line => match super::quiet::fold_of(doc, &meta) {
                Some(fold) => super::quiet::fold_row::<H>(v, meta.file, fold, w.gutters.get(meta.file).copied().unwrap_or(0.0), row_el, p),
                None => line::<H>(v, p, &w, kit_meta.file, meta, row_el),
            },
            DiffRowKind::Gap(gap) => gap_row::<H>(v, p, &w, meta, gap, row_el),
            _ => row_el,
        }
    })
}

/// A line of a hunk: `meta` is the row with the model's file number in it, `kit_file` the kit's, which the kit's own state is asked with.
fn line<H: ReviewHost>(v: &CV<H>, p: &'static Pal, w: &Wire, kit_file: usize, meta: DiffRowMeta, row_el: El) -> El {
    let Some(doc) = v.views.review().kit.as_deref() else { return row_el };
    let st: &DiffState = super::drawn(v);
    let f = meta.file;
    let split = (st.mode() == DiffMode::Split).then(|| st.single_column(kit_file));
    let sides = halves(&meta, split, |side, n| takes_note(&w.by_new, &w.by_old, f, side, n));
    let both = [(Side::Old, meta.old_line), (Side::New, meta.new_line)];
    let seen_at = |side: Side, n: Option<u32>| n.is_some_and(|n| doc.seen.contains(&(f, side, n)));
    let carded = both.iter().any(|&(side, n)| n.is_some_and(|n| doc.cards.lines.contains(&(f, side, n))));
    // A row with a card under its line is taller than the line: what marks the line is the line's own height.
    let sized = |e: El| if carded { e.h(LINE_H) } else { e.h_full() };
    let mut out = row_el;
    // The wash of a line with a note: its own tint stays under it, lighter, as the vendored viewer's did (patch 0021).
    let noted = both.iter().any(|&(side, n)| n.is_some_and(|n| v.code_line_at(f, side, n).is_some_and(|(h, i)| v.has_note(f, h as usize, i))));
    if noted {
        out = out.child(sized(el().key("noted").absolute(0.0, 0.0).w_full().fill(p.text.alpha(0.05)).inert().a11y_hidden()));
    }
    // The bar of a changed line is 3 pt wide (the kit's `BAR`); a seen line's is the same colour at 40 %, as the vendored viewer drew it. A split row's halves are two lines: each has its own.
    let bar = |e: El| e.w(3.0).fill(p.code_bg.alpha(0.6)).a11y_hidden();
    if split == Some(None) {
        if seen_at(Side::Old, meta.old_line) {
            out = out.child(sized(bar(el().key("seen-old").absolute(0.0, 0.0))));
        }
        if seen_at(Side::New, meta.new_line) {
            out = out.child(sized(el().key("seen-new").pin(None, Some(0.0), Some(0.0), None).w_frac(0.5).inert().a11y_hidden().child(bar(el().absolute(0.0, 0.0).h_full()))));
        }
    } else if both.iter().any(|&(side, n)| seen_at(side, n)) {
        out = out.child(sized(bar(el().key("seen").absolute(0.0, 0.0))));
    }
    // A selected line has a 2 pt accent bar beside the diff's (patch 0021): the kit lights the row, as one fill for changed and unchanged lines alike.
    let sel = st.selection().filter(|r| r.file == kit_file).and_then(|r| {
        let (a, b) = (st.row_of_line(kit_file, r.start.side, r.start.line)?, st.row_of_line(kit_file, r.end.side, r.end.line)?);
        Some((r, a.min(b), a.max(b)))
    });
    if sel.is_some_and(|(_, lo, hi)| (lo..=hi).contains(&meta.index)) {
        out = out.child(sized(el().key("picked").absolute(0.0, 0.0).w(2.0).fill(p.accent).inert().a11y_hidden()));
    }
    // The cursor: a 2 pt accent bar and the hover fill, on the half of a split row it is on.
    if let Some(c) = w.cursor.filter(|c| c.file == f) {
        let on = |side: Side, n: Option<u32>| n == Some(c.at.line) && c.at.side == side;
        let halved = split == Some(None);
        let half = halved.then(|| if on(Side::Old, meta.old_line) { Some(Side::Old) } else if on(Side::New, meta.new_line) { Some(Side::New) } else { None });
        if half.map_or_else(|| on(Side::Old, meta.old_line) || on(Side::New, meta.new_line), |h| h.is_some()) {
            let mark = el().key("cursor").inert().a11y_hidden().fill(p.hover).child(el().key("cursor-bar").absolute(0.0, 0.0).w(2.0).h_full().fill(p.accent));
            let mark = match half.flatten() {
                Some(Side::New) => mark.pin(None, Some(0.0), Some(0.0), None).w_frac(0.5),
                Some(Side::Old) => mark.absolute(0.0, 0.0).w_frac(0.5),
                None => mark.absolute(0.0, 0.0).w_full(),
            };
            out = out.child(sized(mark));
        }
    }
    if sides.is_empty() {
        return out;
    }
    // The plus: 24 pt to hit, 20 drawn, in the gutter's last 11 and the 13 of the code's padding after it, shown under the pointer, on the cursor's line and on the last line of a held range.
    let gutter = w.gutters.get(f).copied().unwrap_or(0.0);
    let range = sel.filter(|&(r, ..)| r.start != r.end).map(|(r, _, hi)| (r, hi == meta.index));
    out = out.hover_group();
    let both_halves = sides.len() > 1;
    for (side, n) in sides {
        let at = if side == Side::New && split == Some(None) { (w.width / 2.0).floor() + 1.0 + gutter - 11.0 } else { gutter - 11.0 };
        let held = range.filter(|&(r, last)| last && (split.is_none() || side == r.end.side));
        let rest = if held.is_some() {
            PlusRest::Filled
        } else if w.cursor.is_some_and(|c| c.file == f && c.at.side == side && c.at.line == n) {
            PlusRest::Quiet
        } else {
            PlusRest::Hidden
        };
        let tip = held.map_or_else(|| "Add a note".to_owned(), |(r, _)| format!("Note on lines {}\u{2013}{}", r.start.line.min(r.end.line), r.start.line.max(r.end.line)));
        let space = w.space.clone();
        // A split row has one for each half: each its own key.
        out = out.child(plus_button(p, at, "Add a note", &tip, rest, move |s: &mut H, tx: &mut Tx| plus(s, &space, f, side, n, tx)).key(match (both_halves, side) {
            (false, _) => "comment-plus",
            (true, Side::Old) => "comment-plus-old",
            (true, Side::New) => "comment-plus-new",
        }));
    }
    out
}

fn gap_row<H: ReviewHost>(v: &CV<H>, p: &'static Pal, w: &Wire, meta: DiffRowMeta, gap: usize, row_el: El) -> El {
    // The signature git found above the hunk below, after the count of unchanged lines (the kit's separator row has no place for it).
    let gutter = w.gutters.get(meta.file).copied().unwrap_or(0.0);
    let row_el = match v.fold_section(meta.file, gap) {
        Some(sig) => {
            let count = super::model(v).hidden(meta.file, gap).map_or(3, |n| n.max(1).ilog10() as usize + 1) + " unchanged lines".len();
            let at = gutter + 12.0 + count as f32 * 6.2 + 12.0;
            row_el.child(row().key("signature").absolute(at, 0.0).h_full().w_full().items_center().inert().a11y_hidden().child(text(sig).font(ty::SMALL).color(p.faint).single_line().truncate_fade()))
        }
        None => row_el,
    };
    if v.row(v.nav.cursor) == Some(Row::Bar { f: meta.file as u32, gap: gap as u32 }) { row_el.child(el().key("cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(p.accent).a11y_hidden()) } else { row_el }
}
