//! The walkthrough's diagram. [`layout`] places every node and edge once, as a pure function of the graph and the box it
//! has to fit, so nothing moves between steps (only what shows changes, see [`rundr_change::reveal`]); [`draw`] draws a step of it
//! on rune. Our own layered layout (the app does not depend on `rune-mermaid`, whose `Drawing` exposes no geometry):
//!
//! 1. Cycles are broken by turning the edges a depth-first walk finds going back; ranks are the longest path from a
//!    source, sources pulled down to their first successor so their edges are short.
//! 2. An edge that spans more than one rank gets a dummy item in every rank it crosses, so it is routed round the nodes
//!    in between; the order inside the ranks is by barycentre sweeps, keeping the one with the fewest crossings.
//! 3. Across the ranks the items are placed as near their neighbours as the room allows (isotonic regression, so the
//!    order and the gaps are kept); along them the ranks follow one another, a gap as wide as the lanes of the edges
//!    that bend in it need.
//! 4. Edges are orthogonal paths between the edges of two boxes, one port per edge on a side of a box and one lane per
//!    bending edge in a gap (their order the one with the fewest crossings), with an arrowhead; a self loop is a small
//!    loop off the top right corner.
//! 5. Each label is a chip on its own edge ([`labels`]): wrapped onto two or three lines when that clears the boxes, and
//!    set at the point of the edge that is clear of every box, chip and arrowhead and, as far as there is one, of
//!    every other edge. Where there is none the gap the label is in is widened and the labels are placed again.
//!
//! Left to right at full spacing comes first. When the drawing does not fit its box at full size these are tried in
//! order: top to bottom, then both with the tight spacing; the first that fits wins, else whichever has to shrink least.
//! A drawing that fits is centred with 24 pt of padding and drawn up to [`UPSCALE_MAX`] times its size and [`FILL`] of its box across and down
//! (so a small graph does not look lost, and keeps a margin; [`scale_in`]), and [`framing`] centres and enlarges what a step shows of it, the
//! drawing being placed once for the whole walkthrough; one that has to shrink stops at [`MIN_SCALE`], where its text still reads, and is then larger than
//! the stage ([`Placed::extent`]): the stage scrolls over it, to the step's focus ([`Placed::pan`]) with each step and by hand
//! (see [`crate::pan`]). A node's box is as tall as its label needs ([`node_box`]: one line of 28 characters, or two).

use rundr_change::reveal::{self, EdgeState, NodeState, Plan};
use labels::Chip;
use rundr_explain::model::{NodeKind, WEdge, WNode, Walkthrough};
use rune::{El, Icon, LineCap, Path, Shape, SpringPair, Transition, canvas, col, el, icon, text};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::Kit;
use std::collections::{BTreeSet, HashMap};

/// Space between the box and the drawing, on every side.
pub const PAD: f32 = 24.0;
pub const NODE_H: f32 = 48.0;
const NODE_MIN_W: f32 = 104.0;
const NODE_MAX_W: f32 = 248.0;
const NODE_PAD: f32 = 12.0;
/// What the kind line needs besides its words: the corner glyph and the gap before it.
const GLYPH_ROOM: f32 = 26.0;
const GRID: f32 = 8.0;
/// Advance of the labels' font (the mono face, 0.6 of its size): `ty::MONO_NODE`'s 13 pt for a node's label, `ty::MONO`'s 12 pt for its kind and for an edge's label.
pub const LABEL_ADV: f32 = 7.8;
pub const SMALL_ADV: f32 = 7.2;
const EDGE_LABEL_PAD: f32 = 6.0;
pub const HEAD_LEN: f32 = 8.0;
const HEAD_HALF: f32 = 3.5;
/// Space between two lanes that share a gap, as close as they go; a gap with room spreads them up to [`PITCH`], a chip's height.
const LANE: f32 = 6.0;
const PITCH: f32 = 22.0;
/// Room kept in a gap before its first lane (the corner leaving a box) and after its last (the corner and the arrowhead).
const LEAVE: f32 = 12.0;
const ARRIVE: f32 = 20.0;
/// Two marks across the ranks closer than this are one: the edge does not bend.
const STRAIGHT: f32 = 0.01;
const LOOP: f32 = 14.0;
/// Space between a dummy item (a bend of a long edge) and its neighbours in a rank.
const DUMMY_SEP: f32 = 10.0;
const SWEEPS: usize = 24;
const SETTLE: usize = 8;
/// A drawing is drawn at most this many times its size (it only ever grows from the type scale it is built at: a node's text is 13 / 12 at 1x,
/// so 20.8 / 19.2 at the most, never smaller), and at least [`MIN_SCALE`] times (it pans over the stage from there).
pub const UPSCALE_MAX: f32 = 1.6;
/// How much of the stage, across and down, a drawing that is scaled up to fill it takes at most (the rest is the margin all round).
pub const FILL: f32 = 0.8;
pub const MIN_SCALE: f32 = 0.8;

/// How tall a stage has to be for its drawing to be shown whole at its own size (scale 1, or less where it is not narrow enough for that), with
/// the padding all round it: the room the layout around the stage gives it. 0 where there is nothing to draw. See [`needs`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Need {
    pub full: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    LeftRight,
    TopBottom,
}

#[derive(Clone, Copy)]
struct Spacing {
    node: f32,
    rank: f32,
}

const LOOSE: Spacing = Spacing { node: 24.0, rank: 56.0 };
const TIGHT: Spacing = Spacing { node: 16.0, rank: 32.0 };
const CANDIDATES: [(Dir, Spacing); 4] = [(Dir::LeftRight, LOOSE), (Dir::TopBottom, LOOSE), (Dir::LeftRight, TIGHT), (Dir::TopBottom, TIGHT)];

