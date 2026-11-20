import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { ChangeError, resolveChange } from '../../../src/core/change';
import { dataHome, sessionDir, sessionId } from '../../../src/core/paths';
import {
  loadSession, readChangeFile, readJson, readWalkthrough, recentSessions, saveCoverage, saveNotes,
  writeJsonAtomic, writeTextAtomic,
} from '../../../src/core/store';
import type { CoverageFile, NotesFile, ResolvedChange, Walkthrough } from '../../../src/shared/types';
import { cleanup, commitAll, makeRepo, tempDir, write } from './helpers';

const savedHome = process.env.EXPLAIN_MR_HOME;
let home: string;
let repo: string;
let first: ResolvedChange;
let second: ResolvedChange;

beforeAll(async () => {
  home = tempDir();
  process.env.EXPLAIN_MR_HOME = home;
  repo = makeRepo();
  write(repo, 'a.txt', 'one\n');
  commitAll(repo, 'base');
  write(repo, 'a.txt', 'one\ntwo\n');
  const c2 = commitAll(repo, 'add two');
  write(repo, 'b.txt', 'bee\n');
  const c3 = commitAll(repo, 'add b');
  first = await resolveChange({ repo, commit: c2 });
  second = await resolveChange({ repo, commit: c3 });
});

afterAll(() => {
  if (savedHome === undefined) delete process.env.EXPLAIN_MR_HOME;
  else process.env.EXPLAIN_MR_HOME = savedHome;
  cleanup();
});

describe('paths', () => {
  it('dataHome prefers EXPLAIN_MR_HOME, then the platform default', () => {
    expect(dataHome({ EXPLAIN_MR_HOME: '/custom', XDG_DATA_HOME: '/xdg' }, 'linux')).toBe('/custom');
    expect(dataHome({ XDG_DATA_HOME: '/xdg' }, 'linux')).toBe('/xdg/explain-mr');
    expect(dataHome({}, 'linux')).toBe(join(homedir(), '.local', 'share', 'explain-mr'));
    expect(dataHome({ XDG_DATA_HOME: '/xdg' }, 'darwin')).toBe(join(homedir(), 'Library', 'Application Support', 'explain-mr'));
    expect(dataHome()).toBe(home);
  });

  it('keys a session by repository and the first 12 hex of base and head', () => {
    const span = `${first.base.slice(0, 12)}..${first.head.slice(0, 12)}`;
    expect(sessionId(first)).toBe(`${first.repoKey}/${span}`);
    expect(sessionDir(first)).toBe(join(home, 'sessions', first.repoKey, span));
  });

  it('refuses a key that could leave the sessions directory', () => {
    expect(() => sessionDir({ ...first, repoKey: '..' })).toThrow();
    expect(() => sessionDir({ ...first, repoKey: 'a/b' })).toThrow();
    expect(() => sessionDir({ ...first, head: '../../etc' })).toThrow();
    expect(() => sessionId({ ...first, base: 'abc' })).toThrow();
  });
});

describe('atomic writes', () => {
  it('creates the parent directory and leaves only the file', async () => {
    const dir = join(tempDir(), 'deep', 'er');
    await writeJsonAtomic(join(dir, 'v.json'), { a: 1 });
    expect(readdirSync(dir)).toEqual(['v.json']);
    expect(JSON.parse(readFileSync(join(dir, 'v.json'), 'utf8'))).toEqual({ a: 1 });
  });

  it('replaces an existing file and leaves no temp file', async () => {
    const dir = tempDir();
    const path = join(dir, 'v.txt');
    await writeTextAtomic(path, 'old');
    await writeTextAtomic(path, 'new and longer');
    expect(readFileSync(path, 'utf8')).toBe('new and longer');
    expect(readdirSync(dir)).toEqual(['v.txt']);
  });

  it('on a failed rename, removes the temp file and writes nothing', async () => {
    const dir = tempDir();
    const target = join(dir, 'target.json');
    mkdirSync(target); // a file cannot be renamed over a directory
    await expect(writeJsonAtomic(target, { a: 1 })).rejects.toThrow();
    expect(readdirSync(dir)).toEqual(['target.json']);
    expect(readdirSync(target)).toEqual([]);
  });

  it('on a value that cannot be serialised, keeps the existing file byte for byte', async () => {
    const dir = tempDir();
    const path = join(dir, 'keep.json');
    await writeJsonAtomic(path, { good: true });
    const before = readFileSync(path);
    await expect(writeJsonAtomic(path, { bad: 10n })).rejects.toThrow();
    expect(readFileSync(path).equals(before)).toBe(true);
    expect(readdirSync(dir)).toEqual(['keep.json']);
  });

  it('never shows a reader a partial file while writes race', async () => {
    const dir = tempDir();
    const path = join(dir, 'race.json');
    const values = Array.from({ length: 12 }, (_, i) => ({ n: i, pad: 'x'.repeat(50_000) }));
    await writeJsonAtomic(path, values[0]);
    const seen: unknown[] = [];
    await Promise.all([
      ...values.map((v) => writeJsonAtomic(path, v)),
      ...values.map(async (_, i) => {
        await sleep(i);
        seen.push(JSON.parse(readFileSync(path, 'utf8')));
      }),
    ]);
    expect(seen).toHaveLength(12);
    expect(readdirSync(dir)).toEqual(['race.json']);
    expect(JSON.parse(readFileSync(path, 'utf8'))).toMatchObject({ pad: 'x'.repeat(50_000) });
  });
});

