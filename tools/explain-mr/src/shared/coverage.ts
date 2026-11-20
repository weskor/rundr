// Read coverage, pure. The unit is a changed line (`+` or `-`). Lockfiles, deleted files and
// binary files are outside every total, and so are files with no changed lines at all.

import type { CoverageFile, DiffFile, DiffModel, Hunk, HunkCoverage, HunkId } from './types';

export interface Tally { linesSeen: number; linesTotal: number; hunksRead: number; hunksTotal: number }
/**
 * A hunk's own figures (`hunksTotal` is 1, `hunksRead` 0 or 1). `countable: false` means the hunk
 * belongs to a lockfile, a deleted file or a binary file and is in no file or overall total.
 */
export type HunkTally = Tally & { read: boolean; countable: boolean };
export interface CoverageSummary {
  total: Tally;
  files: Record<string /* path */, Tally>;
  hunks: Record<HunkId, HunkTally>;
}
export type SeenVia = 'review' | 'walkthrough';

export const EMPTY_COVERAGE: CoverageFile = { version: 1, hunks: {} };

/** Files whose hunks count toward coverage. */
export function isCountable(file: DiffFile): boolean {
  return !file.isLock && file.status !== 'deleted' && !file.binary;
}

function isChanged(hunk: Hunk, idx: number): boolean {
  const line = hunk.lines[idx];
  return line !== undefined && line.marker !== ' ';
}

function tallyHunk(hunk: Hunk, entry: HunkCoverage | undefined, countable: boolean): HunkTally {
  let linesTotal = 0;
  for (const line of hunk.lines) if (line.marker !== ' ') linesTotal++;
  let linesSeen = 0;
  if (entry?.marked) linesSeen = linesTotal;
  else if (entry) linesSeen = new Set(entry.seen.filter((idx) => isChanged(hunk, idx))).size;
  const read = entry?.marked === true || (linesTotal > 0 && linesSeen === linesTotal);
  return { linesSeen, linesTotal, hunksRead: read ? 1 : 0, hunksTotal: 1, read, countable };
}

/**
 * Per hunk, per file and overall tallies. A hunk is read when it is marked or all its changed
 * lines are seen; a marked hunk counts all its changed lines as seen. Files that are not
 * countable get a zero tally (`linesTotal === 0`: no bar) and add nothing to `total`.
 */
export function summarize(diff: DiffModel, c: CoverageFile): CoverageSummary {
  const total: Tally = { linesSeen: 0, linesTotal: 0, hunksRead: 0, hunksTotal: 0 };
  const files: Record<string, Tally> = {};
  const hunks: Record<HunkId, HunkTally> = {};
  for (const file of diff.files) {
    const countable = isCountable(file);
    const fileTally: Tally = { linesSeen: 0, linesTotal: 0, hunksRead: 0, hunksTotal: 0 };
    for (const hunk of file.hunks) {
      const tally = tallyHunk(hunk, c.hunks[hunk.id], countable);
      hunks[hunk.id] = tally;
      if (!countable || tally.linesTotal === 0) continue;
      fileTally.linesSeen += tally.linesSeen;
      fileTally.linesTotal += tally.linesTotal;
      fileTally.hunksRead += tally.hunksRead;
      fileTally.hunksTotal += 1;
    }
    files[file.path] = fileTally;
    total.linesSeen += fileTally.linesSeen;
    total.linesTotal += fileTally.linesTotal;
    total.hunksRead += fileTally.hunksRead;
    total.hunksTotal += fileTally.hunksTotal;
  }
  return { total, files, hunks };
}

/**
 * Records lines of `hunk` as seen. Only indices of `+`/`-` lines are kept. Returns `coverage`
 * itself when nothing changes, so callers can skip a save.
 */
export function markSeenIn(coverage: CoverageFile, hunk: Hunk, lineIdxs: readonly number[], via: SeenVia): CoverageFile {
  const changed = lineIdxs.filter((idx) => Number.isInteger(idx) && isChanged(hunk, idx));
  if (changed.length === 0) return coverage;
  const entry = coverage.hunks[hunk.id];
  const seen = [...new Set([...(entry?.seen ?? []), ...changed])].sort((a, b) => a - b);
  if (entry && entry.via[via] && seen.length === entry.seen.length) return coverage;
  const next: HunkCoverage = { ...entry, seen, via: { ...entry?.via, [via]: true } };
  return { version: 1, hunks: { ...coverage.hunks, [hunk.id]: next } };
}

/**
 * Toggles `marked` on the given hunks as one group: when every one of them is already marked
 * they are all unmarked, otherwise they are all marked. Seen lines are kept either way.
 */
export function toggleMarkedIn(coverage: CoverageFile, hunkIds: readonly HunkId[]): CoverageFile {
  if (hunkIds.length === 0) return coverage;
  const unmark = hunkIds.every((id) => coverage.hunks[id]?.marked === true);
  const hunks = { ...coverage.hunks };
  for (const id of hunkIds) {
    const entry = hunks[id];
    if (!unmark) {
      hunks[id] = { seen: entry?.seen ?? [], via: entry?.via ?? {}, marked: true };
    } else if (entry) {
      if (entry.seen.length === 0) delete hunks[id];
      else hunks[id] = { seen: entry.seen, via: entry.via };
    }
  }
  return { version: 1, hunks };
}
