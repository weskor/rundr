// Every child process the core starts goes through here: `spawn` with an argument array,
// never a shell, a cleaned environment, a byte cap on stdout and a timeout.

import { spawn } from 'node:child_process';
import type { ChildProcess } from 'node:child_process';

/** Exit status of the child, or the reason it never produced one. */
export type GitErrorCode = number | 'ENOENT' | 'ESPAWN' | 'ETIMEDOUT' | 'EMAXBYTES' | 'ESIGNAL';

export class GitError extends Error {
  readonly code: GitErrorCode;
  readonly stderr: string;
  /** What the child had printed before it failed. */
  readonly stdout: Buffer;

  constructor(message: string, code: GitErrorCode, stderr: string, stdout: Buffer) {
    super(message);
    this.name = 'GitError';
    this.code = code;
    this.stderr = stderr;
    this.stdout = stdout;
  }
}

export interface RunOptions {
  cwd: string;
  /** Cap on stdout, default 8 MB. Passing it rejects with `EMAXBYTES` unless `overflow` is `'truncate'`. */
  maxBytes?: number;
  /** Default 120 s. The child is killed and the call rejects with `ETIMEDOUT`. */
  timeoutMs?: number;
  /** Written to stdin, which is then closed. */
  input?: string | Buffer;
  /** `'truncate'`: at the cap, kill the child and resolve with the first `maxBytes` bytes. */
  overflow?: 'reject' | 'truncate';
  /** Called per stdout chunk. Returning `'stop'` kills the child and resolves with what has arrived. */
  onData?: (chunk: Buffer) => 'stop' | void;
}

export interface RunResult {
  stdout: Buffer;
  /** True when the output was cut by `overflow: 'truncate'` or by `onData` returning `'stop'`. */
  truncated: boolean;
}

export const MB = 1024 * 1024;
const DEFAULT_MAX_BYTES = 8 * MB;
const DEFAULT_TIMEOUT_MS = 120_000;
const STDERR_CAP = 64 * 1024;

/** Variables that would point git at another repository, index or object store. */
const REMOVED_ENV = [
  'GIT_DIR',
  'GIT_WORK_TREE',
  'GIT_INDEX_FILE',
  'GIT_COMMON_DIR',
  'GIT_OBJECT_DIRECTORY',
  'GIT_ALTERNATE_OBJECT_DIRECTORIES',
  'GIT_NAMESPACE',
  'GIT_PREFIX',
];

/** The environment for git, gh and glab children. Pure. */
export function cleanEnv(parent: NodeJS.ProcessEnv): NodeJS.ProcessEnv {
  const env: NodeJS.ProcessEnv = { ...parent };
  for (const key of REMOVED_ENV) delete env[key];
  env.GIT_TERMINAL_PROMPT = '0';
  env.GIT_OPTIONAL_LOCKS = '0';
  env.GH_PROMPT_DISABLED = '1';
  return env;
}

/** Options placed before the subcommand on every git call. */
export const GIT_PREFIX_ARGS: readonly string[] = [
  '--no-pager',
  '-c', 'core.quotePath=false',
  '-c', 'core.fsmonitor=false',
];

function firstLine(text: string): string {
  const line = text.split('\n').find((l) => l.trim() !== '');
  return line === undefined ? '' : line.trim().replace(/^(fatal|error): /, '');
}