/// `[x, y, width, height]`.
pub type Rect = [f32; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedNode {
    /// Index into the walkthrough's `nodes`.
    pub index: usize,
    pub id: String,
    pub kind: NodeKind,
    /// The label as drawn: one line, or two when it is longer than [`LABEL_CHARS`] (see [`wrap`]).
    pub lines: Vec<String>,
    /// The label was longer than two lines and is cut with an ellipsis: the node says the whole label in its tooltip.
    pub cut: bool,
    /// Where it is drawn, in the box.
    pub rect: Rect,
    /// Its size at full scale: what it is built at (and scaled from, when the drawing had to shrink).
    pub size: [f32; 2],
}

/// A label's chip: its words on lines (never cut, however long), the whole text, and where it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedLabel {
    pub text: String,
    pub lines: Vec<String>,
    pub rect: Rect,
    pub size: [f32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedEdge {
    /// Index into the walkthrough's `edges`.
    pub index: usize,
    /// Index into [`Placed::nodes`] of the node it leaves and the one it points at.
    pub from: usize,
    pub to: usize,
    /// The line from the box it leaves to the box it points at: horizontal and vertical runs, its last point on the target's edge.
    pub points: Vec<[f32; 2]>,
    /// The arrowhead: its tip on the last point, then its two back corners.
    pub head: [[f32; 2]; 3],
    pub label: Option<PlacedLabel>,
}

/// A whole walkthrough's diagram, placed in a box.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub dir: Dir,
    /// How many times its full size the drawing is drawn: [`MIN_SCALE`] to `max`.
    pub scale: f32,
    /// The most it was allowed to be drawn at ([`UPSCALE_MAX`] on the Read page's Map, the Play layout's own on its stage), which [`framing`] counts from too.
    pub max: f32,
    /// The box it was placed in.
    pub size: [f32; 2],
    /// The drawing's own size, with its padding: `size` when it fits, larger on an axis where it does not (the stage then shows a
    /// window of it, see [`Placed::pan`]).
    pub extent: [f32; 2],
    pub nodes: Vec<PlacedNode>,
    pub edges: Vec<PlacedEdge>,
}

impl Placed {
    /// How far the stage moves the drawing up and left to show `focus`, and `also` where the room is for both: per axis nothing where
    /// the drawing fits the stage, else a window that holds what is shown, with the edges of the window across no box or chip where that
    /// can be had, and the nearest to the middle of what is shown among those. Whole points, so the text stays on pixels.
    pub fn pan(&self, focus: &[Rect], also: &[Rect]) -> [f32; 2] {
        let span = |rects: &mut dyn Iterator<Item = &Rect>, a: usize| rects.fold(None, |s: Option<(f32, f32)>, r| Some(s.map_or((r[a], r[a] + r[a + 2]), |(lo, hi)| (lo.min(r[a]), hi.max(r[a] + r[a + 2])))));
        let solids: Vec<Rect> = self.nodes.iter().map(|n| n.rect).chain(self.edges.iter().filter_map(|e| e.label.as_ref().map(|l| l.rect))).collect();
        let mut out = [0.0; 2];
        for (a, at) in out.iter_mut().enumerate() {
            let (view, whole) = (self.size[a], self.extent[a]);
            if whole <= view + 0.5 {
                continue;
            }
            let both = span(&mut focus.iter().chain(also), a);
            let only = span(&mut focus.iter(), a);
            let shown = match (both, only) {
                (Some(b), _) if b.1 - b.0 <= view - PAD => Some(b),
                (_, Some(o)) => Some(o),
                (b, None) => b,
            };
            let Some((lo, hi)) = shown else { continue };
            let want = ((lo + hi - view) / 2.0).clamp(0.0, whole - view).floor();
            let cuts = |o: f32| solids.iter().filter(|r| (r[a] < o && o < r[a] + r[a + 2]) || (r[a] < o + view && o + view < r[a] + r[a + 2])).count();
            // The windows that hold what is shown with a little room round it (or, with none, just hold it).
            let holding = |room: f32| ((hi + room - view).max(0.0).ceil() as i32, (lo - room).min(whole - view).floor() as i32);
            *at = [PAD / 2.0, 0.0]
                .into_iter()
                .map(holding)
                .find(|(first, last)| first <= last)
                .and_then(|(first, last)| (first..=last).map(|o| o as f32).min_by_key(|o| (cuts(*o), ((o - want).abs() * 4.0) as i32)))
                .unwrap_or(want);
        }
        out
    }

    /// How far the drawing can be moved up and left on each axis: nothing where it fits the stage, else how much larger than the stage it is.
    /// The stage's window then never leaves the drawing's extent (its padding is all round), so at either end of the range most of the
    /// stage still shows the drawing: it can never be moved out of sight (the tests hold at least 48 points of it in view).
    pub fn pan_max(&self) -> [f32; 2] {
        [0, 1].map(|a| if self.extent[a] <= self.size[a] + 0.5 { 0.0 } else { self.extent[a] - self.size[a] })
    }

    /// Whether the drawing is larger than the stage on either axis: the stage then scrolls, and has the pan keys, the drag and the affordance.
    pub fn scrolls(&self) -> bool {
        self.pan_max() != [0.0; 2]
    }

    /// Whether every one of `rects` lies whole in the window of the stage when the drawing is moved by `pan`.
    pub fn shows(&self, rects: &[Rect], pan: [f32; 2]) -> bool {
        within(rects, pan, self.size)
    }
}

/// `pan` held to what the drawing allows: from nothing to `max` ([`Placed::pan_max`]) on each axis.
pub fn clamp_pan(pan: [f32; 2], max: [f32; 2]) -> [f32; 2] {
    [0, 1].map(|a| pan[a].clamp(0.0, max[a]))
}

/// What the tests look a placed node or edge up by.
#[cfg(test)]
impl Placed {

}

/// A node's box and what is drawn in it.
pub struct NodeBox {
    /// The box at full scale: [`NODE_H`] high, and a line of the label taller for a second one.
    pub size: [f32; 2],
    pub lines: Vec<String>,
    pub cut: bool,
}

/// The longest line of a node's label, in characters.
pub const LABEL_CHARS: usize = ((NODE_MAX_W - 2.0 * NODE_PAD) / LABEL_ADV) as usize;
/// What a label's line is as tall as: the second line of a label makes the box this much taller.
pub const LABEL_LINE: f32 = 16.0;

/// A node's box: as wide as its longest line or its kind line needs, [`NODE_H`] high on the 8 point grid (a line of [`LABEL_LINE`]
/// more for a label of two lines), and the label as drawn.
pub fn node_box(node: &WNode) -> NodeBox {
    let wrapped = wrap::wrap(&node.label, LABEL_CHARS);
    let kind = kind_word(node.kind);
    let widest = wrapped.lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let inner = (widest as f32 * LABEL_ADV).max(kind.len() as f32 * SMALL_ADV + GLYPH_ROOM);
    let w = ((inner + 2.0 * NODE_PAD) / GRID).ceil() * GRID;
    let h = NODE_H + LABEL_LINE * (wrapped.lines.len() - 1) as f32;
    NodeBox { size: [w.clamp(NODE_MIN_W, NODE_MAX_W), (h / GRID).ceil() * GRID], lines: wrapped.lines, cut: wrapped.cut }
}

/// The word a node's kind is shown as.
pub fn kind_word(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::File => "file",
        NodeKind::Module => "module",
        NodeKind::Function => "function",
        NodeKind::Type => "type",
        NodeKind::Data => "data",
        NodeKind::Actor => "actor",
        NodeKind::External => "external",
        NodeKind::Test => "test",
        NodeKind::Config => "config",
    }
}

// ---- the layers ---------------------------------------------------------------------------------------------------

/// What takes a place in a rank: a node, a bend of an edge that spans ranks, or the chip of an edge's label.
#[derive(Clone, Copy)]
struct Item {
    node: Option<usize>,
    /// The edge whose label this is.
    label: Option<usize>,
}

/// An edge as the layers see it: its items from the lower rank to the higher.
struct Chain {
    edge: usize,
    items: Vec<usize>,
    /// The edge points from the higher rank to the lower: its line is drawn the other way round.
    reversed: bool,
}

struct Core {
    items: Vec<Item>,
    layers: Vec<Vec<usize>>,
    chains: Vec<Chain>,
    /// Edges from a node to itself: (edge, node).
    loops: Vec<(usize, usize)>,
}

fn dfs(u: usize, out: &[Vec<(usize, usize)>], state: &mut [u8], back: &mut [bool]) {
    state[u] = 1;
    for &(v, arc) in &out[u] {
        match state[v] {
            1 => back[arc] = true,
            0 => dfs(v, out, state, back),
            _ => {}
        }
    }
    state[u] = 2;
}

