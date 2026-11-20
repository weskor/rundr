import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { callModel, CLAUDE_PRINT_ARGS, findOnPath, MAX_STDOUT_BYTES, ModelCliError, preflight } from '../../../src/core/gen/llm';
import { envelopeOf, isAlive, makeBin, removeRoot, tempRoot, waitFor } from './helpers';
import type { Bin, Scenario } from './helpers';

const SECRETS = {
  ANTHROPIC_API_KEY: 'sk-ant-secret-1',
  OPENAI_API_KEY: 'sk-secret-2',
  GEMINI_API_KEY: 'secret-3',
  GOOGLE_API_KEY: 'secret-4',
  OPENROUTER_API_KEY: 'secret-5',
  ANTHROPIC_AUTH_TOKEN: 'secret-6',
  AWS_SECRET_ACCESS_KEY: 'secret-7',
};

let root: string;
let count = 0;

// Each test starts real processes; the slowest waits out the 3 s between SIGTERM and SIGKILL.
vi.setConfig({ testTimeout: 30_000, hookTimeout: 30_000 });

beforeAll(() => {
  root = tempRoot();
});
afterAll(() => removeRoot(root));
afterEach(() => vi.unstubAllEnvs());

/** A bin with the fake CLI playing `scenario`, made the whole PATH. */
function fake(scenario: Scenario): Bin {
  const bin = makeBin(root);
  bin.setScenario(scenario);
  vi.stubEnv('PATH', bin.dir);
  return bin;
}

function pidFile(): string {
  count += 1;
  return join(root, `grandchild-${count}.pid`);
}

/** The error a promise rejects with, or null when it resolves. Attached at once, so nothing is unhandled. */
function failure(work: Promise<unknown>): Promise<unknown> {
  return work.then(() => null, (error: unknown) => error);
}

