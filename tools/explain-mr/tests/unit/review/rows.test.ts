import { describe, expect, it } from 'vitest';
import {
  buildRows, centeredScrollTop, columnFor, compileSearch, fileRowOf, findInText, findRow, halfPageDown, halfPageUp,
  hunkOffsets, initialCollapsed, lineDown, lineUp, locateHunk, matchFrom, maxLineNo, nextFile, nextHunk, nextMatch,
  numberGutterWidth, ownerStep, positionText, prevFile, prevHunk, rowText, scrollTopFor, searchRows, seekBackward,
  seekForward, toBottom, visibleRange,
} from '../../../src/renderer/review/rows';
import type { Step } from '../../../src/shared/types';
import { file, hunk, sampleDiff } from './fixture';

const diff = sampleDiff();
const rows = buildRows(diff, initialCollapsed(diff));
const kinds = (list: readonly { kind: string }[]): string => list.map((row) => row.kind[0]).join('');

describe('building rows', () => {
  it('starts deleted files, lockfiles and binary files collapsed', () => {
    expect([...initialCollapsed(diff)]).toEqual(['package-lock.json', 'src/gone.ts', 'img/logo.png']);
  });

  it('lays out a file row, then a hunk row and its lines per hunk, and only the file row of a collapsed file', () => {
    expect(kinds(rows)).toBe('fhllllhllffffhlll');
    expect(rows[0]).toEqual({ kind: 'file', fileIdx: 0 });
    expect(rows[1]).toEqual({ kind: 'hunk', fileIdx: 0, hunkIdx: 0 });
    expect(rows[5]).toEqual({ kind: 'line', fileIdx: 0, hunkIdx: 0, lineIdx: 3 });
    expect(rows[8]).toEqual({ kind: 'line', fileIdx: 0, hunkIdx: 1, lineIdx: 1 });
    expect(rows[9]).toEqual({ kind: 'file', fileIdx: 1 });
    expect(rows[16]).toEqual({ kind: 'line', fileIdx: 4, hunkIdx: 0, lineIdx: 2 });
  });

  it('shows every hunk once nothing is collapsed, and nothing but file rows once everything is', () => {
    expect(kinds(buildRows(diff, new Set()))).toBe('fhllllhllfhlfhllffhlll');
    expect(kinds(buildRows(diff, new Set(diff.files.map((entry) => entry.path))))).toBe('fffff');
  });

  it('gives no rows for an empty diff', () => {
    expect(buildRows({ ...diff, files: [] }, new Set())).toEqual([]);
  });

  it('reads the text of each row kind: path, hunk header, line text', () => {
    expect(rowText(diff, rows[0])).toBe('src/a.ts');
    expect(rowText(diff, rows[1])).toBe('@@ -1,3 +1,3 @@');
    expect(rowText(diff, rows[3])).toBe('h1 line 1');
  });
});

describe('line motions', () => {
  it('j and k move one row and stop at the last and the first', () => {
    expect(lineDown(rows.length, 0)).toBe(1);
    expect(lineDown(rows.length, 16)).toBe(16);
    expect(lineUp(rows.length, 5)).toBe(4);
    expect(lineUp(rows.length, 0)).toBe(0);
  });

  it('Ctrl-d and Ctrl-u move half the visible rows, at least one, and clamp at the ends', () => {
    expect(halfPageDown(rows.length, 0, 10)).toBe(5);
    expect(halfPageDown(rows.length, 14, 10)).toBe(16);
    expect(halfPageUp(rows.length, 12, 10)).toBe(7);
    expect(halfPageUp(rows.length, 3, 10)).toBe(0);
    expect(halfPageDown(rows.length, 0, 1)).toBe(1);
    expect(halfPageUp(rows.length, 4, 0)).toBe(3);
  });

  it('G goes to the last row', () => {
    expect(toBottom(rows.length)).toBe(16);
  });

  it('keeps the cursor at 0 in an empty buffer', () => {
    expect(lineDown(0, 0)).toBe(0);
    expect(lineUp(0, 0)).toBe(0);
    expect(halfPageDown(0, 0, 20)).toBe(0);
    expect(toBottom(0)).toBe(0);
  });

  it('seeks to the nearest row that passes a test, or stays put', () => {
    const even = (index: number): boolean => index % 2 === 0;
    expect(seekForward(10, 3, even)).toBe(4);
    expect(seekForward(10, 8, even)).toBe(8);
    expect(seekBackward(10, 3, even)).toBe(2);
    expect(seekBackward(10, 0, even)).toBe(0);
  });
});

