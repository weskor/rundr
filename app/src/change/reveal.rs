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
    /// The first step that shows node `id` (never for a node the walkthrough does not have).
    #[cfg(test)]
    pub fn node_enters(&self, id: &str) -> Option<usize> {
        self.node_at.get(id).copied()
    }

    /// The first step that shows edge `i`.
    #[cfg(test)]
    pub fn edge_enters(&self, i: usize) -> Option<usize> {
        self.edge_at.get(i).copied()
    }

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

    fn graph() -> (Vec<WNode>, Vec<WEdge>, Vec<Step>) {
        let nodes = ["cli", "run", "store", "disk", "orphan", "late"].map(node).to_vec();
        let edges = vec![edge("cli", "run"), edge("run", "store"), edge("store", "disk"), edge("cli", "disk"), edge("late", "orphan")];
        let steps = vec![step(&["cli"], &[]), step(&["run"], &[("cli", "run")]), step(&["store"], &[("run", "store"), ("store", "disk")])];
        (nodes, edges, steps)
    }

    #[test]
    fn a_node_enters_at_the_first_step_that_focuses_it_or_draws_an_edge_to_it() {
        let (nodes, edges, steps) = graph();
        let p = plan(&nodes, &edges, &steps);
        assert_eq!(p.node_enters("cli"), Some(0), "focused by the first step");
        assert_eq!(p.node_enters("run"), Some(1), "focused and the end of an edge");
        assert_eq!(p.node_enters("store"), Some(2));
        assert_eq!(p.node_enters("disk"), Some(2), "never focused: it enters with the edge that draws to it");
        assert_eq!(p.node_enters("orphan"), Some(2), "named by no step: joins quietly at the last one");
        assert_eq!(p.node_enters("nobody"), None);
    }

    #[test]
    fn an_edge_enters_at_the_step_that_lists_it_and_one_no_step_lists_once_both_its_ends_show() {
        let (nodes, edges, steps) = graph();
        let p = plan(&nodes, &edges, &steps);
        assert_eq!([0, 1, 2].map(|i| p.edge_enters(i)), [Some(1), Some(2), Some(2)]);
        assert_eq!(p.edge_enters(3), Some(2), "cli to disk: listed by nobody, shows once disk does");
        assert_eq!(p.edge_enters(4), Some(2), "late to orphan: both join at the last step");
        assert_eq!(p.edges_of(0), &[] as &[usize]);
        assert_eq!(p.edges_of(1), &[0]);
        assert_eq!(p.edges_of(2), &[1, 2], "in the order the step lists them");
        assert_eq!(p.edges_of(9), &[] as &[usize]);
    }

    #[test]
    fn a_node_is_hidden_before_its_step_dim_after_it_and_lit_only_while_in_focus() {
        let (nodes, edges, steps) = graph();
        let p = plan(&nodes, &edges, &steps);
        let state = |at: usize, id: &str| p.node(&steps[at], at, id);
        assert_eq!([state(0, "cli"), state(0, "run"), state(0, "store")], [NodeState::Lit, NodeState::Hidden, NodeState::Hidden]);
        assert_eq!([state(1, "cli"), state(1, "run"), state(1, "store")], [NodeState::Dim, NodeState::Lit, NodeState::Hidden], "the first step's node dims once the next one is in focus");
        assert_eq!([state(2, "cli"), state(2, "run"), state(2, "store"), state(2, "disk")], [NodeState::Dim, NodeState::Dim, NodeState::Lit, NodeState::Dim], "disk entered with an edge, never focused: dim");
        assert_eq!(state(1, "nobody"), NodeState::Hidden);
    }

    #[test]
    fn an_edge_is_active_at_the_steps_that_draw_it_a_hairline_after_and_absent_before() {
        let (nodes, edges, steps) = graph();
        let p = plan(&nodes, &edges, &steps);
        assert_eq!([p.edge(0, 0), p.edge(1, 0), p.edge(2, 0)], [EdgeState::Hidden, EdgeState::Active, EdgeState::Past]);
        assert_eq!([p.edge(1, 1), p.edge(2, 1)], [EdgeState::Hidden, EdgeState::Active]);
        assert_eq!(p.edge(1, 3), EdgeState::Hidden);
        assert_eq!(p.edge(2, 3), EdgeState::Past, "unlisted: a hairline once it shows");
    }

    #[test]
    fn an_edge_a_step_lists_twice_is_two_parallel_edges_and_one_that_does_not_exist_is_skipped() {
        let nodes = ["a", "b"].map(node).to_vec();
        let edges = vec![edge("a", "b"), edge("a", "b")];
        let steps = vec![step(&["a"], &[("a", "b"), ("a", "b"), ("b", "a")])];
        let p = plan(&nodes, &edges, &steps);
        assert_eq!(p.edges_of(0), &[0, 1]);
    }

    #[test]
    fn the_edges_of_a_step_draw_one_after_another_across_its_narration() {
        let w = windows(3, 10.0);
        assert_eq!(w.len(), 3);
        assert!((w[0].start - 1.5).abs() < 1e-9, "from 15% of the narration");
        assert!(w.windows(2).all(|p| p[0].start < p[1].start && p[0].end <= p[1].start + 1e-9), "one after another, none overlapping the next");
        assert!(w.iter().all(|x| x.end - x.start <= DRAW_MAX + 1e-9), "none takes longer than 0.9 s");
        assert!(w[2].end <= 10.0 * 0.85 + 1e-9, "all drawn by 85%");
        let one = windows(1, 2.0);
        assert!((one[0].end - one[0].start - 0.9f64.min(1.4)).abs() < 1e-9);
        assert!(windows(0, 5.0).is_empty());
        let w = Window { start: 1.0, end: 2.0 };
        assert_eq!([progress(w, 0.0), progress(w, 1.0), progress(w, 1.5), progress(w, 2.0), progress(w, 9.0)], [0.0, 0.0, 0.5, 1.0, 1.0]);
        assert!(eased(0.5) > 0.5 && eased(0.0) == 0.0 && eased(1.0) == 1.0);
    }
}
