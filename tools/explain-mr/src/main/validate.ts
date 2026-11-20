// Shape checks for everything the renderer sends over IPC. Each `as…` function takes the raw
// value, throws an `Error` with a readable message when it is not what the handler expects, and
// returns a fresh value built only from the checked fields (nothing unknown is passed through).
// Pure: no node, no electron.

import type { ChangeSpec, CoverageFile, HunkCoverage, Note, NotesFile } from '../shared/types';

export const DEFAULT_EXPORT_NAME = 'notes.md';

const HUNK_ID = /^[0-9a-f]{12}$/;
// A bare file name ending in `.md`: no separators and no control characters.
const EXPORT_NAME = /^[^/\\\u0000-\u001f\u007f]+\.md$/;
const MAX_EXPORT_NAME = 120;
const MAX_PATH = 4096;
const MAX_REF = 1000;
const MAX_QUERY = 1000;

/** The one object guard of the main process: a non-null, non-array object. Fields stay `unknown`. */
export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isIndex(value: unknown): value is number {
  return typeof value === 'number' && Number.isInteger(value) && value >= 0;
}

function isIndexOrNull(value: unknown): value is number | null {
  return value === null || isIndex(value);
}

/** A string with something in it, no NUL, and no longer than `max`. */
function isText(value: unknown, max: number): value is string {
  return typeof value === 'string' && value !== '' && value.length <= max && !value.includes('\0');
}

/** `open(spec)`: the shape only. What the repo and the revision mean is `resolveChange`'s check. */
export function asChangeSpec(raw: unknown): ChangeSpec {
  if (!isRecord(raw)) throw new Error('The change to open is not valid.');
  const { repo, title, description } = raw;
  if (!isText(repo, MAX_PATH)) throw new Error('Enter the path to a git checkout.');
  if (title !== undefined && typeof title !== 'string') throw new Error('The title must be text.');
  if (description !== undefined && typeof description !== 'string') throw new Error('The description must be text.');

  const kinds = (['range', 'pr', 'commit'] as const).filter((kind) => raw[kind] !== undefined);
  const kind = kinds[0];
  if (kinds.length !== 1 || kind === undefined) {
    throw new Error('Give exactly one of a range, a commit or a PR number.');
  }
  const value = raw[kind];
  if (!isText(value, MAX_REF)) throw new Error(`The ${kind === 'pr' ? 'PR number' : kind} is not valid.`);

  const base = {
    repo,
    ...(title !== undefined && { title }),
    ...(description !== undefined && { description }),
  };
  if (kind === 'range') return { ...base, range: value };
  if (kind === 'pr') return { ...base, pr: value };
  return { ...base, commit: value };
}

/** `readFile`: a path inside the repo's tree. Whether it exists at the revision is `readFileAt`'s check. */
export function asRepoPath(raw: unknown): string {
  if (!isText(raw, MAX_PATH)) throw new Error('The file path is not valid.');
  return raw;
}

/** `readFile`: the side of the change, never a revision. */
export function asSide(raw: unknown): 'head' | 'base' {
  if (raw !== 'head' && raw !== 'base') throw new Error('The file side must be head or base.');
  return raw;
}

export function asGrepQuery(raw: unknown): string {
  if (typeof raw !== 'string' || raw === '') throw new Error('Enter something to search for.');
  if (raw.length > MAX_QUERY) throw new Error(`The search is longer than ${MAX_QUERY} characters.`);
  if (/[\0\n\r]/.test(raw)) throw new Error('The search must be one line.');
  return raw;
}

export function asGrepOptions(raw: unknown): { regex: boolean; ignoreCase: boolean } {
  if (!isRecord(raw) || typeof raw.regex !== 'boolean' || typeof raw.ignoreCase !== 'boolean') {
    throw new Error('The search options are not valid.');
  }
  return { regex: raw.regex, ignoreCase: raw.ignoreCase };
}

/** `generate`: `force` is true only when it is exactly `true`. */
export function asGenerateOptions(raw: unknown): { force: boolean } {
  if (!isRecord(raw) || typeof raw.force !== 'boolean') throw new Error('The generate options are not valid.');
  return { force: raw.force };
}

/**
 * `exportNotes`: a bare file name ending in `.md` (default `notes.md`). No separators, no `..`,
 * so the file can only land inside the session dir, and the `.md` ending keeps it off the
 * session's own `*.json` files.
 */
export function asExportName(raw: unknown): string {
  if (raw === undefined || raw === null) return DEFAULT_EXPORT_NAME;
  if (
    typeof raw !== 'string' ||
    raw.length > MAX_EXPORT_NAME ||
    raw.includes('..') ||
    raw !== raw.trim() ||
    !EXPORT_NAME.test(raw)
  ) {
    throw new Error('The export name must be a file name ending in .md, with no folders.');
  }
  return raw;
}

const BAD_COVERAGE = 'The coverage to save has an unexpected shape.';

export function asCoverageFile(raw: unknown): CoverageFile {
  if (!isRecord(raw) || raw.version !== 1 || !isRecord(raw.hunks)) throw new Error(BAD_COVERAGE);
  const hunks: CoverageFile['hunks'] = {};
  for (const [id, entry] of Object.entries(raw.hunks)) {
    if (!HUNK_ID.test(id) || !isRecord(entry)) throw new Error(BAD_COVERAGE);
    const { seen, marked, via } = entry;
    if (!Array.isArray(seen) || !seen.every(isIndex) || !isRecord(via)) throw new Error(BAD_COVERAGE);
    if (marked !== undefined && marked !== true) throw new Error(BAD_COVERAGE);
    const cleanVia: HunkCoverage['via'] = {};
    if (via.review === true) cleanVia.review = true;
    if (via.walkthrough === true) cleanVia.walkthrough = true;
    hunks[id] = marked === true ? { seen: [...seen], marked, via: cleanVia } : { seen: [...seen], via: cleanVia };
  }
  return { version: 1, hunks };
}

const BAD_NOTES = 'The notes to save have an unexpected shape.';

function asNote(raw: unknown): Note {
  if (!isRecord(raw)) throw new Error(BAD_NOTES);
  const { id, hunkId, path, scope, lineIdx, oldNo, newNo, quote, body, createdAt, updatedAt } = raw;
  if (
    typeof id !== 'string' || id === '' ||
    typeof hunkId !== 'string' || !HUNK_ID.test(hunkId) ||
    typeof path !== 'string' || path === '' ||
    (scope !== 'line' && scope !== 'hunk') ||
    !isIndexOrNull(lineIdx) || !isIndexOrNull(oldNo) || !isIndexOrNull(newNo) ||
    (quote !== null && typeof quote !== 'string') ||
    typeof body !== 'string' ||
    typeof createdAt !== 'string' || typeof updatedAt !== 'string'
  ) {
    throw new Error(BAD_NOTES);
  }
  return { id, hunkId, path, scope, lineIdx, oldNo, newNo, quote, body, createdAt, updatedAt };
}

export function asNotesFile(raw: unknown): NotesFile {
  if (!isRecord(raw) || raw.version !== 1 || !Array.isArray(raw.notes)) throw new Error(BAD_NOTES);
  return { version: 1, notes: raw.notes.map(asNote) };
}
