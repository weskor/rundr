//! The layout: every node placed inside the drawing with its padding, no two boxes overlapping, the same answer every time,
//! whatever the graph (two nodes, a chain, a cycle with a parallel edge and a self loop, the fixture and what a model really wrote);
//! and what makes it readable: every label a whole chip on its own edge, clear of the boxes, the other chips, the arrowheads and
//! the lines of other edges, no line through a box it does not join, no two lines on one another, the scale in its limits and the
//! stage's pan keeping the step's focus in view.

use super::*;
use rundr_change::fixture;
use rundr_explain::model::NodeKind;

fn node(id: &str, label: &str, kind: NodeKind) -> WNode {
    WNode { id: id.into(), label: label.into(), kind, detail: None }
}

fn edge(a: &str, b: &str, label: Option<&str>) -> WEdge {
    WEdge { from: a.into(), to: b.into(), label: label.map(str::to_owned) }
}

const KINDS: [NodeKind; 9] = [NodeKind::File, NodeKind::Module, NodeKind::Function, NodeKind::Type, NodeKind::Data, NodeKind::Actor, NodeKind::External, NodeKind::Test, NodeKind::Config];

fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

fn shrink(r: Rect, by: f32) -> Rect {
    [r[0] + by, r[1] + by, r[2] - 2.0 * by, r[3] - 2.0 * by]
}

/// What every drawing must hold, in `size`: the scale in its limits, boxes inside the drawing with the padding, none on another, labels
/// inside and clear of every box, and each edge's line from the edge of its source box to the edge of its target's.
fn holds(p: &Placed, size: [f32; 2], what: &str) {
    assert!((MIN_SCALE..=p.max).contains(&p.scale), "{what}: scale {}", p.scale);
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
fn the_same_graph_in_the_same_box_is_laid_out_the_same_every_time_and_a_node_named_twice_is_placed_once() {
    let (nodes, edges) = busy();
    let a = layout(&nodes, &edges, [1000.0, 420.0], UPSCALE_MAX);
    for _ in 0..5 {
        assert_eq!(layout(&nodes, &edges, [1000.0, 420.0], UPSCALE_MAX), a);
    }
    let mut twice = nodes.clone();
    twice.push(node("n3", "a copy", NodeKind::File));
    let b = layout(&twice, &edges, [1000.0, 420.0], UPSCALE_MAX);
    assert_eq!(b.nodes.len(), 12, "the first of two nodes with one id wins");
    assert_eq!(b, a);
    assert_eq!(layout(&[], &[], [500.0, 300.0], UPSCALE_MAX).nodes.len(), 0);
}

/// The three walkthroughs the generator wrote for rundr and nudge (`app/tests/fixtures/sessions`): 10 to 11 nodes and 9 to 14 edges each.
fn real() -> Vec<(String, Walkthrough)> {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../app/tests/fixtures/sessions");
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
        for (size, max) in STAGES.into_iter().flat_map(|size| [(size, UPSCALE_MAX), (size, crate::layout::PLAY_UPSCALE_MAX)]) {
            let p = layout(&w.nodes, &w.edges, size, max);
            let what = format!("{name} {size:?} up to {max}");
            assert_eq!(p.nodes.len(), w.nodes.len(), "{what}: every node");
            assert_eq!(p.edges.len(), w.edges.len(), "{what}: every edge");
            holds(&p, size, &what);
            reads(&p, &w.edges, &what);
            assert_eq!(layout(&w.nodes, &w.edges, size, max), p, "{what}: deterministic");
            assert_eq!(p.edges.iter().filter(|e| e.label.is_some()).count(), w.edges.iter().filter(|e| e.label.as_deref().is_some_and(|l| !l.trim().is_empty())).count(), "{what}: every labelled edge has its chip");
        }
    }
}

// ---- node labels on two lines ------------------------------------------------------------------------------------------------