describe('readJson', () => {
  it('returns null for a missing file', async () => {
    expect(await readJson(join(tempDir(), 'nope.json'))).toBeNull();
  });

  it('renames a corrupt file aside instead of overwriting it', async () => {
    const dir = tempDir();
    const path = join(dir, 'coverage.json');
    writeFileSync(path, '{ "version": 1, "hunks": { tru');
    expect(await readJson(path)).toBeNull();
    const names = readdirSync(dir);
    expect(names).toHaveLength(1);
    expect(names[0]).toMatch(/^coverage\.json\.corrupt-/);
    expect(readFileSync(join(dir, names[0]), 'utf8')).toBe('{ "version": 1, "hunks": { tru');

    await writeJsonAtomic(path, { version: 1, hunks: {} });
    expect(readdirSync(dir).sort()).toEqual(['coverage.json', names[0]].sort());
    expect(readFileSync(join(dir, names[0]), 'utf8')).toBe('{ "version": 1, "hunks": { tru');
  });

  it('renames aside a file whose shape the guard refuses', async () => {
    const dir = tempDir();
    const path = join(dir, 'n.json');
    writeFileSync(path, '{"version":2}');
    const guard = (v: unknown): v is { version: 1 } => typeof v === 'object' && v !== null && 'version' in v && v.version === 1;
    expect(await readJson(path, guard)).toBeNull();
    expect(existsSync(path)).toBe(false);
    expect(readdirSync(dir)[0]).toMatch(/^n\.json\.corrupt-/);
  });

  it('returns the value of a good file and leaves it alone', async () => {
    const dir = tempDir();
    const path = join(dir, 'ok.json');
    writeFileSync(path, '{"version":1}');
    expect(await readJson(path)).toEqual({ version: 1 });
    expect(readdirSync(dir)).toEqual(['ok.json']);
  });
});

describe('loadSession', () => {
  const coverage = (): CoverageFile => ({ version: 1, hunks: {} });

  it('writes session.json, loads the diff and starts empty with the default dwell times', async () => {
    const data = await loadSession(first, {});
    expect(data.id).toBe(sessionId(first));
    expect(data.change).toEqual(first);
    expect(data.diff).toMatchObject({ base: first.base, head: first.head });
    expect(data.diff.files.map((f) => f.path)).toEqual(['a.txt']);
    expect(data.walkthrough).toBeNull();
    expect(data.coverage).toEqual({ version: 1, hunks: {} });
    expect(data.notes).toEqual({ version: 1, notes: [] });
    expect(data.dwellMs).toEqual({ line: 600, step: 1500 });

    const file = join(sessionDir(first), 'session.json');
    expect(readChangeFile(file)).toEqual(first);
    expect(typeof JSON.parse(readFileSync(file, 'utf8')).openedAt).toBe('string');
  });

  it('reads the dwell times from the environment it is given, ignoring nonsense', async () => {
    const set = await loadSession(first, { EXPLAIN_MR_DWELL_LINE_MS: '50', EXPLAIN_MR_DWELL_STEP_MS: '70' });
    expect(set.dwellMs).toEqual({ line: 50, step: 70 });
    const bad = await loadSession(first, { EXPLAIN_MR_DWELL_LINE_MS: 'soon', EXPLAIN_MR_DWELL_STEP_MS: '-5' });
    expect(bad.dwellMs).toEqual({ line: 600, step: 1500 });
  });

  it('gives back saved coverage and notes', async () => {
    const hunkId = (await loadSession(first, {})).diff.files[0].hunks[0].id;
    const saved: CoverageFile = { version: 1, hunks: { [hunkId]: { seen: [1], via: { review: true } } } };
    const notes: NotesFile = {
      version: 1,
      notes: [{
        id: 'n1', hunkId, path: 'a.txt', scope: 'line', lineIdx: 1, oldNo: null, newNo: 2, quote: '+two',
        body: 'Why two?', createdAt: '2026-11-18T22:00:00.000Z', updatedAt: '2026-11-18T22:00:00.000Z',
      }],
    };
    await saveCoverage(first, saved);
    await saveNotes(first, notes);
    const data = await loadSession(first, {});
    expect(data.coverage).toEqual(saved);
    expect(data.notes).toEqual(notes);
    expect(readdirSync(sessionDir(first)).sort()).toEqual(['coverage.json', 'notes.json', 'session.json']);
  });

  it('refuses to save a shape it would not load', async () => {
    await expect(saveCoverage(first, { version: 1, hunks: { h: { seen: ['1'] } } } as unknown as CoverageFile)).rejects.toThrow();
    await expect(saveNotes(first, { version: 1 } as unknown as NotesFile)).rejects.toThrow();
  });

  it('starts empty from a corrupt coverage file and keeps the bytes aside', async () => {
    const dir = sessionDir(second);
    await loadSession(second, {});
    writeFileSync(join(dir, 'coverage.json'), 'not json at all');
    const data = await loadSession(second, {});
    expect(data.coverage).toEqual(coverage());
    const aside = readdirSync(dir).filter((n) => n.startsWith('coverage.json.corrupt-'));
    expect(aside).toHaveLength(1);
    expect(readFileSync(join(dir, aside[0]), 'utf8')).toBe('not json at all');
    expect(existsSync(join(dir, 'coverage.json'))).toBe(false);
  });
});

