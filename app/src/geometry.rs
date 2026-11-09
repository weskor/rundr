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
pub fn neighbor<'a>(from: Rect, candidates: &'a [(String, Rect)], dir: &str) -> Option<&'a str> {
    let [cx, cy, cw, ch] = from;
    let (cl, ct, cr, cb) = (cx, cy, cx + cw, cy + ch);
    candidates
        .iter()
        .filter_map(|(id, r)| {
            let [x, y, w, h] = *r;
            let (l, t, rr, b) = (x, y, x + w, y + h);
            let (gap, ov) = match dir {
                "left" => (cl - rr, overlap(ct, cb, t, b)),
                "right" => (l - cr, overlap(ct, cb, t, b)),
                "up" => (ct - b, overlap(cl, cr, l, rr)),
                _ => (t - cb, overlap(cl, cr, l, rr)),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_are_relative_to_the_pane_and_outside_cancels() {
        let b = [100., 200., 800., 400.];
        for (x, y, expected) in [
            (500., 400., Some(None)),
            (110., 400., Some(Some(Edge::Left))),
            (890., 400., Some(Some(Edge::Right))),
            (500., 210., Some(Some(Edge::Top))),
            (500., 590., Some(Some(Edge::Bottom))),
            (99., 400., None),
        ] {
            assert_eq!(drop_zone(b, [x, y]), expected, "{x},{y}");
        }
        assert_eq!(drop_zone([0., 0., 0., 10.], [0., 0.]), None);
    }

    #[test]
    fn a_drop_previews_the_half_it_would_take() {
        let b = [100., 200., 800., 400.];
        assert_eq!(drop_preview(b, Some(Edge::Left)), [100., 200., 400., 400.]);
        assert_eq!(drop_preview(b, Some(Edge::Right)), [500., 200., 400., 400.]);
        assert_eq!(drop_preview(b, Some(Edge::Top)), [100., 200., 800., 200.]);
        assert_eq!(drop_preview(b, Some(Edge::Bottom)), [100., 400., 800., 200.]);
        assert_eq!(drop_preview(b, None), b);
    }

    #[test]
    fn neighbours_are_the_closest_sharing_an_edge() {
        // Two on the left stacked, one on the right.
        let a = ("a".to_owned(), [0., 0., 100., 100.]);
        let b = ("b".to_owned(), [0., 100., 100., 100.]);
        let c = ("c".to_owned(), [100., 0., 100., 200.]);
        let all = [a.clone(), b.clone(), c.clone()];
        assert_eq!(neighbor(a.1, &all[1..], "down"), Some("b"));
        assert_eq!(neighbor(a.1, &all[1..], "right"), Some("c"));
        assert_eq!(neighbor(c.1, &[a.clone(), b.clone()], "left"), Some("a"), "the one sharing more... ties go to the first");
        assert_eq!(neighbor(a.1, &all[1..], "up"), None);
        assert_eq!(neighbor(a.1, &all[1..], "left"), None);
        // The one sharing more of the edge wins over the nearer one that shares less.
        let wide = ("wide".to_owned(), [100., 0., 100., 90.]);
        let narrow = ("narrow".to_owned(), [100., 90., 100., 10.]);
        assert_eq!(neighbor(a.1, &[narrow, wide], "right"), Some("wide"));
    }

    #[test]
    fn dragging_a_divider_shares_weights_by_the_new_ratio() {
        let (a, b) = resize_pair((0., 300.), (300., 300.), 150., None, None, None, None);
        let w = |s: Option<Size>| match s {
            Some(Size::Weight { weight }) => weight,
            _ => panic!("{s:?}"),
        };
        assert!((w(a) - 0.5).abs() < 1e-5 && (w(b) - 1.5).abs() < 1e-5, "{a:?} {b:?}");
        // Dragged past the end: the other side keeps the minimum.
        let (a, b) = resize_pair((0., 300.), (300., 300.), 9999., None, None, None, None);
        assert!((w(b) / (w(a) + w(b)) - MIN_PANE / 600.).abs() < 1e-4);
    }

    #[test]
    fn a_fixed_pane_keeps_its_pixels_and_limits_hold() {
        let (a, b) = resize_pair((0., 200.), (200., 400.), 250., Some(Size::Px { px: 200. }), None, None, None);
        assert_eq!((a, b), (Some(Size::Px { px: 250. }), None));
        let (a, b) = resize_pair((0., 200.), (200., 400.), 100., None, Some(Size::Px { px: 400. }), None, None);
        assert_eq!((a, b), (None, Some(Size::Px { px: 500. })));
        let (a, _) = resize_pair((0., 200.), (200., 400.), 100., Some(Size::Px { px: 200. }), None, Some(150.), None);
        assert_eq!(a, Some(Size::Px { px: 150. }));
        let (a, _) = resize_pair((0., 200.), (200., 400.), 500., Some(Size::Px { px: 200. }), None, None, Some(320.));
        assert_eq!(a, Some(Size::Px { px: 320. }));
    }
}
