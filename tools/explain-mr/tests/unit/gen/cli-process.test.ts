// The CLI as a real process: the entry in src/cli/main.ts is bundled the way build.mjs bundles
// dist/cli.js, then run with node under a PATH that holds only git, node and the fake claude.
// This is where the signal trap and the real exit codes are checked.

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import * as esbuild from 'esbuild';
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import { loadDiff } from '../../../src/core/diff';
import { goodAnswer, isAlive, makeBin, makeRepo, removeRoot, tempRoot, waitFor } from './helpers';
import type { Bin, Repo, Scenario } from './helpers';

vi.setConfig({ testTimeout: 40_000, hookTimeout: 40_000 });

const ENTRY = fileURLToPath(new URL('../../../src/cli/main.ts', import.meta.url));
const EXISTING = '{"version":1,"kind":"walkthrough","title":"The walkthrough Wes already has"}\n';

let root: string;
let repo: Repo;
let good: string;
let cliJs: string;
let count = 0;

beforeAll(async () => {
  root = tempRoot();
  repo = makeRepo(root);
  good = JSON.stringify(goodAnswer(await loadDiff(repo.root, repo.base, repo.head)));
  cliJs = join(root, 'dist', 'cli.js');
  await esbuild.build({
    entryPoints: [ENTRY],
    outfile: cliJs,
    bundle: true,
    platform: 'node',
    format: 'cjs',
    target: 'node22',
    external: ['electron'],
    logLevel: 'silent',
  });
});
afterAll(() => removeRoot(root));

function target(existing: boolean): string {
  count += 1;
  const path = join(root, `proc-out-${count}`, 'walkthrough.json');
  if (existing) {
    mkdirSync(dirname(path));
    writeFileSync(path, EXISTING);
  }
  return path;
}

function fake(scenario: Scenario): Bin {
  const bin = makeBin(root);
  bin.setScenario(scenario);
  return bin;
}

interface Exit {
  code: number | null;
  signal: NodeJS.Signals | null;
  stdout: string;
  stderr: string;
}

interface Running {
  kill: (signal: NodeJS.Signals) => void;
  done: Promise<Exit>;
}

/** Starts `node cli.js <args>` with `binDir` as its whole PATH and the named API keys in its environment. */
function start(binDir: string, args: string[]): Running {
  const child = spawn(process.execPath, [cliJs, ...args], {
    cwd: root,
    env: { PATH: binDir, HOME: root, ANTHROPIC_API_KEY: 'sk-ant-secret-1', OPENAI_API_KEY: 'sk-secret-2' },
  });
  const { promise, resolve } = Promise.withResolvers<Exit>();
  let stdout = '';
  let stderr = '';
  child.stdout.on('data', (chunk: Buffer) => {
    stdout += chunk.toString('utf8');
  });
  child.stderr.on('data', (chunk: Buffer) => {
    stderr += chunk.toString('utf8');
  });
  child.on('close', (code, signal) => resolve({ code, signal, stdout, stderr }));
  return { kill: (signal) => void child.kill(signal), done: promise };
}

function lastJson(text: string): Record<string, unknown> {
  const lines = text.split('\n').filter((line) => line !== '');
  return JSON.parse(lines.at(-1) ?? 'null') as Record<string, unknown>;
}

function generateArgs(out: string, ...extra: string[]): string[] {
  return ['generate', `--change=${repo.changeFile}`, `--out=${out}`, '--json', ...extra];
}