describe('readWalkthrough', () => {
  const summary: Walkthrough = {
    version: 1, kind: 'summary', title: 'T', summary: 'S', nodes: [], edges: [], steps: [],
    meta: { generatedAt: '2026-11-18T22:00:00.000Z', cli: 'none', model: null, attempts: 2, base: 'a'.repeat(40), head: 'b'.repeat(40) },
  };

  it('is null when there is none', async () => {
    expect(await readWalkthrough(tempDir())).toBeNull();
  });

  it('returns a stored walkthrough, and loadSession carries it', async () => {
    const dir = sessionDir(first);
    await writeJsonAtomic(join(dir, 'walkthrough.json'), summary);
    expect(await readWalkthrough(dir)).toEqual(summary);
    expect((await loadSession(first, {})).walkthrough).toEqual(summary);
  });

  it('moves aside a file that is JSON but not a walkthrough', async () => {
    const dir = tempDir();
    writeFileSync(join(dir, 'walkthrough.json'), JSON.stringify({ ...summary, steps: [{ title: 'no fields' }] }));
    expect(await readWalkthrough(dir)).toBeNull();
    expect(readdirSync(dir)[0]).toMatch(/^walkthrough\.json\.corrupt-/);
  });
});

describe('recentSessions', () => {
  it('lists opened sessions, most recently opened first', async () => {
    await loadSession(first, {});
    await sleep(5);
    await loadSession(second, {});
    let recent = await recentSessions();
    expect(recent.map((r) => r.id)).toEqual([sessionId(second), sessionId(first)]);
    expect(recent[0].change).toEqual(second);
    expect(Number.isNaN(Date.parse(recent[0].openedAt))).toBe(false);

    await sleep(5);
    await loadSession(first, {});
    recent = await recentSessions();
    expect(recent.map((r) => r.id)).toEqual([sessionId(first), sessionId(second)]);
  });

  it('skips a directory without a usable session.json', async () => {
    mkdirSync(join(home, 'sessions', 'stray-00000000', 'x..y'), { recursive: true });
    writeFileSync(join(home, 'sessions', 'stray-00000000', 'x..y', 'session.json'), '{"repoRoot":"relative"}');
    expect((await recentSessions()).map((r) => r.id).sort()).toEqual([sessionId(first), sessionId(second)].sort());
  });
});

describe('readChangeFile', () => {
  const fileWith = (value: unknown): string => {
    const path = join(tempDir(), 'session.json');
    writeFileSync(path, typeof value === 'string' ? value : JSON.stringify(value));
    return path;
  };

  it('returns the change and drops fields that are not part of it', () => {
    expect(readChangeFile(fileWith({ ...first, openedAt: 'x', extra: 1 }))).toEqual(first);
  });

  it('throws a ChangeError for a missing file and for text that is not JSON, leaving the file in place', () => {
    expect(() => readChangeFile(join(tempDir(), 'missing.json'))).toThrow(ChangeError);
    const path = fileWith('{ nope');
    expect(() => readChangeFile(path)).toThrow(ChangeError);
    expect(readFileSync(path, 'utf8')).toBe('{ nope');
  });

  const refused: [string, (c: ResolvedChange) => unknown][] = [
    ['a short base', (c: ResolvedChange) => ({ ...c, base: c.base.slice(0, 12) })],
    ['a head that is not hex', (c: ResolvedChange) => ({ ...c, head: 'HEAD' })],
    ['an option as head', (c: ResolvedChange) => ({ ...c, head: '--output=/tmp/x' })],
    ['a relative repoRoot', (c: ResolvedChange) => ({ ...c, repoRoot: 'some/repo' })],
    ['an unsafe repoKey', (c: ResolvedChange) => ({ ...c, repoKey: '../up' })],
    ['a short commit sha', (c: ResolvedChange) => ({ ...c, commits: [{ sha: 'abc', subject: 's', body: '' }] })],
    ['a text pr', (c: ResolvedChange) => ({ ...c, pr: '12' })],
    ['an unknown forge', (c: ResolvedChange) => ({ ...c, forge: 'bitbucket' })],
    ['a missing title', (c: ResolvedChange) => ({ ...c, title: undefined })],
    ['an array', () => []],
    ['null', () => null],
  ];
  it.each(refused)('refuses %s', (_name, make) => {
    expect(() => readChangeFile(fileWith(make(first)))).toThrow(ChangeError);
  });
});
