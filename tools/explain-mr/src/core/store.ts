// Session files on disk: session.json, walkthrough.json, coverage.json, notes.json.
// Writes are atomic (temp file in the same directory, fsync, rename). A file that cannot be
// used is renamed aside, never silently overwritten.

import { randomBytes } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { mkdir, open, readdir, readFile, rename, unlink } from 'node:fs/promises';
import { basename, dirname, isAbsolute, join } from 'node:path';
import type { RecentSession } from '../shared/ipc';
import type {
  Commit, CoverageFile, NotesFile, ResolvedChange, SessionData, Walkthrough,
} from '../shared/types';
import { ChangeError } from './change';
import { loadDiff } from './diff';
import { dataHome, sessionDir, sessionId } from './paths';
import type { ChangeKey } from './paths';

const SHA = /^[0-9a-f]{40}$/;
const DWELL_LINE_MS = 600;
const DWELL_STEP_MS = 1500;

type Guard<T> = (value: unknown) => value is T;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isStrings(value: unknown): value is string[] {
  return Array.isArray(value) && value.every((v) => typeof v === 'string');
}

function isIndex(value: unknown): value is number {
  return typeof value === 'number' && Number.isInteger(value) && value >= 0;
}

function isNumberOrNull(value: unknown): value is number | null {
  return value === null || (typeof value === 'number' && Number.isFinite(value));
}

export function isCoverageFile(value: unknown): value is CoverageFile {
  if (!isRecord(value) || value.version !== 1 || !isRecord(value.hunks)) return false;
  return Object.values(value.hunks).every((h) =>
    isRecord(h) && Array.isArray(h.seen) && h.seen.every(isIndex)
    && (h.marked === undefined || h.marked === true) && isRecord(h.via));
}

export function isNotesFile(value: unknown): value is NotesFile {
  if (!isRecord(value) || value.version !== 1 || !Array.isArray(value.notes)) return false;
  return value.notes.every((n) =>
    isRecord(n) && typeof n.id === 'string' && typeof n.hunkId === 'string' && typeof n.path === 'string'
    && (n.scope === 'line' || n.scope === 'hunk')
    && isNumberOrNull(n.lineIdx) && isNumberOrNull(n.oldNo) && isNumberOrNull(n.newNo)
    && (n.quote === null || typeof n.quote === 'string')
    && typeof n.body === 'string' && typeof n.createdAt === 'string' && typeof n.updatedAt === 'string');
}

/** The shape the renderer relies on. Whether the excerpts match the diff is the generator's check. */
export function isWalkthrough(value: unknown): value is Walkthrough {
  if (!isRecord(value) || value.version !== 1) return false;
  if (value.kind !== 'walkthrough' && value.kind !== 'summary') return false;
  if (typeof value.title !== 'string' || typeof value.summary !== 'string' || !isRecord(value.meta)) return false;
  if (!Array.isArray(value.nodes) || !Array.isArray(value.edges) || !Array.isArray(value.steps)) return false;
  const nodesOk = value.nodes.every((n) =>
    isRecord(n) && typeof n.id === 'string' && typeof n.label === 'string' && typeof n.kind === 'string');
  const edgesOk = value.edges.every((e) => isRecord(e) && typeof e.from === 'string' && typeof e.to === 'string');
  const stepsOk = value.steps.every((s) =>
    isRecord(s) && typeof s.id === 'string' && typeof s.title === 'string' && typeof s.narration === 'string'
    && typeof s.hunkId === 'string' && typeof s.hunkRef === 'string' && typeof s.path === 'string'
    && isIndex(s.lineStart) && isIndex(s.lineEnd) && typeof s.excerpt === 'string'
    && isStrings(s.focus) && Array.isArray(s.edges) && s.edges.every((e) => isStrings(e) && e.length === 2));
  return nodesOk && edgesOk && stepsOk;
}

