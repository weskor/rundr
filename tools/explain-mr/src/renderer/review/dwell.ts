// The Review dwell rule, pure: a changed line counts as seen once it has stayed inside the view
// for the dwell time without a break. The tracker only knows lines and clock readings; the
// caller decides when watching is allowed at all (focus, mode, overlays) and clears it otherwise.

import type { HunkCoverage, HunkId } from '../../shared/types';

export interface DwellKey { hunkId: HunkId; lineIdx: number }

interface Watched extends DwellKey { since: number }

export class DwellTracker {
  private watched = new Map<string, Watched>();

  /**
   * Sets the lines now in view. A line that was already watched keeps its start time, a new one
   * starts at `now`, and a line that left the view is forgotten: coming back starts it afresh.
   */
  observe(visible: readonly DwellKey[], now: number): void {
    const next = new Map<string, Watched>();
    for (const { hunkId, lineIdx } of visible) {
      const key = `${hunkId}:${lineIdx}`;
      next.set(key, this.watched.get(key) ?? { hunkId, lineIdx, since: now });
    }
    this.watched = next;
  }

  /** The lines watched for `dwellMs` or longer, by hunk. They stop being watched. */
  takeDue(now: number, dwellMs: number): Map<HunkId, number[]> {
    const due = new Map<HunkId, number[]>();
    for (const [key, line] of this.watched) {
      if (now - line.since < dwellMs) continue;
      this.watched.delete(key);
      const lines = due.get(line.hunkId);
      if (lines) lines.push(line.lineIdx);
      else due.set(line.hunkId, [line.lineIdx]);
    }
    return due;
  }

  /** Milliseconds until the next watched line is due, or null when nothing is watched. */
  nextDueIn(now: number, dwellMs: number): number | null {
    let earliest: number | null = null;
    for (const line of this.watched.values()) {
      if (earliest === null || line.since < earliest) earliest = line.since;
    }
    return earliest === null ? null : Math.max(0, earliest + dwellMs - now);
  }

  /** Forgets everything: the view lost focus, an overlay opened, or the mode changed. */
  clear(): void {
    this.watched.clear();
  }
}

const NO_LINES: ReadonlySet<number> = new Set();
const seenSets = new WeakMap<HunkCoverage, ReadonlySet<number>>();

/** A hunk's seen line indices as a set. Kept per coverage entry, which is replaced on change. */
export function seenSet(entry: HunkCoverage | undefined): ReadonlySet<number> {
  if (!entry) return NO_LINES;
  let set = seenSets.get(entry);
  if (!set) {
    set = new Set(entry.seen);
    seenSets.set(entry, set);
  }
  return set;
}
