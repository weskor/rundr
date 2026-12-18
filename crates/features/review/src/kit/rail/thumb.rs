//! The thumb: the part of the diff in view, as a box on the track. It follows the scroll through a live value the kit's `on_scroll_offset` writes before paint (`rune::Live`), so a wheel, a drag of the
//! scroll bar or a jump moves it and no view is built. The arithmetic is pure: the thumb's box from a scroll offset or from rows, and where a pointer on the track means the view should be.

use super::WIDTH;
use opencode_code_view::LINE_H;
use rune::{Live, ScrollPos};
use rune_kit::diff::DiffState;
use std::cell::Cell;

/// The shortest the thumb is drawn, so it can be taken hold of on a very long diff.
const MIN_H: f32 = 16.0;
/// Where the thumb is, as the track's own box (x, y, w, h), before any scroll is seen.
const REST: [f32; 4] = [1.0, 0.0, WIDTH - 2.0, 0.0];

/// The scroll as the rail reads it: the track's height, the last scroll seen and the thumb's box.
pub struct Viewport {
    pub(super) track_h: Cell<f32>,
    last: Cell<Option<(f32, f32, f32)>>,
    pub(super) thumb: Live<[f32; 4]>,
}

impl Default for Viewport {
    fn default() -> Viewport {
        Viewport { track_h: Cell::new(0.0), last: Cell::new(None), thumb: Live::new(REST) }
    }
}

impl Viewport {
    /// The kit's scroll report: on every wheel, drag, jump and resize, before paint.
    pub(in crate::kit) fn on_scroll(&self, pos: ScrollPos) {
        let finite = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let max = finite(pos.max[1]);
        let view = finite(if pos.drawn[1] > 0.0 { pos.drawn[1] } else { pos.viewport[1] });
        let offset = if pos.offset[1].is_finite() { pos.offset[1].clamp(0.0, max) } else { 0.0 };
        self.last.set(Some((offset, max, view)));
        self.follow(offset, max, view, false);
    }

    fn follow(&self, offset: f32, max: f32, view: f32, snap: bool) {
        let track = self.track_h.get();
        if track <= 1.0 || view <= 0.0 {
            return;
        }
        self.set(scroll_rect(offset, max, view, track), snap);
    }

    fn set(&self, next: [f32; 4], snap: bool) {
        let now = self.thumb.get();
        if (now[1] - next[1]).abs() >= 0.25 || (now[3] - next[3]).abs() >= 0.25 {
            if snap {
                self.thumb.snap(next);
            } else {
                self.thumb.set(next);
            }
        }
    }

    pub(super) fn clear(&self) {
        self.last.set(None);
        self.thumb.snap(REST);
    }

    /// The track was laid out `h` tall: true when that is a different height, and the thumb is put where the last scroll says.
    pub(super) fn on_track_height(&self, h: f32, st: &DiffState) -> bool {
        if !h.is_finite() || h <= 0.0 || (h - self.track_h.get()).abs() < 0.5 {
            return false;
        }
        self.track_h.set(h);
        self.seed(st, true);
        true
    }

    /// Puts the thumb where the last scroll said, or, before any scroll was seen, where the rows in view are.
    pub(super) fn seed(&self, st: &DiffState, snap: bool) {
        if let Some((offset, max, view)) = self.last.get() {
            return self.follow(offset, max, view, snap);
        }
        let track = self.track_h.get();
        let total = st.row_count();
        if track <= 1.0 || total == 0 {
            return;
        }
        let (start, end) = shown(st, track, total);
        self.set(rows_rect(start, end, total, track), snap);
    }

