// Diagram layout, pure. All nodes and edges of a walkthrough are placed once with dagre
// (layered, left to right; top to bottom when that fits the stage better) and the drawing is
// scaled down, never up, to sit inside the stage with 24 px of padding. Steps change what is
// visible, never where it is.

import { Graph, layout as dagreLayout, type EdgeLabel, type GraphLabel, type NodeLabel } from '@dagrejs/dagre';
import type { NodeKind, WEdge, WNode } from '../../shared/types';

export interface Box { width: number; height: number }
export interface Point { x: number; y: number }
export interface Rect { x: number; y: number; width: number; height: number }
export type RankDir = 'LR' | 'TB';

export interface PlacedNode extends Rect {
  id: string;
  kind: NodeKind;
  label: string;                     // the full label
  text: string;                      // the label as drawn, cut with an ellipsis when it is too long
  detail: string | null;
}
export interface PlacedEdge {
  index: number;                     // index into the walkthrough's `edges`
  from: string;
  to: string;
  d: string;                         // the line, from the edge of one box to the edge of the other
  head: string;                      // the arrowhead, a closed triangle with its tip on the target
  label: string | null;
  labelBox: Rect | null;             // where the label sits, when there is one
}
export interface DiagramLayout {
  rankdir: RankDir;
  /** Size of the drawing in its own units. Node and edge coordinates are in these. */
  width: number;
  height: number;
  /** Drawing to stage: multiply by `scale`, then move by `dx`, `dy`. */
  scale: number;
  dx: number;
  dy: number;
  nodes: PlacedNode[];
  edges: PlacedEdge[];
}

export const STAGE_PAD = 24;
export const NODE_HEIGHT = 56;

const GRID = 8;
const NODE_MIN_WIDTH = 104;
const NODE_MAX_WIDTH = 232;
const NODE_PAD = 12;
const GLYPH_SLOT = 20;               // the 12 px kind glyph and the 8 px gap after it
// Advance widths of the two mono faces the diagram uses, so boxes can be sized without a DOM.
const LABEL_ADVANCE = 7.2;           // IBM Plex Mono 12 px
const KIND_ADVANCE = 7.5;            // IBM Plex Mono 11 px, uppercase, +0.08em
const EDGE_LABEL_ADVANCE = 6.6;      // IBM Plex Mono 11 px
const EDGE_LABEL_HEIGHT = 16;
const EDGE_LABEL_PAD = 4;
const EDGE_LABEL_CHARS = 24;
const HEAD_LENGTH = 8;
const HEAD_HALF_WIDTH = 3;

interface Spacing { nodesep: number; ranksep: number }
const LOOSE: Spacing = { nodesep: 24, ranksep: 56 };
const TIGHT: Spacing = { nodesep: 16, ranksep: 32 };
// Left to right at full spacing comes first. When it does not fit at full size these are tried
// in order: the first that does fit wins, else whichever has to shrink least.
const FALLBACKS: readonly (readonly [RankDir, Spacing])[] = [['TB', LOOSE], ['LR', TIGHT], ['TB', TIGHT]];

function clip(text: string, max: number): string {
  const chars = [...text.trim().replace(/\s+/g, ' ')];
  return chars.length <= max ? chars.join('') : `${chars.slice(0, max - 1).join('')}…`;
}

const at = (p: Point): string => `${Math.round(p.x * 10) / 10} ${Math.round(p.y * 10) / 10}`;

export interface NodeBox { width: number; height: number; text: string }

/** A node's box: 56 high, as wide as its label or its kind line needs, on the 8 px grid. */
export function nodeBox(node: WNode): NodeBox {
  const text = clip(node.label, Math.floor((NODE_MAX_WIDTH - 2 * NODE_PAD) / LABEL_ADVANCE));
  const inner = Math.max([...text].length * LABEL_ADVANCE, GLYPH_SLOT + node.kind.length * KIND_ADVANCE);
  const width = Math.ceil((inner + 2 * NODE_PAD) / GRID) * GRID;
  return { width: Math.min(Math.max(width, NODE_MIN_WIDTH), NODE_MAX_WIDTH), height: NODE_HEIGHT, text };
}

/** A smooth line through dagre's points: it starts and ends exactly on the first and last. */
function pathThrough(points: readonly Point[]): string {
  if (points.length < 2) return '';
  let d = `M${at(points[0])}`;
  if (points.length === 2) return `${d}L${at(points[1])}`;
  for (let i = 1; i < points.length - 1; i++) {
    const control = points[i];
    const next = points[i + 1];
    const end = i === points.length - 2 ? next : { x: (control.x + next.x) / 2, y: (control.y + next.y) / 2 };
    d += `Q${at(control)} ${at(end)}`;
  }
  return d;
}

/** A triangle with its tip on `tip`, pointing along the line that arrives from `from`. */
function arrowHead(tip: Point, from: Point): string {
  const length = Math.hypot(tip.x - from.x, tip.y - from.y);
  if (length === 0) return '';
  const ux = (tip.x - from.x) / length;
  const uy = (tip.y - from.y) / length;
  const base = { x: tip.x - ux * HEAD_LENGTH, y: tip.y - uy * HEAD_LENGTH };
  const left = { x: base.x - uy * HEAD_HALF_WIDTH, y: base.y + ux * HEAD_HALF_WIDTH };
  const right = { x: base.x + uy * HEAD_HALF_WIDTH, y: base.y - ux * HEAD_HALF_WIDTH };
  return `M${at(tip)}L${at(left)}L${at(right)}Z`;
}

