//! Find in the diff the kit draws. The kit paints marks (`DiffView::marks`) and does not search, so the search is this module's: the lines the kit's rows show, once each, folded and scanned
//! as the vendored viewer's find does (`opencode_search::SlabFind`, `DocFind`'s own machine for the query, the lit match and the wrapping steps), on the UI thread as the vendored one does.
//! What is searched is what is drawn: a file that is folded and lines a gap hides are not rows, so they are not matches (the vendored viewer's answer too); a context line drawn on both sides
//! of a split row is one match, lit on both sides.
//!
//! The bar, the keys and the model's cursor are `crate::find`'s; this holds the matches. A step is O(1): the lit match is an index, and a line's matches are a range of the list.

use super::KitDoc;
use crate::codeview::CodeviewExt;
use crate::prelude::*;
use opencode_code_view::{DocFind, DocFindEvent};
use opencode_search::SlabFind;
use rune::Tx;
use rune_kit::diff::{DiffMode, DiffRowKind, DiffState, DiffView, LineRef, Mark, Side};
use std::collections::HashMap;
use std::ops::Range;

/// A shown line: its file, side and number.
type LineId = (u32, Side, u32);
/// A shown line, and for an unchanged line (drawn on both sides of a split row) the number it has on the old side.
type Shown = (LineId, Option<u32>);

/// The shown lines as the kit's rows were when they were folded.
struct Slab {
    keys_rev: u64,
    mode: DiffMode,
    lines: Vec<Shown>,
    folded: SlabFind,
}

#[derive(Default)]
pub struct KitFind {
    state: DocFind,
    slab: Option<Slab>,
    /// Every match, in row order (a split row's old line before its new one), with its line's byte range.
    hits: Vec<(Shown, Range<usize>)>,
    /// The matches of each line, as a range of `hits`.
    by_line: HashMap<LineId, Range<u32>>,
}

/// Each line the kit's rows show, once, in row order. `same(file, old, new)`: whether a row's two numbers are one line (an unchanged one) and not a removed line and an added one.
fn shown_lines(diff: &DiffState, same: &dyn Fn(usize, u32, u32) -> bool) -> Vec<Shown> {
    let mut out = Vec::new();
    for i in 0..diff.row_count() {
        let Some(m) = diff.row_meta(i).filter(|m| m.kind == DiffRowKind::Line) else { continue };
        let f = m.file as u32;
        match (m.old_line, m.new_line) {
            (Some(o), Some(n)) if same(m.file, o, n) => out.push(((f, Side::New, n), Some(o))),
            (old, new) => {
                out.extend(old.map(|o| ((f, Side::Old, o), None)));
                out.extend(new.map(|n| ((f, Side::New, n), None)));
            }
        }
    }
    out
}

impl KitFind {
    /// Finds the query again over the rows as they are.
    fn refind<V: ReviewViews>(&mut self, v: &Change<V>) {
        self.hits.clear();
        self.by_line.clear();
        let query = self.state.query().to_owned();
        if query.is_empty() {
            return;
        }
        let diff = &v.body.diff;
        if self.slab.as_ref().is_none_or(|s| s.keys_rev != diff.keys_rev() || s.mode != diff.mode()) {
            let same = |f: usize, o: u32, n: u32| v.code_line_at(f, Side::Old, o) == v.code_line_at(f, Side::New, n);
            let lines = shown_lines(diff, &same);
            let mut folded = SlabFind::default();
            for &((f, side, n), _) in &lines {
                folded.push(diff.line_text(f as usize, LineRef::new(side, n)).unwrap_or(""));
            }
            self.slab = Some(Slab { keys_rev: diff.keys_rev(), mode: diff.mode(), lines, folded });
        }
        if let Some(slab) = &self.slab {
            slab.folded.find(&query, |m| self.hits.push((slab.lines[m.row], m.bytes)));
        }
        if self.state.active() >= self.hits.len() {
            self.state.step(DocFindEvent::Query(""));
            self.state.step(DocFindEvent::Query(&query));
        }
        for (i, &((line @ (f, _, _), old), _)) in self.hits.iter().enumerate() {
            let i = i as u32;
            let keys = [Some(line), old.map(|o| (f, Side::Old, o))];
            for key in keys.into_iter().flatten() {
                self.by_line.entry(key).and_modify(|r| r.end = i + 1).or_insert(i..i + 1);
            }
        }
    }

    /// The lit match's line, as (file, side, number).
    fn active(&self) -> Option<(usize, Side, u32)> {
        let ((f, side, n), _) = self.hits.get(self.state.active())?.0;
        Some((f as usize, side, n))
    }