    /// The thumb's top and height on a track `track` tall, and whether it leaves room to move: what a press is tested against. The same arithmetic as the paint.
    pub(super) fn thumb_on(&self, st: &DiffState, track: f32) -> (f32, f32, bool) {
        if !track.is_finite() || track <= 1.0 {
            return (0.0, 0.0, false);
        }
        if let Some((offset, max, view)) = self.last.get() {
            if max <= 0.5 || view <= 0.0 {
                return (0.0, track, false);
            }
            let r = scroll_rect(offset, max, view, track);
            return (r[1], r[3], track - r[3] > 0.5);
        }
        let total = st.row_count();
        if total <= 1 {
            return (0.0, track, false);
        }
        let (start, end) = shown(st, track, total);
        if start == 0 && end >= total {
            return (0.0, track, false);
        }
        let r = rows_rect(start, end, total, track);
        (r[1], r[3], track - r[3] > 0.5)
    }

    /// How many rows the view shows: what the kit last reported, else as many as the track is tall in lines.
    pub(super) fn span(&self, st: &DiffState) -> usize {
        let total = st.row_count().max(1);
        let rows = st.visible_rows();
        if rows.is_empty() { ((self.track_h.get() / LINE_H).ceil() as usize).clamp(1, total) } else { rows.len().clamp(1, total) }
    }

    pub(super) fn thumb_h(&self) -> f32 {
        self.thumb.get()[3]
    }
}

/// The rows in view `start..end`, or a track's worth from the top when none are reported yet.
fn shown(st: &DiffState, track: f32, total: usize) -> (usize, usize) {
    let rows = st.visible_rows();
    if rows.is_empty() { (0, ((track / LINE_H).ceil() as usize).clamp(1, total)) } else { (rows.start.min(total), rows.end.min(total)) }
}

/// The thumb's box for a view `ratio` of the content tall, `frac` of the way down it, on a track `track` tall.
fn painted(ratio: f32, frac: f32, track: f32) -> [f32; 4] {
    let w = (WIDTH - 2.0).max(2.0);
    if !track.is_finite() || track <= 1.0 {
        return [1.0, 0.0, w, 0.0];
    }
    let h = (ratio * track).max(MIN_H).min(track).round().max(2.0).min(track);
    let travel = (track - h).max(0.0);
    let f = if frac.is_finite() { frac.clamp(0.0, 1.0) } else { 0.0 };
    let top = (f * travel).clamp(0.0, travel).round().clamp(0.0, travel);
    [1.0, top, w, h]
}

pub(super) fn scroll_rect(offset: f32, max: f32, view: f32, track: f32) -> [f32; 4] {
    let content = (max + view).max(1.0);
    let frac = if max > 0.5 && offset.is_finite() { (offset / max).clamp(0.0, 1.0) } else { 0.0 };
    painted(view / content, frac, track)
}

pub(super) fn rows_rect(start: usize, end: usize, total: usize, track: f32) -> [f32; 4] {
    let span = end.saturating_sub(start).min(total);
    let last = total.saturating_sub(span);
    let frac = if last > 0 { (start.min(last) as f32 / last as f32).clamp(0.0, 1.0) } else { 0.0 };
    painted(span as f32 / total.max(1) as f32, frac, track)
}

/// How far down the scroll (0 to 1) a pointer at `y` on a track `track` tall means, with the thumb `thumb_h` tall held `grab` points below its top: the thumb goes where the pointer carries it.
pub(super) fn aim(y: f32, grab: f32, thumb_h: f32, track: f32) -> f32 {
    let travel = (track - thumb_h).max(0.0);
    if travel <= 0.5 || !y.is_finite() {
        return 0.0;
    }
    ((y - grab).clamp(0.0, travel) / travel).clamp(0.0, 1.0)
}

/// The first row in view when the view is `frac` of the way down a diff of `total` rows that shows `span` of them at once: the view's top row at 0, the one that puts the last row at the bottom at 1.
pub(super) fn top_row(total: usize, span: usize, frac: f32) -> usize {
    let last = total.saturating_sub(span.max(1));
    if !frac.is_finite() {
        return 0;
    }
    ((frac.clamp(0.0, 1.0) * last as f32).round() as usize).min(last)
}
