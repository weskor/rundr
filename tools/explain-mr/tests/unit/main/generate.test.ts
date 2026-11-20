// The runner that main uses to spawn the generator CLI, against fake CLI scripts in a temp dir.
// Under vitest `process.execPath` is node, so the scripts run exactly as dist/cli.js would.

import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, describe, expect, it } from 'vitest';
import type { GenerateProgress } from '../../../src/shared/ipc';
import { classifyStderrLine, GenerateFailure, GenerateRuns, parseOutcome } from '../../../src/main/generate';

const dir = mkdtempSync(join(tmpdir(), 'emr-main-'));
afterAll(() => rmSync(dir, { recursive: true, force: true }));

let scripts = 0;
function fakeCli(source: string): string {
  scripts += 1;
  const path = join(dir, `cli-${scripts}.js`);
  writeFileSync(path, source);
  return path;
}

const CHANGE_FILE = '/sessions/repo-1234/aaaa..bbbb/session.json';
const FAST = { termWaitMs: 300, killWaitMs: 2000, drainMs: 100 };

function options(cliPath: string, force: boolean, onProgress: (p: GenerateProgress) => void = () => {}) {
  return { cliPath, changeFile: CHANGE_FILE, force, onProgress };
}

/** Starts a run and returns its rejection. Fails the test when the run resolves. */
async function failure(runs: GenerateRuns, id: string, cliPath: string): Promise<GenerateFailure> {
  const err: unknown = await runs.start(id, options(cliPath, false)).then(
    () => new Error('the run resolved'),
    (reason: unknown) => reason,
  );
  expect(err).toBeInstanceOf(GenerateFailure);
  return err as GenerateFailure;
}

const WAITS_FOR_SIGNAL = `
process.stderr.write('{"phase":"call","attempt":1}\\n');
setInterval(() => {}, 1000);
`;

describe('GenerateRuns.start', () => {
  it('runs the CLI as node with generate, --change, --json, and --force only when asked', async () => {
    const cli = fakeCli(`
      const reasons = [process.env.ELECTRON_RUN_AS_NODE, ...process.argv.slice(2)];
      process.stdout.write(JSON.stringify({ status: 'walkthrough', path: 'w.json', attempts: 1, reasons }) + '\\n');
    `);
    const runs = new GenerateRuns(FAST);

    const forced = await runs.start('s', options(cli, true));
    expect(forced).toEqual({
      status: 'walkthrough',
      reasons: ['1', 'generate', `--change=${CHANGE_FILE}`, '--json', '--force'],
    });

    const plain = await runs.start('s', options(cli, false));
    expect(plain.reasons).toEqual(['1', 'generate', `--change=${CHANGE_FILE}`, '--json']);
    expect(runs.isRunning('s')).toBe(false);
  });

  it('relays each stderr JSON line as progress, in order', async () => {
    const cli = fakeCli(`
      process.stderr.write('{"phase":"resolve"}\\n{"phase":"call","attempt":1}\\n');
      process.stderr.write('{"phase":"validate","detail":"5 steps"}\\n');
      process.stdout.write('{"status":"summary","path":"w.json","attempts":2,"reasons":["step 2: excerpt not found"]}');
    `);
    const progress: GenerateProgress[] = [];
    const outcome = await new GenerateRuns(FAST).start('s', options(cli, false, (p) => void progress.push(p)));
    expect(outcome).toEqual({ status: 'summary', reasons: ['step 2: excerpt not found'] });
    expect(progress).toEqual([
      { phase: 'resolve' },
      { phase: 'call', detail: 'attempt 1' },
      { phase: 'validate', detail: '5 steps' },
    ]);
  });

  it('rejects with the exit code and the message of the CLI error line', async () => {
    const cli = fakeCli(`
      process.stderr.write('{"phase":"resolve"}\\n');
      process.stderr.write('{"phase":"error","code":3,"reason":"exists","message":"A walkthrough exists."}\\n');
      process.exitCode = 3;
    `);
    const progress: GenerateProgress[] = [];
    const runs = new GenerateRuns(FAST);
    const collect = options(cli, false, (p) => void progress.push(p));
    const err: unknown = await runs.start('s', collect).catch((reason: unknown) => reason);
    expect(err).toBeInstanceOf(GenerateFailure);
    expect(err).toMatchObject({ code: 3, message: 'A walkthrough exists.' });
    expect(progress).toEqual([{ phase: 'resolve' }]); // the error line is not progress
  });

  it('uses the last plain stderr line when there is no error line', async () => {
    const cli = fakeCli(`
      process.stderr.write('first\\nexplain-mr: claude was not found on PATH\\n');
      process.exitCode = 2;
    `);
    const err = await failure(new GenerateRuns(FAST), 's', cli);
    expect(err.code).toBe(2);
    expect(err.message).toBe('claude was not found on PATH');
  });

  it('falls back to a message per exit code, and treats unknown codes as 2', async () => {
    const runs = new GenerateRuns(FAST);
    const one = await failure(runs, 's', fakeCli('process.exitCode = 1;'));
    expect(one.code).toBe(1);
    expect(one.message).toBe('The change could not be resolved.');
    const three = await failure(runs, 's', fakeCli('process.exitCode = 3;'));
    expect(three.code).toBe(3);
    expect(three.message).toBe('A walkthrough already exists for this change.');
    const other = await failure(runs, 's', fakeCli('process.exitCode = 7;'));
    expect(other.code).toBe(2);
    expect(other.message).toBe('The model CLI failed.');
  });

  it('rejects with code 2 when exit 0 comes without a result on stdout', async () => {
    const err = await failure(new GenerateRuns(FAST), 's', fakeCli('process.stdout.write("done\\n");'));
    expect(err.code).toBe(2);
    expect(err.message).toBe('The generator finished without a result.');
  });

  it('rejects with code 2 and spawns nothing when the CLI bundle is missing', async () => {
    const err = await failure(new GenerateRuns(FAST), 's', join(dir, 'missing.js'));
    expect(err.code).toBe(2);
    expect(err.message).toContain('dist/cli.js is missing');
  });

  it('allows one run per session at a time, and other sessions alongside', async () => {
    const cli = fakeCli(WAITS_FOR_SIGNAL);
    const runs = new GenerateRuns(FAST);
    const first = runs.start('a', options(cli, false)).catch((reason: unknown) => reason);
    const second = await failure(runs, 'a', cli);
    expect(second.code).toBe(1);
    expect(second.message).toBe('A generation is already running for this change.');

    const other = runs.start('b', options(cli, false)).catch((reason: unknown) => reason);
    expect(runs.isRunning('a')).toBe(true);
    expect(runs.isRunning('b')).toBe(true);
    await runs.cancelAll();
    expect(await first).toMatchObject({ code: 2, message: 'Generation cancelled.' });
    expect(await other).toMatchObject({ code: 2, message: 'Generation cancelled.' });
    expect(runs.isRunning('a')).toBe(false);
    expect(runs.isRunning('b')).toBe(false);
  });
});

