// The checks main runs on everything the renderer sends over IPC.

import { describe, expect, it } from 'vitest';
import {
  asChangeSpec,
  asCoverageFile,
  asExportName,
  asGenerateOptions,
  asGrepOptions,
  asGrepQuery,
  asNotesFile,
  asRepoPath,
  asSide,
} from '../../../src/main/validate';
import type { Note } from '../../../src/shared/types';

const HUNK = '0123456789ab';

const NOTE: Note = {
  id: 'n1',
  hunkId: HUNK,
  path: 'src/app.ts',
  scope: 'line',
  lineIdx: 3,
  oldNo: null,
  newNo: 12,
  quote: '+const a = 1;',
  body: 'Why not a constant?',
  createdAt: '2026-01-01T00:00:00.000Z',
  updatedAt: '2026-01-01T00:00:00.000Z',
};

describe('asExportName', () => {
  it('defaults to notes.md', () => {
    expect(asExportName(undefined)).toBe('notes.md');
    expect(asExportName(null)).toBe('notes.md');
  });

  it.each(['notes.md', 'review 2.md', 'pr-12.notes.md', '.hidden.md'])('accepts the bare name %j', (name) => {
    expect(asExportName(name)).toBe(name);
  });

  it.each([
    '../notes.md', 'a/b.md', 'a\\b.md', '/tmp/notes.md', '..md', 'a..b.md', '.md', 'notes.txt', 'notes.md.json',
    'session.json', ' notes.md', 'no\ntes.md', 'nul\0.md', '', `${'a'.repeat(120)}.md`,
  ])('refuses %j', (name) => {
    expect(() => asExportName(name)).toThrow('The export name must be a file name ending in .md');
  });

  it('refuses a value that is not text', () => {
    expect(() => asExportName(7)).toThrow();
    expect(() => asExportName(['notes.md'])).toThrow();
  });
});

describe('asChangeSpec', () => {
  it('keeps the known fields of each kind and drops the rest', () => {
    expect(asChangeSpec({ repo: '/r', range: 'a..b', title: 'T', description: 'D', extra: 1 })).toEqual({
      repo: '/r', range: 'a..b', title: 'T', description: 'D',
    });
    expect(asChangeSpec({ repo: '/r', pr: '12' })).toEqual({ repo: '/r', pr: '12' });
    expect(asChangeSpec({ repo: '/r', commit: 'abc123', range: undefined })).toEqual({ repo: '/r', commit: 'abc123' });
  });

  it('needs a repo path', () => {
    expect(() => asChangeSpec({ range: 'a..b' })).toThrow('Enter the path to a git checkout.');
    expect(() => asChangeSpec({ repo: '', range: 'a..b' })).toThrow('Enter the path to a git checkout.');
    expect(() => asChangeSpec({ repo: 5, range: 'a..b' })).toThrow('Enter the path to a git checkout.');
    expect(() => asChangeSpec({ repo: '/r\0x', range: 'a..b' })).toThrow('Enter the path to a git checkout.');
  });

  it('needs exactly one of range, commit and pr, as text', () => {
    expect(() => asChangeSpec({ repo: '/r' })).toThrow('Give exactly one of');
    expect(() => asChangeSpec({ repo: '/r', range: 'a..b', pr: '1' })).toThrow('Give exactly one of');
    expect(() => asChangeSpec({ repo: '/r', pr: 12 })).toThrow('The PR number is not valid.');
    expect(() => asChangeSpec({ repo: '/r', commit: '' })).toThrow('The commit is not valid.');
    expect(() => asChangeSpec({ repo: '/r', range: ['a..b'] })).toThrow('The range is not valid.');
  });

  it('refuses a title or description that is not text, and anything that is not an object', () => {
    expect(() => asChangeSpec({ repo: '/r', range: 'a..b', title: 1 })).toThrow('The title must be text.');
    expect(() => asChangeSpec({ repo: '/r', range: 'a..b', description: {} })).toThrow('The description must be text.');
    expect(() => asChangeSpec(null)).toThrow('The change to open is not valid.');
    expect(() => asChangeSpec('/r')).toThrow('The change to open is not valid.');
    expect(() => asChangeSpec([])).toThrow('The change to open is not valid.');
  });
});