/// Ranks, dummies and the order inside the ranks, for `n` nodes and the edges `(from, to, edge index)` between them; `labelled[edge]`
/// says the edge has a label, which gets a rank of its own to sit in (see the bands below).
fn core(n: usize, edges: &[(usize, usize, usize)], labelled: &[bool]) -> Core {
    let arcs: Vec<(usize, usize, usize)> = edges.iter().copied().filter(|(a, b, _)| a != b).collect();
    let loops = edges.iter().filter(|(a, b, _)| a == b).map(|&(a, _, e)| (e, a)).collect();
    let mut out: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (i, &(a, b, _)) in arcs.iter().enumerate() {
        out[a].push((b, i));
    }
    let mut state = vec![0u8; n];
    let mut back = vec![false; arcs.len()];
    for u in 0..n {
        if state[u] == 0 {
            dfs(u, &out, &mut state, &mut back);
        }
    }
    // The graph without its back edges, as (low, high, arc).
    let dag: Vec<(usize, usize, usize)> = arcs.iter().enumerate().map(|(i, &(a, b, _))| if back[i] { (b, a, i) } else { (a, b, i) }).collect();
    let mut indeg = vec![0usize; n];
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b, _) in &dag {
        indeg[b] += 1;
        succ[a].push(b);
    }
    let sources: Vec<bool> = indeg.iter().map(|d| *d == 0).collect();
    let mut rank = vec![0usize; n];
    let mut left = indeg.clone();
    let mut ready: BTreeSet<usize> = (0..n).filter(|u| left[*u] == 0).collect();
    while let Some(u) = ready.pop_first() {
        for &v in &succ[u] {
            rank[v] = rank[v].max(rank[u] + 1);
            left[v] -= 1;
            if left[v] == 0 {
                ready.insert(v);
            }
        }
    }
    // A source sits next to its nearest successor, so its edges are short.
    for u in (0..n).rev() {
        if sources[u]
            && let Some(first) = succ[u].iter().map(|v| rank[*v]).min()
        {
            rank[u] = first - 1;
        }
    }
    let used: BTreeSet<usize> = rank.iter().copied().collect();
    let dense: HashMap<usize, usize> = used.iter().enumerate().map(|(i, r)| (*r, i)).collect();
    for r in &mut rank {
        *r = dense[r];
    }
    let height = used.len();
    let mut items: Vec<Item> = (0..n).map(|u| Item { node: Some(u), label: None }).collect();
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); height];
    for u in 0..n {
        layers[rank[u]].push(u);
    }
    let mut chains = Vec::with_capacity(dag.len());
    for &(a, b, arc) in &dag {
        let mut chain = vec![a];
        for layer in layers.iter_mut().take(rank[b]).skip(rank[a] + 1) {
            items.push(Item { node: None, label: None });
            layer.push(items.len() - 1);
            chain.push(items.len() - 1);
        }
        chain.push(b);
        chains.push(Chain { edge: arcs[arc].2, items: chain, reversed: back[arc] });
    }
    // A label has a place no box and no line is in: the gap in the middle of its edge gets a rank of its own, a band, between the ranks
    // it lies between. The chip is an item in it, and so is a bend of every other edge that crosses the gap (they pass the band side
    // by side with the chips, kept apart by the order and the spacing of the rank like anything else in one).
    let mut banded = vec![false; height.saturating_sub(1)];
    let mut label_gap: Vec<Option<usize>> = vec![None; chains.len()];
    for (ci, c) in chains.iter().enumerate() {
        if labelled.get(c.edge).copied().unwrap_or(false) {
            let (a, b) = (rank[c.items[0]], rank[c.items[c.items.len() - 1]]);
            let gap = a + (b - a - 1) / 2;
            label_gap[ci] = Some(gap);
            banded[gap] = true;
        }
    }
    let mut with_bands: Vec<Vec<usize>> = Vec::with_capacity(height + banded.iter().filter(|b| **b).count());
    let mut put = vec![0usize; chains.len()];
    for (r, layer) in layers.into_iter().enumerate() {
        with_bands.push(layer);
        if banded.get(r).copied().unwrap_or(false) {
            let mut band = Vec::new();
            for (ci, c) in chains.iter_mut().enumerate() {
                let (a, b) = (rank[c.items[0]], rank[c.items[c.items.len() - 1]]);
                if a <= r && r < b {
                    items.push(Item { node: None, label: (label_gap[ci] == Some(r)).then_some(c.edge) });
                    c.items.insert(r - a + 1 + put[ci], items.len() - 1);
                    put[ci] += 1;
                    band.push(items.len() - 1);
                }
            }
            with_bands.push(band);
        }
    }
    let mut core = Core { items, layers: with_bands, chains, loops };
    order(&mut core);
    core
}

fn crossings(layers: &[Vec<usize>], links: &[(usize, usize)], pos: &mut [usize]) -> usize {
    for layer in layers {
        for (i, &item) in layer.iter().enumerate() {
            pos[item] = i;
        }
    }
    let mut total = 0;
    for layer in &layers[..layers.len().saturating_sub(1)] {
        let at: Vec<(usize, usize)> = links.iter().filter(|(a, _)| layer.contains(a)).map(|&(a, b)| (pos[a], pos[b])).collect();
        for (i, x) in at.iter().enumerate() {
            for y in &at[i + 1..] {
                if (x.0 < y.0 && x.1 > y.1) || (x.0 > y.0 && x.1 < y.1) {
                    total += 1;
                }
            }
        }
    }
    total
}

