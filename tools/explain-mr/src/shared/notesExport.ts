// Review notes as markdown, pure. `:export` writes this text to notes.md and to the clipboard.
//
// Shape of the output:
//
//   # Review notes: <label>: <title>
//
//   - Range: `<base7>..<head7>`
//   - Notes: <count>
//
//   ## `<path>`                      one section per file, in diff order
//
//   ### `<path>:<line>`              a line note: new-side number; a deleted line is
//   ### `<path>:<line>` (old)        written with its old number and "(old)"
//   ### `<path>:<start>-<end>`       a hunk note: the hunk's new-side range
//
//   ```diff
//   <the diff line, or the hunk header>
//   ```
//
//   <body>
//
//   ## Unanchored                    notes whose hunk is no longer in the diff
//
// The same ordering and anchors are used by the notes list in Review.

import type { DiffFile, Hunk, HunkId, DiffModel, Note, NotesFile, ResolvedChange } from './types';

/** Where a note points. `old` marks a line or range numbered on the old side. */
export interface Anchor { ref: string; old: boolean }
/** A note together with the file and hunk it belongs to in the diff. */
export interface PlacedNote { note: Note; file: DiffFile; fileIdx: number; hunk: Hunk; hunkIdx: number }
export interface OrderedNotes { placed: PlacedNote[]; unanchored: Note[] }

function span(start: number, count: number): string {
  return count > 1 ? `${start}-${start + count - 1}` : `${start}`;
}

/**
 * The `path:line` anchor of a note. With the hunk at hand the numbers come from the diff
 * itself; without it (an unanchored note) from what the note stored when it was written.
 */
export function noteAnchor(note: Pick<Note, 'path' | 'scope' | 'lineIdx' | 'oldNo' | 'newNo'>, hunk: Hunk | undefined): Anchor {
  if (note.scope === 'hunk') {
    if (!hunk) return { ref: note.path, old: false };
    if (hunk.newLines > 0) return { ref: `${note.path}:${span(hunk.newStart, hunk.newLines)}`, old: false };
    return { ref: `${note.path}:${span(hunk.oldStart, hunk.oldLines)}`, old: true };
  }
  const line = hunk && note.lineIdx !== null ? hunk.lines[note.lineIdx] : undefined;
  const newNo = line ? line.newNo : note.newNo;
  const oldNo = line ? line.oldNo : note.oldNo;
  if (newNo !== null) return { ref: `${note.path}:${newNo}`, old: false };
  if (oldNo !== null) return { ref: `${note.path}:${oldNo}`, old: true };
  return { ref: note.path, old: false };
}

/** The anchor as plain text: `src/app.ts:12`, `src/app.ts:7 (old)`. */
export function anchorText(anchor: Anchor): string {
  return anchor.old ? `${anchor.ref} (old)` : anchor.ref;
}

/** What the note quotes: its diff line (marker and text), or the hunk header for a hunk note. */
export function noteQuote(note: Pick<Note, 'scope' | 'lineIdx' | 'quote'>, hunk: Hunk | undefined): string | null {
  if (note.scope === 'hunk') return hunk ? hunk.header : note.quote;
  const line = hunk && note.lineIdx !== null ? hunk.lines[note.lineIdx] : undefined;
  return line ? line.marker + line.text : note.quote;
}

function compareText(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

/**
 * Notes in reading order: by file in diff order, then by hunk, then by line (a hunk note comes
 * before the notes on that hunk's lines), then by creation time. Notes whose hunk is not in the
 * diff are returned apart, sorted by path and stored line.
 */
export function orderNotes(diff: DiffModel, notes: readonly Note[]): OrderedNotes {
  const where = new Map<HunkId, Omit<PlacedNote, 'note'>>();
  diff.files.forEach((file, fileIdx) => {
    file.hunks.forEach((hunk, hunkIdx) => where.set(hunk.id, { file, fileIdx, hunk, hunkIdx }));
  });
  const placed: PlacedNote[] = [];
  const unanchored: Note[] = [];
  for (const note of notes) {
    const at = where.get(note.hunkId);
    if (at) placed.push({ note, ...at });
    else unanchored.push(note);
  }
  const lineOf = (note: Note): number => (note.scope === 'hunk' || note.lineIdx === null ? -1 : note.lineIdx);
  const byAge = (a: Note, b: Note): number => compareText(a.createdAt, b.createdAt) || compareText(a.id, b.id);
  placed.sort(
    (a, b) => a.fileIdx - b.fileIdx || a.hunkIdx - b.hunkIdx || lineOf(a.note) - lineOf(b.note) || byAge(a.note, b.note),
  );
  const storedLine = (note: Note): number => note.newNo ?? note.oldNo ?? 0;
  unanchored.sort((a, b) => compareText(a.path, b.path) || storedLine(a) - storedLine(b) || byAge(a, b));
  return { placed, unanchored };
}

/** Inline code that survives backticks in its text. */
function codeSpan(text: string): string {
  if (!text.includes('`')) return `\`${text}\``;
  let longest = 0;
  for (const run of text.match(/`+/g) ?? []) longest = Math.max(longest, run.length);
  const ticks = '`'.repeat(longest + 1);
  return `${ticks} ${text} ${ticks}`;
}

/** A `diff` fence longer than any run of backticks inside it. */
function diffFence(text: string): string {
  let longest = 2;
  for (const run of text.match(/`+/g) ?? []) longest = Math.max(longest, run.length);
  const ticks = '`'.repeat(longest + 1);
  return `${ticks}diff\n${text}\n${ticks}`;
}

function noteBlocks(note: Note, hunk: Hunk | undefined): string[] {
  const anchor = noteAnchor(note, hunk);
  const blocks = [`### ${codeSpan(anchor.ref)}${anchor.old ? ' (old)' : ''}`];
  const quote = noteQuote(note, hunk);
  if (quote !== null) blocks.push(diffFence(quote.replace(/\r$/, '')));
  const body = note.body.replace(/\r\n?/g, '\n').trim();
  if (body !== '') blocks.push(body);
  return blocks;
}

/**
 * The notes of a change as one markdown document. Deterministic: the same notes always give
 * the same text, whatever order they were stored in. Ends with one newline.
 */
export function notesToMarkdown(change: ResolvedChange, diff: DiffModel, notes: NotesFile): string {
  const { placed, unanchored } = orderNotes(diff, notes.notes);
  const title = change.title.trim();
  const blocks = [
    `# Review notes: ${change.label}${title === '' ? '' : `: ${title}`}`,
    `- Range: \`${diff.base.slice(0, 7)}..${diff.head.slice(0, 7)}\`\n- Notes: ${notes.notes.length}`,
  ];
  if (notes.notes.length === 0) blocks.push('No notes.');

  let fileIdx = -1;
  for (const { note, file, fileIdx: idx, hunk } of placed) {
    if (idx !== fileIdx) {
      fileIdx = idx;
      blocks.push(`## ${codeSpan(file.path)}`);
    }
    blocks.push(...noteBlocks(note, hunk));
  }
  if (unanchored.length > 0) {
    blocks.push('## Unanchored');
    for (const note of unanchored) blocks.push(...noteBlocks(note, undefined));
  }
  return `${blocks.join('\n\n')}\n`;
}
