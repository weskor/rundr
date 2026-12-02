//! The layout: every node placed inside the drawing with its padding, no two boxes overlapping, the same answer every time,
//! whatever the graph (two nodes, a chain, a cycle with a parallel edge and a self loop, the fixture and what a model really wrote);
//! and what makes it readable: every label a whole chip on its own edge, clear of the boxes, the other chips, the arrowheads and
//! the lines of other edges, no line through a box it does not join, no two lines on one another, the scale in its limits and the
//! stage's pan keeping the step's focus in view.

use super::*;
use crate::change::fixture;
use rundr_explain::model::NodeKind;

fn node(id: &str, label: &str, kind: NodeKind) -> WNode {
    WNode { id: id.into(), label: label.into(), kind, detail: None }
}

fn edge(a: &str, b: &str, label: Option<&str>) -> WEdge {
    WEdge { from: a.into(), to: b.into(), label: label.map(str::to_owned) }
}

const KINDS: [NodeKind; 9] = [NodeKind::File, NodeKind::Module, NodeKind::Function, NodeKind::Type, NodeKind::Data, NodeKind::Actor, NodeKind::External, NodeKind::Test, NodeKind::Config];

fn chain(n: usize) -> (Vec<WNode>, Vec<WEdge>) {
    let nodes: Vec<WNode> = (0..n).map(|i| node(&format!("n{i}"), &format!("step number {i}"), KINDS[i % 9])).collect();
    let edges = (1..n).map(|i| edge(&format!("n{}", i - 1), &format!("n{i}"), None)).collect();
    (nodes, edges)
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

fn shrink(r: Rect, by: f32) -> Rect {
    [r[0] + by, r[1] + by, r[2] - 2.0 * by, r[3] - 2.0 * by]
}

/// What every drawing must hold, in `size`: the scale in its limits, boxes inside the drawing with the padding, none on another, labels
/// inside and clear of every box, and each edge's line from the edge of its source box to the edge of its target's.
fn holds(p: &Placed, size: [f32; 2], what: &str) {
    assert!((MIN_SCALE..=UPSCALE_MAX).contains(&p.scale), "{what}: scale {}", p.scale);
    assert_eq!(p.size, size, "{what}: placed in the box it was given");
    assert!(p.extent[0] >= size[0] && p.extent[1] >= size[1], "{what}: the drawing {:?} is at least the box {size:?}", p.extent);
    let extent = p.extent;
    for n in &p.nodes {
        let [x, y, w, h] = n.rect;
        assert!(w > 0.0 && h > 0.0, "{what}: {} has a size", n.id);
        assert!(x >= PAD && y >= PAD && x + w <= extent[0] - PAD && y + h <= extent[1] - PAD, "{what}: {} at {:?} is outside {extent:?} with {PAD} of padding", n.id, n.rect);
    }
    for (i, a) in p.nodes.iter().enumerate() {
        for b in &p.nodes[i + 1..] {
            assert!(!overlaps(a.rect, b.rect), "{what}: {} {:?} overlaps {} {:?}", a.id, a.rect, b.id, b.rect);
        }
    }
    let on_edge = |r: Rect, q: [f32; 2]| {
        let (inside_x, inside_y) = (q[0] >= r[0] - 1.0 && q[0] <= r[0] + r[2] + 1.0, q[1] >= r[1] - 1.0 && q[1] <= r[1] + r[3] + 1.0);
        let near_x = (q[0] - r[0]).abs() <= 1.0 || (q[0] - r[0] - r[2]).abs() <= 1.0;
        let near_y = (q[1] - r[1]).abs() <= 1.0 || (q[1] - r[1] - r[3]).abs() <= 1.0;
        inside_x && inside_y && (near_x || near_y)
    };
    for e in &p.edges {
        assert!(e.points.len() >= 2, "{what}: edge {} has a line", e.index);
        let (a, b) = (&p.nodes[e.from], &p.nodes[e.to]);
        assert!(on_edge(a.rect, e.points[0]), "{what}: edge {} starts at {:?}, off {}'s box {:?}", e.index, e.points[0], a.id, a.rect);
        assert!(on_edge(b.rect, *e.points.last().unwrap()), "{what}: edge {} ends at {:?}, off {}'s box {:?}", e.index, e.points.last(), b.id, b.rect);
        assert!(e.head[0] == *e.points.last().unwrap(), "{what}: the arrowhead's tip is where the line ends");
        for q in &e.points {
            assert!(q[0] >= 0.0 && q[1] >= 0.0 && q[0] <= extent[0] && q[1] <= extent[1], "{what}: edge {} leaves the drawing at {q:?}", e.index);
        }
        if let Some(l) = &e.label {
            assert!(l.rect[0] >= PAD - 1.0 && l.rect[1] >= PAD - 1.0 && l.rect[0] + l.rect[2] <= extent[0] - PAD + 1.0 && l.rect[1] + l.rect[3] <= extent[1] - PAD + 1.0, "{what}: the label {:?} is inside", l.rect);
        }
    }
}

/// The distance from box `r` to the nearest run of `line`.
fn distance(r: Rect, line: &[[f32; 2]]) -> f32 {
    line.windows(2)
        .map(|w| {
            let s = [w[0][0].min(w[1][0]), w[0][1].min(w[1][1]), (w[0][0] - w[1][0]).abs(), (w[0][1] - w[1][1]).abs()];
            let dx = (s[0] - (r[0] + r[2])).max(r[0] - (s[0] + s[2])).max(0.0);
            let dy = (s[1] - (r[1] + r[3])).max(r[1] - (s[1] + s[3])).max(0.0);
            dx.hypot(dy)
        })
        .fold(f32::MAX, f32::min)
}

fn runs(p: &Placed) -> Vec<(usize, Rect)> {
    p.edges.iter().enumerate().flat_map(|(i, e)| e.points.windows(2).map(move |w| (i, [w[0][0].min(w[1][0]), w[0][1].min(w[1][1]), (w[0][0] - w[1][0]).abs(), (w[0][1] - w[1][1]).abs()]))).collect()
}

/// What makes a drawing readable: each label a whole chip, on its own edge and clear of everything; no line through a box it does not
/// join; no two lines running on one another. `edges` are the walkthrough's.
fn reads(p: &Placed, edges: &[WEdge], what: &str) {
    let lines = runs(p);
    let chips: Vec<(usize, &PlacedLabel)> = p.edges.iter().enumerate().filter_map(|(i, e)| e.label.as_ref().map(|l| (i, l))).collect();
    for &(i, l) in &chips {
        let e = &p.edges[i];
        let said: Vec<&str> = edges[e.index].label.as_deref().unwrap().split_whitespace().collect();
        assert_eq!(l.lines.iter().flat_map(|line| line.split_whitespace()).collect::<Vec<_>>(), said, "{what}: the chip of edge {} says all of its label and nothing else", e.index);
        assert_eq!(l.text, said.join(" "), "{what}: edge {}", e.index);
        assert!(l.lines.iter().all(|line| !line.trim().is_empty()) && l.lines.len() <= 3, "{what}: edge {}: {:?}", e.index, l.lines);
        for n in &p.nodes {
            assert!(!overlaps(l.rect, n.rect), "{what}: the chip {:?} of edge {} sits on {} {:?}", l.text, e.index, n.id, n.rect);
        }
        for &(j, other) in &chips {
            assert!(j == i || !overlaps(l.rect, other.rect), "{what}: the chip {:?} of edge {} sits on the chip {:?} of edge {}", l.text, e.index, other.text, p.edges[j].index);
        }
        for other in &p.edges {
            let [x, y, w, h] = l.rect;
            let head = {
                let xs = other.head.iter().map(|q| q[0]);
                let ys = other.head.iter().map(|q| q[1]);
                let (x0, y0) = (xs.clone().fold(f32::MAX, f32::min), ys.clone().fold(f32::MAX, f32::min));
                [x0, y0, xs.fold(f32::MIN, f32::max) - x0, ys.fold(f32::MIN, f32::max) - y0]
            };
            assert!(!overlaps([x - 1.0, y - 1.0, w + 2.0, h + 2.0], head), "{what}: the chip {:?} of edge {} covers the arrowhead of edge {}", l.text, e.index, other.index);
        }
        assert!(distance(l.rect, &e.points) <= 3.0, "{what}: the chip {:?} {:?} is {} from its own edge {:?}", l.text, l.rect, distance(l.rect, &e.points), e.points);
        let struck: Vec<usize> = lines.iter().filter(|(j, r)| *j != i && overlaps(l.rect, *r)).map(|(j, _)| p.edges[*j].index).collect();
        assert!(struck.is_empty(), "{what}: the chip {:?} of edge {} {:?} has the lines of edges {struck:?} under it", l.text, e.index, l.rect);
    }
    for (i, e) in p.edges.iter().enumerate() {
        for w in e.points.windows(2) {
            let s = [w[0][0].min(w[1][0]), w[0][1].min(w[1][1]), (w[0][0] - w[1][0]).abs(), (w[0][1] - w[1][1]).abs()];
            for (k, n) in p.nodes.iter().enumerate() {
                if k != e.from && k != e.to {
                    assert!(!overlaps(s, shrink(n.rect, 1.0)), "{what}: edge {} ({}->{}) goes through {} {:?} along {w:?}", e.index, p.nodes[e.from].id, p.nodes[e.to].id, n.id, n.rect);
                }
            }
        }
        // Two lines never run on one another: a pair of runs on one row or column, overlapping by more than a point.
        for f in p.edges.iter().skip(i + 1) {
            for a in e.points.windows(2) {
                for b in f.points.windows(2) {
                    let (ah, bh) = ((a[0][1] - a[1][1]).abs() < 0.01, (b[0][1] - b[1][1]).abs() < 0.01);
                    let (av, bv) = ((a[0][0] - a[1][0]).abs() < 0.01, (b[0][0] - b[1][0]).abs() < 0.01);
                    let along = |lo: f32, hi: f32, lo2: f32, hi2: f32| lo.max(lo2) + 1.0 < hi.min(hi2);
                    if ah && bh && (a[0][1] - b[0][1]).abs() < SEPARATE - 1.0 {
                        assert!(!along(a[0][0].min(a[1][0]), a[0][0].max(a[1][0]), b[0][0].min(b[1][0]), b[0][0].max(b[1][0])), "{what}: edges {} and {} run on one another at y {} ({a:?} {b:?})", e.index, f.index, a[0][1]);
                    }
                    if av && bv && (a[0][0] - b[0][0]).abs() < SEPARATE - 1.0 {
                        assert!(!along(a[0][1].min(a[1][1]), a[0][1].max(a[1][1]), b[0][1].min(b[1][1]), b[0][1].max(b[1][1])), "{what}: edges {} and {} run on one another at x {} ({a:?} {b:?})", e.index, f.index, a[0][0]);
                    }
                }
            }
        }
    }
}

#[test]
fn two_nodes_and_an_edge_sit_inside_the_box_left_to_right_with_the_line_between_them_and_a_small_graph_is_drawn_larger() {
    let nodes = vec![node("a", "Parser", NodeKind::Module), node("b", "Header", NodeKind::Type)];
    let edges = vec![edge("a", "b", Some("builds"))];
    let size = [900.0, 400.0];
    let p = layout(&nodes, &edges, size);
    holds(&p, size, "two nodes");
    reads(&p, &edges, "two nodes");
    assert_eq!((p.dir, p.scale), (Dir::LeftRight, UPSCALE_MAX), "two nodes in a big box are drawn at the most they are scaled up to");
    assert_eq!(p.extent, size, "and fit");
    let (a, b) = (p.node("a").unwrap(), p.node("b").unwrap());
    assert!(a.rect[0] + a.rect[2] < b.rect[0], "the target is right of the source");
    let e = p.edge(0).unwrap();
    assert!((e.points[0][0] - (a.rect[0] + a.rect[2])).abs() <= 1.0 && (e.points.last().unwrap()[0] - b.rect[0]).abs() <= 1.0, "from the source's right edge to the target's left");
    let label = e.label.as_ref().expect("the edge has its label");
    assert_eq!((label.text.as_str(), label.lines.as_slice()), ("builds", &["builds".to_owned()][..]));
    assert!(label.rect[0] >= a.rect[0] + a.rect[2] && label.rect[0] + label.rect[2] <= b.rect[0], "the label is in the gap between the two");
    // Centred in the box both ways.
    let (left, right) = (a.rect[0], size[0] - (b.rect[0] + b.rect[2]));
    assert!((left - right).abs() <= 2.0, "centred across: {left} and {right}");
    let (top, bottom) = (a.rect[1], size[1] - (a.rect[1] + a.rect[3]));
    assert!((top - bottom).abs() <= 2.0, "centred down: {top} and {bottom}");
    // A box too narrow for them side by side stacks them.
    let narrow = [260.0, 600.0];
    let q = layout(&nodes, &edges, narrow);
    holds(&q, narrow, "two nodes in a narrow box");
    reads(&q, &edges, "two nodes in a narrow box");
    assert_eq!(q.dir, Dir::TopBottom, "top to bottom when that fits and left to right does not");
    assert!(q.scale >= 1.0);
}

#[test]
fn a_small_drawing_is_scaled_up_to_one_and_six_tenths_and_never_further_and_its_text_only_ever_grows() {
    assert_eq!(UPSCALE_MAX, 1.6);
    let nodes = vec![node("a", "Parser", NodeKind::Module), node("b", "Header", NodeKind::Type)];
    let edges = vec![edge("a", "b", Some("builds"))];
    // However big the stage, the drawing stops at 1.6 and sits centred in it; the node boxes are the size they were built at, drawn that many times.
    for size in [[900.0, 400.0], [1044.0, 560.0], [1600.0, 900.0]] {
        let p = layout(&nodes, &edges, size);
        assert_eq!(p.scale, UPSCALE_MAX, "{size:?}");
        for n in &p.nodes {
            assert!(n.rect[2] >= (n.size[0] * UPSCALE_MAX).round() - 1.0 && n.rect[3] >= (n.size[1] * UPSCALE_MAX).round() - 1.0, "{size:?}: {} is {:?} for a box built at {:?}", n.id, n.rect, n.size);
        }
    }
    // A stage only 1.3 times as wide as the drawing needs draws it at less than 1.6 and more than 1: it fills the stage, it does not stop at either end.
    let wide = layout(&nodes, &edges, [900.0, 400.0]);
    let span = wide.nodes.iter().map(|n| n.rect[0] + n.rect[2]).fold(0.0f32, f32::max) - wide.nodes.iter().map(|n| n.rect[0]).fold(f32::MAX, f32::min);
    let tight = [span / UPSCALE_MAX * 1.3 + 2.0 * (PAD + 1.0), 400.0];
    let q = layout(&nodes, &edges, tight);
    assert!(q.scale > 1.0 && q.scale < UPSCALE_MAX, "{}", q.scale);
    // What a stage needs is the drawing at scale 1 (and its padding), whatever the upscale: the layout around the stage gives it the rest.
    let need = needs(&nodes, &edges, 1044.0, 400.0);
    assert!(need.full > 2.0 * (PAD + 1.0) && need.full < 400.0, "{need:?}");
}

#[test]
fn a_chain_of_six_is_one_rank_after_the_other_in_either_direction_and_stops_shrinking_where_its_text_still_reads() {
    let (nodes, edges) = chain(6);
    let wide = [1400.0, 400.0];
    let p = layout(&nodes, &edges, wide);
    holds(&p, wide, "chain in a wide box");
    assert_eq!(p.dir, Dir::LeftRight);
    assert!(p.scale >= 1.0);
    let xs: Vec<f32> = (0..6).map(|i| p.node(&format!("n{i}")).unwrap().rect[0]).collect();
    assert!(xs.windows(2).all(|w| w[0] < w[1]), "in rank order, left to right: {xs:?}");
    let tall = [360.0, 800.0];
    let q = layout(&nodes, &edges, tall);
    holds(&q, tall, "chain in a tall box");
    assert_eq!(q.dir, Dir::TopBottom);
    assert!(q.scale >= 1.0);
    let ys: Vec<f32> = (0..6).map(|i| q.node(&format!("n{i}")).unwrap().rect[1]).collect();
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "top to bottom: {ys:?}");
    let small = [380.0, 300.0];
    let s = layout(&nodes, &edges, small);
    holds(&s, small, "chain in a small box");
    assert_eq!(s.scale, MIN_SCALE, "nothing fits: it shrinks to where its text reads and no further");
    assert!(s.extent[0] > small[0] || s.extent[1] > small[1], "and is larger than the box, to pan over: {:?}", s.extent);
    assert_eq!(s.nodes[0].size[1], NODE_H, "a node keeps its size at full scale, for the text to be built at");
    assert!((s.nodes[0].rect[3] - NODE_H * MIN_SCALE).abs() <= 1.0, "and its box is drawn at the scale");
}