/// Orders each rank by barycentre sweeps, keeping the order with the fewest crossings.
fn order(core: &mut Core) {
    let count = core.items.len();
    let mut up: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut down: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut links = Vec::new();
    for c in &core.chains {
        for w in c.items.windows(2) {
            up[w[1]].push(w[0]);
            down[w[0]].push(w[1]);
            links.push((w[0], w[1]));
        }
    }
    let mut pos = vec![0usize; count];
    let mut best = core.layers.clone();
    let mut best_cross = crossings(&best, &links, &mut pos);
    for sweep in 0..SWEEPS {
        if best_cross == 0 {
            break;
        }
        let ranks: Vec<usize> = if sweep % 2 == 0 { (1..core.layers.len()).collect() } else { (0..core.layers.len().saturating_sub(1)).rev().collect() };
        let toward = if sweep % 2 == 0 { &up } else { &down };
        for r in ranks {
            for layer in &core.layers {
                for (i, &item) in layer.iter().enumerate() {
                    pos[item] = i;
                }
            }
            let mut keyed: Vec<(f64, usize, usize)> = core.layers[r]
                .iter()
                .enumerate()
                .map(|(i, &item)| {
                    let nb = &toward[item];
                    let key = if nb.is_empty() { i as f64 } else { nb.iter().map(|n| pos[*n] as f64).sum::<f64>() / nb.len() as f64 };
                    (key, i, item)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            core.layers[r] = keyed.into_iter().map(|k| k.2).collect();
        }
        let cross = crossings(&core.layers, &links, &mut pos);
        if cross < best_cross {
            best_cross = cross;
            best = core.layers.clone();
        }
    }
    core.layers = best;
}

// ---- the geometry ---------------------------------------------------------------------------------------------------

/// Everything the geometry needs to know about the graph, whatever the direction.
struct Graph {
    sizes: Vec<[f32; 2]>,
    /// For each edge, the shapes its label can take (None: no label, or an edge with no room for one).
    labels: Vec<Option<Vec<Chip>>>,
    /// For each edge, its two nodes (None: an edge that is not drawn).
    ends: Vec<Option<(usize, usize)>>,
}

/// An edge as drawn: its index in the walkthrough's `edges`, the points of its line, and its label's box and shape.
type Line = (usize, Vec<[f32; 2]>, Option<(Rect, Chip)>);

/// A drawing before it is scaled into the box: coordinates from 0.
struct Drawing {
    dir: Dir,
    size: [f32; 2],
    nodes: Vec<Rect>,
    edges: Vec<Line>,
}

/// Where items of one rank go across the ranks: as near `desired` as the sizes and gaps allow, in order.
fn settle(sizes: &[f32], seps: &[f32], desired: &[f32]) -> Vec<f32> {
    let n = desired.len();
    let mut off = vec![0.0f32; n];
    for i in 1..n {
        off[i] = off[i - 1] + (sizes[i - 1] + sizes[i]) / 2.0 + seps[i - 1];
    }
    // Isotonic regression of desired - off: the least movement that keeps them in order.
    let mut blocks: Vec<(f32, usize)> = Vec::new();
    for i in 0..n {
        blocks.push((desired[i] - off[i], 1));
        while blocks.len() > 1 {
            let (b, a) = (blocks[blocks.len() - 1], blocks[blocks.len() - 2]);
            if a.0 / a.1 as f32 <= b.0 / b.1 as f32 {
                break;
            }
            blocks.truncate(blocks.len() - 2);
            blocks.push((a.0 + b.0, a.1 + b.1));
        }
    }
    let mut out = Vec::with_capacity(n);
    for (sum, count) in blocks {
        let mean = sum / count as f32;
        for _ in 0..count {
            out.push(mean + off[out.len()]);
        }
    }
    out
}

/// What the geometry settles first: where the items sit across the ranks, how thick each rank is and where the edges meet the boxes.
struct Skeleton {
    dir: Dir,
    lr: bool,
    /// Per item: its size along the ranks.
    along: Vec<f32>,
    cross: Vec<f32>,
    rank_of: HashMap<usize, usize>,
    thick: Vec<f32>,
    /// Where each chain meets an item: (item, the side after it, chain) to a position across the ranks.
    port: HashMap<(usize, bool, usize), f32>,
    /// Per edge: the shape its label is drawn in (None: it has none).
    chips: Vec<Option<Chip>>,
}

fn skeleton(core: &Core, g: &Graph, dir: Dir, sp: Spacing) -> Skeleton {
    let lr = dir == Dir::LeftRight;
    let count = core.items.len();
    let chips: Vec<Option<Chip>> = g.labels.iter().map(|shapes| shapes.as_deref().map(|s| labels::pick(s, lr).clone())).collect();
    // Along the ranks and across them: a box, or a chip, or a point.
    let (along, across): (Vec<f32>, Vec<f32>) = core
        .items
        .iter()
        .map(|it| {
            let size = it.node.map(|n| g.sizes[n]).or_else(|| it.label.and_then(|e| chips[e].as_ref().map(|c| c.size)));
            size.map_or((0.0, 0.0), |[w, h]| if lr { (w, h) } else { (h, w) })
        })
        .unzip();
    let sep_of = |a: usize, b: usize| if core.items[a].node.is_some() && core.items[b].node.is_some() { sp.node } else { DUMMY_SEP };
    let height = core.layers.len();
    let mut up: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut down: Vec<Vec<usize>> = vec![Vec::new(); count];
    for c in &core.chains {
        for w in c.items.windows(2) {
            up[w[1]].push(w[0]);
            down[w[0]].push(w[1]);
        }
    }
    // Across: packed, then moved toward the neighbours, down and up.
    let mut cross = vec![0.0f32; count];
    for layer in &core.layers {
        let mut cursor = 0.0;
        for (i, &it) in layer.iter().enumerate() {
            cross[it] = cursor + across[it] / 2.0;
            cursor += across[it] + layer.get(i + 1).map_or(0.0, |&n| sep_of(it, n));
        }
    }
    for round in 0..SETTLE * 2 {
        let ranks: Vec<usize> = if round % 2 == 0 { (1..height).collect() } else { (0..height.saturating_sub(1)).rev().collect() };
        let toward = if round % 2 == 0 { &up } else { &down };
        for r in ranks {
            let layer = &core.layers[r];
            let desired: Vec<f32> = layer.iter().map(|&it| if toward[it].is_empty() { cross[it] } else { toward[it].iter().map(|n| cross[*n]).sum::<f32>() / toward[it].len() as f32 }).collect();
            let sizes: Vec<f32> = layer.iter().map(|&it| across[it]).collect();
            let seps: Vec<f32> = layer.windows(2).map(|w| sep_of(w[0], w[1])).collect();
            for (&it, y) in layer.iter().zip(settle(&sizes, &seps, &desired)) {
                cross[it] = y;
            }
        }
    }
    let rank_of: HashMap<usize, usize> = core.layers.iter().enumerate().flat_map(|(r, l)| l.iter().map(move |&it| (it, r))).collect();
    let thick: Vec<f32> = core.layers.iter().map(|l| l.iter().map(|&it| along[it]).fold(0.0, f32::max)).collect();
    // Ports: where each chain meets a node, spread over the side it uses in the order of the other end.
    let mut ports: HashMap<(usize, bool), Vec<(f32, usize)>> = HashMap::new();
    for (ci, c) in core.chains.iter().enumerate() {
        let (first, last) = (c.items[0], *c.items.last().expect("a chain has items"));
        ports.entry((first, true)).or_default().push((cross[c.items[1]], ci));
        ports.entry((last, false)).or_default().push((cross[c.items[c.items.len() - 2]], ci));
    }
    let mut port: HashMap<(usize, bool, usize), f32> = HashMap::new();
    for ((it, after_side), list) in &mut ports {
        list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let k = list.len() as f32;
        for (j, (_, ci)) in list.iter().enumerate() {
            port.insert((*it, *after_side, *ci), cross[*it] - across[*it] / 2.0 + across[*it] * (j as f32 + 1.0) / (k + 1.0));
        }
    }
    Skeleton { dir, lr, along, cross, rank_of, thick, port, chips }
}

/// The chains that bend in `gap`, in the order of their lanes (the first lane is the nearest the lower rank) with the fewest
/// crossings. A chain is at `marks[chain][gap - first_rank[chain]]` across the ranks where it enters the gap and at the next where it
/// leaves; it runs along the ranks at the first, across them in its lane, then along them at the second.
fn order_lanes(list: &mut [usize], gap: usize, marks: &[Vec<f32>], first_rank: &[usize]) {
    let at = |ci: usize| (marks[ci][gap - first_rank[ci]], marks[ci][gap - first_rank[ci] + 1]);
    let inside = |v: f32, (a, b): (f32, f32)| v > a.min(b) + 0.5 && v < a.max(b) - 0.5;
    // If `a` has the lane before `b`'s: `a`'s run across meets `b`'s line where it enters, and `b`'s run meets `a`'s where it leaves.
    let cost = |a: usize, b: usize| {
        let (ca, na) = at(a);
        let (cb, nb) = at(b);
        u32::from(inside(cb, (ca, na))) + u32::from(inside(na, (cb, nb)))
    };
    list.sort_by(|a, b| {
        let (ma, mb) = ((at(*a).0 + at(*a).1) / 2.0, (at(*b).0 + at(*b).1) / 2.0);
        ma.total_cmp(&mb).then(a.cmp(b))
    });
    // Each swap lowers the crossings of one pair and no other, so this ends.
    loop {
        let mut moved = false;
        for i in 0..list.len().saturating_sub(1) {
            if cost(list[i + 1], list[i]) < cost(list[i], list[i + 1]) {
                list.swap(i, i + 1);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
}

/// Two runs of different lines on one row or column are moved apart until they are this far from each other.
const SEPARATE: f32 = 4.0;

/// Moves the run `run` of `line` (the points `run` and `run + 1`, which lie on one row or column) by `by` across itself: its two
/// neighbours get longer or shorter, and a run that leaves a box moves along the side of it, as far as the side goes. False when that
/// would turn a neighbour back on itself or leave the box's side.
fn shift_run(line: &mut [[f32; 2]], run: usize, axis: usize, by: f32, ends: (Option<Rect>, Option<Rect>)) -> bool {
    let (from, to) = (line[run][axis], line[run][axis] + by);
    let side = |r: Rect| to >= r[axis] + 4.0 && to <= r[axis] + r[axis + 2] - 4.0;
    if (run == 0 && !ends.0.is_none_or(side)) || (run + 2 == line.len() && !ends.1.is_none_or(side)) {
        return false;
    }
    for n in [run.checked_sub(1), Some(run + 2).filter(|n| *n < line.len())].into_iter().flatten() {
        let (before, after) = (line[n][axis] - from, line[n][axis] - to);
        if before * after <= 0.0 || after.abs() < 4.0 {
            return false;
        }
    }
    line[run][axis] = to;
    line[run + 1][axis] = to;
    true
}

/// Moves apart the runs of different lines that lie on one another: on one row or column, closer than [`SEPARATE`] and overlapping
/// along it (a port of a box and the straight run of a long edge past it can fall on one row). `ends` are each line's two boxes
/// (a self loop has none and stays where it is).
fn separate(lines: &mut [Vec<[f32; 2]>], nodes: &[Rect], ends: &[Option<(usize, usize)>]) {
    let boxes = |i: usize| ends[i].map_or((None, None), |(a, b)| (Some(nodes[a]), Some(nodes[b])));
    for _ in 0..64 {
        // The first two runs found on one another: (axis, line, run, line, run, which side of the first the second lies, how far apart).
        let mut found = None;
        'scan: for axis in 0..2 {
            let mut runs: Vec<(usize, usize, f32, f32, f32)> = Vec::new();
            for (li, l) in lines.iter().enumerate() {
                for (si, w) in l.windows(2).enumerate() {
                    if (w[0][axis] - w[1][axis]).abs() < 0.01 && (w[0][1 - axis] - w[1][1 - axis]).abs() > 0.5 {
                        runs.push((li, si, w[0][axis], w[0][1 - axis].min(w[1][1 - axis]), w[0][1 - axis].max(w[1][1 - axis])));
                    }
                }
            }
            for (i, a) in runs.iter().enumerate() {
                for b in &runs[i + 1..] {
                    if a.0 != b.0 && (a.2 - b.2).abs() < SEPARATE && a.3.max(b.3) + 0.5 < a.4.min(b.4) {
                        found = Some((axis, a.0, a.1, b.0, b.1, if b.2 >= a.2 { 1.0 } else { -1.0 }, SEPARATE - (a.2 - b.2).abs()));
                        break 'scan;
                    }
                }
            }
        }
        let Some((axis, la, ra, lb, rb, toward, short)) = found else { return };
        // The second moves away from the first; if it cannot, the first moves away from it; if neither can, they are left.
        let moved = (ends[lb].is_some() && shift_run(&mut lines[lb], rb, axis, toward * short, boxes(lb))) || (ends[la].is_some() && shift_run(&mut lines[la], ra, axis, -toward * short, boxes(la)));
        if !moved {
            return;
        }
    }
}

/// The geometry in one direction and spacing, from 0: the nodes, the line of each edge and the chip of each label.
fn arrange(core: &Core, g: &Graph, dir: Dir, sp: Spacing) -> Drawing {
    let sk = skeleton(core, g, dir, sp);
    let lr = sk.lr;
    let height = core.layers.len();
    let gaps = height.saturating_sub(1);
    let to_xy = |a: f32, c: f32| if lr { [a, c] } else { [c, a] };
    let first_rank: Vec<usize> = core.chains.iter().map(|c| sk.rank_of[&c.items[0]]).collect();
    // Where each chain is across the ranks: at its source's port, at each bend item and at its target's port.
    let marks: Vec<Vec<f32>> = core
        .chains
        .iter()
        .enumerate()
        .map(|(ci, c)| {
            let last = c.items.len() - 1;
            (0..=last).map(|j| if j == 0 { sk.port[&(c.items[0], true, ci)] } else if j == last { sk.port[&(c.items[last], false, ci)] } else { sk.cross[c.items[j]] }).collect()
        })
        .collect();
    // The chains that bend in each gap take a lane each; the others pass straight through.
    let mut bends: Vec<Vec<usize>> = vec![Vec::new(); gaps];
    for (ci, m) in marks.iter().enumerate() {
        for j in 0..m.len() - 1 {
            if (m[j] - m[j + 1]).abs() > STRAIGHT {
                bends[first_rank[ci] + j].push(ci);
            }
        }
    }
    for (gap, list) in bends.iter_mut().enumerate() {
        order_lanes(list, gap, &marks, &first_rank);
    }
    // Along: the ranks, one after another. A gap is as wide as its lanes need, and a band (the rank a label sits in) is as thick as its
    // widest chip; the gaps either side of one are half the usual, a line goes into and comes out of a chip, not out of a box.
    let band: Vec<bool> = core.layers.iter().map(|l| l.iter().all(|&it| core.items[it].node.is_none())).collect();
    let mut start = vec![0.0f32; height];
    let mut room = vec![0.0f32; gaps];
    let margins: Vec<(f32, f32)> = (0..gaps).map(|r| (LEAVE, if band[r + 1] { LEAVE } else { ARRIVE })).collect();
    for r in 0..gaps {
        let n = bends[r].len();
        let need = if n == 0 { 0.0 } else { (n - 1) as f32 * LANE + margins[r].0 + margins[r].1 };
        room[r] = (if band[r] || band[r + 1] { sp.rank / 2.0 } else { sp.rank }).max(need);
        start[r + 1] = start[r] + sk.thick[r] + room[r];
    }
    let centre = |it: usize| start[sk.rank_of[&it]] + sk.thick[sk.rank_of[&it]] / 2.0;
    let (after, before) = (|it: usize| centre(it) + sk.along[it] / 2.0, |it: usize| centre(it) - sk.along[it] / 2.0);
    // Lanes: the lanes of a gap are spread over it, a chip's height apart when there is room for that.
    let mut lane: HashMap<(usize, usize), f32> = HashMap::new();
    for (gap, list) in bends.iter().enumerate() {
        let n = list.len();
        let free = room[gap] - margins[gap].0 - margins[gap].1;
        let pitch = if n > 1 { (free / (n - 1) as f32).clamp(LANE, PITCH) } else { 0.0 };
        let first = start[gap] + sk.thick[gap] + margins[gap].0 + (free - pitch * n.saturating_sub(1) as f32).max(0.0) / 2.0;
        for (k, &ci) in list.iter().enumerate() {
            lane.insert((gap, ci), first + k as f32 * pitch);
        }
    }
    let mut nodes: Vec<Rect> = vec![[0.0; 4]; g.sizes.len()];
    for (it, item) in core.items.iter().enumerate() {
        if let Some(n) = item.node {
            let [w, h] = g.sizes[n];
            let [x, y] = to_xy(centre(it), sk.cross[it]);
            nodes[n] = [x - w / 2.0, y - h / 2.0, w, h];
        }
    }
    let mut lines: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut edge_of: Vec<usize> = Vec::new();
    let mut ends: Vec<Option<(usize, usize)>> = Vec::new();
    let mut chips: Vec<Option<(Rect, Chip)>> = Vec::new();
    for (ci, c) in core.chains.iter().enumerate() {
        let span = c.items.len() - 1;
        let (first, last) = (c.items[0], c.items[span]);
        let mut pts = vec![to_xy(after(first), marks[ci][0])];
        for j in 0..span {
            let gap = first_rank[ci] + j;
            let at = lane.get(&(gap, ci)).copied().unwrap_or(start[gap] + sk.thick[gap] + room[gap] / 2.0);
            pts.push(to_xy(at, marks[ci][j]));
            pts.push(to_xy(at, marks[ci][j + 1]));
        }
        pts.push(to_xy(before(last), marks[ci][span]));
        let mut pts = tidy(pts);
        if c.reversed {
            pts.reverse();
        }
        lines.push(pts);
        edge_of.push(c.edge);
        let (a, b) = (core.items[first].node, core.items[last].node);
        ends.push(a.zip(b).map(|(a, b)| if c.reversed { (b, a) } else { (a, b) }));
        // The chip: in the band of the gap in the middle of the edge, with the line through it.
        let chip = c.items.iter().find(|&&it| core.items[it].label == Some(c.edge)).and_then(|&it| {
            let chip = sk.chips[c.edge].clone()?;
            let [x, y] = to_xy(centre(it), sk.cross[it]);
            Some(([x - chip.size[0] / 2.0, y - chip.size[1] / 2.0, chip.size[0], chip.size[1]], chip))
        });
        chips.push(chip);
    }
    for &(edge, n) in &core.loops {
        let [x, y, w, _] = nodes[n];
        // A second loop on the same node goes round the first.
        let k = core.loops.iter().take_while(|(e, _)| *e != edge).filter(|(_, m)| *m == n).count() as f32 * 8.0;
        lines.push(vec![[x + w - 24.0 - k, y], [x + w - 24.0 - k, y - LOOP - k], [x + w + LOOP + k, y - LOOP - k], [x + w + LOOP + k, y + 16.0], [x + w, y + 16.0]]);
        edge_of.push(edge);
        ends.push(None);
        chips.push(None);
    }
    separate(&mut lines, &nodes, &ends);
    let mut edges: Vec<Line> = lines.into_iter().zip(chips).enumerate().map(|(i, (pts, chip))| (edge_of[i], pts, chip)).collect();
    edges.sort_by_key(|e| e.0);
    // Everything inside, from 0.
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    let mut take = |x: f32, y: f32| {
        lo = [lo[0].min(x), lo[1].min(y)];
        hi = [hi[0].max(x), hi[1].max(y)];
    };
    for r in &nodes {
        take(r[0], r[1]);
        take(r[0] + r[2], r[1] + r[3]);
    }
    for (_, pts, label) in &edges {
        for p in pts {
            take(p[0], p[1]);
        }
        if let Some((r, _)) = label {
            take(r[0], r[1]);
            take(r[0] + r[2], r[1] + r[3]);
        }
    }
    let shift = |p: [f32; 2]| [p[0] - lo[0], p[1] - lo[1]];
    Drawing {
        dir: sk.dir,
        size: [hi[0] - lo[0], hi[1] - lo[1]],
        nodes: nodes.iter().map(|r| [r[0] - lo[0], r[1] - lo[1], r[2], r[3]]).collect(),
        edges: edges.into_iter().map(|(e, pts, label)| (e, pts.into_iter().map(shift).collect(), label.map(|(r, t)| ([r[0] - lo[0], r[1] - lo[1], r[2], r[3]], t)))).collect(),
    }
}

/// A polyline without repeated points and without a middle point on a straight run.
fn tidy(points: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    let mut out: Vec<[f32; 2]> = Vec::with_capacity(points.len());
    for p in points {
        if out.last().is_some_and(|q| (q[0] - p[0]).abs() < 0.01 && (q[1] - p[1]).abs() < 0.01) {
            continue;
        }
        while out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let straight = ((a[0] - b[0]).abs() < 0.01 && (b[0] - p[0]).abs() < 0.01) || ((a[1] - b[1]).abs() < 0.01 && (b[1] - p[1]).abs() < 0.01);
            if !straight {
                break;
            }
            out.pop();
        }
        out.push(p);
    }
    out
}

/// The corners of the arrowhead of a line that ends at `points.last()`, pointing along its last run.
pub fn arrow(points: &[[f32; 2]]) -> [[f32; 2]; 3] {
    let tip = *points.last().unwrap_or(&[0.0, 0.0]);
    let from = points.iter().rev().find(|p| (p[0] - tip[0]).abs() > 0.01 || (p[1] - tip[1]).abs() > 0.01).copied().unwrap_or([tip[0] - 1.0, tip[1]]);
    let len = ((tip[0] - from[0]).powi(2) + (tip[1] - from[1]).powi(2)).sqrt().max(0.001);
    let (ux, uy) = ((tip[0] - from[0]) / len, (tip[1] - from[1]) / len);
    let base = [tip[0] - ux * HEAD_LEN, tip[1] - uy * HEAD_LEN];
    [tip, [base[0] - uy * HEAD_HALF, base[1] + ux * HEAD_HALF], [base[0] + uy * HEAD_HALF, base[1] - ux * HEAD_HALF]]
}

/// What both [`layout`] and [`needs`] start from: the nodes that are placed (the first of each id), their boxes, the graph and its ranks.
struct Prepared {
    kept: Vec<usize>,
    boxes: Vec<NodeBox>,
    graph: Graph,
    core: Core,
}

fn prepare(nodes: &[WNode], edges: &[WEdge]) -> Option<Prepared> {
    let mut ids: HashMap<&str, usize> = HashMap::new();
    let mut kept: Vec<usize> = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        if !ids.contains_key(n.id.as_str()) {
            ids.insert(n.id.as_str(), kept.len());
            kept.push(i);
        }
    }
    if kept.is_empty() {
        return None;
    }
    let boxes: Vec<NodeBox> = kept.iter().map(|&i| node_box(&nodes[i])).collect();
    let ends: Vec<Option<(usize, usize)>> = edges.iter().map(|e| Some((*ids.get(e.from.as_str())?, *ids.get(e.to.as_str())?))).collect();
    let labels: Vec<Option<Vec<Chip>>> = edges
        .iter()
        .zip(&ends)
        .map(|(e, end)| {
            // A self loop has no room for its label.
            end.filter(|(a, b)| a != b)?;
            let shapes = labels::variants(e.label.as_deref()?);
            (!shapes.is_empty()).then_some(shapes)
        })
        .collect();
    let graph = Graph { sizes: boxes.iter().map(|b| b.size).collect(), labels, ends };
    let links: Vec<(usize, usize, usize)> = graph.ends.iter().enumerate().filter_map(|(i, e)| e.map(|(a, b)| (a, b, i))).collect();
    let labelled: Vec<bool> = graph.labels.iter().map(Option::is_some).collect();
    let core = core(kept.len(), &links, &labelled);
    Some(Prepared { kept, boxes, graph, core })
}

/// How tall a stage `width` points wide has to be for the drawing to be shown whole at its own size (see [`Need`]):
/// the arrangement [`layout`] picks in a stage `cap` points tall (the tallest the stage will be of its own accord) and the scale it is
/// drawn at there (never under [`MIN_SCALE`]), cut to 1. A smaller stage of exactly that height picks the same arrangement at
/// that scale, so the stage is no taller than the drawing it holds until the excerpt under it is short and gives it more room; a drawing that does not fit even
/// `cap` high is drawn at [`MIN_SCALE`] and its need is more than `cap`, which the caller cuts (the stage then scrolls). It depends on the
/// width and the cap and not on the stage's own height, so the layout around the stage does not chase itself. Nothing to draw needs nothing.
pub fn needs(nodes: &[WNode], edges: &[WEdge], width: f32, cap: f32) -> Need {
    let Some(p) = prepare(nodes, edges) else { return Need::default() };
    let (fit, d) = choose(&p, [width, cap]);
    let scale = scale_in(fit, d.size, [width, cap], UPSCALE_MAX);
    let padding = 2.0 * (PAD + 1.0);
    Need { full: d.size[1] * scale.min(1.0) + padding }
}

/// How many times its natural size a drawing `natural` points big is drawn in a stage `size`, `fit` being how many times it fits the room inside the padding:
/// one that has to shrink goes down to [`MIN_SCALE`] (and pans from there); one that fits is drawn up to `max` times, never so large that it is more than
/// [`FILL`] of the stage across or down, and never under 1 (a drawing that already fills the stage is drawn as it is).
fn scale_in(fit: f32, natural: [f32; 2], size: [f32; 2], max: f32) -> f32 {
    if fit < 1.0 {
        return fit.max(MIN_SCALE);
    }
    max.min(FILL * size[0] / natural[0].max(1.0)).min(FILL * size[1] / natural[1].max(1.0)).max(1.0)
}

/// The arrangement that suits a stage `size`: the first that fits at its own size, else the one that fits best, and how well it fits.
fn choose(p: &Prepared, size: [f32; 2]) -> (f32, Drawing) {
    let room = [(size[0] - 2.0 * (PAD + 1.0)).max(1.0), (size[1] - 2.0 * (PAD + 1.0)).max(1.0)];
    let mut best: Option<(f32, Drawing)> = None;
    for (dir, sp) in CANDIDATES {
        let drawing = arrange(&p.core, &p.graph, dir, sp);
        let fit = (room[0] / drawing.size[0].max(1.0)).min(room[1] / drawing.size[1].max(1.0));
        let better = best.as_ref().is_none_or(|(s, _)| fit > *s);
        if better {
            best = Some((fit, drawing));
        }
        if fit >= 1.0 {
            break;
        }
    }
    best.expect("a candidate")
}

/// Places every node and edge of a walkthrough in `size` (`[width, height]`, in points), with [`PAD`] of padding: left to
/// right, or top to bottom when that fits better; a drawing that fits is drawn up to `max` times its size, one that does
/// not shrinks to [`MIN_SCALE`] and no further (see [`Placed::extent`]). Edges to a node that does not exist are left out, and a
/// node named twice is placed once (the first).
pub fn layout(nodes: &[WNode], edges: &[WEdge], size: [f32; 2], max: f32) -> Placed {
    let Some(prepared) = prepare(nodes, edges) else {
        return Placed { dir: Dir::LeftRight, scale: 1.0, max, size, extent: size, nodes: Vec::new(), edges: Vec::new() };
    };
    let (fit, d) = choose(&prepared, size);
    let Prepared { kept, boxes, graph, .. } = prepared;
    let scale = scale_in(fit, d.size, size, max);
    // Centred where it fits; where it does not the padding is all round it and the stage shows a window of it.
    let drawn = [d.size[0] * scale, d.size[1] * scale];
    let extent = [size[0].max(drawn[0] + 2.0 * (PAD + 1.0)), size[1].max(drawn[1] + 2.0 * (PAD + 1.0))];
    // The drawing as it lands on whole points is what is centred, so the room either side of it differs by a point at the most.
    let (dx, dy) = (((extent[0] - drawn[0].round()) / 2.0).floor(), ((extent[1] - drawn[1].round()) / 2.0).floor());
    let at = |v: f32, o: f32| (o + v * scale).round();
    let rect = |r: Rect| [at(r[0], dx), at(r[1], dy), at(r[0] + r[2], dx) - at(r[0], dx), at(r[1] + r[3], dy) - at(r[1], dy)];
    let snap = |p: [f32; 2]| [(dx + p[0] * scale).floor() + 0.5, (dy + p[1] * scale).floor() + 0.5];
    let placed: Vec<PlacedNode> = kept
        .iter()
        .enumerate()
        .map(|(k, &i)| PlacedNode { index: i, id: nodes[i].id.clone(), kind: nodes[i].kind, lines: boxes[k].lines.clone(), cut: boxes[k].cut, rect: rect(d.nodes[k]), size: boxes[k].size })
        .collect();
    let placed_edges = d
        .edges
        .into_iter()
        .filter_map(|(index, points, label)| {
            let (from, to) = graph.ends[index]?;
            let points: Vec<[f32; 2]> = points.into_iter().map(snap).collect();
            let head = arrow(&points);
            let label = label.map(|(r, chip)| PlacedLabel { text: chip.lines.join(" "), lines: chip.lines, rect: rect(r), size: chip.size });
            Some(PlacedEdge { index, from, to, points, head, label })
        })
        .collect();
    Placed { dir: d.dir, scale, max, size, extent, nodes: placed, edges: placed_edges }
}

// ---- drawing a step ----------------------------------------------------------------------------------------------------

/// What [`draw`] shows of a placed walkthrough: which step, and how far along its narration.
pub struct Frame<'a> {
    pub walkthrough: &'a Walkthrough,
    pub plan: &'a Plan,
    pub step: usize,
    /// Seconds into the step's narration at 1x.
    pub t: f64,
    /// The length of that narration.
    pub total: f64,
    /// The step is playing or has been played into: its edges draw in along the narration. Otherwise it is at rest at its start
    /// and its edges are whole.
    pub playing: bool,
}

impl Frame<'_> {
    /// How far of 0 to 1 edge `index` is drawn: its window of the narration while the step plays, whole otherwise and for an
    /// edge of an earlier step; nothing for one that is not shown yet.
    pub fn drawn(&self, index: usize) -> f64 {
        match self.plan.edge(self.step, index) {
            EdgeState::Hidden => 0.0,
            EdgeState::Past => 1.0,
            EdgeState::Active if !self.playing => reveal::AT_REST,
            EdgeState::Active => {
                let edges = self.plan.edges_of(self.step);
                let windows = reveal::windows(edges.len(), self.total);
                edges.iter().position(|e| *e == index).map_or(1.0, |k| reveal::eased(reveal::progress(windows[k], self.t)))
            }
        }
    }

    /// Whether any edge of the step is in the middle of drawing at the moment: the frame changes with the clock.
    pub fn is_drawing(&self) -> bool {
        self.playing && self.plan.edges_of(self.step).iter().any(|e| self.drawn(*e) > 0.0 && self.drawn(*e) < 1.0)
    }
}

