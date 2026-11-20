// The playback clock's pure parts: the playhead (position inside the current step, shared by
// the components that paint it straight into the DOM) and the per-frame step function.

/** Position inside the current step's narration, in schedule milliseconds. */
export interface Playhead {
  get(): number;
  set(t: number): void;
  /** Calls `listener` now with the current position and again on every change. */
  subscribe(listener: (t: number) => void): () => void;
}

export function createPlayhead(): Playhead {
  let position = 0;
  const listeners = new Set<(t: number) => void>();
  return {
    get: () => position,
    set(t) {
      if (t === position) return;
      position = t;
      for (const listener of listeners) listener(t);
    },
    subscribe(listener) {
      listeners.add(listener);
      listener(position);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

export const SPEEDS: readonly number[] = [1, 1.25, 1.5, 2];
/** How long a finished step rests before playback moves on. */
export const STEP_HOLD_MS = 600;
/** A longer gap between frames (a stalled or hidden window) counts as this much, not as a jump. */
export const MAX_FRAME_MS = 100;

export interface ClockState {
  t: number;                         // position in the narration, schedule ms
  hold: number;                      // wall ms spent resting at the end of the narration
}

/**
 * One frame of playback: `dtMs` of wall time at `speed` over a narration `total` long.
 * `ended` turns true once the narration is over and the rest after it has lasted STEP_HOLD_MS.
 */
export function advance(state: ClockState, dtMs: number, speed: number, total: number): ClockState & { ended: boolean } {
  const dt = Math.min(Math.max(dtMs, 0), MAX_FRAME_MS);
  if (state.t < total) return { t: Math.min(state.t + dt * speed, total), hold: 0, ended: false };
  const hold = state.hold + dt;
  return { t: total, hold, ended: hold >= STEP_HOLD_MS };
}