/** Validates a `ResolvedChange` that came from a file and returns a copy with only its own fields. */
function parseChange(value: unknown, source: string): ResolvedChange {
  const bad = (what: string): ChangeError => new ChangeError(`${source} is not a change file: ${what}.`);
  if (!isRecord(value)) throw bad('it does not hold an object');
  const { repoRoot, repoKey, base, head, title, description, commits, pr, forge, label } = value;
  if (typeof repoRoot !== 'string' || !isAbsolute(repoRoot)) throw bad('repoRoot must be an absolute path');
  if (typeof repoKey !== 'string' || !/^[\w.-]+$/.test(repoKey) || /^\.+$/.test(repoKey)) throw bad('repoKey is missing or unsafe');
  if (typeof base !== 'string' || !SHA.test(base)) throw bad('base must be a full 40-hex commit id');
  if (typeof head !== 'string' || !SHA.test(head)) throw bad('head must be a full 40-hex commit id');
  if (typeof title !== 'string' || typeof description !== 'string' || typeof label !== 'string') {
    throw bad('title, description and label must be text');
  }
  if (!Array.isArray(commits)) throw bad('commits must be a list');
  const cleanCommits: Commit[] = commits.map((c: unknown) => {
    if (!isRecord(c) || typeof c.sha !== 'string' || !SHA.test(c.sha) || typeof c.subject !== 'string' || typeof c.body !== 'string') {
      throw bad('every commit needs a full sha, a subject and a body');
    }
    return { sha: c.sha, subject: c.subject, body: c.body };
  });
  if (pr !== null && !(typeof pr === 'number' && Number.isInteger(pr) && pr > 0)) throw bad('pr must be null or a positive number');
  if (forge !== null && forge !== 'github' && forge !== 'gitlab') throw bad('forge must be null, "github" or "gitlab"');
  return { repoRoot, repoKey, base, head, title, description, commits: cleanCommits, pr, forge, label };
}

/**
 * Reads a serialised `ResolvedChange` (a session's `session.json`). Throws a `ChangeError`
 * when the file is missing, is not JSON or has the wrong shape. The file is left as it is.
 */
export function readChangeFile(path: string): ResolvedChange {
  let text: string;
  try {
    text = readFileSync(path, 'utf8');
  } catch {
    throw new ChangeError(`Cannot read the change file ${path}.`);
  }
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    throw new ChangeError(`${path} is not a change file: it is not JSON.`);
  }
  return parseChange(value, path);
}

async function moveAside(path: string): Promise<void> {
  const stamp = new Date().toISOString().replace(/[:.]/g, '-');
  await rename(path, `${path}.corrupt-${stamp}-${randomBytes(2).toString('hex')}`);
}

/**
 * Reads a JSON file. A missing file is null. A file that is not JSON, or that `guard` refuses,
 * is renamed to `<name>.corrupt-<timestamp>` and null is returned, so the next write starts
 * clean and the old bytes are still there to look at.
 */
export async function readJson<T = unknown>(path: string, guard?: Guard<T>): Promise<T | null> {
  let text: string;
  try {
    text = await readFile(path, 'utf8');
  } catch (err) {
    if ((err as NodeJS.ErrnoException).code === 'ENOENT') return null;
    throw err;
  }
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    await moveAside(path);
    return null;
  }
  if (guard !== undefined && !guard(value)) {
    await moveAside(path);
    return null;
  }
  return value as T;
}

/**
 * Writes `text` to `path` through a temp file in the same directory: write, fsync, rename.
 * A reader sees the old file or the new one, never part of one. On failure the temp file is
 * removed and the target is untouched. Creates the parent directory.
 */
export async function writeTextAtomic(path: string, text: string): Promise<void> {
  const dir = dirname(path);
  await mkdir(dir, { recursive: true });
  const tmp = join(dir, `.${basename(path)}.${process.pid}.${randomBytes(6).toString('hex')}.tmp`);
  try {
    const file = await open(tmp, 'wx', 0o644);
    try {
      await file.writeFile(text, 'utf8');
      await file.sync();
    } finally {
      await file.close();
    }
    await rename(tmp, path);
  } catch (err) {
    await unlink(tmp).catch(() => undefined);
    throw err;
  }
  // Make the rename itself durable. Not every platform lets a directory be opened; the data is safe either way.
  try {
    const handle = await open(dir, 'r');
    try {
      await handle.sync();
    } finally {
      await handle.close();
    }
  } catch {
    // Nothing to undo.
  }
}