/// The line of an edge as a path: its runs, the corners rounded, ending [`HEAD_LEN`] short of the tip (the arrowhead is
/// there).
fn path_of(points: &[[f32; 2]]) -> Path {
    const CORNER: f32 = 8.0;
    let mut pts: Vec<[f32; 2]> = points.to_vec();
    if let [.., a, b] = pts[..] {
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let cut = (HEAD_LEN - 1.0).min(len);
        if len > 0.0 {
            let n = pts.len();
            pts[n - 1] = [b[0] - (b[0] - a[0]) / len * cut, b[1] - (b[1] - a[1]) / len * cut];
        }
    }
    let Some(&first) = pts.first() else { return Path::new() };
    let mut path = Path::new().move_to(first);
    for i in 1..pts.len() {
        if i + 1 == pts.len() {
            path = path.line_to(pts[i]);
            break;
        }
        let (a, p, b) = (pts[i - 1], pts[i], pts[i + 1]);
        let (la, lb) = (((p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2)).sqrt(), ((b[0] - p[0]).powi(2) + (b[1] - p[1]).powi(2)).sqrt());
        let r = CORNER.min(la / 2.0).min(lb / 2.0);
        if r <= 0.0 {
            path = path.line_to(p);
            continue;
        }
        let into = [p[0] - (p[0] - a[0]) / la * r, p[1] - (p[1] - a[1]) / la * r];
        let out = [p[0] + (b[0] - p[0]) / lb * r, p[1] + (b[1] - p[1]) / lb * r];
        path = path.line_to(into).quad_to(p, out);
    }
    path
}