describe('hunk motions', () => {
  it('] c goes to the next hunk row, within a file', () => {
    expect(nextHunk(rows, 0)).toBe(1);
    expect(nextHunk(rows, 1)).toBe(6);
    expect(nextHunk(rows, 3)).toBe(6);
  });

  it('] c crosses into the next file and passes over collapsed files', () => {
    expect(nextHunk(rows, 6)).toBe(13);
    expect(nextHunk(rows, 10)).toBe(13);
  });

  it('] c stays put after the last hunk', () => {
    expect(nextHunk(rows, 13)).toBe(13);
    expect(nextHunk(rows, 16)).toBe(16);
  });

  it('[ c goes to the hunk row of the current hunk, then to the one before, across files', () => {
    expect(prevHunk(rows, 3)).toBe(1);
    expect(prevHunk(rows, 8)).toBe(6);
    expect(prevHunk(rows, 6)).toBe(1);
    expect(prevHunk(rows, 13)).toBe(6);
    expect(prevHunk(rows, 9)).toBe(6);
  });

  it('[ c stays put before the first hunk', () => {
    expect(prevHunk(rows, 1)).toBe(1);
    expect(prevHunk(rows, 0)).toBe(0);
  });

  it('stops at the hunks of a file once it is unfolded', () => {
    const unfolded = buildRows(diff, new Set());
    expect(nextHunk(unfolded, 6)).toBe(10);
  });
});

describe('file motions', () => {
  it('] goes to the next file row, collapsed or not, and stays on the last file', () => {
    expect(nextFile(rows, 0)).toBe(9);
    expect(nextFile(rows, 4)).toBe(9);
    expect(nextFile(rows, 9)).toBe(10);
    expect(nextFile(rows, 12)).toBe(12);
    expect(nextFile(rows, 14)).toBe(14);
  });

  it('[ goes to the row of the current file, then to the file before, and stays on the first', () => {
    expect(prevFile(rows, 14)).toBe(12);
    expect(prevFile(rows, 12)).toBe(11);
    expect(prevFile(rows, 3)).toBe(0);
    expect(prevFile(rows, 0)).toBe(0);
  });
});

describe('finding a place', () => {
  it('finds the row of a line by hunk id and line index', () => {
    expect(findRow(rows, diff, 'h1', 2)).toBe(4);
    expect(findRow(rows, diff, 'h2', 1)).toBe(8);
    expect(findRow(rows, diff, 'h5', 0)).toBe(14);
  });

  it('gives the hunk row for no line or a line outside the hunk', () => {
    expect(findRow(rows, diff, 'h1', null)).toBe(1);
    expect(findRow(rows, diff, 'h1', 99)).toBe(1);
  });

  it('gives the file row while the file is collapsed, and -1 for an unknown hunk', () => {
    expect(findRow(rows, diff, 'h3', 0)).toBe(9);
    expect(findRow(rows, diff, 'nope', 0)).toBe(-1);
  });

  it('locates hunks and file rows', () => {
    expect(locateHunk(diff, 'h2')).toEqual({ fileIdx: 0, hunkIdx: 1 });
    expect(locateHunk(diff, 'nope')).toBeNull();
    expect(fileRowOf(rows, 4)).toBe(12);
    expect(fileRowOf(rows, 9)).toBe(-1);
  });

  it('names the walkthrough step that owns a line: range first, then the first step on the hunk', () => {
    const step = (hunkId: string, lineStart: number, lineEnd: number): Step => ({
      id: `${hunkId}-${lineStart}`, title: '', narration: '', hunkId, hunkRef: '', path: '', lineStart, lineEnd, excerpt: '', focus: [], edges: [],
    });
    const steps = [step('h1', 0, 1), step('h5', 0, 2), step('h1', 2, 3)];
    expect(ownerStep(steps, 'h1', 3)).toBe(2);
    expect(ownerStep(steps, 'h1', 0)).toBe(0);
    expect(ownerStep(steps, 'h1', 9)).toBe(0);
    expect(ownerStep(steps, 'h1', null)).toBe(0);
    expect(ownerStep(steps, 'h5', 1)).toBe(1);
    expect(ownerStep(steps, 'h2', 0)).toBe(-1);
  });
});

