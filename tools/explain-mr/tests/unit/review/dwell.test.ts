import { describe, expect, it } from 'vitest';
import { DwellTracker, seenSet } from '../../../src/renderer/review/dwell';
import type { HunkCoverage } from '../../../src/shared/types';

const DWELL = 600;
const line = (hunkId: string, lineIdx: number) => ({ hunkId, lineIdx });

describe('review dwell', () => {
  it('marks nothing before the dwell time has passed', () => {
    const tracker = new DwellTracker();
    tracker.observe([line('a', 1)], 0);
    expect(tracker.takeDue(599, DWELL).size).toBe(0);
    expect(tracker.nextDueIn(100, DWELL)).toBe(500);
  });

  it('hands over a line once it has stayed in view for the dwell time, by hunk, and only once', () => {
    const tracker = new DwellTracker();
    tracker.observe([line('a', 1), line('a', 2), line('b', 0)], 0);
    expect([...tracker.takeDue(600, DWELL)]).toEqual([
      ['a', [1, 2]],
      ['b', [0]],
    ]);
    expect(tracker.takeDue(5000, DWELL).size).toBe(0);
    expect(tracker.nextDueIn(5000, DWELL)).toBeNull();
  });

  it('a motion that leaves sooner marks nothing', () => {
    const tracker = new DwellTracker();
    tracker.observe([line('a', 1)], 0);
    tracker.observe([line('a', 7)], 300); // scrolled on after 300 ms
    expect([...tracker.takeDue(600, DWELL)]).toEqual([]);
    expect([...tracker.takeDue(900, DWELL)]).toEqual([['a', [7]]]);
  });

  it('starts a line afresh when it leaves the view and comes back', () => {
    const tracker = new DwellTracker();
    tracker.observe([line('a', 1), line('a', 2)], 0);
    tracker.observe([line('a', 1)], 300);
    tracker.observe([line('a', 1), line('a', 2)], 400);
    expect([...tracker.takeDue(600, DWELL)]).toEqual([['a', [1]]]);
    expect(tracker.nextDueIn(600, DWELL)).toBe(400);
    expect([...tracker.takeDue(1000, DWELL)]).toEqual([['a', [2]]]);
  });

  it('keeps the start time of a line that stays in view while others come and go', () => {
    const tracker = new DwellTracker();
    tracker.observe([line('a', 1)], 0);
    tracker.observe([line('a', 1), line('a', 2)], 550);
    expect([...tracker.takeDue(600, DWELL)]).toEqual([['a', [1]]]);
  });

  it('forgets everything on clear: lost focus, an overlay, another mode', () => {
    const tracker = new DwellTracker();
    tracker.observe([line('a', 1)], 0);
    tracker.clear();
    expect(tracker.takeDue(10_000, DWELL).size).toBe(0);
    tracker.observe([line('a', 1)], 10_000);
    expect(tracker.takeDue(10_599, DWELL).size).toBe(0);
    expect(tracker.takeDue(10_600, DWELL).size).toBe(1);
  });

  it('turns the seen lines of a coverage entry into a set, once per entry', () => {
    const entry: HunkCoverage = { seen: [1, 4], via: { review: true } };
    expect(seenSet(entry).has(4)).toBe(true);
    expect(seenSet(entry).has(2)).toBe(false);
    expect(seenSet(entry)).toBe(seenSet(entry));
    expect(seenSet(undefined).size).toBe(0);
  });
});
