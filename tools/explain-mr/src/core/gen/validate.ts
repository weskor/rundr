// The checks between the model's answer and a walkthrough on disk. Pure. The answer is parsed
// field by field; nothing from it is trusted until it has been matched against the diff:
//   1. 3 to 6 steps, 2 to 12 nodes, unique node ids, known kinds, non-empty title, summary and
//      narration, narration of 12 to 120 words;
//   2. every step names an existing hunk that was shown in the prompt;
//   3. every excerpt is 1 to 40 marked lines equal to one contiguous run of that hunk, in order,
//      marker and text (a trailing "\r" aside);
//   4. no excerpt is blank-only;
//   5. every node a step or an edge names exists, and every step edge is a top-level edge.
// Every failed rule adds one reason that names the step, node or edge.

import type { DiffFile, DiffModel, Hunk, NodeKind, Step, Walkthrough, WEdge, WNode } from '../../shared/types';
import { isRecord } from './guards';

export type CheckedWalkthrough = Pick<Walkthrough, 'title' | 'summary' | 'nodes' | 'edges' | 'steps'>;

export type Validation =
  | { ok: true; value: CheckedWalkthrough }
  | { ok: false; reasons: string[]; partial?: { title?: string; summary?: string } };

const NODE_KINDS: Record<NodeKind, true> = {
  file: true,
  module: true,
  function: true,
  type: true,
  data: true,
  actor: true,
  external: true,
  test: true,
  config: true,
};

const MIN_STEPS = 3;
const MAX_STEPS = 6;
const MIN_NODES = 2;
const MAX_NODES = 12;
const MIN_WORDS = 12;
const MAX_WORDS = 120;
const MAX_EXCERPT_LINES = 40;
/** How many `{` positions `extractJson` tries before giving up. */
const MAX_JSON_STARTS = 64;
/** Reasons past this many are counted, not listed: they end up in a prompt and in `meta.fallbackReasons`. */
const MAX_REASONS = 40;

