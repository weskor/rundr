//! The rows that are not lines: whitespace-only changes hidden, a hunk folded to one row, the files the model does not list, and a file's note. The kit has four kinds of row (file header, file note,
//! gap, line), so what the model keeps out of its rows is kept out of the kit's the only way there is: the kit is given other files.
//!
//! While "hide whitespace changes" is on (and something is quiet) or a file is hidden, the kit draws [`Rewritten`], a `DiffState` of the model's files rewritten the way the model's rows are:
//! - the removed half of a pair of lines that differ in whitespace only is dropped, its added half is an unchanged line with the removed one's old number; an added or removed blank line is one too;
//! - a hunk that is whitespace only, and not open, is one unchanged line, the first of its lines that has a number on the new side (`map::placeholder`), which `fold_row` draws as the row that says so
//!   and opens the hunk on a press (`Change::open_quiet`, as the old viewer's);
//! - a hidden file is not in the list at all (the toolbar's chip says how many): the kit's file numbers are the model's less those, [`Rewritten::to_model`] says which.
//!
//! The line numbers are the model's own, so a line crosses by side and number as before; hunk and range numbers are the model's too (a hunk keeps its counts, so the ranges of unchanged lines are what
//! they were). Only the file number crosses through the map ([`model_file`], [`kit_file`]).
//!
//! What is the model's stays the model's: `body.diff` keeps the real files, which of them are folded and which ranges are open (`Reveals`); the shadow follows it ([`sync`]: folds and texts, and
//! [`mirror`]: ranges), and what the person opens by the kit's own separator is read back from the shadow into the model (`gaps::read_back`). With the option off and no file hidden there is no shadow:
//! the kit draws `body.diff` itself, as it did before.

use super::KitDoc;
use super::gaps::steps;
use super::map::placeholder;
use crate::cursor::CursorActs;
use crate::prelude::*;
use opencode_ui::palette::Pal;
use rundr_change::rows::Row;
use rundr_explain::whitespace::Ws;
use rundr_ui::tokens::ty;
use rune::{Cursor, El, Tx, el, row, text};
use rune_kit::diff::Side;
use rune_kit::diff::{DiffLine, DiffRowMeta, DiffState, DiffView, FileDiff, FileStatus, Line, LineKind};
use std::collections::{HashMap, HashSet};

/// What a shadow is made from: when any of it changes, the shadow is made again.
#[derive(PartialEq, Eq)]
pub(super) struct Recipe {
    hide_ws: bool,
    folded: Vec<(u32, u32)>,
    hidden: Vec<u32>,
}

/// The hunks drawn as one row: by the model's file and the new number of the line that stands for the hunk, the hunk and how many lines of whitespace changes it holds.
type Folds = HashMap<(usize, u32), (u32, usize)>;

/// The kit's own copy of the files while the model hides something from them.
pub struct Rewritten {
    pub(super) state: DiffState,
    /// The model's file of each of the kit's.
    pub(super) to_model: Vec<usize>,
    to_kit: Vec<Option<usize>>,
    pub(super) folds: Folds,
    /// The model's `rows_rev` the ranges were last made equal at.
    mirrored: u64,
}

