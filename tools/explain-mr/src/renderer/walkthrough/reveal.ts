// Which parts of the diagram show at which step, pure. The layout never changes between
// steps; only these states do.

import type { Step, WEdge, WNode } from '../../shared/types';

export type NodeState = 'hidden' | 'dim' | 'lit';
export type EdgeState = 'hidden' | 'past' | 'active';

export interface RevealPlan {
  /** Per node id: the first step that shows it. */
  nodeAt: Record<string, number>;
  /** Per edge (index into the walkthrough's `edges`): the first step that shows it. */
  edgeAt: number[];
  /** Per step: the edges it draws, as indices into the walkthrough's `edges`, in drawing order. */
  stepEdges: number[][];
}

interface Graph { nodes: readonly WNode[]; edges: readonly WEdge[]; steps: readonly Step[] }

/**
 * A node enters at the first step that focuses it or draws an edge to it. An edge enters at
 * the first step that lists it. Whatever no step ever names (a node nobody focuses, an edge
 * nobody draws) joins quietly: the node at the last step, the edge once both its ends show.
 */
export function revealPlan({ nodes, edges, steps }: Graph): RevealPlan {
  const last = Math.max(steps.length - 1, 0);
  const nodeAt: Record<string, number> = {};
  const edgeListedAt: (number | undefined)[] = edges.map(() => undefined);
  const stepEdges: number[][] = [];

  const enter = (id: string, at: number): void => {
    if (!Object.hasOwn(nodeAt, id)) nodeAt[id] = at;
  };

  steps.forEach((step, at) => {
    const drawn: number[] = [];
    for (const [from, to] of step.edges) {
      const index = edges.findIndex((edge, i) => edge.from === from && edge.to === to && !drawn.includes(i));
      if (index === -1) continue;
      drawn.push(index);
      edgeListedAt[index] ??= at;
    }
    stepEdges.push(drawn);
    for (const id of step.focus) enter(id, at);
    for (const index of drawn) {
      enter(edges[index].from, at);
      enter(edges[index].to, at);
    }
  });
  for (const node of nodes) enter(node.id, last);

  const edgeAt = edges.map((edge, i) => edgeListedAt[i] ?? Math.max(nodeAt[edge.from] ?? last, nodeAt[edge.to] ?? last));
  return { nodeAt, edgeAt, stepEdges };
}

export function nodeState(plan: RevealPlan, step: Pick<Step, 'focus'>, stepIndex: number, id: string): NodeState {
  if ((plan.nodeAt[id] ?? Infinity) > stepIndex) return 'hidden';
  return step.focus.includes(id) ? 'lit' : 'dim';
}

export function edgeState(plan: RevealPlan, stepIndex: number, edgeIndex: number): EdgeState {
  if (plan.stepEdges[stepIndex]?.includes(edgeIndex)) return 'active';
  return (plan.edgeAt[edgeIndex] ?? Infinity) <= stepIndex ? 'past' : 'hidden';
}

export interface DrawWindow { start: number; end: number }

// A step's edges draw one after another between these two points of its narration.
const DRAW_FROM = 0.15;
const DRAW_SPAN = 0.7;
const DRAW_MAX_MS = 900;

/** When each of a step's `count` edges draws, inside a narration `total` ms long. */
export function drawWindows(count: number, total: number): DrawWindow[] {
  const slot = (total * DRAW_SPAN) / Math.max(count, 1);
  const duration = Math.min(slot, DRAW_MAX_MS);
  const windows: DrawWindow[] = [];
  for (let k = 0; k < count; k++) {
    const start = total * DRAW_FROM + slot * k;
    windows.push({ start, end: start + duration });
  }
  return windows;
}

/** How far an edge is drawn at `t`: 0 before its window, 1 after it. */
export function drawProgress(window: DrawWindow, t: number): number {
  if (t <= window.start) return 0;
  if (t >= window.end) return 1;
  return (t - window.start) / (window.end - window.start);
}