/// Twelve nodes: a cycle of four, a parallel edge, a self loop, a long edge across ranks, a source that is also a sink and a node
/// with no edges at all.
fn busy() -> (Vec<WNode>, Vec<WEdge>) {
    let nodes: Vec<WNode> = (0..12).map(|i| node(&format!("n{i}"), &format!("{} {i}", ["alpha", "a rather long label that needs cutting down", "gamma"][i % 3]), KINDS[i % 9])).collect();
    let e = |a: usize, b: usize, l: Option<&str>| edge(&format!("n{a}"), &format!("n{b}"), l);
    let edges = vec![
        e(0, 1, Some("opens")),
        e(1, 2, None),
        e(2, 3, Some("a label that is far too long to be kept whole")),
        e(3, 1, Some("back")),
        e(0, 4, None),
        e(4, 5, None),
        e(5, 6, None),
        e(6, 7, None),
        e(0, 7, Some("shortcut")),
        e(2, 2, Some("loops")),
        e(8, 9, None),
        e(8, 9, Some("again")),
        e(9, 10, None),
        e(10, 8, None),
        e(2, 99, None),
        e(11, 11, None),
    ];
    (nodes, edges)
}

#[test]
fn twelve_nodes_with_a_cycle_a_parallel_edge_and_a_self_loop_are_all_placed_apart_and_inside() {
    let (nodes, edges) = busy();
    for size in [[1200.0, 520.0], [900.0, 400.0], [640.0, 700.0], [1000.0, 300.0]] {
        let p = layout(&nodes, &edges, size);
        assert_eq!(p.nodes.len(), 12, "{size:?}: every node");
        holds(&p, size, &format!("busy {size:?}"));
        reads(&p, &edges, &format!("busy {size:?}"));
        assert!(p.edge(14).is_none(), "an edge to a node that does not exist is left out");
        for i in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15] {
            assert!(p.edge(i).is_some(), "{size:?}: edge {i} is drawn");
        }
        // The self loop leaves and returns to its own box.
        let looped = p.edge(9).unwrap();
        assert_eq!((looped.from, looped.to), (2, 2));
        let n2 = p.node("n2").unwrap().rect;
        assert!(looped.points.iter().any(|q| q[1] < n2[1]) && looped.points.iter().any(|q| q[0] > n2[0] + n2[2]), "a loop off the top right corner");
        assert!(looped.label.is_none(), "a loop has no room for a label");
    }
    // Parallel edges are apart: neither their first points nor their lines are the same.
    let p = layout(&nodes, &edges, [1200.0, 520.0]);
    let (a, b) = (p.edge(10).unwrap(), p.edge(11).unwrap());
    assert_ne!(a.points, b.points, "two edges between the same nodes are two lines");
    // The back edge of the cycle points at its target: its line ends on the box it points at, whatever way the ranks run.
    let back = p.edge(3).unwrap();
    assert_eq!((p.nodes[back.to].id.as_str(), p.nodes[back.from].id.as_str()), ("n1", "n3"));
    // A long label is wrapped, not cut: its chip says all of it.
    let long = p.edge(2).unwrap().label.as_ref().unwrap();
    assert_eq!(long.text, "a label that is far too long to be kept whole");
    assert!(long.lines.len() >= 2, "{:?}", long.lines);
    assert!(p.nodes.iter().all(|n| n.lines.iter().all(|l| l.chars().count() <= LABEL_CHARS)), "a node's label is on lines of the box's width");
    let n1 = p.node("n1").unwrap();
    assert_eq!((n1.lines.len(), n1.cut), (2, false), "a rather long label is wrapped, not cut: {:?}", n1.lines);
    assert_eq!(n1.size[1], NODE_H + LABEL_LINE, "and its box is a line taller");
}