/// The files of `files` as the kit is to draw them: see the module's words. `class` is what each line is (`Change::quiet_class`).
fn rewrite(files: &[FileDiff], class: &dyn Fn(usize, usize, usize) -> Ws, folded: &HashSet<(u32, u32)>, hidden: &HashSet<u32>) -> (Vec<FileDiff>, Vec<usize>, Folds) {
    let (mut out, mut to_model, mut folds) = (Vec::new(), Vec::new(), HashMap::new());
    for (f, file) in files.iter().enumerate() {
        if hidden.contains(&(f as u32)) {
            continue;
        }
        let mut file = file.clone();
        for (h, hunk) in file.hunks.iter_mut().enumerate() {
            if folded.contains(&(f as u32, h as u32)) && placeholder(hunk).is_some() {
                let quiet = (0..hunk.lines.len()).filter(|&i| class(f, h, i) != Ws::No).count();
                let at = hunk.lines.iter().position(|l| l.new.is_some()).unwrap_or(0);
                let mut stand = hunk.lines[at].clone();
                let old = stand.old;
                plain(&mut stand, old);
                // Nothing of it is drawn (the row is drawn over it): an empty line cannot wrap the row taller.
                stand.text.clear();
                folds.insert((f, stand.new.unwrap_or(0)), (h as u32, quiet));
                hunk.lines = vec![stand];
                continue;
            }
            let was = std::mem::take(&mut hunk.lines);
            let mut at: Vec<Option<usize>> = Vec::with_capacity(was.len());
            let mut kept: Vec<Line> = Vec::with_capacity(was.len());
            for (i, line) in was.iter().enumerate() {
                match class(f, h, i) {
                    Ws::No => {
                        at.push(Some(kept.len()));
                        kept.push(line.clone());
                    }
                    Ws::Pair(_) if line.kind == LineKind::Removed => at.push(None),
                    Ws::Pair(partner) => {
                        at.push(Some(kept.len()));
                        let mut l = line.clone();
                        plain(&mut l, was.get(partner as usize).and_then(|p| p.old));
                        kept.push(l);
                    }
                    Ws::Blank => {
                        at.push(Some(kept.len()));
                        let mut l = line.clone();
                        plain(&mut l, line.old);
                        kept.push(l);
                    }
                }
            }
            // The pairs of what is left point at where their partners went.
            for l in &mut kept {
                l.pair = l.pair.and_then(|p| at.get(p).copied().flatten());
            }
            hunk.lines = kept;
        }
        to_model.push(f);
        out.push(file);
    }
    (out, to_model, folds)
}

/// A line drawn as an unchanged one: no tint, no marked words, the old number it is given.
fn plain(line: &mut Line, old: Option<u32>) {
    line.kind = LineKind::Context;
    line.old = old;
    line.changes.clear();
    line.pair = None;
}

/// Whether the shadow has something to do for `v`, and what it is made from.
fn recipe<V: ReviewViews>(v: &Change<V>) -> Option<Recipe> {
    let hidden = v.hidden_files();
    let folded: Vec<(u32, u32)> = v.body.rows.iter().filter_map(|r| if let Row::Ws { f, h } = *r { Some((f, h)) } else { None }).collect();
    let quiet = v.body.hide_ws && v.body.ws.iter().any(|hunks| hunks.iter().any(|lines| lines.iter().any(|w| *w != Ws::No)));
    if hidden.is_empty() && folded.is_empty() && !quiet {
        return None;
    }
    let mut hidden: Vec<u32> = hidden.into_iter().collect();
    hidden.sort_unstable();
    Some(Recipe { hide_ws: v.body.hide_ws, folded, hidden })
}

/// Makes the shadow if the model hides something, drops it if not, and brings its folds and texts to the model's. True when the kit's state is another or something of it changed; then everything
/// that was told to the kit's state (the highlight provider, the cards, which ranges were read) is to be told again.
pub(super) fn sync<V: ReviewViews>(v: &mut Change<V>, kit: &mut KitDoc, files_changed: bool) -> bool {
    let mut changed = false;
    // What it is made from is in the model's rows (and its files): it is looked at when those were made again.
    if files_changed || kit.recipe_rev != v.body.rows_rev {
        kit.recipe_rev = v.body.rows_rev;
        let want = recipe(v);
        if files_changed || kit.recipe != want {
            changed = kit.quiet.is_some() || want.is_some();
            match &want {
                Some(r) => {
                    let (hidden, folded): (HashSet<u32>, HashSet<(u32, u32)>) = (r.hidden.iter().copied().collect(), r.folded.iter().copied().collect());
                    let class = |f: usize, h: usize, i: usize| v.quiet_class(f, h, i);
                    let (files, to_model, folds) = rewrite(super::model(v).files(), &class, &folded, &hidden);
                    let mut to_kit = vec![None; super::model(v).files().len()];
                    for (k, &f) in to_model.iter().enumerate() {
                        to_kit[f] = Some(k);
                    }
                    kit.quiet = Some(Box::new(Rewritten { state: DiffState::new(files), to_model, to_kit, folds, mirrored: u64::MAX }));
                }
                None => kit.quiet = None,
            }
            kit.recipe = want;
        }
    }
    let Some(q) = kit.quiet.as_deref_mut() else { return changed };
    for (k, &f) in q.to_model.iter().enumerate() {
        let folded = super::model(v).collapsed(f);
        if q.state.collapsed(k) != folded {
            q.state.set_collapsed(k, folded);
            changed = true;
        }
        if q.state.attached_text(k).is_none()
            && let Some(text) = super::model(v).attached_text(f)
        {
            q.state.attach_file_text(k, text.clone());
            changed = true;
        }
    }
    changed
}

