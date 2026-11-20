import { describe, expect, it } from 'vitest';
import { EMPTY_COVERAGE, isCountable, markSeenIn, summarize, toggleMarkedIn } from '../../../src/shared/coverage';
import type { CoverageFile, DiffFile, DiffModel, Hunk, Marker } from '../../../src/shared/types';

/** A hunk from a string of markers: "  +-+ " is context, context, add, delete, add, context. */
function hunk(id: string, markers: string): Hunk {
  const lines = [...markers].map((marker, i) => ({
    marker: marker as Marker,
    text: `line ${i}`,
    oldNo: marker === '+' ? null : i + 1,
    newNo: marker === '-' ? null : i + 1,
  }));
  return { id, ref: id, header: '@@ -1,1 +1,1 @@', oldStart: 1, oldLines: 1, newStart: 1, newLines: 1, section: '', lines };
}

function file(path: string, hunks: Hunk[], over: Partial<DiffFile> = {}): DiffFile {
  return { path, oldPath: null, status: 'modified', binary: false, isLock: false, additions: 0, deletions: 0, hunks, ...over };
}

function diffOf(...files: DiffFile[]): DiffModel {
  return { base: 'a'.repeat(40), head: 'b'.repeat(40), files };
}

// h1: changed lines at 1, 2; h2: changed lines at 0, 2, 3.
const h1 = hunk('h1', ' +- ');
const h2 = hunk('h2', '+ ++');
const source = file('src/app.ts', [h1, h2]);

describe('isCountable', () => {
  it('excludes lockfiles, deleted files and binary files', () => {
    expect(isCountable(source)).toBe(true);
    expect(isCountable(file('new.ts', [], { status: 'added' }))).toBe(true);
    expect(isCountable(file('moved.ts', [], { status: 'renamed', oldPath: 'old.ts' }))).toBe(true);
    expect(isCountable(file('Cargo.lock', [], { isLock: true }))).toBe(false);
    expect(isCountable(file('gone.ts', [], { status: 'deleted' }))).toBe(false);
    expect(isCountable(file('logo.png', [], { binary: true }))).toBe(false);
  });
});

describe('markSeenIn', () => {
  it('keeps only indices of changed lines, sorted and without duplicates', () => {
    const coverage = markSeenIn(EMPTY_COVERAGE, h1, [3, 2, 0, 1, 2], 'review');
    expect(coverage.hunks.h1).toEqual({ seen: [1, 2], via: { review: true } });
  });

  it('drops context-line, out-of-range and fractional indices', () => {
    expect(markSeenIn(EMPTY_COVERAGE, h1, [0, 3], 'review')).toBe(EMPTY_COVERAGE);
    expect(markSeenIn(EMPTY_COVERAGE, h1, [-1, 4, 99, 1.5, Number.NaN], 'review')).toBe(EMPTY_COVERAGE);
  });

  it('returns a new file and leaves the input untouched', () => {
    const before: CoverageFile = { version: 1, hunks: { h1: { seen: [1], via: { review: true } } } };
    const after = markSeenIn(before, h1, [2], 'walkthrough');
    expect(after).not.toBe(before);
    expect(before.hunks.h1).toEqual({ seen: [1], via: { review: true } });
    expect(after.hunks.h1).toEqual({ seen: [1, 2], via: { review: true, walkthrough: true } });
  });

  it('returns the same file when nothing new was seen', () => {
    const before = markSeenIn(EMPTY_COVERAGE, h1, [1, 2], 'review');
    expect(markSeenIn(before, h1, [2, 1], 'review')).toBe(before);
  });

  it('records a second source for lines already seen', () => {
    const before = markSeenIn(EMPTY_COVERAGE, h1, [1], 'review');
    const after = markSeenIn(before, h1, [1], 'walkthrough');
    expect(after.hunks.h1).toEqual({ seen: [1], via: { review: true, walkthrough: true } });
  });

  it('keeps the marked flag', () => {
    const marked = toggleMarkedIn(EMPTY_COVERAGE, ['h1']);
    expect(markSeenIn(marked, h1, [1], 'review').hunks.h1).toEqual({ seen: [1], marked: true, via: { review: true } });
  });
});

describe('toggleMarkedIn', () => {
  it('marks, then unmarks, one hunk', () => {
    const marked = toggleMarkedIn(EMPTY_COVERAGE, ['h1']);
    expect(marked.hunks.h1).toEqual({ seen: [], via: {}, marked: true });
    expect(toggleMarkedIn(marked, ['h1']).hunks).toEqual({});
  });

  it('keeps seen lines when unmarking', () => {
    const seen = markSeenIn(EMPTY_COVERAGE, h1, [1], 'review');
    const unmarked = toggleMarkedIn(toggleMarkedIn(seen, ['h1']), ['h1']);
    expect(unmarked.hunks.h1).toEqual({ seen: [1], via: { review: true } });
  });

  it('marks every hunk of a group unless all are marked already', () => {
    const one = toggleMarkedIn(EMPTY_COVERAGE, ['h1']);
    const both = toggleMarkedIn(one, ['h1', 'h2']);
    expect(both.hunks.h1.marked).toBe(true);
    expect(both.hunks.h2.marked).toBe(true);
    expect(toggleMarkedIn(both, ['h1', 'h2']).hunks).toEqual({});
  });

  it('does nothing for an empty group', () => {
    expect(toggleMarkedIn(EMPTY_COVERAGE, [])).toBe(EMPTY_COVERAGE);
  });
});

