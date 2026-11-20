import { describe, expect, it, vi } from 'vitest';
import { advance, createPlayhead, MAX_FRAME_MS, SPEEDS, STEP_HOLD_MS } from '../../../src/renderer/walkthrough/clock';

describe('advance', () => {
  it('moves the position by the frame time at the given speed', () => {
    expect(advance({ t: 100, hold: 0 }, 16, 1, 1000)).toEqual({ t: 116, hold: 0, ended: false });
    expect(advance({ t: 100, hold: 0 }, 16, 2, 1000)).toEqual({ t: 132, hold: 0, ended: false });
  });

  it('stops at the end of the narration without ending the step yet', () => {
    expect(advance({ t: 995, hold: 0 }, 16, 1, 1000)).toEqual({ t: 1000, hold: 0, ended: false });
  });

  it('rests at the end, in wall time whatever the speed, then ends the step', () => {
    let state = { t: 1000, hold: 0 };
    let frames = 0;
    for (;;) {
      const next = advance(state, 50, 2, 1000);
      frames++;
      expect(next.t).toBe(1000);
      if (next.ended) break;
      state = next;
    }
    expect(frames).toBe(STEP_HOLD_MS / 50);
  });

  it('keeps position and rest across a pause: nothing moves without a frame', () => {
    const paused = { t: 420, hold: 0 };
    const resumed = advance(paused, 16, 1, 1000);
    expect(resumed.t).toBe(436);
    const resting = advance({ t: 1000, hold: 300 }, 16, 1, 1000);
    expect(resting).toEqual({ t: 1000, hold: 316, ended: false });
  });

  it('counts a long gap between frames as one frame, not a jump', () => {
    expect(advance({ t: 0, hold: 0 }, 5000, 1, 100_000).t).toBe(MAX_FRAME_MS);
    expect(advance({ t: 0, hold: 0 }, -20, 1, 1000).t).toBe(0);
  });

  it('ends an empty narration after the rest alone', () => {
    expect(advance({ t: 0, hold: 0 }, 50, 1, 0)).toEqual({ t: 0, hold: 50, ended: false });
    expect(advance({ t: 0, hold: STEP_HOLD_MS - 50 }, 50, 1, 0).ended).toBe(true);
  });

  it('offers the four speeds', () => {
    expect(SPEEDS).toEqual([1, 1.25, 1.5, 2]);
  });
});

describe('createPlayhead', () => {
  it('starts at 0 and tells a new listener the current position at once', () => {
    const playhead = createPlayhead();
    expect(playhead.get()).toBe(0);
    playhead.set(250);
    const listener = vi.fn();
    playhead.subscribe(listener);
    expect(listener).toHaveBeenCalledExactlyOnceWith(250);
  });

  it('tells listeners about changes only, until they unsubscribe', () => {
    const playhead = createPlayhead();
    const listener = vi.fn();
    const unsubscribe = playhead.subscribe(listener);
    listener.mockClear();
    playhead.set(10);
    playhead.set(10);
    playhead.set(20);
    expect(listener.mock.calls).toEqual([[10], [20]]);
    unsubscribe();
    playhead.set(30);
    expect(listener).toHaveBeenCalledTimes(2);
    expect(playhead.get()).toBe(30);
  });
});