/// Makes the shadow's ranges of unchanged lines what the model's are, after the model moved them (a command, a jump, texts that arrived). `Reveals` is what both are made to say: when any range
/// differs, the shadow's are all closed and opened again as `Reveals` has them.
pub(super) fn mirror<V: ReviewViews>(v: &mut Change<V>, kit: &mut KitDoc, force: bool) -> bool {
    let Some(q) = kit.quiet.as_deref_mut() else { return false };
    if q.mirrored == v.body.rows_rev && !force {
        return false;
    }
    q.mirrored = v.body.rows_rev;
    let body = super::model(v);
    let differ = q.to_model.iter().enumerate().any(|(k, &f)| (0..=body.files()[f].hunks.len()).any(|gap| body.hidden(f, gap) != q.state.hidden(k, gap)));
    if !differ {
        return false;
    }
    q.state.set_gaps_expanded(false);
    for (k, &f) in q.to_model.iter().enumerate() {
        for gap in 0..=body.files()[f].hunks.len() {
            let all = body.hidden(f, gap) == Some(0);
            for (_, gap, how) in steps(f, gap, (0, 0), v.body.reveals.get(f, gap), all) {
                q.state.expand(k, gap, how);
            }
        }
    }
    true
}

/// The kit's file that is the model's `f`; `None` for a file that is not drawn.
pub(super) fn kit_file(kit: &KitDoc, f: usize) -> Option<usize> {
    match kit.quiet.as_deref() {
        Some(q) => q.to_kit.get(f).copied().flatten(),
        None => Some(f),
    }
}

/// The kit's file that is the model's `f` of view `v`.
pub(super) fn kit_file_of<V: ReviewViews>(v: &Change<V>, f: usize) -> Option<usize> {
    v.views.review().kit.as_deref().map_or(Some(f), |kit| kit_file(kit, f))
}

/// The model's file that is the kit's `k` of view `v`.
pub(super) fn model_file_of<V: ReviewViews>(v: &Change<V>, k: usize) -> usize {
    v.views.review().kit.as_deref().map_or(k, |kit| model_file(kit, k))
}

/// The model's file that is the kit's `k` of the view of `space`.
pub(super) fn model_of<H: ReviewHost>(s: &H, space: &str, k: usize) -> usize {
    s.view(space).and_then(|v| v.views.review().kit.as_deref()).map_or(k, |kit| model_file(kit, k))
}

/// The model's file that is the kit's `k`.
pub(super) fn model_file(kit: &KitDoc, k: usize) -> usize {
    kit.quiet.as_deref().and_then(|q| q.to_model.get(k).copied()).unwrap_or(k)
}

/// The kit's row `meta` with the model's file number in it.
pub(super) fn model_meta(kit: &KitDoc, meta: DiffRowMeta) -> DiffRowMeta {
    DiffRowMeta { file: model_file(kit, meta.file), ..meta }
}

/// The kit's line `line` of the model's file as the kit's own state numbers it.
pub(super) fn kit_line(kit: &KitDoc, line: DiffLine) -> Option<DiffLine> {
    Some(DiffLine { file: kit_file(kit, line.file)?, ..line })
}

/// The hunk and the number of whitespace changes of the hunk that the kit's line row `meta` (with the model's file number in it) stands for, when it is folded to one row.
pub(super) fn fold_of(kit: &KitDoc, meta: &DiffRowMeta) -> Option<(u32, usize)> {
    kit.quiet.as_deref()?.folds.get(&(meta.file, meta.new_line?)).copied()
}

/// The model's file that is the kit's `k`, given the shadow of the files if the kit draws one: for a caller that holds the kit's parts apart.
pub(super) fn model_idx(shadow: Option<&Rewritten>, k: usize) -> usize {
    shadow.and_then(|q| q.to_model.get(k).copied()).unwrap_or(k)
}