#[test]
fn the_same_graph_in_the_same_box_is_laid_out_the_same_every_time_and_a_node_named_twice_is_placed_once() {
    let (nodes, edges) = busy();
    let a = layout(&nodes, &edges, [1000.0, 420.0]);
    for _ in 0..5 {
        assert_eq!(layout(&nodes, &edges, [1000.0, 420.0]), a);
    }
    let mut twice = nodes.clone();
    twice.push(node("n3", "a copy", NodeKind::File));
    let b = layout(&twice, &edges, [1000.0, 420.0]);
    assert_eq!(b.nodes.len(), 12, "the first of two nodes with one id wins");
    assert_eq!(b, a);
    assert_eq!(layout(&[], &[], [500.0, 300.0]).nodes.len(), 0);
}

#[test]
fn a_box_too_small_for_its_padding_still_places_everything_at_the_least_scale_and_a_walkthrough_with_no_edges_is_a_grid_of_ranks_of_one() {
    let (nodes, edges) = busy();
    let p = layout(&nodes, &edges, [60.0, 40.0]);
    assert_eq!(p.nodes.len(), 12);
    assert_eq!(p.scale, MIN_SCALE, "{}", p.scale);
    holds(&p, [60.0, 40.0], "busy in a tiny box");
    let lone: Vec<WNode> = (0..5).map(|i| node(&format!("x{i}"), "x", NodeKind::File)).collect();
    let q = layout(&lone, &[], [800.0, 300.0]);
    holds(&q, [800.0, 300.0], "five nodes and no edges");
    assert_eq!(q.nodes.len(), 5);
}

