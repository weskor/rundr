// The dwell rule wired to the app: which lines are in view, whether watching is allowed at all,
// and the one timer that marks lines seen when their time is up. One instance per open change.
//
// A changed line is marked seen (`markSeen(…, 'review')`) after `dwellMs` inside the view, and
// only while all of this holds: a key has been pressed in the diff buffer this session, Review is
// the mode on screen, no overlay is open, no file buffer is on top, the window has focus. When
// any of it stops holding the watch is cleared, so the time starts again from nothing.

import { isCountable } from '../../shared/coverage';
import type { DiffModel } from '../../shared/types';
import { hasFocus, useStore } from '../state/store';
import { DwellTracker, seenSet, type DwellKey } from './dwell';
import type { Row } from './rows';

export class DwellWatch {
  /** The buffer's rows and the range of them wholly in view; Review keeps these current. */
  rows: readonly Row[] = [];
  first = 0;
  last = -1;
  fileOpen = false;
  /** Set by the first key pressed in the diff buffer. Opening a change marks nothing. */
  started = false;

  private readonly diff: DiffModel;
  private readonly dwellMs: number;
  private readonly tracker = new DwellTracker();
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(diff: DiffModel, dwellMs: number) {
    this.diff = diff;
    this.dwellMs = dwellMs;
  }

  /** Call after anything changed: the view, the rows, coverage, mode, overlay, focus. */
  refresh = (): void => {
    clearTimeout(this.timer);
    const store = useStore.getState();
    if (!this.started || this.fileOpen || store.mode !== 'review' || store.overlay !== null || !hasFocus()) {
      this.tracker.clear();
      return;
    }
    const visible: DwellKey[] = [];
    const end = Math.min(this.last, this.rows.length - 1);
    for (let i = Math.max(this.first, 0); i <= end; i++) {
      const row = this.rows[i];
      if (row.kind !== 'line') continue;
      const file = this.diff.files[row.fileIdx];
      if (!isCountable(file)) continue;
      const hunk = file.hunks[row.hunkIdx];
      if (hunk.lines[row.lineIdx].marker === ' ') continue;
      if (seenSet(store.coverage.hunks[hunk.id]).has(row.lineIdx)) continue;
      visible.push({ hunkId: hunk.id, lineIdx: row.lineIdx });
    }
    const now = performance.now();
    this.tracker.observe(visible, now);
    for (const [hunkId, lineIdxs] of this.tracker.takeDue(now, this.dwellMs)) store.markSeen(hunkId, lineIdxs, 'review');
    const wait = this.tracker.nextDueIn(now, this.dwellMs);
    if (wait !== null) this.timer = setTimeout(this.refresh, Math.ceil(wait) + 1);
  };

  stop(): void {
    clearTimeout(this.timer);
    this.tracker.clear();
  }
}
