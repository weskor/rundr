// The one place a model is run: `claude -p` with every tool, MCP server, slash command and
// setting source off, the prompt on stdin, in an empty scratch directory, with the stripped
// environment from env.ts. The child leads its own process group so a timeout, a cancel or a
// runaway answer takes down everything it started (the `claude` on PATH may be a wrapper script).

import { spawn } from 'node:child_process';
import type { ChildProcessWithoutNullStreams } from 'node:child_process';
import { accessSync, constants, rmSync, statSync } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { delimiter, isAbsolute, join } from 'node:path';
import { buildChildEnv } from './env';
import { isRecord } from './guards';

export type ModelCliReason =
  | 'not-found'
  | 'spawn'
  | 'timeout'
  | 'exit'
  | 'envelope'
  | 'empty'
  | 'too-large'
  | 'no-tools-flag'
  | 'not-subscription'
  | 'cancelled';

/** Any failure of the model CLI itself. The generator maps every one to exit code 2 and writes nothing. */
export class ModelCliError extends Error {
  readonly reason: ModelCliReason;
  readonly detail: string;

  constructor(reason: ModelCliReason, detail: string) {
    super(detail);
    this.name = 'ModelCliError';
    this.reason = reason;
    this.detail = detail;
  }
}

export interface CallModelOptions {
  prompt: string;
  model?: string;
  /** Per call. Once it fires the call has failed, whatever the child then prints or exits with. */
  timeoutMs: number;
  signal?: AbortSignal;
}

export interface ModelAnswer {
  text: string;
  /** Model name(s) from the envelope's `modelUsage`, or null when it lists none. */
  model: string | null;
}

/** Tools, MCP servers, slash commands, customisations, settings and session files all off. */
export const CLAUDE_PRINT_ARGS: readonly string[] = [
  '-p',
  '--tools',
  '',
  '--strict-mcp-config',
  '--disable-slash-commands',
  '--safe-mode',
  '--setting-sources',
  '',
  '--no-session-persistence',
  '--output-format',
  'json',
];

export const MAX_STDOUT_BYTES = 4 * 1024 * 1024;
const MAX_STDERR_BYTES = 64 * 1024;
const PREFLIGHT_TIMEOUT_MS = 20_000;
const PREFLIGHT_MAX_BYTES = 1024 * 1024;
/** SIGTERM to the group first; SIGKILL to whatever is left after this long. */
const KILL_GRACE_MS = 3_000;
/** After SIGKILL, how long to wait for the pipes before giving up on a process that left the group. */
const PIPE_GRACE_MS = 500;

// A stricter form of `/^\s+--tools\b/m`: the option itself, not `--tools-something`.
const TOOLS_FLAG = /^[ \t]+--tools(?=[ \t,<=]|$)/m;

const LOGIN_FIX = 'Run `claude login` and sign in with your Claude subscription.';
const CANCELLED = 'Generation was cancelled.';

/** The first executable file called `name` in the absolute directories of `pathVar`, or null. */
export function findOnPath(name: string, pathVar: string | undefined): string | null {
  for (const dir of (pathVar ?? '').split(delimiter)) {
    // An empty or relative entry means "the current directory": never run a CLI from there.
    if (!isAbsolute(dir)) continue;
    const candidate = join(dir, name);
    try {
      if (!statSync(candidate).isFile()) continue;
      accessSync(candidate, constants.X_OK);
      return candidate;
    } catch {
      continue;
    }
  }
  return null;
}

function requireClaude(): string {
  const found = findOnPath('claude', process.env.PATH);
  if (found === null) {
    throw new ModelCliError('not-found', `The claude CLI was not found on PATH. Install Claude Code first. ${LOGIN_FIX}`);
  }
  return found;
}

/** Rejects with `cancelled` as soon as the signal aborts; the work itself is left to finish alone. */
export function cancellable<T>(work: Promise<T>, signal: AbortSignal | undefined): Promise<T> {
  if (signal === undefined) return work;
  const { promise, resolve, reject } = Promise.withResolvers<T>();
  const onAbort = (): void => reject(new ModelCliError('cancelled', CANCELLED));
  if (signal.aborted) onAbort();
  else signal.addEventListener('abort', onAbort, { once: true });
  void work.then(resolve, reject).finally(() => signal.removeEventListener('abort', onAbort));
  return promise;
}

// Whatever is still alive or on disk when the process exits by any route (an uncaught error,
// the signal trap's hard deadline) goes with it.
const liveGroups = new Set<number>();
const scratchDirs = new Set<string>();
let exitHookInstalled = false;

function installExitHook(): void {
  if (exitHookInstalled) return;
  exitHookInstalled = true;
  process.on('exit', () => {
    for (const pid of liveGroups) signalGroup(pid, 'SIGKILL');
    for (const dir of scratchDirs) {
      try {
        rmSync(dir, { recursive: true, force: true });
      } catch {
        // Nothing more can be done while exiting.
      }
    }
  });
}