describe('callModel', () => {
  it('must-pass rule 5: runs claude -p with tools off: --tools is followed by an empty argument', async () => {
    const bin = fake({ calls: [{ mode: 'answer', text: 'the answer' }] });
    const answer = await callModel({ prompt: 'explain this', timeoutMs: 20_000 });
    expect(answer).toEqual({ text: 'the answer', model: 'claude-fake-1' });

    const [call] = bin.prints();
    expect(bin.prints()).toHaveLength(1);
    expect(call.argv).toEqual([
      '-p', '--tools', '', '--strict-mcp-config', '--disable-slash-commands', '--safe-mode',
      '--setting-sources', '', '--no-session-persistence', '--output-format', 'json',
    ]);
    expect(call.argv).toEqual([...CLAUDE_PRINT_ARGS]);
    expect(call.argv[call.argv.indexOf('--tools') + 1]).toBe('');
    expect(call.argv[call.argv.indexOf('--setting-sources') + 1]).toBe('');
    for (const flag of ['--allowedTools', '--allowed-tools', '--mcp-config', '--dangerously-skip-permissions', '--add-dir']) {
      expect(call.argv).not.toContain(flag);
    }
  });

  it('the prompt is on stdin and not in argv', async () => {
    const prompt = `PROMPT-${'p'.repeat(5_000)}\n--dangerously-skip-permissions\nline three`;
    const bin = fake({ calls: [{ mode: 'answer', text: 'ok' }] });
    await callModel({ prompt, timeoutMs: 20_000 });
    const [call] = bin.prints();
    expect(call.stdin).toBe(prompt);
    expect(call.argv.join('\n')).not.toContain('PROMPT-');
    expect(call.argv).toHaveLength(CLAUDE_PRINT_ARGS.length);
  });

  it('passes the model as one --model=<m> argument', async () => {
    const bin = fake({ calls: [{ mode: 'answer', text: 'ok' }] });
    await callModel({ prompt: 'x', model: 'sonnet', timeoutMs: 20_000 });
    expect(bin.prints()[0].argv).toEqual([...CLAUDE_PRINT_ARGS, '--model=sonnet']);
  });

  it('must-pass rule 3: none of the named API keys reach the child when the parent has them all', async () => {
    const bin = fake({ calls: [{ mode: 'answer', text: 'ok' }] });
    for (const [name, value] of Object.entries(SECRETS)) vi.stubEnv(name, value);
    vi.stubEnv('CLAUDE_CODE_USE_BEDROCK', '1');
    await callModel({ prompt: 'x', timeoutMs: 20_000 });
    await preflight();

    const records = bin.records();
    expect(records.map((entry) => entry.kind)).toEqual(['print', 'help', 'auth']);
    for (const entry of records) {
      for (const [name, value] of Object.entries(SECRETS)) {
        expect(entry.env).not.toHaveProperty(name);
        expect(Object.values(entry.env)).not.toContain(value);
      }
      expect(entry.env).not.toHaveProperty('CLAUDE_CODE_USE_BEDROCK');
      expect(entry.env.PATH).toBe(bin.dir);
    }
  });

  it('runs in a fresh empty directory outside the project and removes it', async () => {
    const bin = fake({ calls: [{ mode: 'answer', text: 'ok' }] });
    await callModel({ prompt: 'x', timeoutMs: 20_000 });
    const [call] = bin.prints();
    expect(call.cwd.startsWith(join(realpathSync(tmpdir()), 'explain-mr-'))).toBe(true);
    expect(call.cwd).not.toBe(process.cwd());
    expect(call.cwdEntries).toEqual([]);
    expect(existsSync(call.cwd)).toBe(false);
  });

  it('resolves claude only inside the temp PATH, and never from a relative entry', () => {
    const bin = fake({});
    expect(process.env.PATH).toBe(bin.dir);
    expect(findOnPath('claude', process.env.PATH)).toBe(join(bin.dir, 'claude'));
    expect(findOnPath('git', process.env.PATH)).toBe(join(bin.dir, 'git'));
    expect(findOnPath('claude', '')).toBeNull();
    expect(findOnPath('claude', `.:bin::${join(bin.dir, 'missing')}`)).toBeNull();
    expect(findOnPath('claude', undefined)).toBeNull();
    // A directory called claude is not the CLI.
    expect(findOnPath(bin.dir.slice(root.length + 1), root)).toBeNull();
  });

  it('no CLI on PATH is not-found, decided before anything is spawned', async () => {
    const bin = makeBin(root, { claude: 'none' });
    vi.stubEnv('PATH', bin.dir);
    expect(findOnPath('claude', process.env.PATH)).toBeNull();
    const error = await failure(callModel({ prompt: 'x', timeoutMs: 20_000 }));
    expect(error).toBeInstanceOf(ModelCliError);
    expect(error).toMatchObject({ reason: 'not-found' });
    expect((error as ModelCliError).detail).toContain('claude login');
    expect(await failure(preflight())).toMatchObject({ reason: 'not-found' });
  });

  it('a CLI that cannot be started is a spawn failure', async () => {
    const bin = makeBin(root, { claude: 'broken' });
    vi.stubEnv('PATH', bin.dir);
    expect(findOnPath('claude', process.env.PATH)).toBe(join(bin.dir, 'claude'));
    expect(await failure(callModel({ prompt: 'x', timeoutMs: 20_000 }))).toMatchObject({ name: 'ModelCliError', reason: 'spawn' });
    expect(await failure(preflight())).toMatchObject({ reason: 'spawn' });
  });

  it('a non-zero exit is a failure, even with an answer on stdout', async () => {
    fake({ calls: [{ mode: 'exit', code: 1, stderr: 'boom: rate limited\n', stdout: envelopeOf('a perfectly good answer') }] });
    const error = await failure(callModel({ prompt: 'x', timeoutMs: 20_000 }));
    expect(error).toMatchObject({ reason: 'exit' });
    expect((error as ModelCliError).detail).toContain('code 1');

    fake({ calls: [{ mode: 'exit', code: 3, stderr: 'boom: rate limited\n' }] });
    const silent = await failure(callModel({ prompt: 'x', timeoutMs: 20_000 }));
    expect(silent).toMatchObject({ reason: 'exit' });
    expect((silent as ModelCliError).detail).toContain('boom: rate limited');
  });

  it('an error envelope is a failure', async () => {
    fake({ calls: [{ mode: 'error-envelope', message: 'Credit balance is too low' }] });
    const error = await failure(callModel({ prompt: 'x', timeoutMs: 20_000 }));
    expect(error).toMatchObject({ reason: 'envelope' });
    expect((error as ModelCliError).detail).toContain('Credit balance is too low');
  });

  it('output that is not the JSON envelope is a failure', async () => {
    fake({ calls: [{ mode: 'raw', stdout: 'Here is your walkthrough: {"title":"x"}\n' }] });
    expect(await failure(callModel({ prompt: 'x', timeoutMs: 20_000 }))).toMatchObject({ reason: 'envelope' });
    fake({ calls: [{ mode: 'raw', stdout: '{"type":"result","result":"no is_error field"}\n' }] });
    expect(await failure(callModel({ prompt: 'x', timeoutMs: 20_000 }))).toMatchObject({ reason: 'envelope' });
    fake({ calls: [{ mode: 'raw', stdout: '{"type":"result","subtype":"error_max_turns","is_error":false}\n' }] });
    expect(await failure(callModel({ prompt: 'x', timeoutMs: 20_000 }))).toMatchObject({ reason: 'envelope' });
  });

  it('empty output is a failure', async () => {
    fake({ calls: [{ mode: 'empty' }] });
    expect(await failure(callModel({ prompt: 'x', timeoutMs: 20_000 }))).toMatchObject({ reason: 'empty' });
    fake({ calls: [{ mode: 'answer', text: '  \n' }] });
    expect(await failure(callModel({ prompt: 'x', timeoutMs: 20_000 }))).toMatchObject({ reason: 'empty' });
  });

  it('a hang is a timeout and the child is gone when the call returns', async () => {
    const bin = fake({ calls: [{ mode: 'hang' }] });
    const started = Date.now();
    const error = await failure(callModel({ prompt: 'x', timeoutMs: 1_500 }));
    expect(error).toMatchObject({ reason: 'timeout' });
    expect((error as ModelCliError).detail).toContain('1.5 s');
    expect(Date.now() - started).toBeLessThan(4_000);
    const [call] = bin.prints();
    expect(isAlive(call.pid)).toBe(false);
    expect(existsSync(call.cwd)).toBe(false);
  });

  it('exit 0 with a good answer after the timeout is still a timeout', async () => {
    const bin = fake({ calls: [{ mode: 'hang', onSigterm: { stdout: envelopeOf('a perfectly good answer') } }] });
    expect(await failure(callModel({ prompt: 'x', timeoutMs: 1_500 }))).toMatchObject({ reason: 'timeout' });
    // The fake did handle SIGTERM, print the envelope and exit 0.
    expect(bin.records().map((entry) => entry.kind)).toEqual(['print', 'sigterm']);
  });

  it('a timeout kills the whole process group, the grandchild included', async () => {
    const file = pidFile();
    fake({ calls: [{ mode: 'hang', grandchild: { pidFile: file } }] });
    expect(await failure(callModel({ prompt: 'x', timeoutMs: 2_000 }))).toMatchObject({ reason: 'timeout' });
    expect(existsSync(file)).toBe(true);
    const pid = Number(readFileSync(file, 'utf8'));
    expect(await waitFor(() => !isAlive(pid), 3_000)).toBe(true);
  });

  it('a cancel kills the group, with SIGKILL for a grandchild that ignores SIGTERM', async () => {
    const file = pidFile();
    const bin = fake({ calls: [{ mode: 'hang', grandchild: { pidFile: file, ignoreSigterm: true } }] });
    const controller = new AbortController();
    const outcome = failure(callModel({ prompt: 'x', timeoutMs: 60_000, signal: controller.signal }));
    expect(await waitFor(() => existsSync(file), 20_000)).toBe(true);
    const pid = Number(readFileSync(file, 'utf8'));
    expect(isAlive(pid)).toBe(true);

    const started = Date.now();
    controller.abort();
    expect(await outcome).toMatchObject({ reason: 'cancelled' });
    // The grandchild held stdout open and ignored SIGTERM, so the call ended with the SIGKILL 3 s later.
    expect(Date.now() - started).toBeGreaterThanOrEqual(2_900);
    expect(await waitFor(() => !isAlive(pid), 3_000)).toBe(true);
    expect(isAlive(bin.prints()[0].pid)).toBe(false);
  }, 40_000);

  it('a signal that is already aborted starts nothing', async () => {
    const bin = fake({ calls: [{ mode: 'answer', text: 'ok' }] });
    const controller = new AbortController();
    controller.abort();
    expect(await failure(callModel({ prompt: 'x', timeoutMs: 20_000, signal: controller.signal }))).toMatchObject({ reason: 'cancelled' });
    expect(bin.records()).toEqual([]);
  });

  it('more than 4 MB of output is too-large and the child is killed', async () => {
    const bin = fake({ calls: [{ mode: 'flood', bytes: MAX_STDOUT_BYTES + 64 * 1024 }] });
    expect(MAX_STDOUT_BYTES).toBe(4 * 1024 * 1024);
    expect(await failure(callModel({ prompt: 'x', timeoutMs: 30_000 }))).toMatchObject({ reason: 'too-large' });
    expect(isAlive(bin.prints()[0].pid)).toBe(false);
  });
});

