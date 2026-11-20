// The Review buffer as data, pure. A diff becomes one flat array of fixed-height rows (file,
// hunk, line); every motion and every search step is a function from rows and a cursor index
// to a new cursor index. Nothing here touches the DOM or the store.

import type { DiffFile, DiffModel, HunkId, Step } from '../../shared/types';

export const ROW_HEIGHT = 20;
/** Rows kept between the cursor and the top or bottom edge of the view. */
export const SCROLL_MARGIN = 4;
/** Columns moved by `z l` and `z h`. */
export const COLUMN_STEP = 16;

export type Row =
  | { kind: 'file'; fileIdx: number }
  | { kind: 'hunk'; fileIdx: number; hunkIdx: number }
  | { kind: 'line'; fileIdx: number; hunkIdx: number; lineIdx: number };

// ---------------------------------------------------------------------------------------------
// Building

/** The paths that start folded to their file row: deleted files, lockfiles and binary files. */
export function initialCollapsed(diff: DiffModel): Set<string> {
  const collapsed = new Set<string>();
  for (const file of diff.files) {
    if (file.status === 'deleted' || file.isLock || file.binary) collapsed.add(file.path);
  }
  return collapsed;
}

/** One file row per file; under it, unless the file is collapsed, a hunk row and its line rows per hunk. */
export function buildRows(diff: DiffModel, collapsed: ReadonlySet<string>): Row[] {
  const rows: Row[] = [];
  diff.files.forEach((file, fileIdx) => {
    rows.push({ kind: 'file', fileIdx });
    if (collapsed.has(file.path)) return;
    file.hunks.forEach((hunk, hunkIdx) => {
      rows.push({ kind: 'hunk', fileIdx, hunkIdx });
      for (let lineIdx = 0; lineIdx < hunk.lines.length; lineIdx++) rows.push({ kind: 'line', fileIdx, hunkIdx, lineIdx });
    });
  });
  return rows;
}

/** The text a row shows, which is also what search looks through. */
export function rowText(diff: DiffModel, row: Row): string {
  const file = diff.files[row.fileIdx];
  if (row.kind === 'file') return file.path;
  const hunk = file.hunks[row.hunkIdx];
  return row.kind === 'hunk' ? hunk.header : hunk.lines[row.lineIdx].text;
}

// ---------------------------------------------------------------------------------------------
// Motions. `count` is the number of rows in the buffer; an empty buffer keeps the cursor at 0.

function clampRow(count: number, index: number): number {
  return Math.min(Math.max(index, 0), Math.max(count - 1, 0));
}

export function lineDown(count: number, cursor: number): number {
  return clampRow(count, cursor + 1);
}

export function lineUp(count: number, cursor: number): number {
  return clampRow(count, cursor - 1);
}

/** Half of the visible rows, at least one. `pageRows` is how many rows the view shows. */
export function halfPageDown(count: number, cursor: number, pageRows: number): number {
  return clampRow(count, cursor + Math.max(1, Math.floor(pageRows / 2)));
}

export function halfPageUp(count: number, cursor: number, pageRows: number): number {
  return clampRow(count, cursor - Math.max(1, Math.floor(pageRows / 2)));
}

export function toBottom(count: number): number {
  return clampRow(count, count - 1);
}

/** The first index after `cursor` where `test` holds, or `cursor` when there is none. */
export function seekForward(count: number, cursor: number, test: (index: number) => boolean): number {
  for (let i = cursor + 1; i < count; i++) if (test(i)) return i;
  return clampRow(count, cursor);
}

/** The last index before `cursor` where `test` holds, or `cursor` when there is none. */
export function seekBackward(count: number, cursor: number, test: (index: number) => boolean): number {
  for (let i = Math.min(cursor, count) - 1; i >= 0; i--) if (test(i)) return i;
  return clampRow(count, cursor);
}

/** `] c`: the next hunk row, in this file or a later one. Collapsed files have none to stop at. */
export function nextHunk(rows: readonly Row[], cursor: number): number {
  return seekForward(rows.length, cursor, (i) => rows[i].kind === 'hunk');
}

/** `[ c`: from inside a hunk, its hunk row; from a hunk row, the hunk row before it. */
export function prevHunk(rows: readonly Row[], cursor: number): number {
  return seekBackward(rows.length, cursor, (i) => rows[i].kind === 'hunk');
}

/** `]`: the next file row. */
export function nextFile(rows: readonly Row[], cursor: number): number {
  return seekForward(rows.length, cursor, (i) => rows[i].kind === 'file');
}