describe('readFile and grep arguments', () => {
  it('takes head or base, never a revision', () => {
    expect(asSide('head')).toBe('head');
    expect(asSide('base')).toBe('base');
    for (const rev of ['HEAD', 'main', '4b825dc642cb6eb9a060e54bf8d69288fbee4904', '', undefined, 1]) {
      expect(() => asSide(rev)).toThrow('The file side must be head or base.');
    }
  });

  it('takes a non-empty path without NUL', () => {
    expect(asRepoPath('src/a b.ts')).toBe('src/a b.ts');
    for (const path of ['', 'a\0b', 5, null, 'x'.repeat(4097)]) {
      expect(() => asRepoPath(path)).toThrow('The file path is not valid.');
    }
  });

  it('takes a one-line query of at most 1000 characters', () => {
    expect(asGrepQuery('fn main(')).toBe('fn main(');
    expect(asGrepQuery('-e --files')).toBe('-e --files'); // dashes are data: core passes the query after -e
    expect(() => asGrepQuery('')).toThrow('Enter something to search for.');
    expect(() => asGrepQuery(3)).toThrow('Enter something to search for.');
    expect(() => asGrepQuery('a\nb')).toThrow('The search must be one line.');
    expect(() => asGrepQuery('a\0b')).toThrow('The search must be one line.');
    expect(() => asGrepQuery('x'.repeat(1001))).toThrow('longer than 1000 characters');
  });

  it('takes exactly two booleans as grep options', () => {
    expect(asGrepOptions({ regex: true, ignoreCase: false, max: 1e9 })).toEqual({ regex: true, ignoreCase: false });
    expect(() => asGrepOptions({ regex: 'yes', ignoreCase: false })).toThrow('The search options are not valid.');
    expect(() => asGrepOptions({ regex: true })).toThrow('The search options are not valid.');
    expect(() => asGrepOptions(undefined)).toThrow('The search options are not valid.');
  });
});

describe('asGenerateOptions', () => {
  it('takes force as a boolean and nothing truthy in its place', () => {
    expect(asGenerateOptions({ force: true })).toEqual({ force: true });
    expect(asGenerateOptions({ force: false, extra: 1 })).toEqual({ force: false });
    for (const opts of [{ force: 1 }, { force: 'true' }, {}, null, undefined, true]) {
      expect(() => asGenerateOptions(opts)).toThrow('The generate options are not valid.');
    }
  });
});

describe('asCoverageFile', () => {
  it('rebuilds the file from the checked fields only', () => {
    const clean = asCoverageFile({
      version: 1,
      extra: true,
      hunks: {
        [HUNK]: { seen: [1, 2], marked: true, via: { review: true, other: 1 }, junk: 'x' },
        abcdefabcdef: { seen: [], marked: undefined, via: { walkthrough: true, review: undefined } },
      },
    });
    expect(JSON.parse(JSON.stringify(clean))).toEqual({
      version: 1,
      hunks: {
        [HUNK]: { seen: [1, 2], marked: true, via: { review: true } },
        abcdefabcdef: { seen: [], via: { walkthrough: true } },
      },
    });
  });

  it.each([
    ['not an object', null],
    ['another version', { version: 2, hunks: {} }],
    ['hunks as a list', { version: 1, hunks: [] }],
    ['a key that is not a hunk id', { version: 1, hunks: { '../x': { seen: [], via: {} } } }],
    ['a __proto__ key', JSON.parse(`{"version":1,"hunks":{"__proto__":{"seen":[],"via":{}}}}`)],
    ['seen that is not a list', { version: 1, hunks: { [HUNK]: { seen: 3, via: {} } } }],
    ['a negative index', { version: 1, hunks: { [HUNK]: { seen: [-1], via: {} } } }],
    ['a fractional index', { version: 1, hunks: { [HUNK]: { seen: [1.5], via: {} } } }],
    ['marked false', { version: 1, hunks: { [HUNK]: { seen: [], marked: false, via: {} } } }],
    ['no via', { version: 1, hunks: { [HUNK]: { seen: [] } } }],
  ])('refuses %s', (_name, raw: unknown) => {
    expect(() => asCoverageFile(raw)).toThrow('The coverage to save has an unexpected shape.');
  });
});

describe('asNotesFile', () => {
  it('rebuilds line and hunk notes from the checked fields only', () => {
    const hunkNote = { ...NOTE, id: 'n2', scope: 'hunk', lineIdx: null, newNo: null, quote: null };
    const clean = asNotesFile({ version: 1, notes: [{ ...NOTE, junk: 1 }, hunkNote], extra: 1 });
    expect(clean).toEqual({ version: 1, notes: [NOTE, hunkNote] });
  });

  it.each([
    ['not an object', 'notes'],
    ['another version', { version: 3, notes: [] }],
    ['notes that are not a list', { version: 1, notes: {} }],
    ['a note that is not an object', { version: 1, notes: ['x'] }],
    ['an empty id', { version: 1, notes: [{ ...NOTE, id: '' }] }],
    ['a hunk id of the wrong shape', { version: 1, notes: [{ ...NOTE, hunkId: 'H1' }] }],
    ['an unknown scope', { version: 1, notes: [{ ...NOTE, scope: 'file' }] }],
    ['a line index that is not a number', { version: 1, notes: [{ ...NOTE, lineIdx: '3' }] }],
    ['a missing quote', { version: 1, notes: [{ ...NOTE, quote: undefined }] }],
    ['a body that is not text', { version: 1, notes: [{ ...NOTE, body: 5 }] }],
    ['a missing timestamp', { version: 1, notes: [{ ...NOTE, updatedAt: undefined }] }],
  ])('refuses %s', (_name, raw: unknown) => {
    expect(() => asNotesFile(raw)).toThrow('The notes to save have an unexpected shape.');
  });
});