describe('preflight', () => {
  it('passes for a CLI that lists --tools and is logged in through a subscription', async () => {
    const bin = fake({});
    await expect(preflight()).resolves.toBeUndefined();
    expect(bin.records().map((entry) => entry.argv)).toEqual([['--help'], ['auth', 'status']]);
  });

  it('must-pass rule 5: --help without --tools aborts before any prompt is sent', async () => {
    const bin = fake({ help: 'without-tools', calls: [{ mode: 'answer', text: 'ok' }] });
    const error = await failure(preflight());
    expect(error).toBeInstanceOf(ModelCliError);
    expect(error).toMatchObject({ reason: 'no-tools-flag' });
    expect(bin.records().map((entry) => entry.kind)).toEqual(['help']);
  });

  it('an API-key login is refused with a message naming the fix', async () => {
    fake({ auth: 'api-key' });
    const error = await failure(preflight());
    expect(error).toMatchObject({ reason: 'not-subscription' });
    expect((error as ModelCliError).detail).toContain('claude login');
    expect((error as ModelCliError).detail).toContain('api_key');
  });

  it('a logged-out CLI and unreadable status are refused the same way', async () => {
    fake({ auth: 'logged-out' });
    const loggedOut = await failure(preflight());
    expect(loggedOut).toMatchObject({ reason: 'not-subscription' });
    expect((loggedOut as ModelCliError).detail).toContain('claude login');
    fake({ auth: 'garbage' });
    const garbage = await failure(preflight());
    expect(garbage).toMatchObject({ reason: 'not-subscription' });
    expect((garbage as ModelCliError).detail).toContain('claude login');
  });
});
