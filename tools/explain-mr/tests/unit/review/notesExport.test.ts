import { describe, expect, it } from 'vitest';
import { anchorText, noteAnchor, noteQuote, notesToMarkdown, orderNotes } from '../../../src/shared/notesExport';
import type { DiffModel, Hunk, NotesFile, ResolvedChange } from '../../../src/shared/types';
import { file, hunk, note, SHA_A, SHA_B } from './fixture';

const change: ResolvedChange = {
  repoRoot: '/repo', repoKey: 'nudge-12345678', base: SHA_A, head: SHA_B, title: 'Add retry to sender', description: '',
  commits: [], pr: 12, forge: 'github', label: 'nudge #12',
};

const send: Hunk = {
  id: 'h1', ref: 'H1', header: '@@ -10,4 +10,5 @@ function send()', oldStart: 10, oldLines: 4, newStart: 10, newLines: 5,
  section: 'function send()',
  lines: [
    { marker: ' ', text: 'const a = 1;', oldNo: 10, newNo: 10 },
    { marker: '-', text: 'send(a);', oldNo: 11, newNo: null },
    { marker: '+', text: 'send(a, retry);', oldNo: null, newNo: 11 },
    { marker: '+', text: 'log(a);', oldNo: null, newNo: 12 },
    { marker: ' ', text: '}', oldNo: 12, newNo: 13 },
    { marker: ' ', text: '', oldNo: 13, newNo: 14 },
  ],
};

const helper: Hunk = {
  id: 'h2', ref: 'H2', header: '@@ -0,0 +1,2 @@', oldStart: 0, oldLines: 0, newStart: 1, newLines: 2, section: '',
  lines: [
    { marker: '+', text: 'export const retry = 3;', oldNo: null, newNo: 1 },
    { marker: '+', text: 'export const wait = 10;', oldNo: null, newNo: 2 },
  ],
};

const diff: DiffModel = {
  base: SHA_A,
  head: SHA_B,
  files: [file('src/app.ts', [send]), file('src/util/retry_helper.ts', [helper], { status: 'added' })],
};

// Stored out of reading order on purpose.
const notes: NotesFile = {
  version: 1,
  notes: [
    note('n4', { hunkId: 'gone', path: 'src/old.ts', lineIdx: 3, newNo: 42, quote: '+removed later', body: 'Stale.' }),
    note('n3', { hunkId: 'h2', path: 'src/util/retry_helper.ts', scope: 'hunk', body: 'Needs a test.' }),
    note('n1', { lineIdx: 2, newNo: 11, quote: '+send(a, retry);', body: 'Why not a constant?' }),
    note('n2', { lineIdx: 1, oldNo: 11, quote: '-send(a);', body: 'This call had no retry.\nGood to see it go.' }),
  ],
};

const GOLDEN = [
  '# Review notes: nudge #12: Add retry to sender',
  '',
  '- Range: `aaaaaaa..bbbbbbb`',
  '- Notes: 4',
  '',
  '## `src/app.ts`',
  '',
  '### `src/app.ts:11` (old)',
  '',
  '```diff',
  '-send(a);',
  '```',
  '',
  'This call had no retry.',
  'Good to see it go.',
  '',
  '### `src/app.ts:11`',
  '',
  '```diff',
  '+send(a, retry);',
  '```',
  '',
  'Why not a constant?',
  '',
  '## `src/util/retry_helper.ts`',
  '',
  '### `src/util/retry_helper.ts:1-2`',
  '',
  '```diff',
  '@@ -0,0 +1,2 @@',
  '```',
  '',
  'Needs a test.',
  '',
  '## Unanchored',
  '',
  '### `src/old.ts:42`',
  '',
  '```diff',
  '+removed later',
  '```',
  '',
  'Stale.',
  '',
].join('\n');