/** `writeTextAtomic` of the pretty-printed value. A value that cannot be serialised rejects before anything is written. */
export async function writeJsonAtomic(path: string, value: unknown): Promise<void> {
  await writeTextAtomic(path, `${JSON.stringify(value, null, 2)}\n`);
}

export function readWalkthrough(dir: string): Promise<Walkthrough | null> {
  return readJson(join(dir, 'walkthrough.json'), isWalkthrough);
}

export async function saveCoverage(change: ChangeKey, coverage: CoverageFile): Promise<void> {
  if (!isCoverageFile(coverage)) throw new Error('Refusing to save coverage with an unexpected shape.');
  await writeJsonAtomic(join(sessionDir(change), 'coverage.json'), coverage);
}

export async function saveNotes(change: ChangeKey, notes: NotesFile): Promise<void> {
  if (!isNotesFile(notes)) throw new Error('Refusing to save notes with an unexpected shape.');
  await writeJsonAtomic(join(sessionDir(change), 'notes.json'), notes);
}

function dwell(raw: string | undefined, fallback: number): number {
  if (raw === undefined || raw.trim() === '') return fallback;
  const ms = Number(raw);
  return Number.isFinite(ms) && ms >= 0 ? Math.round(ms) : fallback;
}

/**
 * Opens (or creates) the session of a resolved change: records it in `session.json` with the
 * time it was opened, then loads the diff and whatever the session already holds.
 * `env` supplies the dwell times; the data directory always comes from `dataHome()`.
 */
export async function loadSession(change: ResolvedChange, env: NodeJS.ProcessEnv = process.env): Promise<SessionData> {
  const dir = sessionDir(change);
  await writeJsonAtomic(join(dir, 'session.json'), { ...change, openedAt: new Date().toISOString() });
  const [diff, walkthrough, coverage, notes] = await Promise.all([
    loadDiff(change.repoRoot, change.base, change.head),
    readWalkthrough(dir),
    readJson(join(dir, 'coverage.json'), isCoverageFile),
    readJson(join(dir, 'notes.json'), isNotesFile),
  ]);
  return {
    id: sessionId(change),
    change,
    diff,
    walkthrough,
    coverage: coverage ?? { version: 1, hunks: {} },
    notes: notes ?? { version: 1, notes: [] },
    dwellMs: {
      line: dwell(env.EXPLAIN_MR_DWELL_LINE_MS, DWELL_LINE_MS),
      step: dwell(env.EXPLAIN_MR_DWELL_STEP_MS, DWELL_STEP_MS),
    },
  };
}

async function subdirs(dir: string): Promise<string[]> {
  const entries = await readdir(dir, { withFileTypes: true }).catch(() => []);
  return entries.filter((e) => e.isDirectory()).map((e) => join(dir, e.name));
}

/** Every session that has been opened, most recently opened first. Unreadable ones are skipped, not moved. */
export async function recentSessions(): Promise<RecentSession[]> {
  const sessions: RecentSession[] = [];
  for (const repoDir of await subdirs(join(dataHome(), 'sessions'))) {
    for (const dir of await subdirs(repoDir)) {
      const file = join(dir, 'session.json');
      try {
        const value: unknown = JSON.parse(await readFile(file, 'utf8'));
        const change = parseChange(value, file);
        const openedAt = isRecord(value) && typeof value.openedAt === 'string' ? value.openedAt : '';
        sessions.push({ id: sessionId(change), change, openedAt });
      } catch {
        // Missing, unreadable or not a change: not a session to offer.
      }
    }
  }
  // ISO timestamps sort as text.
  return sessions.sort((a, b) => (a.openedAt < b.openedAt ? 1 : a.openedAt > b.openedAt ? -1 : 0));
}