describe('position', () => {
  const offsets = hunkOffsets(diff);

  it('counts the hunks before each file', () => {
    expect(offsets).toEqual([0, 2, 3, 4, 4, 5]);
  });

  it('writes file, hunk and line for the status line', () => {
    expect(positionText(diff, rows[0], offsets)).toBe('file 1/5');
    expect(positionText(diff, rows[1], offsets)).toBe('file 1/5 · hunk 1/5');
    expect(positionText(diff, rows[3], offsets)).toBe('file 1/5 · hunk 1/5 · line 2');
    expect(positionText(diff, rows[4], offsets)).toBe('file 1/5 · hunk 1/5 · line 2 (old)');
    expect(positionText(diff, rows[15], offsets)).toBe('file 5/5 · hunk 5/5 · line 2');
    expect(positionText(diff, undefined, offsets)).toBe('');
  });

  it('sizes the number gutter by the widest line number', () => {
    expect(maxLineNo(diff.files)).toBe(22);
    expect(numberGutterWidth(22)).toBe(40);
    expect(numberGutterWidth(9999)).toBe(40);
    expect(numberGutterWidth(10_000)).toBe(48);
    expect(numberGutterWidth(123_456)).toBe(64);
    expect(maxLineNo([file('big.ts', [hunk('hx', '+', 41_000)])])).toBe(41_001);
  });
});

describe('scrolling', () => {
  // A view of 400 px shows 20 rows; the buffer has 100.
  it('leaves the offset alone while the cursor is inside the margins', () => {
    expect(scrollTopFor(0, 0, 400, 100)).toBe(0);
    expect(scrollTopFor(15, 0, 400, 100)).toBe(0);
    expect(scrollTopFor(60, 1000, 400, 100)).toBe(1000);
  });

  it('keeps four rows between the cursor and the bottom edge', () => {
    expect(scrollTopFor(16, 0, 400, 100)).toBe(20);
    expect(scrollTopFor(17, 0, 400, 100)).toBe(40);
  });

  it('keeps four rows between the cursor and the top edge', () => {
    expect(scrollTopFor(50, 1000, 400, 100)).toBe(920);
  });

  it('never scrolls past either end, where the margin cannot be kept', () => {
    expect(scrollTopFor(99, 0, 400, 100)).toBe(1600);
    expect(scrollTopFor(1, 600, 400, 100)).toBe(0);
    expect(scrollTopFor(3, 0, 400, 5)).toBe(0);
  });

  it('shrinks the margin in a view too small for it', () => {
    expect(scrollTopFor(5, 0, 60, 100)).toBe(80);
  });

  it('centres a row, as far as the ends allow', () => {
    expect(centeredScrollTop(50, 400, 100)).toBe(820);
    expect(centeredScrollTop(2, 400, 100)).toBe(0);
    expect(centeredScrollTop(99, 400, 100)).toBe(1600);
  });

  it('reports the rows wholly in view', () => {
    expect(visibleRange(0, 400, 100)).toEqual({ first: 0, last: 19 });
    expect(visibleRange(30, 400, 100)).toEqual({ first: 2, last: 20 });
    expect(visibleRange(0, 400, 5)).toEqual({ first: 0, last: 4 });
    expect(visibleRange(0, 0, 100)).toEqual({ first: 0, last: -1 });
  });

  it('moves sideways only when a match is off screen', () => {
    expect(columnFor(0, 10, 3, 80)).toBe(0);
    expect(columnFor(0, 200, 3, 80)).toBe(192);
    expect(columnFor(192, 200, 3, 80)).toBe(192);
    expect(columnFor(192, 10, 3, 80)).toBe(0);
  });
});

