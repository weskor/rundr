import { describe, expect, it } from 'vitest';
import { seenLevel, shouldMarkStep, stepCoverage, stepLineIdxs, type DwellInput } from '../../../src/renderer/walkthrough/arrival';
import type { Hunk, Marker } from '../../../src/shared/types';

const DWELL = 1500;
const settled: DwellInput = { arrival: 'manual', mode: 'walkthrough', focused: true, elapsedMs: DWELL, dwellMs: DWELL };

function hunk(markers: string): Hunk {
  const lines = [...markers].map((marker, i) => ({ marker: marker as Marker, text: `line ${i}`, oldNo: i + 1, newNo: i + 1 }));
  return { id: 'h1', ref: 'H1', header: '@@ -1,6 +1,6 @@', oldStart: 1, oldLines: 6, newStart: 1, newLines: 6, section: '', lines };
}

describe('shouldMarkStep', () => {
  it('never marks an auto arrival, however long it stays', () => {
    expect(shouldMarkStep({ ...settled, arrival: 'auto' })).toBe(false);
    expect(shouldMarkStep({ ...settled, arrival: 'auto', elapsedMs: DWELL * 100 })).toBe(false);
  });

  it('never marks the initial step, however long it stays', () => {
    expect(shouldMarkStep({ ...settled, arrival: 'initial' })).toBe(false);
    expect(shouldMarkStep({ ...settled, arrival: 'initial', elapsedMs: DWELL * 100 })).toBe(false);
  });

  it('marks a manual arrival only once the dwell has passed', () => {
    expect(shouldMarkStep({ ...settled, elapsedMs: 0 })).toBe(false);
    expect(shouldMarkStep({ ...settled, elapsedMs: DWELL - 1 })).toBe(false);
    expect(shouldMarkStep({ ...settled, elapsedMs: DWELL })).toBe(true);
    expect(shouldMarkStep({ ...settled, elapsedMs: DWELL + 1 })).toBe(true);
  });

  it('uses the dwell it is given', () => {
    expect(shouldMarkStep({ ...settled, elapsedMs: 100, dwellMs: 100 })).toBe(true);
    expect(shouldMarkStep({ ...settled, elapsedMs: DWELL, dwellMs: DWELL * 2 })).toBe(false);
  });

  it('marks nothing while the window is not focused', () => {
    expect(shouldMarkStep({ ...settled, focused: false })).toBe(false);
  });

  it('marks nothing outside Walkthrough mode', () => {
    expect(shouldMarkStep({ ...settled, mode: 'review' })).toBe(false);
    expect(shouldMarkStep({ ...settled, mode: 'start' })).toBe(false);
  });
});

describe('stepLineIdxs', () => {
  it('lists lineStart to lineEnd inclusive', () => {
    expect(stepLineIdxs({ lineStart: 2, lineEnd: 5 })).toEqual([2, 3, 4, 5]);
    expect(stepLineIdxs({ lineStart: 3, lineEnd: 3 })).toEqual([3]);
  });
});

describe('stepCoverage', () => {
  //                 0123456
  const h = hunk(' +-  + ');
  const step = { lineStart: 0, lineEnd: 3 }; // one context line, "+", "-", one context line

  it('counts only the changed lines of the excerpt', () => {
    expect(stepCoverage(step, h, undefined)).toEqual({ seen: 0, total: 2 });
    expect(stepCoverage(step, h, { seen: [1], via: { walkthrough: true } })).toEqual({ seen: 1, total: 2 });
    expect(stepCoverage(step, h, { seen: [1, 2], via: { walkthrough: true } })).toEqual({ seen: 2, total: 2 });
  });

  it('ignores seen lines outside the excerpt', () => {
    expect(stepCoverage(step, h, { seen: [5], via: { review: true } })).toEqual({ seen: 0, total: 2 });
  });

  it('counts every changed line of a marked hunk', () => {
    expect(stepCoverage(step, h, { seen: [], marked: true, via: {} })).toEqual({ seen: 2, total: 2 });
  });

  it('has nothing to count when the hunk is unknown or the excerpt is context only', () => {
    expect(stepCoverage(step, undefined, undefined)).toEqual({ seen: 0, total: 0 });
    expect(stepCoverage({ lineStart: 3, lineEnd: 4 }, h, { seen: [1, 2, 5], via: {} })).toEqual({ seen: 0, total: 0 });
  });
});

describe('seenLevel', () => {
  it('is full only when every changed line is seen', () => {
    expect(seenLevel({ seen: 0, total: 2 })).toBe('none');
    expect(seenLevel({ seen: 1, total: 2 })).toBe('part');
    expect(seenLevel({ seen: 2, total: 2 })).toBe('full');
  });

  it('is none when there is nothing to count', () => {
    expect(seenLevel({ seen: 0, total: 0 })).toBe('none');
  });
});
