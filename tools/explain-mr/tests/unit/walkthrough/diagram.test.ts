import { describe, expect, it } from 'vitest';
import { layoutDiagram, nodeBox, NODE_HEIGHT, STAGE_PAD, toStage, type Box, type DiagramLayout } from '../../../src/renderer/walkthrough/diagram';
import type { NodeKind, WEdge, WNode } from '../../../src/shared/types';

const KINDS: NodeKind[] = ['file', 'module', 'function', 'type', 'data', 'actor', 'external', 'test', 'config'];
const STAGE: Box = { width: 800, height: 320 };

function nodes(count: number): WNode[] {
  return Array.from({ length: count }, (_, i) => ({ id: `n${i}`, label: `node ${i}`, kind: KINDS[i % KINDS.length] }));
}

function chain(count: number): WEdge[] {
  return Array.from({ length: count - 1 }, (_, i) => ({ from: `n${i}`, to: `n${i + 1}` }));
}

/** Every node placed once, inside the padded stage, and no two boxes touching. */
function expectSound(layout: DiagramLayout, input: WNode[], box: Box): void {
  expect(layout.nodes.map((n) => n.id).sort()).toEqual(input.map((n) => n.id).sort());
  expect(layout.scale).toBeGreaterThan(0);
  expect(layout.scale).toBeLessThanOrEqual(1);

  const slack = 0.01;
  for (const node of layout.nodes) {
    const r = toStage(layout, node);
    expect(r.x).toBeGreaterThanOrEqual(STAGE_PAD - slack);
    expect(r.y).toBeGreaterThanOrEqual(STAGE_PAD - slack);
    expect(r.x + r.width).toBeLessThanOrEqual(box.width - STAGE_PAD + slack);
    expect(r.y + r.height).toBeLessThanOrEqual(box.height - STAGE_PAD + slack);
  }

  for (const [i, a] of layout.nodes.entries()) {
    for (const b of layout.nodes.slice(i + 1)) {
      const apart = a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;
      expect(apart, `${a.id} and ${b.id} overlap`).toBe(true);
    }
  }
}

describe('nodeBox', () => {
  it('sizes a box to its label on the 8 px grid', () => {
    const short = nodeBox({ id: 'a', label: 'git', kind: 'file' });
    const long = nodeBox({ id: 'b', label: 'validateWalkthrough()', kind: 'function' });
    expect(short.height).toBe(NODE_HEIGHT);
    expect(short.width % 8).toBe(0);
    expect(long.width % 8).toBe(0);
    expect(long.width).toBeGreaterThan(short.width);
    expect(long.text).toBe('validateWalkthrough()');
  });

  it('cuts a label that is too long and caps the width', () => {
    const box = nodeBox({ id: 'a', label: 'a label that goes on for much longer than any box should be', kind: 'module' });
    expect(box.text.endsWith('…')).toBe(true);
    expect(box.text.length).toBeLessThan(40);
    expect(box.width).toBe(232);
  });
});