/// The three walkthroughs the generator wrote for rundr and nudge (`app/tests/fixtures/sessions`): 10 to 11 nodes and 9 to 14 edges each.
fn real() -> Vec<(String, Walkthrough)> {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sessions");
    let mut found = Vec::new();
    for project in std::fs::read_dir(&base).expect("the generator's walkthroughs are in app/tests/fixtures/sessions") {
        for session in std::fs::read_dir(project.unwrap().path()).unwrap() {
            let dir = session.unwrap().path();
            if let Some(w) = rundr_explain::store::read_json::<rundr_explain::model::Walkthrough>(&dir.join(rundr_explain::store::WALKTHROUGH_FILE)).unwrap() {
                found.push((dir.file_name().unwrap().to_string_lossy().into_owned(), w));
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The stage the player has at 1280 x 800, a wide one, a tall one, a small one and a large one.
const STAGES: [[f32; 2]; 6] = [[723.0, 395.0], [990.0, 400.0], [1100.0, 360.0], [700.0, 520.0], [520.0, 300.0], [1600.0, 900.0]];

#[test]
fn the_three_walkthroughs_a_model_wrote_and_the_fixture_read_in_every_stage_labels_whole_clear_and_on_their_edges() {
    let mut all = real();
    assert_eq!(all.len(), 3, "three real walkthroughs");
    all.push(("fixture".to_owned(), fixture::walkthrough()));
    for (name, w) in &all {
        for size in STAGES {
            let p = layout(&w.nodes, &w.edges, size);
            let what = format!("{name} {size:?}");
            assert_eq!(p.nodes.len(), w.nodes.len(), "{what}: every node");
            assert_eq!(p.edges.len(), w.edges.len(), "{what}: every edge");
            holds(&p, size, &what);
            reads(&p, &w.edges, &what);
            assert_eq!(layout(&w.nodes, &w.edges, size), p, "{what}: deterministic");
            assert_eq!(p.edges.iter().filter(|e| e.label.is_some()).count(), w.edges.iter().filter(|e| e.label.as_deref().is_some_and(|l| !l.trim().is_empty())).count(), "{what}: every labelled edge has its chip");
        }
    }
}

#[test]
fn the_busy_graph_and_a_chain_with_labels_read_in_every_stage_too() {
    let (nodes, edges) = busy();
    let labelled: Vec<WEdge> = (1..8).map(|i| edge(&format!("n{}", i - 1), &format!("n{i}"), Some(&format!("{} {}", ["calls", "reads and writes", "hands it to"][i % 3], i)))).collect();
    let (chain_nodes, _) = chain(8);
    for size in STAGES {
        let p = layout(&nodes, &edges, size);
        holds(&p, size, &format!("busy {size:?}"));
        reads(&p, &edges, &format!("busy {size:?}"));
        let q = layout(&chain_nodes, &labelled, size);
        holds(&q, size, &format!("labelled chain {size:?}"));
        reads(&q, &labelled, &format!("labelled chain {size:?}"));
    }
}

#[test]
fn a_drawing_in_its_stage_is_scaled_within_its_limits_and_pans_with_the_steps_focus_when_it_is_larger() {
    let mut panned = 0;
    for (name, w) in &real() {
        let plan = reveal::plan(&w.nodes, &w.edges, &w.steps);
        for size in STAGES {
            let p = layout(&w.nodes, &w.edges, size);
            assert!((MIN_SCALE..=UPSCALE_MAX).contains(&p.scale), "{name} {size:?}: {}", p.scale);
            for (n, step) in w.steps.iter().enumerate() {
                let frame = Frame { walkthrough: w, plan: &plan, step: n, t: 0.0, total: 10.0, playing: false };
                let pan = pan_of(&p, &frame);
                for a in 0..2 {
                    assert!(pan[a] >= 0.0 && pan[a] + size[a] <= p.extent[a].max(size[a]), "{name} {size:?} step {n}: pan {pan:?} stays on the drawing {:?}", p.extent);
                    if p.extent[a] <= size[a] {
                        assert_eq!(pan[a], 0.0, "{name} {size:?} step {n}: a drawing that fits does not pan");
                    }
                }
                let focus: Vec<Rect> = step.focus.iter().filter_map(|id| p.node(id)).map(|n| n.rect).collect();
                for a in 0..2 {
                    let (lo, hi) = (focus.iter().map(|r| r[a]).fold(f32::MAX, f32::min), focus.iter().map(|r| r[a] + r[a + 2]).fold(f32::MIN, f32::max));
                    if hi - lo <= size[a] - PAD {
                        assert!(lo >= pan[a] && hi <= pan[a] + size[a], "{name} {size:?} step {n}: the focus {lo}..{hi} is inside the window {}..{} on axis {a}", pan[a], pan[a] + size[a]);
                    } else {
                        // Wider than the stage: its middle is what is centred.
                        assert!(((lo + hi) / 2.0 - (pan[a] + size[a] / 2.0)).abs() <= size[a] / 2.0 + 1.0, "{name} {size:?} step {n}: the middle of a wide focus is in the window");
                    }
                }
                if pan != [0.0; 2] {
                    panned += 1;
                }
            }
        }
    }
    assert!(panned > 0, "some real walkthrough in some stage is larger than it and pans");
}

#[test]
fn the_layout_of_a_walkthrough_takes_no_longer_than_a_window_resize_can_afford() {
    let started = std::time::Instant::now();
    let mut n = 0;
    for (_, w) in &real() {
        for size in STAGES {
            layout(&w.nodes, &w.edges, size);
            n += 1;
        }
    }
    let each = started.elapsed() / n;
    eprintln!("a layout of a real walkthrough takes {each:?} (unoptimised)");
    assert!(each < std::time::Duration::from_millis(400), "{each:?} for a layout");
}

#[test]
fn a_long_label_wraps_a_label_of_one_long_word_widens_its_chip_and_a_blank_one_has_none_and_nothing_is_cut() {
    let long = "reads the saved node out of the state file and hands every other byte of it back to the window untouched";
    let word = "a_single_identifier_that_cannot_be_wrapped_anywhere_at_all";
    let (nodes, _) = chain(5);
    let edges = vec![edge("n0", "n1", Some(long)), edge("n1", "n2", Some(word)), edge("n2", "n3", Some("   ")), edge("n3", "n4", Some("  spaced   out \n words ")), edge("n0", "n4", Some(long))];
    for size in STAGES {
        let p = layout(&nodes, &edges, size);
        let what = format!("long labels {size:?}");
        holds(&p, size, &what);
        let said = |i: usize| p.edge(i).and_then(|e| e.label.as_ref()).map(|l| l.lines.clone());
        assert!(said(0).is_some_and(|lines| lines.len() >= 2 && lines.join(" ") == long), "{what}: {:?}", said(0));
        assert!(said(1).is_some_and(|lines| lines == [word]), "{what}: a word is not broken: {:?}", said(1));
        assert!(said(2).is_none(), "{what}: a blank label has no chip");
        assert!(said(3).is_some_and(|lines| lines.join(" ") == "spaced out words"), "{what}: whitespace is one space: {:?}", said(3));
        let mut shown = edges.clone();
        shown[2].label = None;
        reads(&p, &shown, &what);
    }
}

// ---- node labels on two lines ------------------------------------------------------------------------------------------------

/// Twelve nodes: eleven with labels of 30 to 61 characters (paths, symbols, sentences, one word with no break in it, one a character over
/// two lines) and a short one to set the others against.
fn wordy() -> (Vec<WNode>, Vec<WEdge>) {
    let labels = [
        "crates/rundr-explain/src/gen/validate.rs",
        "Keymap::find_with_focus_and_section",
        "Remove deletes only untouched copies of it",
        "a_single_identifier_that_cannot_be_wrapped_anywhere",
        "app/src/change/diagram/labels.rs and its chips",
        "the state file under layouts/.state/<name>.json",
        "Walkthrough::install_walkthrough(Option<Walkthrough>)",
        "abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxy",
        "herdr-app command line interface and everything it does",
        "rune_kit::diff::DiffState::scroll_to_line (virtual rows)",
        "short one",
        "a label of exactly thirty chars",
    ];
    assert!(labels.iter().filter(|l| **l != "short one").all(|l| (30..=61).contains(&l.chars().count())));
    let nodes: Vec<WNode> = labels.iter().enumerate().map(|(i, l)| node(&format!("n{i}"), l, KINDS[i % 9])).collect();
    let e = |a: usize, b: usize, l: Option<&str>| edge(&format!("n{a}"), &format!("n{b}"), l);
    let edges = vec![
        e(0, 1, Some("opens")),
        e(1, 2, None),
        e(2, 3, Some("hands the result to")),
        e(3, 4, None),
        e(0, 5, Some("reads")),
        e(5, 6, None),
        e(6, 7, Some("writes")),
        e(7, 8, None),
        e(1, 9, None),
        e(9, 10, Some("and then")),
        e(10, 11, None),
        e(4, 8, Some("calls")),
        e(11, 0, None),
    ];
    (nodes, edges)
}

#[test]
fn diagram2_a_node_box_is_48_high_on_one_line_and_64_on_two_both_on_the_8_point_grid() {
    let boxed = |label: &str| node_box(&node("a", label, NodeKind::File));
    let (one, two, cut) = (boxed(&"x".repeat(28)), boxed(&"x".repeat(29)), boxed(&"x".repeat(80)));
    assert_eq!((one.lines.len(), two.lines.len(), cut.lines.len()), (1, 2, 2));
    assert_eq!((one.size[1], two.size[1], cut.size[1]), (48.0, 64.0, 64.0), "a line of 16 more for the second");
    assert_eq!((one.cut, two.cut, cut.cut), (false, false, true));
    for b in [&one, &two, &cut, &boxed("a"), &boxed("crates/rundr-explain/src/gen/validate.rs")] {
        assert_eq!(b.size[0] % 8.0, 0.0, "{:?} is on the grid across", b.size);
        assert_eq!(b.size[1] % 8.0, 0.0, "{:?} is on the grid down", b.size);
        assert!((NODE_MIN_W..=NODE_MAX_W).contains(&b.size[0]), "{:?}", b.size);
    }
    // The box is as wide as its longest line needs: the path's first line is 25 characters, its second 15.
    let path = boxed("crates/rundr-explain/src/gen/validate.rs");
    assert_eq!(path.lines, ["crates/rundr-explain/src/", "gen/validate.rs"]);
    assert_eq!(path.size[0], ((25.0 * LABEL_ADV + 2.0 * NODE_PAD) / 8.0).ceil() * 8.0);
    assert_eq!(LABEL_CHARS, 28);
}

#[test]
fn diagram2_nodes_with_labels_of_30_to_60_characters_are_placed_apart_and_inside_on_their_real_boxes_in_every_stage() {
    let (nodes, edges) = wordy();
    let mut wrapped = 0;
    for size in STAGES {
        let p = layout(&nodes, &edges, size);
        let what = format!("wordy {size:?}");
        assert_eq!(p.nodes.len(), 12, "{what}: every node");
        holds(&p, size, &what);
        reads(&p, &edges, &what);
        assert_eq!(layout(&nodes, &edges, size), p, "{what}: deterministic");
        for n in &p.nodes {
            let boxed = node_box(&nodes[n.index]);
            assert_eq!(n.size, boxed.size, "{what}: {} is placed at the size it is drawn at, not a fixed one", n.id);
            assert!((n.rect[3] - boxed.size[1] * p.scale).abs() <= 1.0 && (n.rect[2] - boxed.size[0] * p.scale).abs() <= 1.0, "{what}: {} {:?} is drawn at the scale of {:?}", n.id, n.rect, boxed.size);
            let chars = nodes[n.index].label.chars().count();
            assert_eq!(n.lines.len(), if chars > LABEL_CHARS { 2 } else { 1 }, "{what}: {} ({chars} characters) {:?}", n.id, n.lines);
            assert_eq!(n.cut, chars > 2 * LABEL_CHARS, "{what}: {}", n.id);
            wrapped += usize::from(n.lines.len() == 2);
        }
        // Boxes of two lines are taller than boxes of one in the same drawing, and nothing is between them and the next rank.
        let tall = p.nodes.iter().filter(|n| n.lines.len() == 2).map(|n| n.rect[3]).fold(f32::MAX, f32::min);
        let short = p.nodes.iter().filter(|n| n.lines.len() == 1).map(|n| n.rect[3]).fold(0.0, f32::max);
        assert!(tall > short, "{what}: {tall} against {short}");
    }
    assert_eq!(wrapped, 11 * STAGES.len(), "eleven of the twelve labels wrap");
}

#[test]
fn diagram2_a_cut_label_is_the_only_one_with_an_ellipsis_and_says_whole_in_its_tooltip() {
    let (nodes, edges) = wordy();
    let p = layout(&nodes, &edges, [1100.0, 600.0]);
    let cut: Vec<&PlacedNode> = p.nodes.iter().filter(|n| n.cut).collect();
    let long: Vec<usize> = nodes.iter().enumerate().filter(|(_, n)| n.label.chars().count() > 2 * LABEL_CHARS).map(|(i, _)| i).collect();
    assert_eq!(cut.iter().map(|n| n.index).collect::<Vec<_>>(), long, "exactly the labels over two lines are cut");
    assert!(!long.is_empty());
    for n in &p.nodes {
        let ellipses: usize = n.lines.iter().map(|l| l.matches('\u{2026}').count()).sum();
        assert_eq!(ellipses, usize::from(n.cut), "{}: {:?}", n.id, n.lines);
        if n.cut {
            assert!(n.lines[1].ends_with('\u{2026}'), "the ellipsis ends the second line: {:?}", n.lines);
        }
    }
}

#[test]
fn diagram2_in_the_three_real_walkthroughs_no_label_is_cut_and_each_one_over_28_characters_wraps() {
    let (mut wrapped, mut all) = (Vec::new(), 0);
    for (name, w) in &real() {
        for n in &w.nodes {
            all += 1;
            let chars = n.label.chars().count();
            let b = node_box(n);
            assert!(chars <= 2 * LABEL_CHARS && !b.cut, "{name}: {:?} is cut", n.label);
            assert_eq!(b.lines.len(), if chars > LABEL_CHARS { 2 } else { 1 }, "{name}: {:?}", n.label);
            assert_eq!(b.lines.join(" ").replace(' ', ""), n.label.replace(' ', ""), "{name}: nothing of {:?} is lost", n.label);
            if b.lines.len() == 2 {
                wrapped.push(format!("{name}: {:?} -> {:?}", n.label, b.lines));
            }
        }
    }
    eprintln!("{} of {all} real node labels wrap onto two lines, none is cut:\n{}", wrapped.len(), wrapped.join("\n"));
    assert_eq!((wrapped.len(), all), (1, 31));
}

/// The bounding box of the nodes of `p`, as it is drawn.
fn span(p: &Placed) -> [f32; 2] {
    let lo = |a: usize| p.nodes.iter().map(|n| n.rect[a]).fold(f32::MAX, f32::min);
    let hi = |a: usize| p.nodes.iter().map(|n| n.rect[a] + n.rect[a + 2]).fold(f32::MIN, f32::max);
    [hi(0) - lo(0), hi(1) - lo(1)]
}

#[test]
fn a_drawing_smaller_than_its_stage_is_drawn_up_to_the_least_of_one_and_six_tenths_and_four_fifths_of_the_stage_across_and_one_that_fills_it_is_drawn_as_it_is() {
    let (nodes, edges) = chain(3);
    let big = layout(&nodes, &edges, [2400.0, 1400.0]);
    assert_eq!((big.dir, big.scale), (Dir::LeftRight, UPSCALE_MAX));
    let natural = [span(&big)[0] / big.scale, span(&big)[1] / big.scale];
    // The stage's width decides: four fifths of it is what the drawing may take, so it is drawn at 0.8 * width / natural width, whatever is left of the 1.6.
    for want in [1.1f32, 1.25, 1.4, 1.55] {
        let size = [(natural[0] * want / FILL).round(), 600.0];
        let p = layout(&nodes, &edges, size);
        holds(&p, size, "a stage that bounds the scale");
        assert!((p.scale - want).abs() < 0.02, "a stage {:.0} wide for a drawing {:.0} wide: {} and not {want}", size[0], natural[0], p.scale);
        let across = span(&p)[0];
        assert!((across - FILL * size[0]).abs() <= 2.0, "it takes four fifths of the stage across: {across} of {}", size[0]);
        // Centred in the stage both ways, to within a point.
        let (left, right) = (p.nodes.iter().map(|n| n.rect[0]).fold(f32::MAX, f32::min), size[0] - p.nodes.iter().map(|n| n.rect[0] + n.rect[2]).fold(f32::MIN, f32::max));
        assert!((left - right).abs() <= 1.0, "centred across: {left} and {right}");
        let (top, bottom) = (p.nodes.iter().map(|n| n.rect[1]).fold(f32::MAX, f32::min), size[1] - p.nodes.iter().map(|n| n.rect[1] + n.rect[3]).fold(f32::MIN, f32::max));
        assert!((top - bottom).abs() <= 1.0, "centred down: {top} and {bottom}");
    }
    // A stage with room to spare is the 1.6 cap; one the drawing only just fits (less than a quarter more across) draws it as it is, not larger.
    assert_eq!(layout(&nodes, &edges, [natural[0] * 3.0, 600.0]).scale, UPSCALE_MAX);
    let tight = [natural[0] + 2.0 * (PAD + 1.0) + 2.0, 600.0];
    assert_eq!(layout(&nodes, &edges, tight).scale, 1.0, "a drawing that fills its stage is drawn at its own size");
    // The text of a node only grows from the scale it is built at: a node is its built size times the scale, at least.
    for n in &layout(&nodes, &edges, [natural[0] * 1.25 / FILL, 600.0]).nodes {
        assert!(n.rect[2] >= n.size[0].round() - 1.0 && n.rect[3] >= n.size[1].round() - 1.0, "{} is {:?} for a box built at {:?}", n.id, n.rect, n.size);
    }
}

#[test]
fn a_step_is_framed_on_what_it_shows_the_nodes_that_came_in_centred_in_the_stage_and_as_large_as_the_cap_and_four_fifths_of_the_stage_allow() {
    let mut framed = 0;
    let mut all = real();
    all.push(("fixture".to_owned(), fixture::walkthrough()));
    for (name, w) in &all {
        let plan = reveal::plan(&w.nodes, &w.edges, &w.steps);
        for size in [[1044.0, 508.0], [1500.0, 700.0], [1600.0, 900.0], [723.0, 395.0]] {
            let p = layout(&w.nodes, &w.edges, size);
            for n in 0..w.steps.len() {
                let frame = Frame { walkthrough: w, plan: &plan, step: n, t: 0.0, total: 10.0, playing: false };
                let what = format!("{name} {size:?} step {n}");
                let f = framing(&p, &frame);
                if p.scrolls() {
                    assert_eq!(f, Framing::NONE, "{what}: a drawing larger than its stage scrolls and is not framed");
                    continue;
                }
                let Some(b) = shown(&p, &frame) else { continue };
                assert!(f.zoom >= 1.0 && p.scale * f.zoom <= UPSCALE_MAX + 0.001, "{what}: zoom {} on a drawing at {}", f.zoom, p.scale);
                assert!(f.zoom <= 1.0 + 0.001 || (b[2] * f.zoom <= FILL * size[0] + 0.5 && b[3] * f.zoom <= FILL * size[1] + 0.5), "{what}: a zoomed view takes at most four fifths of the stage: {b:?} x {}", f.zoom);
                // Where the middle of what is shown is drawn: about the middle of the drawing, then moved by the shift.
                for a in 0..2 {
                    let c = p.extent[a] / 2.0;
                    let at = c + f.zoom * (b[a] + b[a + 2] / 2.0 - c) + f.shift[a];
                    assert!((at - size[a] / 2.0).abs() <= 1.0, "{what}: the shown nodes are centred on axis {a}: {at} for a stage {}", size[a]);
                }
                if f != Framing::NONE {
                    framed += 1;
                }
            }
        }
    }
    assert!(framed > 0, "some step of some real walkthrough shows a part of its drawing and is framed");
}