/** `[`: from inside a file, its file row; from a file row, the file row before it. */
export function prevFile(rows: readonly Row[], cursor: number): number {
  return seekBackward(rows.length, cursor, (i) => rows[i].kind === 'file');
}

/** The index of a file's own row, or -1. */
export function fileRowOf(rows: readonly Row[], fileIdx: number): number {
  return rows.findIndex((row) => row.kind === 'file' && row.fileIdx === fileIdx);
}

/** Where a hunk sits in the diff, or null when the diff has no such hunk. */
export function locateHunk(diff: DiffModel, hunkId: HunkId): { fileIdx: number; hunkIdx: number } | null {
  for (let fileIdx = 0; fileIdx < diff.files.length; fileIdx++) {
    const hunkIdx = diff.files[fileIdx].hunks.findIndex((hunk) => hunk.id === hunkId);
    if (hunkIdx !== -1) return { fileIdx, hunkIdx };
  }
  return null;
}

/**
 * The row of line `lineIdx` of a hunk. `lineIdx` null, or outside the hunk, gives the hunk row;
 * a collapsed file gives its file row; an unknown hunk gives -1.
 */
export function findRow(rows: readonly Row[], diff: DiffModel, hunkId: HunkId, lineIdx: number | null): number {
  const at = locateHunk(diff, hunkId);
  if (!at) return -1;
  let fileRow = -1;
  let hunkRow = -1;
  for (let i = 0; i < rows.length; i++) {
    const row = rows[i];
    if (row.fileIdx < at.fileIdx) continue;
    if (row.fileIdx > at.fileIdx) break;
    if (row.kind === 'file') fileRow = i;
    else if (row.hunkIdx === at.hunkIdx) {
      if (row.kind === 'hunk') hunkRow = i;
      else if (row.lineIdx === lineIdx) return i;
    } else if (row.hunkIdx > at.hunkIdx) break;
  }
  return hunkRow !== -1 ? hunkRow : fileRow;
}

/**
 * The walkthrough step that owns a place in the diff: the first step on that hunk whose line
 * range holds `lineIdx`, else the first step on that hunk, else -1.
 */
export function ownerStep(steps: readonly Step[], hunkId: HunkId, lineIdx: number | null): number {
  let first = -1;
  for (let i = 0; i < steps.length; i++) {
    const step = steps[i];
    if (step.hunkId !== hunkId) continue;
    if (first === -1) first = i;
    if (lineIdx !== null && lineIdx >= step.lineStart && lineIdx <= step.lineEnd) return i;
  }
  return first;
}

// ---------------------------------------------------------------------------------------------
// Position

/** For each file, how many hunks come before it in the diff; one extra entry holds the total. */
export function hunkOffsets(diff: DiffModel): number[] {
  const offsets = [0];
  for (const file of diff.files) offsets.push(offsets[offsets.length - 1] + file.hunks.length);
  return offsets;
}

/** The status line's position: `file 3/26 · hunk 7/41 · line 212`. */
export function positionText(diff: DiffModel, row: Row | undefined, offsets: readonly number[]): string {
  if (!row) return '';
  const parts = [`file ${row.fileIdx + 1}/${diff.files.length}`];
  if (row.kind === 'file') return parts[0];
  parts.push(`hunk ${offsets[row.fileIdx] + row.hunkIdx + 1}/${offsets[offsets.length - 1]}`);
  if (row.kind === 'line') {
    const line = diff.files[row.fileIdx].hunks[row.hunkIdx].lines[row.lineIdx];
    const no = line.newNo ?? line.oldNo;
    if (no !== null) parts.push(line.newNo === null ? `line ${no} (old)` : `line ${no}`);
  }
  return parts.join(' · ');
}

/** The widest line number a diff file can show, for sizing the number gutters. */
export function maxLineNo(files: readonly DiffFile[]): number {
  let max = 0;
  for (const file of files) {
    for (const hunk of file.hunks) max = Math.max(max, hunk.oldStart + hunk.oldLines, hunk.newStart + hunk.newLines);
  }
  return max;
}

/** Width in px of one number gutter that holds `maxNo`, on the 8 px grid. */
export function numberGutterWidth(maxNo: number): number {
  const digits = String(Math.max(maxNo, 1)).length;
  return digits <= 4 ? 40 : digits <= 5 ? 48 : 64;
}

// ---------------------------------------------------------------------------------------------
// Scrolling

/**
 * The scroll offset that keeps the cursor row inside the view with `margin` rows to spare on
 * both sides. Returns `scrollTop` unchanged when the cursor already sits there.
 */
