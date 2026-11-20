// Shared fixtures for the generator tests: hand-built diffs, a tiny real git repository, and a
// temp bin directory that is the whole PATH (symlinks to `git` and `node`, plus the fake `claude`).

import { execFileSync } from 'node:child_process';
import {
  chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { findOnPath } from '../../../src/core/gen/llm';
import type { DiffFile, DiffModel, Hunk, Marker, ResolvedChange } from '../../../src/shared/types';

const FAKE_CLAUDE = fileURLToPath(new URL('../../fixtures/fake-cli/claude.cjs', import.meta.url));
const GIT_LOGGER = fileURLToPath(new URL('../../fixtures/fake-cli/git.cjs', import.meta.url));

/** The PATH the test runner started with, before any test narrows it. */
export const REAL_PATH = process.env.PATH ?? '';
const found = findOnPath('git', REAL_PATH);
if (found === null) throw new Error('The generator tests need git on PATH.');
export const REAL_GIT: string = found;

export const NARRATION = 'The queue now hands every job to the retry helper, which runs it up to three times before giving up.';

// ---- hand-built diff ----

/** A hunk from rows of marker + text, such as ' unchanged', '+added', '-removed'. */
export function hunkOf(ref: string, rows: string[]): Hunk {
  let oldNo = 0;
  let newNo = 0;
  const lines = rows.map((row) => {
    const marker = row[0] as Marker;
    if (marker !== '+') oldNo += 1;
    if (marker !== '-') newNo += 1;
    return { marker, text: row.slice(1), oldNo: marker === '+' ? null : oldNo, newNo: marker === '-' ? null : newNo };
  });
  return {
    id: `id-${ref.toLowerCase()}`, ref, header: `@@ -1,${oldNo} +1,${newNo} @@ fn`,
    oldStart: 1, oldLines: oldNo, newStart: 1, newLines: newNo, section: 'fn', lines,
  };
}

export function fileOf(path: string, hunks: Hunk[], over: Partial<DiffFile> = {}): DiffFile {
  let additions = 0;
  let deletions = 0;
  for (const line of hunks.flatMap((hunk) => hunk.lines)) {
    if (line.marker === '+') additions += 1;
    else if (line.marker === '-') deletions += 1;
  }
  return { path, oldPath: null, status: 'modified', binary: false, isLock: false, additions, deletions, hunks, ...over };
}

export function diffOf(...files: DiffFile[]): DiffModel {
  return { base: 'a'.repeat(40), head: 'b'.repeat(40), files };
}

export function changeOf(over: Partial<ResolvedChange> = {}): ResolvedChange {
  return {
    repoRoot: '/nowhere/fixture',
    repoKey: 'fixture-0a1b2c3d',
    base: 'a'.repeat(40),
    head: 'b'.repeat(40),
    title: 'Retry failed jobs',
    description: 'Jobs that fail are now retried before the queue gives up.',
    commits: [{ sha: 'b'.repeat(40), subject: 'Retry failed jobs', body: 'Three tries, then the error is thrown.' }],
    pr: null,
    forge: null,
    label: 'fixture bbbbbbb',
    ...over,
  };
}

/** The lines `from..to` of a hunk as an excerpt string. */
export function excerptOf(hunk: Hunk, from: number, to: number): string {
  return hunk.lines.slice(from, to + 1).map((line) => `${line.marker}${line.text}`).join('\n');
}

/**
 * An answer that passes every check for `diff`: three steps over the hunks that may be quoted
 * (not lockfile, binary or deleted), each excerpt two lines from its first added line.
 */
export function goodAnswer(diff: DiffModel): Record<string, unknown> {
  const usable = diff.files.filter((file) => !file.isLock && !file.binary && file.status !== 'deleted').flatMap((file) => file.hunks);
  if (usable.length === 0) throw new Error('goodAnswer needs a diff with a hunk that may be quoted.');
  const steps = [0, 1, 2].map((i) => {
    const hunk = usable[i % usable.length];
    const at = hunk.lines.findIndex((line) => line.marker === '+' && line.text.trim() !== '');
    const from = at === -1 ? 0 : at;
    return {
      title: `Step ${i + 1}`,
      narration: NARRATION,
      hunk: hunk.ref,
      excerpt: excerptOf(hunk, from, Math.min(from + 1, hunk.lines.length - 1)),
      focus: ['queue'],
      edges: [['queue', 'retry']],
    };
  });
  return {
    title: 'Retry failed jobs',
    summary: 'The queue retries a failing job up to three times.',
    nodes: [
      { id: 'queue', label: 'Queue', kind: 'module' },
      { id: 'retry', label: 'Retry helper', kind: 'function', detail: 'Runs the work again after a failure.' },
    ],
    edges: [{ from: 'queue', to: 'retry', label: 'calls' }],
    steps,
  };
}

// ---- temp directories ----

/** A fresh temp directory with symlinks resolved (macOS /tmp is a link). */
export function tempRoot(): string {
  return realpathSync(mkdtempSync(join(tmpdir(), 'explain-mr-test-')));
}

export function removeRoot(root: string): void {
  rmSync(root, { recursive: true, force: true });
}

// ---- the fake CLI and its PATH ----

export type Call =
  | { mode: 'answer'; text: string }
  | { mode: 'error-envelope'; message?: string }
  | { mode: 'exit'; code: number; stderr?: string; stdout?: string }
  | { mode: 'empty' }
  | { mode: 'raw'; stdout: string }
  | { mode: 'flood'; bytes: number }
  | { mode: 'hang'; grandchild?: { pidFile: string; ignoreSigterm?: boolean }; onSigterm?: { stdout: string } };

export interface Scenario {
  help?: 'with-tools' | 'without-tools';
  auth?: 'subscription' | 'api-key' | 'logged-out' | 'garbage';
  calls?: Call[];
}

export interface FakeRecord {
  /** `sigterm` is the extra line a hanging call writes when it handles SIGTERM; it carries only `pid`. */
  kind: 'help' | 'auth' | 'print' | 'other' | 'sigterm';
  argv: string[];
  stdin: string;
  env: Record<string, string>;
  cwd: string;
  cwdEntries: string[];
  pid: number;
}

export interface Bin {
  /** The directory to use as the whole PATH. */
  dir: string;
  setScenario(scenario: Scenario): void;
  /** Every invocation of the fake so far. */
  records(): FakeRecord[];
  /** The `-p` invocations only. */
  prints(): FakeRecord[];
  /** Argument lists of every git call, when the bin was made with `logGit`. */
  gitCalls(): string[][];
}

let binCount = 0;

/**
 * A bin directory holding only `git`, `node` and, unless `claude` says otherwise, the fake CLI.
 * `claude: 'broken'` installs an executable whose interpreter does not exist, so spawning it fails.
 */
export function makeBin(root: string, options: { claude?: 'fake' | 'none' | 'broken'; logGit?: boolean } = {}): Bin {
  binCount += 1;
  const dir = join(root, `bin-${binCount}`);
  mkdirSync(dir);
  symlinkSync(process.execPath, join(dir, 'node'));
  const gitLog = join(dir, 'git-calls.jsonl');
  if (options.logGit) {
    copyFileSync(GIT_LOGGER, join(dir, 'git'));
    chmodSync(join(dir, 'git'), 0o755);
    writeFileSync(join(dir, 'git-logger.json'), JSON.stringify({ log: gitLog, git: REAL_GIT }));
  } else {
    symlinkSync(REAL_GIT, join(dir, 'git'));
  }

  const kind = options.claude ?? 'fake';
  if (kind === 'fake') {
    copyFileSync(FAKE_CLAUDE, join(dir, 'claude'));
    chmodSync(join(dir, 'claude'), 0o755);
  } else if (kind === 'broken') {
    writeFileSync(join(dir, 'claude'), '#!/nonexistent/explain-mr-test-interpreter\n');
    chmodSync(join(dir, 'claude'), 0o755);
  }

  const recordFile = join(dir, 'record.jsonl');
  const jsonLines = <T>(file: string): T[] =>
    existsSync(file) ? readFileSync(file, 'utf8').split('\n').filter((line) => line !== '').map((line) => JSON.parse(line) as T) : [];
  const bin: Bin = {
    dir,
    setScenario: (scenario) => writeFileSync(join(dir, 'scenario.json'), JSON.stringify({ ...scenario, record: recordFile })),
    records: () => jsonLines<FakeRecord>(recordFile),
    prints: () => jsonLines<FakeRecord>(recordFile).filter((entry) => entry.kind === 'print'),
    gitCalls: () => jsonLines<string[]>(gitLog),
  };
  bin.setScenario({});
  return bin;
}

/** The envelope `claude -p --output-format json` prints for a successful answer. */
export function envelopeOf(text: string): string {
  return `${JSON.stringify({ type: 'result', subtype: 'success', is_error: false, result: text, modelUsage: { 'claude-fake-1': {} } })}\n`;
}

/** False once the process has ended, a zombie nobody has reaped yet included. */
export function isAlive(pid: number): boolean {
  try {
    process.kill(pid, 0);
  } catch {
    return false;
  }
  // Without /proc (macOS) the signal probe is all there is.
  if (!existsSync('/proc/self/stat')) return true;
  try {
    const stat = readFileSync(`/proc/${pid}/stat`, 'utf8');
    return stat.charAt(stat.lastIndexOf(')') + 2) !== 'Z';
  } catch {
    return false;
  }
}

/** Polls until `test` is true; false when `timeoutMs` passes first. */
export async function waitFor(test: () => boolean, timeoutMs: number): Promise<boolean> {
  const end = Date.now() + timeoutMs;
  while (!test()) {
    if (Date.now() > end) return false;
    await sleep(20);
  }
  return true;
}

// ---- a real repository ----

const QUEUE_BASE = `export interface Job {
  id: string;
  run: () => Promise<void>;
}

export class Queue {
  private jobs: Job[] = [];

  add(job: Job): void {
    this.jobs.push(job);
  }

  size(): number {
    return this.jobs.length;
  }

  async drain(): Promise<void> {
    for (const job of this.jobs) {
      await job.run();
    }
    this.jobs = [];
  }

  clear(): void {
    this.jobs = [];
  }
}
`;

const QUEUE_HEAD = `import { retry } from './retry';

${QUEUE_BASE.replace('await job.run();', 'await retry(() => job.run(), 3);')}`;

const RETRY = `export async function retry<T>(work: () => Promise<T>, times: number): Promise<T> {
  let lastError: unknown;
  for (let attempt = 0; attempt < times; attempt += 1) {
    try {
      return await work();
    } catch (error) {
      lastError = error;
    }
  }
  throw lastError;
}
`;

export interface Repo {
  root: string;
  base: string;
  head: string;
  /** The id of a blob, which is an object but not a commit. */
  blob: string;
  /** The change base..head, as `resolveChange` would describe it. */
  change: ResolvedChange;
  /** A `session.json` holding `change`, for `--change=`. */
  changeFile: string;
}

/**
 * A repository with two commits. The second modifies `src/queue.ts` in two places, adds
 * `src/retry.ts`, deletes `src/old.ts` and touches `package-lock.json`.
 */
export function makeRepo(root: string): Repo {
  const repo = join(root, 'repo');
  const env = {
    PATH: REAL_PATH,
    HOME: root,
    GIT_CONFIG_GLOBAL: '/dev/null',
    GIT_CONFIG_NOSYSTEM: '1',
    GIT_AUTHOR_NAME: 'Test',
    GIT_AUTHOR_EMAIL: 'test@example.invalid',
    GIT_COMMITTER_NAME: 'Test',
    GIT_COMMITTER_EMAIL: 'test@example.invalid',
    GIT_AUTHOR_DATE: '2026-01-01T00:00:00Z',
    GIT_COMMITTER_DATE: '2026-01-01T00:00:00Z',
  };
  const git = (...args: string[]): string => execFileSync(REAL_GIT, args, { cwd: repo, env, encoding: 'utf8' }).trim();

  mkdirSync(join(repo, 'src'), { recursive: true });
  git('init', '-q', '-b', 'main');
  writeFileSync(join(repo, 'src', 'queue.ts'), QUEUE_BASE);
  writeFileSync(join(repo, 'src', 'old.ts'), 'export const legacy = true;\n');
  writeFileSync(join(repo, 'package-lock.json'), '{\n  "name": "fixture",\n  "lockfileVersion": 3\n}\n');
  git('add', '-A');
  git('commit', '-q', '-m', 'Add the queue');
  const base = git('rev-parse', 'HEAD');

  writeFileSync(join(repo, 'src', 'queue.ts'), QUEUE_HEAD);
  writeFileSync(join(repo, 'src', 'retry.ts'), RETRY);
  rmSync(join(repo, 'src', 'old.ts'));
  writeFileSync(join(repo, 'package-lock.json'), '{\n  "name": "fixture",\n  "lockfileVersion": 3,\n  "packages": {}\n}\n');
  git('add', '-A');
  git('commit', '-q', '-m', 'Retry failed jobs', '-m', 'Three tries, then the error is thrown.');
  const head = git('rev-parse', 'HEAD');

  const change = changeOf({ repoRoot: repo, base, head, commits: [{ sha: head, subject: 'Retry failed jobs', body: 'Three tries, then the error is thrown.' }] });
  const changeFile = join(root, 'session.json');
  writeFileSync(changeFile, JSON.stringify(change));
  return { root: repo, base, head, blob: git('rev-parse', 'HEAD:src/queue.ts'), change, changeFile };
}