describe('summarize', () => {
  it('counts changed lines and hunks per hunk, per file and overall', () => {
    const coverage = markSeenIn(markSeenIn(EMPTY_COVERAGE, h1, [1, 2], 'review'), h2, [0], 'walkthrough');
    const summary = summarize(diffOf(source), coverage);
    expect(summary.hunks.h1).toEqual({ linesSeen: 2, linesTotal: 2, hunksRead: 1, hunksTotal: 1, read: true, countable: true });
    expect(summary.hunks.h2).toEqual({ linesSeen: 1, linesTotal: 3, hunksRead: 0, hunksTotal: 1, read: false, countable: true });
    expect(summary.files['src/app.ts']).toEqual({ linesSeen: 3, linesTotal: 5, hunksRead: 1, hunksTotal: 2 });
    expect(summary.total).toEqual({ linesSeen: 3, linesTotal: 5, hunksRead: 1, hunksTotal: 2 });
  });

  it('starts at zero with empty coverage', () => {
    const summary = summarize(diffOf(source), EMPTY_COVERAGE);
    expect(summary.total).toEqual({ linesSeen: 0, linesTotal: 5, hunksRead: 0, hunksTotal: 2 });
    expect(summary.hunks.h1.read).toBe(false);
  });

  it('counts every changed line of a marked hunk as seen', () => {
    const summary = summarize(diffOf(source), toggleMarkedIn(EMPTY_COVERAGE, ['h2']));
    expect(summary.hunks.h2).toMatchObject({ linesSeen: 3, linesTotal: 3, read: true });
    expect(summary.total).toEqual({ linesSeen: 3, linesTotal: 5, hunksRead: 1, hunksTotal: 2 });
  });

  it('ignores context-line and stale indices found in a stored file', () => {
    const stored: CoverageFile = { version: 1, hunks: { h1: { seen: [0, 1, 1, 3, 42], via: { review: true } } } };
    const summary = summarize(diffOf(source), stored);
    expect(summary.hunks.h1).toMatchObject({ linesSeen: 1, linesTotal: 2, read: false });
    expect(summary.total.linesSeen).toBe(1);
  });

  it('ignores coverage for hunks that are not in the diff', () => {
    const stored: CoverageFile = { version: 1, hunks: { gone: { seen: [0, 1], marked: true, via: {} } } };
    const summary = summarize(diffOf(source), stored);
    expect(summary.total).toEqual({ linesSeen: 0, linesTotal: 5, hunksRead: 0, hunksTotal: 2 });
    expect(summary.hunks.gone).toBeUndefined();
  });

  it('keeps lockfiles, deleted files and binary files outside totals', () => {
    const lock = file('Cargo.lock', [hunk('lock', '++++++++')], { isLock: true });
    const deleted = file('old.ts', [hunk('del', '----')], { status: 'deleted' });
    const binary = file('logo.png', [hunk('bin', '+')], { binary: true });
    // Even fully seen and marked, they add nothing.
    let coverage = markSeenIn(EMPTY_COVERAGE, lock.hunks[0], [0, 1, 2, 3, 4, 5, 6, 7], 'review');
    coverage = toggleMarkedIn(coverage, ['del', 'bin']);
    const summary = summarize(diffOf(source, lock, deleted, binary), coverage);

    expect(summary.total).toEqual({ linesSeen: 0, linesTotal: 5, hunksRead: 0, hunksTotal: 2 });
    for (const path of ['Cargo.lock', 'old.ts', 'logo.png']) {
      expect(summary.files[path]).toEqual({ linesSeen: 0, linesTotal: 0, hunksRead: 0, hunksTotal: 0 });
    }
    // The hunks still report their own state, flagged as not countable.
    expect(summary.hunks.lock).toMatchObject({ linesSeen: 8, linesTotal: 8, read: true, countable: false });
    expect(summary.hunks.del).toMatchObject({ read: true, countable: false });
    expect(summary.hunks.bin).toMatchObject({ read: true, countable: false });
  });

  it('keeps files with zero changed lines outside totals', () => {
    const modeOnly = file('bin/run.sh', []);
    const renameOnly = file('src/new-name.ts', [], { status: 'renamed', oldPath: 'src/old-name.ts' });
    const summary = summarize(diffOf(source, modeOnly, renameOnly), EMPTY_COVERAGE);
    expect(summary.files['bin/run.sh']).toEqual({ linesSeen: 0, linesTotal: 0, hunksRead: 0, hunksTotal: 0 });
    expect(summary.files['src/new-name.ts']).toEqual({ linesSeen: 0, linesTotal: 0, hunksRead: 0, hunksTotal: 0 });
    expect(summary.total).toEqual({ linesSeen: 0, linesTotal: 5, hunksRead: 0, hunksTotal: 2 });
  });

  it('gives an empty diff an empty summary', () => {
    expect(summarize(diffOf(), EMPTY_COVERAGE)).toEqual({
      total: { linesSeen: 0, linesTotal: 0, hunksRead: 0, hunksTotal: 0 },
      files: {},
      hunks: {},
    });
  });
});