function signalGroup(pid: number, signal: NodeJS.Signals): void {
  try {
    process.kill(-pid, signal);
  } catch {
    // ESRCH: every process of the group has already gone.
  }
}

/** Runs `work` in a fresh empty directory (no CLAUDE.md, no settings, no repo in reach) and removes it. */
async function withScratchDir<T>(work: (cwd: string) => Promise<T>): Promise<T> {
  installExitHook();
  let dir: string;
  try {
    dir = await mkdtemp(join(tmpdir(), 'explain-mr-'));
  } catch (error) {
    throw new ModelCliError('spawn', `Could not create a scratch directory for claude: ${errorText(error)}`);
  }
  scratchDirs.add(dir);
  try {
    return await work(dir);
  } finally {
    await rm(dir, { recursive: true, force: true }).catch(() => undefined);
    scratchDirs.delete(dir);
  }
}

interface RunOptions {
  args: readonly string[];
  cwd: string;
  stdin: string;
  timeoutMs: number;
  maxBytes: number;
  signal?: AbortSignal;
}

interface RunResult {
  code: number | null;
  signal: NodeJS.Signals | null;
  stdout: string;
  stderr: string;
}

/**
 * Runs the CLI to completion. Resolves only for a child that closed on its own; a timeout, a
 * cancel or too much output marks the run failed at that moment, kills the process group and
 * rejects once the child is gone, so nothing it prints or exits with afterwards can count.
 */