describe('explain-mr as a process: signals', () => {
  it.each(['SIGTERM', 'SIGINT'] as const)('%s to the CLI kills the grandchild, removes the scratch directory and exits 2', async (signal) => {
    const pidFile = join(root, `proc-${signal}.pid`);
    const bin = fake({ calls: [{ mode: 'hang', grandchild: { pidFile } }] });
    const out = target(true);
    const running = start(bin.dir, generateArgs(out, '--force'));

    expect(await waitFor(() => existsSync(pidFile), 20_000)).toBe(true);
    const grandchild = Number(readFileSync(pidFile, 'utf8'));
    const [call] = bin.prints();
    expect(isAlive(grandchild)).toBe(true);
    expect(isAlive(call.pid)).toBe(true);
    expect(existsSync(call.cwd)).toBe(true);

    running.kill(signal);
    const exit = await running.done;
    expect(exit).toMatchObject({ code: 2, signal: null, stdout: '' });
    expect(lastJson(exit.stderr)).toMatchObject({ phase: 'error', code: 2, reason: 'cancelled' });
    expect(await waitFor(() => !isAlive(grandchild), 3_000)).toBe(true);
    expect(isAlive(call.pid)).toBe(false);
    expect(existsSync(call.cwd)).toBe(false);
    expect(readFileSync(out, 'utf8')).toBe(EXISTING);
  });

  it('SIGTERM with a grandchild that ignores it: SIGKILL follows and the CLI still exits 2', async () => {
    const pidFile = join(root, 'proc-stubborn.pid');
    const bin = fake({ calls: [{ mode: 'hang', grandchild: { pidFile, ignoreSigterm: true } }] });
    const out = target(true);
    const running = start(bin.dir, generateArgs(out, '--force'));
    expect(await waitFor(() => existsSync(pidFile), 20_000)).toBe(true);
    const grandchild = Number(readFileSync(pidFile, 'utf8'));

    const started = Date.now();
    running.kill('SIGTERM');
    const exit = await running.done;
    expect(exit.code).toBe(2);
    expect(Date.now() - started).toBeLessThan(6_000);
    expect(await waitFor(() => !isAlive(grandchild), 3_000)).toBe(true);
    expect(existsSync(bin.prints()[0].cwd)).toBe(false);
    expect(readFileSync(out, 'utf8')).toBe(EXISTING);
  });
});

describe('explain-mr as a process: exit codes', () => {
  it('0: writes the walkthrough, one JSON result on stdout, and no API key in the child env', async () => {
    const bin = fake({ calls: [{ mode: 'answer', text: good }] });
    const out = target(false);
    const exit = await start(bin.dir, generateArgs(out)).done;
    expect(exit.code).toBe(0);
    expect(lastJson(exit.stdout)).toEqual({ status: 'walkthrough', path: out, attempts: 1, reasons: [] });
    expect(exit.stdout.trim().split('\n')).toHaveLength(1);
    expect(JSON.parse(readFileSync(out, 'utf8'))).toMatchObject({ version: 1, kind: 'walkthrough' });
    for (const entry of bin.records()) {
      expect(entry.env).not.toHaveProperty('ANTHROPIC_API_KEY');
      expect(entry.env).not.toHaveProperty('OPENAI_API_KEY');
    }
  });

  it('1: a revision that starts with "-"', async () => {
    const bin = fake({ calls: [{ mode: 'answer', text: good }] });
    const exit = await start(bin.dir, ['generate', `--repo=${repo.root}`, '--ref=--upload-pack=id', '--json']).done;
    expect(exit.code).toBe(1);
    expect(lastJson(exit.stderr)).toMatchObject({ phase: 'error', code: 1 });
    expect(bin.records()).toEqual([]);
  });

  it('2: no CLI on PATH, and the existing walkthrough is intact', async () => {
    const bin = makeBin(root, { claude: 'none' });
    const out = target(true);
    const exit = await start(bin.dir, generateArgs(out, '--force')).done;
    expect(exit.code).toBe(2);
    expect(lastJson(exit.stderr)).toMatchObject({ phase: 'error', code: 2, reason: 'not-found' });
    expect(readFileSync(out, 'utf8')).toBe(EXISTING);
  });

  it('3: an existing walkthrough without --force, and the fake is never started', async () => {
    const bin = fake({ calls: [{ mode: 'answer', text: good }] });
    const out = target(true);
    const exit = await start(bin.dir, generateArgs(out)).done;
    expect(exit.code).toBe(3);
    expect(lastJson(exit.stderr)).toMatchObject({ phase: 'error', code: 3, reason: 'exists' });
    expect(bin.records()).toEqual([]);
    expect(readFileSync(out, 'utf8')).toBe(EXISTING);
  });

  it('prints the usage for --help', async () => {
    const bin = fake({});
    const exit = await start(bin.dir, ['--help']).done;
    expect(exit.code).toBe(0);
    expect(exit.stdout).toContain('explain-mr generate --repo=<path>');
    expect(exit.stdout).toContain('explain-mr open');
  });
});