    /// The marks of line `at` of file `f`.
    fn marks(&self, f: usize, at: LineRef) -> Vec<(Range<usize>, Mark)> {
        let Some(r) = self.by_line.get(&(f as u32, at.side, at.line)) else { return Vec::new() };
        let active = self.state.active();
        (r.start as usize..r.end as usize).map(|i| (self.hits[i].1.clone(), if i == active { Mark::Active } else { Mark::Match })).collect()
    }
}

/// Runs `f` on the view's find, out of the kit's state for the call (the find reads the model's rows, which the kit's state is a part of). `None` for a view the kit does not draw.
fn work<V: ReviewViews, R>(v: &mut Change<V>, f: impl FnOnce(&Change<V>, &mut KitFind) -> R) -> Option<R> {
    let mut find = std::mem::take(&mut v.views.review_mut().kit.as_deref_mut()?.find);
    let r = f(v, &mut find);
    if let Some(kit) = v.views.review_mut().kit.as_deref_mut() {
        kit.find = find;
    }
    Some(r)
}

/// The bar opens: the last query is searched again.
pub fn open<V: ReviewViews>(v: &mut Change<V>, query: &str) {
    work(v, |v, f| {
        if f.state.step(DocFindEvent::Open) {
            f.slab = None;
            f.refind(v);
        }
        if f.state.step(DocFindEvent::Query(query)) {
            f.refind(v);
        }
    });
}

/// The field's text is the query: true when the matches changed.
pub fn query<V: ReviewViews>(v: &mut Change<V>, text: &str) -> bool {
    work(v, |v, f| f.state.step(DocFindEvent::Query(text)).then(|| f.refind(v)).is_some()).unwrap_or(false)
}

/// The lit match moves on (or back), wrapping. True when it moved.
pub fn step<V: ReviewViews>(v: &mut Change<V>, forward: bool) -> bool {
    work(v, |_, f| f.state.step(DocFindEvent::Step { forward, count: f.hits.len() })).unwrap_or(false)
}

/// The bar closes: nothing is marked, and what was folded is dropped.
pub fn close<V: ReviewViews>(v: &mut Change<V>) {
    work(v, |_, f| *f = KitFind::default());
}

/// The match count and the lit one's index, for the bar.
pub fn counts<V: ReviewViews>(v: &Change<V>) -> (usize, usize) {
    v.views.review().kit.as_deref().map_or((0, 0), |k| (k.find.hits.len(), k.find.state.active()))
}

/// Whether the bar is open and has a match (what `n` and `N` need).
pub fn has_match<V: ReviewViews>(v: &Change<V>) -> bool {
    v.views.review().kit.as_deref().is_some_and(|k| k.find.state != DocFind::Closed && !k.find.hits.is_empty())
}

/// The lit match's line, as (file, side, number).
pub fn active<V: ReviewViews>(v: &Change<V>) -> Option<(usize, Side, u32)> {
    v.views.review().kit.as_deref()?.find.active()
}

/// The kit's list scrolls to the lit match's line, at once.
pub fn reveal<V: ReviewViews>(v: &mut Change<V>, tx: &mut Tx) {
    if let Some((f, side, n)) = active(v) {
        tx.instant();
        v.body.diff.scroll_to_line(f, LineRef::new(side, n), tx);
    }
}

/// At each poll, with the kit's state out of the view: the matches are found again when the rows they were found in are not the kit's now (a file folded or a range opened, the layout, new
/// files). True when they were.
pub(super) fn sync<V: ReviewViews>(v: &Change<V>, kit: &mut KitDoc, files_changed: bool) -> bool {
    let diff = &v.body.diff;
    let stale = kit.find.slab.as_ref().is_some_and(|s| files_changed || s.keys_rev != diff.keys_rev() || s.mode != diff.mode());
    if stale {
        kit.find.slab = None;
        kit.find.refind(v);
    }
    stale
}

/// The marks of the find on the kit's view, while the bar is open: the matches of the lines in view, the lit one as the current.
pub fn marks<H: ReviewHost>(dv: DiffView<H>, v: &CV<H>, space: &str) -> DiffView<H> {
    if !v.views.review().kit.as_deref().is_some_and(|k| k.find.state != DocFind::Closed) {
        return dv;
    }
    let space = space.to_owned();
    dv.marks(move |s: &H, f, at| s.view(&space).and_then(|v| v.views.review().kit.as_deref()).map_or_else(Vec::new, |k| k.find.marks(f, at)))
}

#[cfg(test)]
mod tests;
