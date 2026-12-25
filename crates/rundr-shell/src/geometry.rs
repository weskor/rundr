//! Pane geometry from the rects the last layout reported: the neighbour in a direction,
//! where a dragged pane would land, and how a divider drag resizes two siblings. Ported from
//! herdr-app's `window.rs` (`neighbor`, `drag_to`) and `window/pane_drag.rs` (`drop_zone`).

use rundr_core::layout::{Edge, Size};

/// `[x, y, w, h]`, window points.
pub type Rect = [f32; 4];

fn overlap(a0: f32, a1: f32, b0: f32, b1: f32) -> f32 {
    (a1.min(b1) - a0.max(b0)).max(0.0)
}

/// The nearest of `candidates` in a direction (`left`, `right`, `up`, `down`) from `from`, by what's
/// on screen: the smallest gap, among those that share some of its edge, the most shared.
pub fn neighbor<'a>(from: Rect, candidates: &'a [(String, Rect)], dir: Edge) -> Option<&'a str> {
    let [cx, cy, cw, ch] = from;
    let (cl, ct, cr, cb) = (cx, cy, cx + cw, cy + ch);
    candidates
        .iter()
        .filter_map(|(id, r)| {
            let [x, y, w, h] = *r;
            let (l, t, rr, b) = (x, y, x + w, y + h);
            let (gap, ov) = match dir {
                Edge::Left => (cl - rr, overlap(ct, cb, t, b)),
                Edge::Right => (l - cr, overlap(ct, cb, t, b)),
                Edge::Top => (ct - b, overlap(cl, cr, l, rr)),
                Edge::Bottom => (t - cb, overlap(cl, cr, l, rr)),
            };
            (gap > -2.0 && ov > 0.0).then_some((gap, -ov, id.as_str()))
        })
        .min_by(|a, b| a.partial_cmp(b).unwrap())
        .map(|(_, _, id)| id)
}

/// The outer quarter of a pane chooses its nearest edge; the middle swaps. `None`: outside it.
pub fn drop_zone(bounds: Rect, at: [f32; 2]) -> Option<Option<Edge>> {
    let [x0, y0, w, h] = bounds;
    if w <= 0.0 || h <= 0.0 || at[0] < x0 || at[0] > x0 + w || at[1] < y0 || at[1] > y0 + h {
        return None;
    }
    let x = (at[0] - x0) / w;
    let y = (at[1] - y0) / h;
    let (distance, edge) = [(x, Edge::Left), (1. - x, Edge::Right), (y, Edge::Top), (1. - y, Edge::Bottom)]
        .into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    Some((distance < 0.25).then_some(edge))
}

/// Half of the target pane a drop on `edge` would take (the whole pane for a swap).
pub fn drop_preview(bounds: Rect, edge: Option<Edge>) -> Rect {
    let [x, y, w, h] = bounds;
    match edge {
        Some(Edge::Left) => [x, y, w / 2., h],
        Some(Edge::Right) => [x + w / 2., y, w / 2., h],
        Some(Edge::Top) => [x, y, w, h / 2.],
        Some(Edge::Bottom) => [x, y + h / 2., w, h / 2.],
        None => bounds,
    }
}

/// The smallest a pane gets from a divider drag.
pub const MIN_PANE: f32 = 24.0;

/// A divider dragged to `pointer` (along the container's axis) between two siblings whose
/// extents were `a` and `b` (start, length), with their sizes `sa`, `sb`: the new sizes.
/// A fixed-size sibling keeps a pixel size; two weighted ones share their weight by the new ratio.
pub fn resize_pair(a: (f32, f32), b: (f32, f32), pointer: f32, sa: Option<Size>, sb: Option<Size>, min_a: Option<f32>, max_a: Option<f32>) -> (Option<Size>, Option<Size>) {
    let (start, end) = (a.0, b.0 + b.1);
    let total = a.1 + b.1;
    let mut new_a = (pointer - start).clamp(MIN_PANE, ((end - start) - MIN_PANE).max(MIN_PANE));
    if let Some(min) = min_a {
        new_a = new_a.max(min);
    }
    if let Some(max) = max_a {
        new_a = new_a.min(max);
    }
    let new_a = new_a.min(total - MIN_PANE);
    match (sa, sb) {
        (Some(Size::Px { .. }), _) => (Some(Size::Px { px: new_a.round() }), sb),
        (_, Some(Size::Px { .. })) => (sa, Some(Size::Px { px: (total - new_a).round() })),
        _ => {
            let weight = |s: Option<Size>| match s {
                Some(Size::Weight { weight }) => weight,
                _ => 1.0,
            };
            let sum = weight(sa) + weight(sb);
            (Some(Size::Weight { weight: sum * new_a / total }), Some(Size::Weight { weight: sum * (total - new_a) / total }))
        }
    }
}

