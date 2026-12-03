//! Which parts of the diagram show at which step, pure. The layout never changes between steps ([`super::diagram`]); only
//! these states do. Port of `tools/explain-mr/src/renderer/walkthrough/reveal.ts`, with the times in seconds.
//!
//! A node enters at the first step that focuses it or draws an edge to it; an edge enters at the first step that lists it.
//! What no step ever names joins quietly: a node at the last step, an edge once both its ends show.

use rundr_explain::model::{Step, WEdge, WNode};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeState {
    /// Not introduced yet: absent.
    Hidden,
    /// Introduced at an earlier step (or this one) and not in focus.
    Dim,
    /// In this step's focus.
    Lit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeState {
    Hidden,
    /// Drawn at an earlier step: stays as a hairline.
    Past,
    /// One of this step's edges: draws in along the narration.
    Active,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Per node id: the first step that shows it.
    node_at: HashMap<String, usize>,
    /// Per edge (index into the walkthrough's `edges`): the first step that shows it.
    edge_at: Vec<usize>,
    /// Per step: the edges it draws, as indices into the walkthrough's `edges`, in drawing order.
    step_edges: Vec<Vec<usize>>,
}

pub fn plan(nodes: &[WNode], edges: &[WEdge], steps: &[Step]) -> Plan {
    let last = steps.len().saturating_sub(1);
    let mut node_at: HashMap<String, usize> = HashMap::new();
    let mut edge_listed: Vec<Option<usize>> = vec![None; edges.len()];
    let mut step_edges = Vec::with_capacity(steps.len());
    for (at, step) in steps.iter().enumerate() {
        let mut drawn: Vec<usize> = Vec::new();
        for (from, to) in &step.edges {
            // The first edge that matches and is not already one of this step's: two listings of one pair draw two parallel edges.
            let Some(i) = edges.iter().enumerate().position(|(i, e)| e.from == *from && e.to == *to && !drawn.contains(&i)) else { continue };
            drawn.push(i);
            edge_listed[i].get_or_insert(at);
        }
        for id in &step.focus {
            node_at.entry(id.clone()).or_insert(at);
        }
        for &i in &drawn {
            node_at.entry(edges[i].from.clone()).or_insert(at);
            node_at.entry(edges[i].to.clone()).or_insert(at);
        }
        step_edges.push(drawn);
    }
    for node in nodes {
        node_at.entry(node.id.clone()).or_insert(last);
    }
    let edge_at = edges.iter().enumerate().map(|(i, e)| edge_listed[i].unwrap_or_else(|| node_at.get(&e.from).copied().unwrap_or(last).max(node_at.get(&e.to).copied().unwrap_or(last)))).collect();
    Plan { node_at, edge_at, step_edges }
}

impl Plan {

    /// The edges step `step` draws, in drawing order.
    pub fn edges_of(&self, step: usize) -> &[usize] {
        self.step_edges.get(step).map_or(&[], Vec::as_slice)
    }

    pub fn node(&self, step: &Step, at: usize, id: &str) -> NodeState {
        if self.node_at.get(id).is_none_or(|first| *first > at) {
            NodeState::Hidden
        } else if step.focus.iter().any(|f| f == id) {
            NodeState::Lit
        } else {
            NodeState::Dim
        }
    }

    pub fn edge(&self, at: usize, i: usize) -> EdgeState {
        if self.edges_of(at).contains(&i) {
            EdgeState::Active
        } else if self.edge_at.get(i).is_some_and(|first| *first <= at) {
            EdgeState::Past
        } else {
            EdgeState::Hidden
        }
    }
}

/// When one of a step's edges draws, in seconds of the narration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub start: f64,
    pub end: f64,
}

/// A step's edges draw one after another between these two points of its narration.
const DRAW_FROM: f64 = 0.15;
const DRAW_SPAN: f64 = 0.7;
const DRAW_MAX: f64 = 0.9;

/// When each of a step's `count` edges draws, inside a narration `total` seconds long.
pub fn windows(count: usize, total: f64) -> Vec<Window> {
    let slot = total * DRAW_SPAN / count.max(1) as f64;
    let duration = slot.min(DRAW_MAX);
    (0..count).map(|k| Window { start: total * DRAW_FROM + slot * k as f64, end: total * DRAW_FROM + slot * k as f64 + duration }).collect()
}

/// How far an edge is drawn at `t`: 0 before its window, 1 after it.
pub fn progress(w: Window, t: f64) -> f64 {
    if t <= w.start {
        0.0
    } else if t >= w.end {
        1.0
    } else {
        (t - w.start) / (w.end - w.start)
    }
}

/// The ease an edge is drawn with: it starts quickly and settles, as a line drawn by a hand does.
pub fn eased(p: f64) -> f64 {
    1.0 - (1.0 - p).powi(3)
}

/// How far the edges of a step are drawn when it is at rest at its start (paused at 0): all of them, whole.
pub const AT_REST: f64 = 1.0;

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_explain::model::NodeKind;

    fn node(id: &str) -> WNode {
        WNode { id: id.into(), label: id.into(), kind: NodeKind::Module, detail: None }
    }

    fn edge(a: &str, b: &str) -> WEdge {
        WEdge { from: a.into(), to: b.into(), label: None }
    }

    fn step(focus: &[&str], edges: &[(&str, &str)]) -> Step {
        let mut s = crate::change::fixture::walkthrough().steps.remove(0);
        s.focus = focus.iter().map(|f| (*f).to_owned()).collect();
        s.edges = edges.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect();
        s
    }

    #[test]
    fn an_edge_a_step_lists_twice_is_two_parallel_edges_and_one_that_does_not_exist_is_skipped() {
        let nodes = ["a", "b"].map(node).to_vec();
        let edges = vec![edge("a", "b"), edge("a", "b")];
        let steps = vec![step(&["a"], &[("a", "b"), ("a", "b"), ("b", "a")])];
        let p = plan(&nodes, &edges, &steps);
        assert_eq!(p.edges_of(0), &[0, 1]);
    }

}