/// `e` with its box `rect` and the size it is built at, drawn `scale` times that about its centre.
fn placed(e: El, rect: Rect, size: [f32; 2], scale: f32) -> El {
    let (cx, cy) = (rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0);
    let e = e.absolute(cx - size[0] / 2.0, cy - size[1] / 2.0).size(size[0], size[1]);
    if (scale - 1.0).abs() > 0.001 { e.scale(scale) } else { e }
}

/// How the stage frames a step of a drawing that fits it: the drawing is placed once for the whole walkthrough, so at an early step the nodes that have
/// come in are a part of it, with the room of the ones that have not. The stage draws the whole `zoom` times larger (about its middle) and moves it by
/// `shift` points, so that what is shown is centred, and as large as `max` (counted from the scale it is placed at) and [`FILL`] of the stage allow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framing {
    pub zoom: f32,
    pub shift: [f32; 2],
}

impl Framing {
    pub const NONE: Framing = Framing { zoom: 1.0, shift: [0.0; 2] };
}

/// The box of what step `f.step` shows (its nodes, the lines and labels of its edges), in the drawing's own points.
pub fn shown(p: &Placed, f: &Frame) -> Option<Rect> {
    let step = f.walkthrough.steps.get(f.step)?;
    let mut boxes: Vec<Rect> = p.nodes.iter().filter(|n| f.plan.node(step, f.step, &n.id) != NodeState::Hidden).map(|n| n.rect).collect();
    for e in p.edges.iter().filter(|e| f.plan.edge(f.step, e.index) != EdgeState::Hidden) {
        boxes.extend(e.label.as_ref().map(|l| l.rect));
        let span = |a: usize| e.points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), q| (lo.min(q[a]), hi.max(q[a])));
        if !e.points.is_empty() {
            boxes.push([span(0).0, span(1).0, span(0).1 - span(0).0, span(1).1 - span(1).0]);
        }
    }
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for r in &boxes {
        for a in 0..2 {
            lo[a] = lo[a].min(r[a]);
            hi[a] = hi[a].max(r[a] + r[a + 2]);
        }
    }
    (!boxes.is_empty()).then(|| [lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]])
}