export function scrollTopFor(
  cursor: number, scrollTop: number, viewHeight: number, count: number,
  rowHeight = ROW_HEIGHT, margin = SCROLL_MARGIN,
): number {
  const viewRows = Math.floor(viewHeight / rowHeight);
  const spare = Math.max(0, Math.min(margin, Math.floor((viewRows - 1) / 2)));
  const highest = (cursor - spare) * rowHeight; // any further down and the top margin is lost
  const lowest = (cursor + 1 + spare) * rowHeight - viewHeight; // any further up and the bottom one is
  const wanted = Math.max(Math.min(scrollTop, highest), lowest);
  return Math.min(Math.max(wanted, 0), Math.max(0, count * rowHeight - viewHeight));
}

/** The scroll offset that puts the cursor row in the middle of the view. */
export function centeredScrollTop(cursor: number, viewHeight: number, count: number, rowHeight = ROW_HEIGHT): number {
  const above = Math.floor((viewHeight - rowHeight) / 2 / rowHeight) * rowHeight;
  return Math.min(Math.max(cursor * rowHeight - above, 0), Math.max(0, count * rowHeight - viewHeight));
}

/** The rows that are wholly inside the view. `last < first` means none. */
export function visibleRange(scrollTop: number, viewHeight: number, count: number, rowHeight = ROW_HEIGHT): { first: number; last: number } {
  const first = Math.ceil(scrollTop / rowHeight);
  const last = Math.min(count - 1, Math.floor((scrollTop + viewHeight) / rowHeight) - 1);
  return { first, last };
}

/**
 * The horizontal offset (in columns) that shows a match: unchanged when the match is already
 * visible, 0 when it fits on the first screen, else the match is brought near the left edge.
 */
export function columnFor(current: number, matchCol: number, matchLen: number, visibleCols: number): number {
  if (matchCol >= current && matchCol + matchLen <= current + visibleCols) return current;
  if (matchCol + matchLen <= visibleCols) return 0;
  return Math.max(0, Math.floor((matchCol - COLUMN_STEP / 2) / COLUMN_STEP) * COLUMN_STEP);
}

// ---------------------------------------------------------------------------------------------
// Search: a plain substring, smart case (an upper-case letter in the query makes it exact).

export interface Hit { col: number; len: number }
export interface Match extends Hit { row: number }

let compiled: { query: string; pattern: RegExp | null } = { query: '', pattern: null };

/** The query as a global pattern, or null for an empty query. The last one is kept. */
export function compileSearch(query: string): RegExp | null {
  if (query === compiled.query) return compiled.pattern;
  const exact = query !== query.toLowerCase();
  const pattern = query === '' ? null : new RegExp(query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), exact ? 'g' : 'gi');
  compiled = { query, pattern };
  return pattern;
}

/** Every occurrence in one line, left to right, not overlapping. */
export function findInText(text: string, pattern: RegExp): Hit[] {
  const hits: Hit[] = [];
  pattern.lastIndex = 0;
  for (let found = pattern.exec(text); found !== null; found = pattern.exec(text)) {
    hits.push({ col: found.index, len: found[0].length });
  }
  return hits;
}

/** Every occurrence of `query` in a buffer of `count` rows, in reading order. */
export function searchRows(count: number, textAt: (row: number) => string, query: string): Match[] {
  const pattern = compileSearch(query);
  if (!pattern) return [];
  const matches: Match[] = [];
  for (let row = 0; row < count; row++) {
    for (const hit of findInText(textAt(row), pattern)) matches.push({ row, col: hit.col, len: hit.len });
  }
  return matches;
}

/** The index of the first match on or after `row`, wrapping to the first; -1 when there are none. */
export function matchFrom(matches: readonly Match[], row: number): number {
  if (matches.length === 0) return -1;
  const index = matches.findIndex((match) => match.row >= row);
  return index === -1 ? 0 : index;
}

/**
 * The index of the match after (`dir` 1) or before (`dir` -1) the place `from`, wrapping round
 * the buffer; -1 when there are none. A cursor that is not on a match counts as column -1.
 */
export function nextMatch(matches: readonly Match[], from: { row: number; col: number }, dir: 1 | -1): number {
  if (matches.length === 0) return -1;
  if (dir === 1) {
    const index = matches.findIndex((match) => match.row > from.row || (match.row === from.row && match.col > from.col));
    return index === -1 ? 0 : index;
  }
  const index = matches.findLastIndex((match) => match.row < from.row || (match.row === from.row && match.col < from.col));
  return index === -1 ? matches.length - 1 : index;
}
