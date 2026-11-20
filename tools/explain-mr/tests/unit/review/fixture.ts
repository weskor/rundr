// A small diff for the Review unit tests: a modified file with two hunks, a lockfile, a deleted
// file, a binary file and an added file, in that order.

import type { DiffFile, DiffLine, DiffModel, Hunk, Marker, Note } from '../../../src/shared/types';

/** A hunk whose lines are one per character of `markers` (` `, `+`, `-`), numbered from `start`. */
export function hunk(id: string, markers: string, start = 1): Hunk {
  let oldNo = start;
  let newNo = start;
  const lines = [...markers].map((char, i): DiffLine => {
    const marker = char as Marker;
    const line: DiffLine = {
      marker,
      text: `${id} line ${i}`,
      oldNo: marker === '+' ? null : oldNo,
      newNo: marker === '-' ? null : newNo,
    };
    if (marker !== '+') oldNo += 1;
    if (marker !== '-') newNo += 1;
    return line;
  });
  const oldLines = lines.filter((line) => line.marker !== '+').length;
  const newLines = lines.filter((line) => line.marker !== '-').length;
  return {
    id,
    ref: id.toUpperCase(),
    header: `@@ -${start},${oldLines} +${start},${newLines} @@`,
    oldStart: start,
    oldLines,
    newStart: start,
    newLines,
    section: '',
    lines,
  };
}

export function file(path: string, hunks: Hunk[], over: Partial<DiffFile> = {}): DiffFile {
  return { path, oldPath: null, status: 'modified', binary: false, isLock: false, additions: 0, deletions: 0, hunks, ...over };
}

export const SHA_A = 'a'.repeat(40);
export const SHA_B = 'b'.repeat(40);

/**
 * Rows with the default folds (lockfile, deleted and binary files collapsed):
 *    0 file  src/a.ts
 *    1 hunk  h1        2..5  its four lines (` +- `)
 *    6 hunk  h2        7..8  its two lines (`++`)
 *    9 file  package-lock.json (collapsed, h3)
 *   10 file  src/gone.ts (collapsed, h4)
 *   11 file  img/logo.png (collapsed, no hunks)
 *   12 file  src/b.ts
 *   13 hunk  h5        14..16 its three lines (`+++`)
 */
export function sampleDiff(): DiffModel {
  return {
    base: SHA_A,
    head: SHA_B,
    files: [
      file('src/a.ts', [hunk('h1', ' +- '), hunk('h2', '++', 20)]),
      file('package-lock.json', [hunk('h3', '+')], { isLock: true }),
      file('src/gone.ts', [hunk('h4', '--')], { status: 'deleted' }),
      file('img/logo.png', [], { binary: true }),
      file('src/b.ts', [hunk('h5', '+++')], { status: 'added' }),
    ],
  };
}

export function note(id: string, over: Partial<Note>): Note {
  return {
    id,
    hunkId: 'h1',
    path: 'src/app.ts',
    scope: 'line',
    lineIdx: null,
    oldNo: null,
    newNo: null,
    quote: null,
    body: '',
    createdAt: '2026-11-18T10:00:00.000Z',
    updatedAt: '2026-11-18T10:00:00.000Z',
    ...over,
  };
}