/** The index of the `}` that closes the `{` at `start`, skipping braces inside strings; -1 when there is none. */
function matchingBrace(text: string, start: number): number {
  let depth = 0;
  let inString = false;
  for (let i = start; i < text.length; i += 1) {
    const ch = text[i];
    if (inString) {
      if (ch === '\\') i += 1;
      else if (ch === '"') inString = false;
    } else if (ch === '"') {
      inString = true;
    } else if (ch === '{') {
      depth += 1;
    } else if (ch === '}') {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return -1;
}

/**
 * The JSON object in a model answer: the text itself, or what a code fence or prose wraps.
 * Scans from the first `{` to its matching `}`; if that is not JSON, tries the next `{`.
 * Undefined when the answer holds no JSON object.
 */
export function extractJson(text: string): unknown | undefined {
  let from = 0;
  for (let tries = 0; tries < MAX_JSON_STARTS; tries += 1) {
    const start = text.indexOf('{', from);
    if (start === -1) return undefined;
    const end = matchingBrace(text, start);
    if (end !== -1) {
      try {
        const parsed: unknown = JSON.parse(text.slice(start, end + 1));
        if (isRecord(parsed)) return parsed;
      } catch {
        // Not JSON from this brace; the object may start at a later one.
      }
    }
    from = start + 1;
  }
  return undefined;
}

/** A value from the answer, shown in a reason: clipped, on one line, text in quotes. */
function shown(value: unknown): string {
  if (value === undefined) return 'nothing';
  const text = typeof value === 'string' ? value : String(JSON.stringify(value));
  const clipped = text.length > 60 ? `${text.slice(0, 60)}…` : text;
  return typeof value === 'string' ? JSON.stringify(clipped) : clipped;
}

function nonEmpty(value: unknown): string | null {
  if (typeof value !== 'string') return null;
  const trimmed = value.trim();
  return trimmed === '' ? null : trimmed;
}

function withoutCr(text: string): string {
  return text.endsWith('\r') ? text.slice(0, -1) : text;
}

/** The first index at which `lines` (marker + text each) equals a contiguous run of the hunk's lines; -1 when none. */
function findRun(hunk: Hunk, lines: string[]): number {
  const wanted = lines.map((line) => ({ marker: line[0], text: withoutCr(line.slice(1)) }));
  for (let start = 0; start + wanted.length <= hunk.lines.length; start += 1) {
    let same = true;
    for (let i = 0; i < wanted.length && same; i += 1) {
      const line = hunk.lines[start + i];
      same = line.marker === wanted[i].marker && withoutCr(line.text) === wanted[i].text;
    }
    if (same) return start;
  }
  return -1;
}

interface Located { hunk: Hunk; file: DiffFile }

/**
 * Checks a parsed answer against the diff. `includedRefs` are the hunks the prompt showed
 * (`buildPrompt().includedRefs`). On success the steps carry `hunkId`, `path`, `lineStart`,
 * `lineEnd` and the excerpt as it stands in the hunk.
 */
export function validateWalkthrough(raw: unknown, diff: DiffModel, includedRefs: ReadonlySet<string>): Validation {
  if (!isRecord(raw)) return { ok: false, reasons: ['the answer is not a JSON object'] };
  const reasons: string[] = [];

  // Rule 1: title and summary.
  const title = nonEmpty(raw.title);
  const summary = nonEmpty(raw.summary);
  if (title === null) reasons.push('title is missing or empty');
  if (summary === null) reasons.push('summary is missing or empty');
  const partial = {
    ...(title === null ? {} : { title }),
    ...(summary === null ? {} : { summary }),
  };

  // Rule 1: nodes.
  const nodes: WNode[] = [];
  const nodeIds = new Set<string>();
  if (!Array.isArray(raw.nodes)) {
    reasons.push(`nodes must be a list of ${MIN_NODES} to ${MAX_NODES} nodes`);
  } else {
    if (raw.nodes.length < MIN_NODES || raw.nodes.length > MAX_NODES) {
      reasons.push(`there are ${raw.nodes.length} nodes; ${MIN_NODES} to ${MAX_NODES} are needed`);
    }
    raw.nodes.forEach((node: unknown, index) => {
      const name = `node ${index + 1}`;
      if (!isRecord(node)) {
        reasons.push(`${name} is not an object`);
        return;
      }
      const id = nonEmpty(node.id);
      const label = nonEmpty(node.label);
      const kind = typeof node.kind === 'string' && Object.hasOwn(NODE_KINDS, node.kind) ? (node.kind as NodeKind) : null;
      if (id === null) reasons.push(`${name}: id is missing or empty`);
      else if (nodeIds.has(id)) reasons.push(`${name}: id ${shown(id)} is used by more than one node`);
      if (label === null) reasons.push(`${name}: label is missing or empty`);
      if (kind === null) {
        reasons.push(`${name}: kind ${shown(node.kind)} is not one of ${Object.keys(NODE_KINDS).join(', ')}`);
      }
      if (node.detail !== undefined && typeof node.detail !== 'string') reasons.push(`${name}: detail must be text`);
      if (id === null) return;
      nodeIds.add(id);
      if (label === null || kind === null) return;
      const detail = nonEmpty(node.detail);
      nodes.push(detail === null ? { id, label, kind } : { id, label, kind, detail });
    });
  }

  // Rule 5: top-level edges join existing nodes.
  const edges: WEdge[] = [];
  const edgeKeys = new Set<string>();
  const rawEdges: unknown = raw.edges ?? [];
  if (!Array.isArray(rawEdges)) {
    reasons.push('edges must be a list');
  } else {
    rawEdges.forEach((edge: unknown, index) => {
      const name = `edge ${index + 1}`;
      if (!isRecord(edge) || typeof edge.from !== 'string' || typeof edge.to !== 'string') {
        reasons.push(`${name} needs "from" and "to" node ids`);
        return;
      }
      const unknownEnds = [edge.from, edge.to].filter((id) => !nodeIds.has(id));
      if (unknownEnds.length > 0) {
        reasons.push(`${name}: ${unknownEnds.map(shown).join(' and ')} ${unknownEnds.length > 1 ? 'are not node ids' : 'is not a node id'}`);
        return;
      }
      if (edge.label !== undefined && typeof edge.label !== 'string') {
        reasons.push(`${name}: label must be text`);
        return;
      }
      const key = JSON.stringify([edge.from, edge.to]);
      if (edgeKeys.has(key)) return;
      edgeKeys.add(key);
      const label = nonEmpty(edge.label);
      edges.push(label === null ? { from: edge.from, to: edge.to } : { from: edge.from, to: edge.to, label });
    });
  }

  const byRef = new Map<string, Located>();
  for (const file of diff.files) {
    for (const hunk of file.hunks) byRef.set(hunk.ref, { hunk, file });
  }

  // Rule 1: step count; then rules 1 to 5 per step.
  const steps: Step[] = [];
  if (!Array.isArray(raw.steps)) {
    reasons.push(`steps must be a list of ${MIN_STEPS} to ${MAX_STEPS} steps`);
  } else {
    if (raw.steps.length < MIN_STEPS || raw.steps.length > MAX_STEPS) {
      reasons.push(`there are ${raw.steps.length} steps; ${MIN_STEPS} to ${MAX_STEPS} are needed`);
    }
    raw.steps.forEach((step: unknown, index) => {
      const name = `step ${index + 1}`;
      if (!isRecord(step)) {
        reasons.push(`${name} is not an object`);
        return;
      }
      const before = reasons.length;

      // Rule 1.
      const stepTitle = nonEmpty(step.title);
      if (stepTitle === null) reasons.push(`${name}: title is missing or empty`);
      const narration = nonEmpty(step.narration);
      if (narration === null) {
        reasons.push(`${name}: narration is missing or empty`);
      } else {
        const words = narration.split(/\s+/).length;
        if (words < MIN_WORDS || words > MAX_WORDS) {
          reasons.push(`${name}: narration has ${words} words; ${MIN_WORDS} to ${MAX_WORDS} are accepted, 20 to 90 asked for`);
        }
      }

      // Rule 2.
      let located: Located | null = null;
      if (typeof step.hunk !== 'string') {
        reasons.push(`${name}: hunk must be a hunk ref such as "H1", not ${shown(step.hunk)}`);
      } else {
        const found = byRef.get(step.hunk);
        if (found === undefined) {
          reasons.push(`${name}: hunk ${shown(step.hunk)} does not exist in the diff`);
        } else if (!includedRefs.has(found.hunk.ref)) {
          reasons.push(`${name}: hunk ${found.hunk.ref} was not shown (lockfile, binary, deleted or omitted) and cannot be used`);
        } else {
          located = found;
        }
      }

      // Rules 3 and 4.
      let lineStart = -1;
      let lineCount = 0;
      if (typeof step.excerpt !== 'string') {
        reasons.push(`${name}: excerpt must be text, not ${shown(step.excerpt)}`);
      } else {
        const lines = step.excerpt.split('\n');
        const unmarked = lines.findIndex((line) => line[0] !== '+' && line[0] !== '-' && line[0] !== ' ');
        if (lines.length > MAX_EXCERPT_LINES) {
          reasons.push(`${name}: excerpt has ${lines.length} lines; 1 to ${MAX_EXCERPT_LINES} are allowed`);
        } else if (unmarked !== -1) {
          reasons.push(`${name}: excerpt line ${unmarked + 1} does not start with "+", "-" or a space (an empty unchanged line is one space)`);
        } else if (located !== null) {
          lineStart = findRun(located.hunk, lines);
          lineCount = lines.length;
          if (lineStart === -1) {
            reasons.push(`${name}: excerpt is not a run of consecutive lines of ${located.hunk.ref}; copy the lines exactly, in order, with their markers, skipping none`);
          }
        }
        if (unmarked === -1 && !lines.some((line) => line.slice(1).trim() !== '')) {
          reasons.push(`${name}: excerpt is blank; at least one line needs text after its marker`);
        }
      }

      // Rule 5.
      const focus: string[] = [];
      if (!Array.isArray(step.focus) || step.focus.length === 0) {
        reasons.push(`${name}: focus needs at least one node id`);
      } else {
        const strangers = step.focus.filter((id: unknown) => typeof id !== 'string' || !nodeIds.has(id));
        if (strangers.length > 0) {
          reasons.push(`${name}: focus names ${strangers.map(shown).join(', ')}, not a node id`);
        } else {
          for (const id of new Set<string>(step.focus)) focus.push(id);
        }
      }
      const stepEdges: [string, string][] = [];
      const rawStepEdges: unknown = step.edges ?? [];
      if (!Array.isArray(rawStepEdges)) {
        reasons.push(`${name}: edges must be a list of [from, to] pairs`);
      } else {
        const problems: string[] = [];
        for (const pair of rawStepEdges as unknown[]) {
          if (!Array.isArray(pair) || pair.length !== 2 || typeof pair[0] !== 'string' || typeof pair[1] !== 'string') {
            problems.push('an entry is not a [from, to] pair of node ids');
            continue;
          }
          const [from, to] = pair as [string, string];
          if (!nodeIds.has(from) || !nodeIds.has(to)) {
            problems.push(`[${shown(from)}, ${shown(to)}] names a node that does not exist`);
          } else if (!edgeKeys.has(JSON.stringify([from, to]))) {
            problems.push(`[${shown(from)}, ${shown(to)}] is not in the top-level edges`);
          } else {
            stepEdges.push([from, to]);
          }
        }
        if (problems.length > 0) reasons.push(`${name}: edges: ${[...new Set(problems)].slice(0, 3).join('; ')}`);
      }

      if (reasons.length > before || stepTitle === null || narration === null || located === null || lineStart === -1) return;
      const lineEnd = lineStart + lineCount - 1;
      steps.push({
        id: `s${index + 1}`,
        title: stepTitle,
        narration,
        hunkId: located.hunk.id,
        hunkRef: located.hunk.ref,
        path: located.file.path,
        lineStart,
        lineEnd,
        excerpt: located.hunk.lines.slice(lineStart, lineEnd + 1).map((line) => `${line.marker}${line.text}`).join('\n'),
        focus,
        edges: stepEdges,
      });
    });
  }

  if (reasons.length > 0 || title === null || summary === null) {
    const listed = reasons.length > MAX_REASONS
      ? [...reasons.slice(0, MAX_REASONS), `and ${reasons.length - MAX_REASONS} more failed checks`]
      : reasons;
    return title === null && summary === null ? { ok: false, reasons: listed } : { ok: false, reasons: listed, partial };
  }
  return { ok: true, value: { title, summary, nodes, edges, steps } };
}
