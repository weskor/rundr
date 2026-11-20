// Shared by the core tests: throwaway git repositories in temp dirs. Nothing here reads or
// writes a real repository or the user's git config.

import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';

// The code under test inherits this process's environment: keep the user's and the system's
// git config (signing, aliases, diff settings) out of it.
process.env.GIT_CONFIG_GLOBAL = '/dev/null';
process.env.GIT_CONFIG_NOSYSTEM = '1';

const SETUP_ENV: NodeJS.ProcessEnv = {
  ...process.env,
  GIT_AUTHOR_DATE: '2026-01-01T00:00:00Z',
  GIT_COMMITTER_DATE: '2026-01-01T00:00:00Z',
};
for (const key of ['GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE']) delete SETUP_ENV[key];

const IDENTITY = [
  '-c', 'user.name=Test',
  '-c', 'user.email=test@example.invalid',
  '-c', 'commit.gpgsign=false',
  '-c', 'init.defaultBranch=main',
];

const created: string[] = [];

/** A fresh directory under the system temp dir, removed by `cleanup()`. */
export function tempDir(): string {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), 'emr-core-')));
  created.push(dir);
  return dir;
}

/** Call from `afterAll`. */
export function cleanup(): void {
  for (const dir of created.splice(0)) rmSync(dir, { recursive: true, force: true });
}

/** Test setup only: runs the real git with a throwaway identity. Returns trimmed stdout. */
export function git(cwd: string, ...args: string[]): string {
  return execFileSync('git', [...IDENTITY, ...args], { cwd, env: SETUP_ENV, encoding: 'utf8' }).trim();
}

export function makeRepo(): string {
  const dir = tempDir();
  git(dir, 'init', '-q');
  return dir;
}

export function write(repo: string, path: string, content: string | Buffer): void {
  const full = join(repo, path);
  mkdirSync(dirname(full), { recursive: true });
  writeFileSync(full, content);
}

/** Stages everything, commits, returns the full commit id. */
export function commitAll(repo: string, message: string): string {
  git(repo, 'add', '-A');
  git(repo, 'commit', '-q', '--allow-empty', '-m', message);
  return git(repo, 'rev-parse', 'HEAD');
}

export function lines(prefix: string, count: number): string {
  return Array.from({ length: count }, (_, i) => `${prefix} ${i + 1}\n`).join('');
}