/// Whether the line `n` on `side` of the model's file `f` is the one that stands for a hunk folded to one row, which is no line of the model's: a placeholder never matches a find, takes no note and is
/// no selection. It is known by its number on the new side (`folds`); a removed line of the file with the same old number is another line.
pub(super) fn is_placeholder(shadow: Option<&Rewritten>, f: usize, side: Side, n: u32) -> bool {
    side == Side::New && shadow.is_some_and(|q| q.folds.contains_key(&(f, n)))
}

/// The kit's range of lines with the model's file number in it, as the model's own (`take`): `None` for a file the model has none for.
pub(super) fn model_range(kit: &KitDoc, r: rune_kit::diff::LineRange) -> Option<rune_kit::diff::LineRange> {
    let f = model_file(kit, r.file);
    (kit.quiet.is_none() || kit.quiet.as_deref().is_some_and(|q| r.file < q.to_model.len())).then_some(rune_kit::diff::LineRange { file: f, ..r })
}

/// The model's range of lines with the kit's file number in it, for the kit's selection: `None` for a file the kit does not draw.
pub(super) fn kit_range(kit: &KitDoc, r: rune_kit::diff::LineRange) -> Option<rune_kit::diff::LineRange> {
    Some(rune_kit::diff::LineRange { file: kit_file(kit, r.file)?, ..r })
}

/// The row that stands for a hunk folded to one (`h` of file `f`, holding `n` changes): drawn over the kit's line row, pressed it opens the hunk.
pub(super) fn fold_row<H: ReviewHost>(v: &CV<H>, f: usize, (h, n): (u32, usize), gutter: f32, row_el: El, p: &Pal) -> El {
    let words = format!("whitespace only \u{b7} {n} {}", if n == 1 { "line" } else { "lines" });
    let mut over = row()
        .key("ws-fold")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(p.diff.separator)
        .items_center()
        .pl(gutter + 8.0)
        .role("button")
        .label(format!("{words}: show the changes"))
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut H, tx: &mut Tx| s.change_open_ws(f, h as usize, tx))
        .child(text(words).font(ty::SMALL).color(p.muted).single_line());
    if v.row(v.nav.cursor) == Some(Row::Ws { f: f as u32, h }) {
        over = over.child(el().key("cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(p.accent).a11y_hidden());
    }
    row_el.child(over)
}

/// The kit's note row of a file with nothing to draw (binary, too large, renamed or re-moded only): what the model says of it, else the kit's own words for it.
pub(super) fn note<H: ReviewHost>(dv: DiffView<H>, s: &H, space: &str, p: &'static Pal) -> DiffView<H> {
    let Some(v) = s.view(space) else { return dv };
    let st = super::drawn(v);
    let gutters: HashMap<usize, f32> = st.files().iter().enumerate().filter(|(_, file)| file.hunks.is_empty()).map(|(k, _)| (k, dv.annotation_gutter_w(st, k))).collect();
    if gutters.is_empty() {
        return dv;
    }
    let sp = space.to_owned();
    dv.file_note(move |s: &H, k: usize| {
        let (words, gutter) = match s.view(&sp) {
            Some(v) => {
                let kit = v.views.review().kit.as_deref();
                let f = kit.map_or(k, |kit| model_file(kit, k));
                let file = super::model(v).files().get(f);
                let said = file.and_then(|file| v.subject.notices.get(file.path()).cloned());
                (said.unwrap_or_else(|| file.map_or("No changes", note_words).to_owned()), gutters.get(&k).copied().unwrap_or(0.0))
            }
            None => (String::new(), 0.0),
        };
        row().w_full().h(40.0).fill(p.code_bg).role("note").label(words.clone()).items_center().pl(gutter + 8.0).child(text(words).font(ty::MONO).color(p.muted).single_line())
    })
}

/// What the kit says of a file that has no lines to draw.
fn note_words(file: &FileDiff) -> &'static str {
    if file.binary {
        "Binary file not shown"
    } else if matches!(file.status, FileStatus::Renamed | FileStatus::Copied) {
        "File moved without changes"
    } else if matches!(file.status, FileStatus::Added | FileStatus::Deleted) {
        "Empty file"
    } else if matches!((&file.old_mode, &file.new_mode), (Some(a), Some(b)) if a != b) {
        "File mode changed"
    } else {
        "No changes"
    }
}

#[cfg(test)]
#[path = "quiet_tests.rs"]
mod tests;