describe('search', () => {
  const text = ['Foo bar', 'foo', 'baz Foo foo', 'a.b axb'];
  const search = (query: string) => searchRows(text.length, (row) => text[row], query);

  it('smart case: a lower-case query ignores case', () => {
    expect(search('foo')).toEqual([
      { row: 0, col: 0, len: 3 },
      { row: 1, col: 0, len: 3 },
      { row: 2, col: 4, len: 3 },
      { row: 2, col: 8, len: 3 },
    ]);
  });

  it('smart case: an upper-case letter in the query makes it exact', () => {
    expect(search('Foo')).toEqual([
      { row: 0, col: 0, len: 3 },
      { row: 2, col: 4, len: 3 },
    ]);
    expect(search('FOO')).toEqual([]);
  });

  it('treats the query as plain text, not as a pattern', () => {
    expect(search('a.b')).toEqual([{ row: 3, col: 0, len: 3 }]);
    expect(search('(')).toEqual([]);
  });

  it('finds nothing for an empty query', () => {
    expect(search('')).toEqual([]);
    expect(compileSearch('')).toBeNull();
  });

  it('finds every occurrence in one line, left to right', () => {
    const pattern = compileSearch('ab');
    expect(pattern).not.toBeNull();
    expect(findInText('abXabab', pattern as RegExp)).toEqual([{ col: 0, len: 2 }, { col: 3, len: 2 }, { col: 5, len: 2 }]);
    expect(findInText('abXabab', pattern as RegExp)).toHaveLength(3); // the pattern keeps no position between calls
  });

  it('n goes to the next match and wraps from the last to the first', () => {
    const matches = search('foo');
    expect(nextMatch(matches, { row: 0, col: 0 }, 1)).toBe(1);
    expect(nextMatch(matches, { row: 2, col: 4 }, 1)).toBe(3);
    expect(nextMatch(matches, { row: 2, col: 8 }, 1)).toBe(0);
  });

  it('N goes to the previous match and wraps from the first to the last', () => {
    const matches = search('foo');
    expect(nextMatch(matches, { row: 2, col: 8 }, -1)).toBe(2);
    expect(nextMatch(matches, { row: 0, col: 0 }, -1)).toBe(3);
  });

  it('counts a cursor that is not on a match as the start of its row', () => {
    const matches = search('foo');
    expect(nextMatch(matches, { row: 1, col: -1 }, 1)).toBe(1);
    expect(nextMatch(matches, { row: 1, col: -1 }, -1)).toBe(0);
    expect(nextMatch(matches, { row: 3, col: -1 }, 1)).toBe(0);
  });

  it('starts an incremental search at the first match on or after the cursor row, wrapping', () => {
    const matches = search('foo');
    expect(matchFrom(matches, 0)).toBe(0);
    expect(matchFrom(matches, 2)).toBe(2);
    expect(matchFrom(matches, 3)).toBe(0);
  });

  it('answers -1 when there is nothing to go to', () => {
    expect(nextMatch([], { row: 0, col: 0 }, 1)).toBe(-1);
    expect(nextMatch([], { row: 0, col: 0 }, -1)).toBe(-1);
    expect(matchFrom([], 0)).toBe(-1);
  });
});