function run(command: string, options: RunOptions): Promise<RunResult> {
  const { promise, resolve, reject } = Promise.withResolvers<RunResult>();
  if (options.signal?.aborted) {
    reject(new ModelCliError('cancelled', CANCELLED));
    return promise;
  }
  installExitHook();

  let child: ChildProcessWithoutNullStreams;
  try {
    child = spawn(command, [...options.args], {
      cwd: options.cwd,
      env: buildChildEnv(process.env),
      detached: true,
      windowsHide: true,
    });
  } catch (error) {
    reject(new ModelCliError('spawn', `Could not start ${command}: ${errorText(error)}`));
    return promise;
  }
  const pid = child.pid;
  if (pid !== undefined) liveGroups.add(pid);

  const out: Buffer[] = [];
  const err: Buffer[] = [];
  let outBytes = 0;
  let errBytes = 0;
  // Set the moment the run is given up on; decides the outcome once the child has gone.
  let failure: ModelCliError | null = null;
  let settled = false;
  let killTimer: NodeJS.Timeout | undefined;
  let pipeTimer: NodeJS.Timeout | undefined;

  const settle = (code: number | null, signal: NodeJS.Signals | null): void => {
    if (settled) return;
    settled = true;
    clearTimeout(deadline);
    clearTimeout(killTimer);
    clearTimeout(pipeTimer);
    options.signal?.removeEventListener('abort', onAbort);
    if (pid !== undefined) liveGroups.delete(pid);
    if (failure !== null) {
      // Whatever outlived SIGTERM without holding a pipe goes now.
      if (pid !== undefined) signalGroup(pid, 'SIGKILL');
      child.stdout.destroy();
      child.stderr.destroy();
      reject(failure);
      return;
    }
    resolve({
      code,
      signal,
      stdout: Buffer.concat(out).toString('utf8'),
      stderr: Buffer.concat(err).toString('utf8'),
    });
  };

  const fail = (error: ModelCliError): void => {
    if (failure !== null || settled) return;
    failure = error;
    out.length = 0;
    if (pid === undefined) return;
    signalGroup(pid, 'SIGTERM');
    killTimer = setTimeout(() => {
      signalGroup(pid, 'SIGKILL');
      pipeTimer = setTimeout(() => settle(null, null), PIPE_GRACE_MS);
    }, KILL_GRACE_MS);
  };

  const onAbort = (): void => fail(new ModelCliError('cancelled', CANCELLED));
  const deadline = setTimeout(() => {
    const seconds = Math.round(options.timeoutMs / 100) / 10;
    fail(new ModelCliError('timeout', `claude did not answer within ${seconds} s and was stopped.`));
  }, options.timeoutMs);
  options.signal?.addEventListener('abort', onAbort, { once: true });

  child.stdout.on('data', (chunk: Buffer) => {
    if (failure !== null) return;
    outBytes += chunk.length;
    if (outBytes > options.maxBytes) {
      fail(new ModelCliError('too-large', `claude printed more than ${options.maxBytes} bytes and was stopped.`));
      return;
    }
    out.push(chunk);
  });
  child.stderr.on('data', (chunk: Buffer) => {
    if (errBytes >= MAX_STDERR_BYTES) return;
    errBytes += chunk.length;
    err.push(chunk);
  });
  // The child may exit without reading its stdin; that shows up as its exit code, not here.
  child.stdin.on('error', () => undefined);
  child.on('error', (error) => {
    failure ??= new ModelCliError('spawn', `Could not start ${command}: ${errorText(error)}`);
    settle(null, null);
  });
  child.on('close', settle);
  child.stdin.end(options.stdin);
  return promise;
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** One printable line from the end of some child output, for an error message. */
function tail(text: string, max = 400): string {
  const flat = text.replace(/[\u0000-\u001f\u007f]+/g, ' ').trim();
  return flat.length > max ? `…${flat.slice(flat.length - max)}` : flat;
}

function describeExit(result: RunResult): string {
  return result.signal !== null ? `was killed by ${result.signal}` : `exited with code ${result.code}`;
}

function parseObject(text: string): Record<string, unknown> | null {
  try {
    const parsed: unknown = JSON.parse(text);
    return isRecord(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

/**
 * Once per run, before any prompt is sent: the installed CLI must list `--tools` in its help
 * (the generator never runs a model with tools on) and must be logged in through a Claude
 * subscription, not an API key.
 */
export async function preflight(options: { signal?: AbortSignal } = {}): Promise<void> {
  const claude = requireClaude();
  await withScratchDir(async (cwd) => {
    const base = { cwd, stdin: '', timeoutMs: PREFLIGHT_TIMEOUT_MS, maxBytes: PREFLIGHT_MAX_BYTES, signal: options.signal };

    const help = await run(claude, { ...base, args: ['--help'] });
    if (help.code !== 0) {
      throw new ModelCliError('exit', `\`claude --help\` ${describeExit(help)}. ${tail(help.stderr)}`.trim());
    }
    if (!TOOLS_FLAG.test(help.stdout)) {
      throw new ModelCliError(
        'no-tools-flag',
        '`claude --help` does not list the --tools option, so the model cannot be run with tools off. Update Claude Code (`claude update`) and try again.',
      );
    }

    const auth = await run(claude, { ...base, args: ['auth', 'status'] });
    const status = parseObject(auth.stdout);
    if (status === null) {
      throw new ModelCliError(
        'not-subscription',
        `\`claude auth status\` did not report a login (it ${describeExit(auth)}). ${LOGIN_FIX}`,
      );
    }
    if (status.loggedIn !== true) {
      throw new ModelCliError('not-subscription', `claude is not logged in. ${LOGIN_FIX}`);
    }
    if (status.authMethod !== 'claude.ai') {
      const method = typeof status.authMethod === 'string' ? tail(status.authMethod, 40) : 'unknown';
      throw new ModelCliError(
        'not-subscription',
        `claude is logged in through "${method}", not a Claude subscription. ${LOGIN_FIX} The generator never uses an API key.`,
      );
    }
  });
}

function parseEnvelope(stdout: string): ModelAnswer {
  const envelope = parseObject(stdout);
  if (envelope === null) {
    throw new ModelCliError('envelope', `claude did not print a JSON result: ${tail(stdout, 200)}`);
  }
  if (envelope.is_error !== false) {
    const subtype = typeof envelope.subtype === 'string' ? ` (${tail(envelope.subtype, 60)})` : '';
    const message = typeof envelope.result === 'string' ? tail(envelope.result) : 'no message';
    throw new ModelCliError('envelope', `claude reported an error${subtype}: ${message}`);
  }
  if (typeof envelope.result !== 'string') {
    throw new ModelCliError('envelope', 'claude printed a result without any text.');
  }
  if (envelope.result.trim() === '') {
    throw new ModelCliError('empty', 'claude returned an empty answer.');
  }
  const models = isRecord(envelope.modelUsage) ? Object.keys(envelope.modelUsage) : [];
  return { text: envelope.result, model: models.length > 0 ? models.join(', ').slice(0, 200) : null };
}

/**
 * One model call. Resolves only for a clean exit 0 with a non-error envelope holding text;
 * everything else throws `ModelCliError`.
 */
export async function callModel(options: CallModelOptions): Promise<ModelAnswer> {
  const claude = requireClaude();
  const args = options.model === undefined ? CLAUDE_PRINT_ARGS : [...CLAUDE_PRINT_ARGS, `--model=${options.model}`];
  const result = await withScratchDir((cwd) =>
    run(claude, {
      args,
      cwd,
      stdin: options.prompt,
      timeoutMs: options.timeoutMs,
      maxBytes: MAX_STDOUT_BYTES,
      signal: options.signal,
    }),
  );
  if (result.code !== 0) {
    const envelope = parseObject(result.stdout);
    const said = typeof envelope?.result === 'string' ? envelope.result : result.stderr;
    throw new ModelCliError('exit', `claude ${describeExit(result)}. ${tail(said)}`.trim());
  }
  if (result.stdout.trim() === '') {
    throw new ModelCliError('empty', 'claude exited without printing anything.');
  }
  return parseEnvelope(result.stdout);
}
