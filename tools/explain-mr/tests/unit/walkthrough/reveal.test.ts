import { describe, expect, it } from 'vitest';
import { drawProgress, drawWindows, edgeState, nodeState, revealPlan } from '../../../src/renderer/walkthrough/reveal';
import type { Step, WEdge, WNode } from '../../../src/shared/types';

const NODES: WNode[] = ['a', 'b', 'c', 'd', 'e'].map((id) => ({ id, label: id, kind: 'module' as const }));
const EDGES: WEdge[] = [
  { from: 'a', to: 'b' }, // 0: drawn by step 1, again by step 2
  { from: 'b', to: 'c' }, // 1: drawn by step 2
  { from: 'a', to: 'c' }, // 2: no step draws it
  { from: 'c', to: 'e' }, // 3: no step draws it, and no step names e
];

function step(focus: string[], edges: [string, string][]): Step {
  return {
    id: focus.join('+'), title: '', narration: '', hunkId: 'h1', hunkRef: 'H1', path: 'a.ts',
    lineStart: 0, lineEnd: 0, excerpt: '', focus, edges,
  };
}

const STEPS = [step(['a'], []), step(['b'], [['a', 'b']]), step(['c'], [['b', 'c'], ['a', 'b']])];
const plan = revealPlan({ nodes: NODES, edges: EDGES, steps: STEPS });

describe('revealPlan', () => {
  it('brings a node in at the first step that focuses it', () => {
    expect(plan.nodeAt).toMatchObject({ a: 0, b: 1, c: 2 });
  });

  it('brings in the nodes no step names at the last step', () => {
    expect(plan.nodeAt).toMatchObject({ d: 2, e: 2 });
  });

  it('brings a node in with the first edge drawn to it, focused or not', () => {
    const early = revealPlan({ nodes: NODES, edges: EDGES, steps: [step(['a'], [['a', 'b']]), step(['c'], [])] });
    expect(early.nodeAt.b).toBe(0);
  });

  it('lists the edges each step draws, in the step\'s order', () => {
    expect(plan.stepEdges).toEqual([[], [0], [1, 0]]);
  });

  it('shows a drawn edge from the first step that draws it', () => {
    expect(plan.edgeAt[0]).toBe(1);
    expect(plan.edgeAt[1]).toBe(2);
  });

  it('shows an edge no step draws once both its ends show', () => {
    expect(plan.edgeAt[2]).toBe(2); // a at 0, c at 2
    expect(plan.edgeAt[3]).toBe(2); // e joins at the last step
  });

  it('skips a step edge that is not in the walkthrough', () => {
    const odd = revealPlan({ nodes: NODES, edges: EDGES, steps: [step(['a'], [['d', 'a'], ['a', 'b']])] });
    expect(odd.stepEdges).toEqual([[0]]);
  });
});

describe('nodeState', () => {
  it('is hidden before a node comes in, lit while focused, dim afterwards', () => {
    expect(nodeState(plan, STEPS[0], 0, 'b')).toBe('hidden');
    expect(nodeState(plan, STEPS[1], 1, 'b')).toBe('lit');
    expect(nodeState(plan, STEPS[2], 2, 'b')).toBe('dim');
    expect(nodeState(plan, STEPS[1], 1, 'a')).toBe('dim');
    expect(nodeState(plan, STEPS[1], 1, 'c')).toBe('hidden');
  });

  it('is hidden for an id the plan does not know', () => {
    expect(nodeState(plan, STEPS[2], 2, 'nope')).toBe('hidden');
  });
});

describe('edgeState', () => {
  it('is hidden, then active in the steps that draw it, past in between', () => {
    expect(edgeState(plan, 0, 0)).toBe('hidden');
    expect(edgeState(plan, 1, 0)).toBe('active');
    expect(edgeState(plan, 2, 0)).toBe('active');
    expect(edgeState(plan, 1, 1)).toBe('hidden');
    expect(edgeState(plan, 2, 1)).toBe('active');
  });

  it('is past for an edge no step draws, once it shows', () => {
    expect(edgeState(plan, 1, 2)).toBe('hidden');
    expect(edgeState(plan, 2, 2)).toBe('past');
  });

  it('turns a drawn edge into a hairline in later steps', () => {
    const later = revealPlan({ nodes: NODES, edges: EDGES, steps: [...STEPS, step(['d'], [])] });
    expect(edgeState(later, 3, 0)).toBe('past');
    expect(edgeState(later, 3, 1)).toBe('past');
  });
});

describe('drawWindows', () => {
  it('spreads a step\'s edges across its narration, in order', () => {
    const windows = drawWindows(3, 10_000);
    expect(windows).toHaveLength(3);
    for (const [k, window] of windows.entries()) {
      expect(window.start).toBeGreaterThan(0);
      expect(window.end).toBeGreaterThan(window.start);
      expect(window.end).toBeLessThan(10_000);
      if (k > 0) expect(window.start).toBeGreaterThanOrEqual(windows[k - 1].end);
    }
  });

  it('has no windows for no edges', () => {
    expect(drawWindows(0, 10_000)).toEqual([]);
  });
});

describe('drawProgress', () => {
  it('runs from 0 to 1 across the window', () => {
    const window = { start: 100, end: 300 };
    expect(drawProgress(window, 0)).toBe(0);
    expect(drawProgress(window, 100)).toBe(0);
    expect(drawProgress(window, 200)).toBeCloseTo(0.5, 6);
    expect(drawProgress(window, 300)).toBe(1);
    expect(drawProgress(window, 5000)).toBe(1);
  });

  it('is all or nothing for an empty window', () => {
    expect(drawProgress({ start: 0, end: 0 }, 0)).toBe(0);
    expect(drawProgress({ start: 0, end: 0 }, 1)).toBe(1);
  });
});