/** The last point before `points.at(-1)` that is not on top of it, for the arrow's direction. */
function approach(points: readonly Point[]): Point {
  const tip = points[points.length - 1];
  for (let i = points.length - 2; i >= 0; i--) {
    if (points[i].x !== tip.x || points[i].y !== tip.y) return points[i];
  }
  return tip;
}

/** An edge from a node to itself: a small loop off the top right corner, inside the padding. */
function selfLoop(node: Rect): { d: string; head: string } {
  const start = { x: node.x + node.width - 24, y: node.y };
  const end = { x: node.x + node.width, y: node.y + 16 };
  const c1 = { x: start.x, y: start.y - 20 };
  const c2 = { x: end.x + 20, y: end.y };
  return { d: `M${at(start)}C${at(c1)} ${at(c2)} ${at(end)}`, head: arrowHead(end, c2) };
}

interface Drawing { rankdir: RankDir; width: number; height: number; nodes: PlacedNode[]; edges: PlacedEdge[] }

function draw(nodes: readonly WNode[], edges: readonly WEdge[], rankdir: RankDir, spacing: Spacing): Drawing {
  const g = new Graph<GraphLabel, NodeLabel, EdgeLabel>({ multigraph: true });
  g.setGraph({ rankdir, ...spacing, edgesep: 16, marginx: 0, marginy: 0 });

  const boxes = new Map<string, NodeBox>();
  for (const node of nodes) {
    if (boxes.has(node.id)) continue; // ids are unique in a checked walkthrough; the first wins otherwise
    const box = nodeBox(node);
    boxes.set(node.id, box);
    g.setNode(node.id, { width: box.width, height: box.height });
  }

  const labels = edges.map((edge) => (edge.label?.trim() ? clip(edge.label, EDGE_LABEL_CHARS) : null));
  // Edges dagre routes: both ends known, not a loop. Named by index, so parallel edges stay apart.
  const routed = edges.map((edge) => edge.from !== edge.to && boxes.has(edge.from) && boxes.has(edge.to));
  edges.forEach((edge, index) => {
    if (!routed[index]) return;
    const label = labels[index];
    const size = label === null ? {} : { width: [...label].length * EDGE_LABEL_ADVANCE + 2 * EDGE_LABEL_PAD, height: EDGE_LABEL_HEIGHT, labelpos: 'c' as const };
    g.setEdge(edge.from, edge.to, size, String(index));
  });

  dagreLayout(g);

  const placed = new Map<string, PlacedNode>();
  for (const node of nodes) {
    const box = boxes.get(node.id);
    if (!box || placed.has(node.id)) continue;
    const { x = 0, y = 0 } = g.node(node.id);
    placed.set(node.id, {
      id: node.id, kind: node.kind, label: node.label, text: box.text, detail: node.detail?.trim() || null,
      x: Math.round(x - box.width / 2), y: Math.round(y - box.height / 2), width: box.width, height: box.height,
    });
  }

  const placedEdges: PlacedEdge[] = [];
  edges.forEach((edge, index) => {
    const base = { index, from: edge.from, to: edge.to, label: labels[index] };
    if (routed[index]) {
      const { points = [], x, y, width = 0, height = 0 } = g.edge(edge.from, edge.to, String(index));
      if (points.length < 2) return;
      const labelBox = base.label !== null && x !== undefined && y !== undefined
        ? { x: Math.round(x - width / 2), y: Math.round(y - height / 2), width: Math.round(width), height }
        : null;
      placedEdges.push({ ...base, d: pathThrough(points), head: arrowHead(points[points.length - 1], approach(points)), labelBox });
      return;
    }
    const node = edge.from === edge.to ? placed.get(edge.from) : undefined;
    if (node) placedEdges.push({ ...base, ...selfLoop(node), label: null, labelBox: null });
  });

  const graph = g.graph();
  return { rankdir, width: graph.width ?? 0, height: graph.height ?? 0, nodes: [...placed.values()], edges: placedEdges };
}

/** Places every node and edge of a walkthrough inside a stage `box` wide and high. */
export function layoutDiagram(nodes: readonly WNode[], edges: readonly WEdge[], box: Box): DiagramLayout {
  if (nodes.length === 0) return { rankdir: 'LR', width: 0, height: 0, scale: 1, dx: 0, dy: 0, nodes: [], edges: [] };

  const fitted = (rankdir: RankDir, spacing: Spacing): { drawing: Drawing; scale: number } => {
    const drawing = draw(nodes, edges, rankdir, spacing);
    const roomX = Math.max(box.width - 2 * STAGE_PAD, 1);
    const roomY = Math.max(box.height - 2 * STAGE_PAD, 1);
    return { drawing, scale: Math.min(1, roomX / drawing.width, roomY / drawing.height) };
  };

  let best = fitted('LR', LOOSE);
  for (const [rankdir, spacing] of FALLBACKS) {
    if (best.scale >= 1) break;
    const next = fitted(rankdir, spacing);
    if (next.scale > best.scale) best = next;
  }
  const { drawing, scale } = best;
  return {
    ...drawing,
    scale,
    dx: Math.round((box.width - drawing.width * scale) / 2),
    dy: Math.round((box.height - drawing.height * scale) / 2),
  };
}

/** A rectangle of the drawing in stage pixels. */
export function toStage(layout: Pick<DiagramLayout, 'scale' | 'dx' | 'dy'>, rect: Rect): Rect {
  return {
    x: layout.dx + rect.x * layout.scale,
    y: layout.dy + rect.y * layout.scale,
    width: rect.width * layout.scale,
    height: rect.height * layout.scale,
  };
}