function run(cmd: string, args: readonly string[], shown: string, opts: RunOptions): Promise<RunResult> {
  const maxBytes = opts.maxBytes ?? DEFAULT_MAX_BYTES;
  const timeoutMs = opts.timeoutMs ?? DEFAULT_TIMEOUT_MS;
  const { promise, resolve, reject } = Promise.withResolvers<RunResult>();

  let child: ChildProcess;
  try {
    child = spawn(cmd, [...args], {
      cwd: opts.cwd,
      env: cleanEnv(process.env),
      stdio: ['pipe', 'pipe', 'pipe'],
      windowsHide: true,
    });
  } catch (err) {
    const detail = err instanceof Error ? err.message : String(err);
    reject(new GitError(`${shown}: could not start: ${detail}`, 'ESPAWN', '', Buffer.alloc(0)));
    return promise;
  }

  const chunks: Buffer[] = [];
  let total = 0;
  let stderr = '';
  let settled = false;
  // Set when this side kills the child; decides the outcome once it has closed.
  let forced: 'cut' | 'ETIMEDOUT' | 'EMAXBYTES' | null = null;

  const kill = (why: 'cut' | 'ETIMEDOUT' | 'EMAXBYTES'): void => {
    if (forced !== null) return;
    forced = why;
    child.kill('SIGKILL');
  };
  const timer = setTimeout(() => kill('ETIMEDOUT'), timeoutMs);
  const output = (): Buffer => {
    const all = Buffer.concat(chunks);
    return all.length > maxBytes ? all.subarray(0, maxBytes) : all;
  };

  child.stdout?.on('data', (chunk: Buffer) => {
    if (forced !== null) return;
    chunks.push(chunk);
    total += chunk.length;
    if (opts.onData?.(chunk) === 'stop') kill('cut');
    else if (total > maxBytes) kill(opts.overflow === 'truncate' ? 'cut' : 'EMAXBYTES');
  });
  child.stderr?.on('data', (chunk: Buffer) => {
    if (stderr.length < STDERR_CAP) stderr += chunk.toString('utf8');
  });
  // A child that exits without reading its stdin must not take this process down with EPIPE.
  child.stdin?.on('error', () => undefined);
  child.stdin?.end(opts.input ?? '');

  child.on('error', (err: NodeJS.ErrnoException) => {
    if (settled) return;
    settled = true;
    clearTimeout(timer);
    const missing = err.code === 'ENOENT';
    const message = missing ? `${cmd} is not installed or not on PATH` : `${shown}: ${err.message}`;
    reject(new GitError(message, missing ? 'ENOENT' : 'ESPAWN', stderr, output()));
  });
  const finish = (code: number | null, signal: NodeJS.Signals | null): void => {
    if (settled) return;
    settled = true;
    clearTimeout(timer);
    if (forced === 'cut') {
      resolve({ stdout: output(), truncated: true });
    } else if (forced === 'ETIMEDOUT') {
      reject(new GitError(`${shown}: timed out after ${Math.round(timeoutMs / 1000)} s`, 'ETIMEDOUT', stderr, output()));
    } else if (forced === 'EMAXBYTES') {
      reject(new GitError(`${shown}: output is larger than ${Math.round(maxBytes / MB)} MB`, 'EMAXBYTES', stderr, output()));
    } else if (code === 0) {
      resolve({ stdout: output(), truncated: false });
    } else if (code === null) {
      reject(new GitError(`${shown}: killed by ${signal ?? 'a signal'}`, 'ESIGNAL', stderr, output()));
    } else {
      reject(new GitError(`${shown}: ${firstLine(stderr) || `exit ${code}`}`, code, stderr, output()));
    }
  };
  child.on('close', finish);
  // After a kill, do not wait for a helper (ssh under fetch) that still holds the pipes open.
  child.on('exit', (code, signal) => {
    if (forced !== null) finish(code, signal);
  });
  return promise;
}

/**
 * Runs `git <args>` in `cwd`. Rejects with a `GitError` on a non-zero exit, a missing binary,
 * a timeout or output over the cap.
 */
export function runGit(args: readonly string[], opts: RunOptions): Promise<RunResult> {
  return run('git', [...GIT_PREFIX_ARGS, ...args], `git ${args[0] ?? ''}`.trim(), opts);
}

/** Runs a forge CLI (`gh`, `glab`) under the same rules as `runGit`. */
export function runTool(cmd: string, args: readonly string[], opts: RunOptions): Promise<RunResult> {
  return run(cmd, args, `${cmd} ${args.slice(0, 2).join(' ')}`.trim(), opts);
}