describe('layoutDiagram', () => {
  it('places two nodes left to right at full size, centred', () => {
    const input = nodes(2);
    const layout = layoutDiagram(input, chain(2), STAGE);
    expectSound(layout, input, STAGE);
    expect(layout.rankdir).toBe('LR');
    expect(layout.scale).toBe(1);
    const [a, b] = layout.nodes;
    expect(a.x + a.width).toBeLessThan(b.x);
    expect(a.y).toBe(b.y);
    // Centred: the same room on both sides, give or take the rounding to whole pixels.
    const left = toStage(layout, a).x;
    const right = STAGE.width - (toStage(layout, b).x + b.width);
    expect(Math.abs(left - right)).toBeLessThanOrEqual(1);
  });

  it('places a chain of six in order, scaled to fit the stage', () => {
    const input = nodes(6);
    const layout = layoutDiagram(input, chain(6), STAGE);
    expectSound(layout, input, STAGE);
    expect(layout.rankdir).toBe('LR');
    const byId = new Map(layout.nodes.map((n) => [n.id, n]));
    for (let i = 0; i < 5; i++) expect(byId.get(`n${i}`)!.x).toBeLessThan(byId.get(`n${i + 1}`)!.x);
    expect(layout.edges).toHaveLength(5);
  });

  it('turns top to bottom when the stage is taller than the graph is deep', () => {
    const input = nodes(6);
    const tall: Box = { width: 320, height: 900 };
    const layout = layoutDiagram(input, chain(6), tall);
    expectSound(layout, input, tall);
    expect(layout.rankdir).toBe('TB');
    expect(layout.scale).toBe(1);
    const byId = new Map(layout.nodes.map((n) => [n.id, n]));
    for (let i = 0; i < 5; i++) expect(byId.get(`n${i}`)!.y).toBeLessThan(byId.get(`n${i + 1}`)!.y);
  });

  it('places twelve nodes with a cycle, parallel edges, labels and a self loop', () => {
    const input = nodes(12);
    const edges: WEdge[] = [
      ...chain(12),
      { from: 'n11', to: 'n0', label: 'loops back' }, // the cycle
      { from: 'n3', to: 'n7', label: 'skips' },
      { from: 'n2', to: 'n9' },
      { from: 'n0', to: 'n1', label: 'again' }, // parallel to the first chain edge
      { from: 'n5', to: 'n5' }, // self loop
    ];
    for (const box of [STAGE, { width: 1200, height: 640 }, { width: 480, height: 480 }]) {
      const layout = layoutDiagram(input, edges, box);
      expectSound(layout, input, box);
      expect(layout.edges.map((e) => e.index)).toEqual(edges.map((_, i) => i));
      for (const edge of layout.edges) {
        expect(edge.d.startsWith('M')).toBe(true);
        expect(edge.head.endsWith('Z')).toBe(true);
        expect(edge.d).not.toContain('NaN');
        expect(edge.head).not.toContain('NaN');
      }
      const labelled = layout.edges.filter((e) => e.labelBox !== null);
      expect(labelled.map((e) => e.label)).toEqual(['loops back', 'skips', 'again']);
    }
  });

  it('places nodes that no edge touches', () => {
    const input = nodes(4);
    const layout = layoutDiagram(input, [], STAGE);
    expectSound(layout, input, STAGE);
    expect(layout.edges).toEqual([]);
  });

  it('leaves out an edge whose end is not a node, and keeps the rest', () => {
    const input = nodes(3);
    const layout = layoutDiagram(input, [{ from: 'n0', to: 'ghost' }, { from: 'n1', to: 'n2' }], STAGE);
    expectSound(layout, input, STAGE);
    expect(layout.edges.map((e) => e.index)).toEqual([1]);
  });

  it('is the same every time for the same input', () => {
    const input = nodes(8);
    const edges = [...chain(8), { from: 'n0', to: 'n4' }, { from: 'n7', to: 'n2' }];
    expect(layoutDiagram(input, edges, STAGE)).toEqual(layoutDiagram(input, edges, STAGE));
  });

  it('never scales up, and shrinks only as far as the padding needs', () => {
    const input = nodes(6);
    const roomy = layoutDiagram(input, chain(6), { width: 4000, height: 2000 });
    expect(roomy.scale).toBe(1);
    const tight = layoutDiagram(input, chain(6), { width: 400, height: 200 });
    expect(tight.scale).toBeLessThan(1);
    expectSound(tight, input, { width: 400, height: 200 });
    const scaledWidth = tight.width * tight.scale;
    const scaledHeight = tight.height * tight.scale;
    // One dimension is filled exactly; the other has room to spare.
    expect(Math.min(400 - 2 * STAGE_PAD - scaledWidth, 200 - 2 * STAGE_PAD - scaledHeight)).toBeCloseTo(0, 6);
  });

  it('returns an empty layout for no nodes', () => {
    expect(layoutDiagram([], [], STAGE)).toMatchObject({ nodes: [], edges: [], scale: 1 });
  });
});