describe('GenerateRuns.cancel', () => {
  it('sends SIGTERM and resolves once a CLI that honours it is gone', async () => {
    const cli = fakeCli(`
      process.on('SIGTERM', () => {
        process.stderr.write('{"phase":"error","code":2,"reason":"cancelled","message":"stopped by signal"}\\n');
        process.exit(2);
      });
      ${WAITS_FOR_SIGNAL}
    `);
    // The SIGTERM wait is far longer than the test may take: cancel can only resolve in time
    // because the CLI went away on SIGTERM.
    const runs = new GenerateRuns({ ...FAST, termWaitMs: 60_000 });
    const listening = Promise.withResolvers<void>();
    const run = runs.start('s', options(cli, false, () => listening.resolve())).catch((reason: unknown) => reason);
    await listening.promise;

    await runs.cancel('s');
    expect(await run).toMatchObject({ code: 2, message: 'Generation cancelled.' });
    expect(runs.isRunning('s')).toBe(false);
  });

  it('follows with SIGKILL when the CLI ignores SIGTERM', async () => {
    // The fake never exits on SIGTERM, so the run can only end through the SIGKILL that follows.
    const cli = fakeCli(`process.on('SIGTERM', () => {});${WAITS_FOR_SIGNAL}`);
    const runs = new GenerateRuns(FAST);
    const listening = Promise.withResolvers<void>();
    const run = runs.start('s', options(cli, false, () => listening.resolve())).catch((reason: unknown) => reason);
    await listening.promise;

    await Promise.all([runs.cancel('s'), runs.cancel('s')]); // a second cancel joins the first
    expect(await run).toMatchObject({ code: 2, message: 'Generation cancelled.' });
    expect(runs.isRunning('s')).toBe(false);
  });

  it('resolves at once when nothing is running for the session', async () => {
    const runs = new GenerateRuns(FAST);
    await expect(runs.cancel('nobody')).resolves.toBeUndefined();
    await expect(runs.cancelAll()).resolves.toBeUndefined();
  });
});

describe('classifyStderrLine', () => {
  it('sorts progress, the error line, plain text and noise', () => {
    expect(classifyStderrLine('{"phase":"diff","detail":"12 files"}')).toEqual({
      kind: 'progress',
      progress: { phase: 'diff', detail: '12 files' },
    });
    expect(classifyStderrLine('{"phase":"retry","attempt":2}')).toEqual({
      kind: 'progress',
      progress: { phase: 'retry', detail: 'attempt 2' },
    });
    expect(classifyStderrLine('{"phase":"error","code":2,"message":"timed out"}')).toEqual({
      kind: 'error',
      message: 'timed out',
    });
    expect(classifyStderrLine('  explain-mr: no model CLI found  ')).toEqual({ kind: 'text', text: 'no model CLI found' });
    expect(classifyStderrLine('{broken json')).toEqual({ kind: 'text', text: '{broken json' });
    expect(classifyStderrLine('{"note":"no phase"}')).toEqual({ kind: 'ignored' });
    expect(classifyStderrLine('   ')).toEqual({ kind: 'ignored' });
  });
});

describe('parseOutcome', () => {
  it('reads the three statuses and keeps only string reasons', () => {
    expect(parseOutcome('{"status":"kept-existing","path":"p","attempts":2,"reasons":["a",3,"b"]}\n')).toEqual({
      status: 'kept-existing',
      reasons: ['a', 'b'],
    });
    expect(parseOutcome('{"status":"walkthrough"}')).toEqual({ status: 'walkthrough', reasons: [] });
  });

  it('refuses anything else', () => {
    expect(parseOutcome('')).toBeNull();
    expect(parseOutcome('not json')).toBeNull();
    expect(parseOutcome('{"status":"done"}')).toBeNull();
    expect(parseOutcome('["walkthrough"]')).toBeNull();
  });
});