/// The framing of step `f.step` in `p`: none where the drawing is larger than the stage (it scrolls then, see [`crate::pan`]) or nothing is shown.
pub fn framing(p: &Placed, f: &Frame) -> Framing {
    let Some(b) = shown(p, f).filter(|_| !p.scrolls()) else { return Framing::NONE };
    let most = (p.max / p.scale).max(1.0);
    let zoom = most.min(FILL * p.size[0] / b[2].max(1.0)).min(FILL * p.size[1] / b[3].max(1.0)).max(1.0);
    let shift = [0, 1].map(|a| (-zoom * (b[a] + b[a + 2] / 2.0 - p.extent[a] / 2.0)).round());
    Framing { zoom, shift }
}

/// The diagram of step `f.step` over `p`: the nodes that have been introduced (a node not yet shown is absent), the earlier
/// ones dim and the step's focus lit; the step's edges drawn along their paths as far as the narration has got, the earlier
/// ones as hairlines, an edge's label with it. An element of the size of `p.extent`, in flow: the stage shows it whole when the
/// drawing fits, and a scroll viewport over it when the drawing is larger (see [`crate::pan`]).
pub fn draw(p: &Placed, f: &Frame, k: &Kit) -> El {
    let c = &k.c;
    let walkthrough = f.walkthrough;
    let Some(step) = walkthrough.steps.get(f.step) else { return el().key("diagram") };
    let mono = rundr_ui::tokens::ty::MONO_NODE;
    let small = rundr_ui::tokens::ty::MONO;
    let mut stage = el().key("diagram").size(p.extent[0], p.extent[1]);
    // The lines first, then the chips over them (a chip hides the line of its own edge and no other), then the boxes.
    let mut chips: Vec<El> = Vec::new();
    for e in &p.edges {
        let state = f.plan.edge(f.step, e.index);
        if state == EdgeState::Hidden {
            continue;
        }
        let drawn = f.drawn(e.index) as f32;
        // An edge is lit only when both its ends are: a dim node's edge goes dim with it (a lit line out of a grey box says the box is part of this step).
        let ends_lit = [e.from, e.to].iter().all(|i| f.plan.node(step, f.step, &p.nodes[*i].id) == NodeState::Lit);
        let active = state == EdgeState::Active && ends_lit;
        let (width, color) = if active { (1.5, c.icon_accent) } else { (1.0, c.border_strong) };
        let mut shape = Shape::new().stroke_path(&path_of(&e.points), width, LineCap::Round, color);
        shape = shape.fill(e.head.to_vec(), color);
        let (from, to) = (&p.nodes[e.from].id, &p.nodes[e.to].id);
        let said = format!("{from} to {to}: {}, drawn {drawn:.2}", if active { "this step" } else { "earlier" });
        stage = stage.child(canvas(shape.trimmed(0.0, drawn)).key(format!("edge-{}", e.index)).absolute(0.0, 0.0).size(p.extent[0], p.extent[1]).label(said));
        if let Some(label) = &e.label {
            // The label comes in over the second half of the drawing.
            let shown = ((drawn - 0.5) / 0.5).clamp(0.0, 1.0);
            let mut chip = col().key(format!("edge-label-{}", e.index)).items_center().justify_center().radius(k.radius.sm).fill(c.bg_base).line(if active { c.border_base } else { c.border_muted }).opacity(shown);
            for line in &label.lines {
                chip = chip.child(text(line.clone()).font(small).color(if active { c.text_base } else { c.text_muted }).single_line());
            }
            chips.push(placed(chip, label.rect, label.size, p.scale));
        }
    }
    for chip in chips {
        stage = stage.child(chip);
    }
    let enter = rundr_ui::motion::transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()).springs(SpringPair::new(k.motion.overlay, k.motion.overlay)));
    for n in &p.nodes {
        let state = f.plan.node(step, f.step, &n.id);
        if state == NodeState::Hidden {
            continue;
        }
        let lit = state == NodeState::Lit;
        let wnode = &walkthrough.nodes[n.index];
        let (label_c, kind_c, glyph_c, border, fill) = if lit { (c.text_base, c.text_muted, c.icon_accent, c.icon_accent, c.layer_01) } else { (c.text_muted, c.text_muted, c.icon_faint, c.border_base, c.bg_base) };
        let [w, h] = n.size;
        let mut body = el().key(format!("node-{}", n.id)).radius(k.radius.md).clip_rounded(k.radius.md).fill(fill).line(border).motion(k.motion.control).transition(enter);
        if lit {
            body = body.child(el().key("bar").absolute(0.0, 0.0).size(2.0, h).fill(c.icon_accent).a11y_hidden());
        }
        body = body
            .child(text(kind_word(n.kind)).key("kind").font(small).color(kind_c).single_line().absolute(NODE_PAD, 6.0))
            .child(icon(kind_icon(n.kind), 14.0).key("glyph").color(glyph_c).absolute(w - NODE_PAD - 14.0 + 2.0, 7.0).a11y_hidden())
            .child(text(n.lines[0].clone()).key("label").font(mono).color(label_c).single_line().absolute(NODE_PAD, 25.0));
        if let Some(second) = n.lines.get(1) {
            body = body.child(text(second.clone()).key("label-2").font(mono).color(label_c).single_line().absolute(NODE_PAD, 25.0 + LABEL_LINE));
        }
        let said = format!("{}, {}, {}", wnode.label, kind_word(n.kind), if lit { "lit" } else { "dim" });
        let mut body = body.label(said).role("group");
        if let Some(detail) = wnode.detail.as_deref().filter(|d| !d.trim().is_empty()) {
            body = body.help(format!("{}: {detail}", wnode.label));
        } else if n.cut {
            body = body.help(wnode.label.clone());
        }
        stage = stage.child(placed(body, n.rect, [w, h], p.scale));
    }
    let framing = framing(p, f);
    if framing != Framing::NONE {
        let spring = k.motion.disclosure;
        stage = stage.scale(framing.zoom).scale_motion(spring).offset(framing.shift[0], framing.shift[1]).offset_motion(spring);
    }
    // The figure is the player's own choreography: its nodes rise in and its framing moves while what is around it lands at once.
    rundr_ui::motion::animated(stage, rundr_ui::motion::Reason::Player)
}

