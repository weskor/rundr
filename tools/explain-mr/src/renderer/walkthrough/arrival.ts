// The walkthrough side of read coverage, pure. A step's excerpt counts as seen only when the
// reader came to the step on purpose and stayed (ARCHITECTURE.md sections 5 and 11).

import type { Hunk, HunkCoverage, Step } from '../../shared/types';
import type { Arrival, Mode } from '../state/store';

export interface DwellInput {
  arrival: Arrival;
  mode: Mode;
  focused: boolean;                  // hasFocus() from the store module
  elapsedMs: number;                 // focused time the step has been current since it was arrived at
  dwellMs: number;                   // data.dwellMs.step
}

/** Auto-played and initial steps never count. A manual arrival counts once the dwell has passed. */
export function shouldMarkStep({ arrival, mode, focused, elapsedMs, dwellMs }: DwellInput): boolean {
  return arrival === 'manual' && mode === 'walkthrough' && focused && elapsedMs >= dwellMs;
}

/** The indices into `hunk.lines` a step's excerpt covers, `lineStart` to `lineEnd` inclusive. */
export function stepLineIdxs(step: Pick<Step, 'lineStart' | 'lineEnd'>): number[] {
  const idxs: number[] = [];
  for (let i = step.lineStart; i <= step.lineEnd; i++) idxs.push(i);
  return idxs;
}

export interface StepCoverage { seen: number; total: number }

/** How many of the excerpt's changed lines are seen. A marked hunk counts them all. */
export function stepCoverage(
  step: Pick<Step, 'lineStart' | 'lineEnd'>,
  hunk: Hunk | undefined,
  entry: HunkCoverage | undefined,
): StepCoverage {
  if (!hunk) return { seen: 0, total: 0 };
  const seenIdxs = new Set(entry?.seen);
  let seen = 0;
  let total = 0;
  for (const idx of stepLineIdxs(step)) {
    const line = hunk.lines[idx];
    if (line === undefined || line.marker === ' ') continue;
    total++;
    if (entry?.marked === true || seenIdxs.has(idx)) seen++;
  }
  return { seen, total };
}

export type SeenLevel = 'none' | 'part' | 'full';

/** A step with no changed lines in its excerpt can not be seen: there is nothing to count. */
export function seenLevel({ seen, total }: StepCoverage): SeenLevel {
  if (total === 0 || seen === 0) return 'none';
  return seen === total ? 'full' : 'part';
}