describe('notesToMarkdown', () => {
  it('rule 8: notes export is correct markdown with file:line anchors (added line, deleted line, hunk, two files, unanchored)', () => {
    expect(notesToMarkdown(change, diff, notes)).toBe(GOLDEN);
  });

  it('rule 8: a line note on an added line is anchored at its new-side line number', () => {
    const markdown = notesToMarkdown(change, diff, { version: 1, notes: [notes.notes[2]] });
    expect(markdown).toContain('### `src/app.ts:11`\n\n```diff\n+send(a, retry);\n```\n\nWhy not a constant?\n');
    expect(markdown).not.toContain('(old)');
  });

  it('rule 8: a line note on a deleted line is anchored at its old line number, marked (old)', () => {
    const markdown = notesToMarkdown(change, diff, { version: 1, notes: [notes.notes[3]] });
    expect(markdown).toContain('### `src/app.ts:11` (old)\n\n```diff\n-send(a);\n```\n');
  });

  it('rule 8: a hunk note is anchored at the new-side range of its hunk and quotes the hunk header', () => {
    const onSend = note('n5', { scope: 'hunk', body: 'Whole hunk.' });
    const markdown = notesToMarkdown(change, diff, { version: 1, notes: [onSend] });
    expect(markdown).toContain('### `src/app.ts:10-14`\n\n```diff\n@@ -10,4 +10,5 @@ function send()\n```\n\nWhole hunk.\n');
  });

  it('gives the same text whatever order the notes are stored in, and ends with one newline', () => {
    const reversed: NotesFile = { version: 1, notes: [...notes.notes].reverse() };
    expect(notesToMarkdown(change, diff, reversed)).toBe(GOLDEN);
    expect(GOLDEN.endsWith('Stale.\n')).toBe(true);
  });

  it('puts a hunk note before the notes on that hunk, and older notes first on the same line', () => {
    const list = [
      note('b', { lineIdx: 2, body: 'second', createdAt: '2026-11-18T11:00:00.000Z' }),
      note('a', { lineIdx: 2, body: 'first' }),
      note('c', { scope: 'hunk', body: 'hunk' }),
    ];
    expect(orderNotes(diff, list).placed.map((placed) => placed.note.body)).toEqual(['hunk', 'first', 'second']);
  });

  it('writes the count line and says so when there are no notes', () => {
    expect(notesToMarkdown(change, diff, { version: 1, notes: [] })).toBe(
      '# Review notes: nudge #12: Add retry to sender\n\n- Range: `aaaaaaa..bbbbbbb`\n- Notes: 0\n\nNo notes.\n',
    );
  });

  it('leaves the title out of the first line when the change has none', () => {
    const untitled = notesToMarkdown({ ...change, title: '  ' }, diff, { version: 1, notes: [] });
    expect(untitled.split('\n')[0]).toBe('# Review notes: nudge #12');
  });

  it('anchors a hunk note in a deleted file at the old range, and a one-line hunk at one number', () => {
    const gone = hunk('h9', '--', 7);
    const one = hunk('h8', '+', 3);
    expect(anchorText(noteAnchor(note('x', { path: 'src/gone.ts', scope: 'hunk' }), gone))).toBe('src/gone.ts:7-8 (old)');
    expect(anchorText(noteAnchor(note('y', { path: 'src/one.ts', scope: 'hunk' }), one))).toBe('src/one.ts:3');
  });

  it('falls back to what the note stored when its hunk is gone', () => {
    expect(anchorText(noteAnchor(note('x', { path: 'src/old.ts', oldNo: 7 }), undefined))).toBe('src/old.ts:7 (old)');
    expect(anchorText(noteAnchor(note('y', { path: 'src/old.ts' }), undefined))).toBe('src/old.ts');
    expect(noteQuote(note('z', { quote: '+kept' }), undefined)).toBe('+kept');
    expect(noteQuote(note('w', { scope: 'hunk' }), undefined)).toBeNull();
  });

  it('uses a longer fence when the quoted line holds backticks, and a wider code span for such a path', () => {
    const ticks: Hunk = { ...helper, id: 'h3', lines: [{ marker: '+', text: 'const fence = "```";', oldNo: null, newNo: 1 }] };
    const odd: DiffModel = { ...diff, files: [file('docs/a`b.md', [ticks], { status: 'added' })] };
    const markdown = notesToMarkdown(change, odd, {
      version: 1,
      notes: [note('n', { hunkId: 'h3', path: 'docs/a`b.md', lineIdx: 0, newNo: 1, body: 'Careful.' })],
    });
    expect(markdown).toContain('## `` docs/a`b.md ``\n');
    expect(markdown).toContain('### `` docs/a`b.md:1 ``\n');
    expect(markdown).toContain('````diff\n+const fence = "```";\n````\n');
  });
});