/// Whether every one of `rects` lies whole in a window `view` points big when the drawing is moved by `pan` (half a point of give).
pub fn within(rects: &[Rect], pan: [f32; 2], view: [f32; 2]) -> bool {
    rects.iter().all(|r| (0..2).all(|a| r[a] >= pan[a] - 0.5 && r[a] + r[a + 2] <= pan[a] + view[a] + 0.5))
}

/// The nodes the stage shows for step `f.step`: its focus (the lit ones), or where it has none what has been introduced so far.
pub fn focus_of(p: &Placed, f: &Frame) -> Vec<Rect> {
    let Some(step) = f.walkthrough.steps.get(f.step) else { return Vec::new() };
    let state = |n: &PlacedNode| f.plan.node(step, f.step, &n.id);
    let focus: Vec<Rect> = p.nodes.iter().filter(|n| state(n) == NodeState::Lit).map(|n| n.rect).collect();
    if focus.is_empty() { p.nodes.iter().filter(|n| state(n) != NodeState::Hidden).map(|n| n.rect).collect() } else { focus }
}

/// How far the stage moves the drawing up and left at step `f.step` to show [`focus_of`] it (and the ends of the edges it draws, where the
/// stage has room for both): the pan a step arrives at, and `0` goes back to.
pub fn pan_of(p: &Placed, f: &Frame) -> [f32; 2] {
    if f.walkthrough.steps.get(f.step).is_none() {
        return [0.0; 2];
    }
    let ends: Vec<Rect> = p.edges.iter().filter(|e| f.plan.edge(f.step, e.index) == EdgeState::Active).flat_map(|e| [p.nodes[e.from].rect, p.nodes[e.to].rect]).collect();
    p.pan(&focus_of(p, f), &ends)
}

mod labels;
#[cfg(test)]
mod tests;
mod wrap;

/// The glyph in the corner of a node of `kind`: OpenCode's icon where it has one of that meaning, rundr's own where not.
fn kind_icon(kind: NodeKind) -> &'static Icon {
    use rune_theme_opencode::icons as ic;
    match kind {
        NodeKind::File => &ic::FILE_DOCUMENT,
        NodeKind::Module => &rundr_ui::icons::KIND_MODULE,
        NodeKind::Function => &rundr_ui::icons::KIND_FUNCTION,
        NodeKind::Type => &ic::CODE,
        NodeKind::Data => &rundr_ui::icons::KIND_DATA,
        NodeKind::Actor => &rundr_ui::icons::KIND_ACTOR,
        NodeKind::External => &ic::OUTLINE_SQUARE_ARROW,
        NodeKind::Test => &ic::CHECK,
        NodeKind::Config => &ic::SLIDERS,
    }
}
