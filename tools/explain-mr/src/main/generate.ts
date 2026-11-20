// Runs the built generator CLI as a child of the main process: one run per session at a time.
// Node only (no electron import), so it is unit-tested with a fake CLI script.
//
//   <execPath> <cli.js> generate --change=<session.json> --json [--force]     ELECTRON_RUN_AS_NODE=1
//
// stderr carries one JSON object per line: progress `{ phase, detail?, attempt? }` and, before a
// non-zero exit, `{ phase: 'error', message }`. stdout carries the one result object on exit 0.
// The parent environment goes to the CLI unchanged: the CLI builds the model child's env itself.

import { spawn, type ChildProcessByStdio } from 'node:child_process';
import { existsSync } from 'node:fs';
import type { Readable } from 'node:stream';
import type { GenerateProgress, GenerateRejection, GenerateResult } from '../shared/ipc';
import { isRecord } from './validate';

/** What the CLI reports on exit 0. The walkthrough itself is re-read from disk by the caller. */
export interface GenerateOutcome {
  status: GenerateResult['status'];
  reasons: string[];
}

/** A failed run. `code` is the CLI's exit code, with every other way of failing folded into 2. */
export class GenerateFailure extends Error {
  readonly code: GenerateRejection['code'];

  constructor(code: GenerateRejection['code'], message: string) {
    super(message);
    this.name = 'GenerateFailure';
    this.code = code;
  }
}

export interface RunOptions {
  cliPath: string;                   // the built dist/cli.js
  changeFile: string;                // <sessionDir>/session.json
  force: boolean;
  onProgress(progress: GenerateProgress): void;
}

export interface RunTimings {
  termWaitMs: number;                // after SIGTERM, before SIGKILL
  killWaitMs: number;                // after SIGKILL, before giving up on the wait
  drainMs: number;                   // after exit, for the pipes to close on their own
}

const DEFAULT_TIMINGS: RunTimings = { termWaitMs: 4000, killWaitMs: 1000, drainMs: 500 };
const STDOUT_CAP = 1024 * 1024;
const STDERR_LINE_CAP = 64 * 1024;
const CANCELLED = 'Generation cancelled.';
const DEFAULT_MESSAGE: Record<GenerateRejection['code'], string> = {
  1: 'The change could not be resolved.',
  2: 'The model CLI failed.',
  3: 'A walkthrough already exists for this change.',
};

interface Run {
  child: ChildProcessByStdio<null, Readable, Readable>;
  cancelled: boolean;
  exited: Promise<void>;             // the process is gone (or never started)
  stopping: Promise<void> | null;    // the one cancel in flight, shared by every caller
}

function parseObject(text: string): Record<string, unknown> | null {
  if (!text.startsWith('{')) return null;
  try {
    const value: unknown = JSON.parse(text);
    return isRecord(value) ? value : null;
  } catch {
    return null;
  }
}

function isStatus(value: unknown): value is GenerateOutcome['status'] {
  return value === 'walkthrough' || value === 'summary' || value === 'kept-existing';
}

/** The CLI's `--json` result on stdout, or null when it is not one. */
export function parseOutcome(stdout: string): GenerateOutcome | null {
  const value = parseObject(stdout.trim());
  if (!value || !isStatus(value.status)) return null;
  const reasons = Array.isArray(value.reasons) ? value.reasons.filter((r): r is string => typeof r === 'string') : [];
  return { status: value.status, reasons };
}

/** One stderr line, sorted into what main does with it. */
export type StderrLine =
  | { kind: 'progress'; progress: GenerateProgress }
  | { kind: 'error'; message: string }   // the CLI's final `{ phase: 'error', message }`
  | { kind: 'text'; text: string }       // anything that is not a JSON object
  | { kind: 'ignored' };

export function classifyStderrLine(raw: string): StderrLine {
  const line = raw.trim();
  if (line === '') return { kind: 'ignored' };
  const value = parseObject(line);
  if (!value) return { kind: 'text', text: line.replace(/^explain-mr: /, '') };
  if (typeof value.phase !== 'string' || value.phase === '') return { kind: 'ignored' };
  if (value.phase === 'error') {
    return typeof value.message === 'string' && value.message !== ''
      ? { kind: 'error', message: value.message }
      : { kind: 'ignored' };
  }
  const detail =
    typeof value.detail === 'string' && value.detail !== ''
      ? value.detail
      : typeof value.attempt === 'number'
        ? `attempt ${value.attempt}`
        : undefined;
  return { kind: 'progress', progress: detail === undefined ? { phase: value.phase } : { phase: value.phase, detail } };
}

function exitedWithin(run: Run, ms: number): Promise<boolean> {
  const { promise, resolve } = Promise.withResolvers<boolean>();
  const timer = setTimeout(() => resolve(false), ms);
  void run.exited.then(() => {
    clearTimeout(timer);
    resolve(true);
  });
  return promise;
}

export class GenerateRuns {
  private readonly runs = new Map<string, Run>();
  private readonly timings: RunTimings;

  constructor(timings: Partial<RunTimings> = {}) {
    this.timings = { ...DEFAULT_TIMINGS, ...timings };
  }

  isRunning(id: string): boolean {
    return this.runs.has(id);
  }

  /** Resolves on exit 0 with the CLI's result; rejects with a `GenerateFailure` otherwise. */
  start(id: string, { cliPath, changeFile, force, onProgress }: RunOptions): Promise<GenerateOutcome> {
    if (this.runs.has(id)) {
      return Promise.reject(new GenerateFailure(1, 'A generation is already running for this change.'));
    }
    // Without this the child is node failing to load a module: exit 1 and a stack trace for a message.
    if (!existsSync(cliPath)) {
      return Promise.reject(new GenerateFailure(2, 'The generator is not built: dist/cli.js is missing. Run `npm run build`.'));
    }
    const args = [cliPath, 'generate', `--change=${changeFile}`, '--json', ...(force ? ['--force'] : [])];
    let child: Run['child'];
    try {
      child = spawn(process.execPath, args, {
        env: { ...process.env, ELECTRON_RUN_AS_NODE: '1' },
        stdio: ['ignore', 'pipe', 'pipe'],
        windowsHide: true,
      });
    } catch (err) {
      const reason = err instanceof Error ? err.message : String(err);
      return Promise.reject(new GenerateFailure(2, `Could not start the generator: ${reason}`));
    }

    const exited = Promise.withResolvers<void>();
    const result = Promise.withResolvers<GenerateOutcome>();
    const run: Run = { child, cancelled: false, exited: exited.promise, stopping: null };
    this.runs.set(id, run);

    let stdout = '';
    let pending = '';
    let errorMessage: string | null = null;
    let lastText: string | null = null;
    let drain: NodeJS.Timeout | undefined;
    let settled = false;

    const takeLine = (raw: string): void => {
      const line = classifyStderrLine(raw);
      if (line.kind === 'progress') onProgress(line.progress);
      else if (line.kind === 'error') errorMessage = line.message;
      else if (line.kind === 'text') lastText = line.text;
    };

    /** Ends the run once: frees the session's slot and returns true the first time only. */
    const settle = (): boolean => {
      if (settled) return false;
      settled = true;
      clearTimeout(drain);
      this.runs.delete(id);
      exited.resolve();
      return true;
    };

    child.stdout.setEncoding('utf8');
    child.stderr.setEncoding('utf8');
    child.stdout.on('data', (chunk: string) => {
      if (stdout.length < STDOUT_CAP) stdout += chunk;
    });
    child.stderr.on('data', (chunk: string) => {
      pending += chunk;
      for (let end = pending.indexOf('\n'); end !== -1; end = pending.indexOf('\n')) {
        takeLine(pending.slice(0, end));
        pending = pending.slice(end + 1);
      }
      if (pending.length > STDERR_LINE_CAP) pending = '';
    });

    // Always attached: a failed `kill` also reports here, and an unhandled 'error' would throw.
    child.on('error', (err) => {
      if (child.pid !== undefined) return; // the process is running; only a spawn failure ends the run
      if (settle()) result.reject(new GenerateFailure(2, `Could not start the generator: ${err.message}`));
    });

    // 'close' waits for the pipes. A grandchild that inherited one must not hold the run open.
    child.once('exit', () => {
      exited.resolve();
      drain = setTimeout(() => {
        child.stdout.destroy();
        child.stderr.destroy();
      }, this.timings.drainMs);
    });

    child.once('close', (code, signal) => {
      if (!settle()) return;
      if (pending !== '') takeLine(pending);
      if (code === 0) {
        const outcome = parseOutcome(stdout);
        if (outcome) result.resolve(outcome);
        else result.reject(new GenerateFailure(2, 'The generator finished without a result.'));
        return;
      }
      const exit: GenerateRejection['code'] = code === 1 || code === 3 ? code : 2;
      const message =
        exit === 2 && run.cancelled
          ? CANCELLED
          : (errorMessage ?? lastText ?? (signal ? `The generator was stopped by ${signal}.` : DEFAULT_MESSAGE[exit]));
      result.reject(new GenerateFailure(exit, message));
    });

    return result.promise;
  }

  /** SIGTERM, then SIGKILL when the CLI is still there after `termWaitMs`. Resolves once it is gone. */
  cancel(id: string): Promise<void> {
    const run = this.runs.get(id);
    if (!run) return Promise.resolve();
    run.stopping ??= this.stop(run);
    return run.stopping;
  }

  async cancelAll(): Promise<void> {
    await Promise.all([...this.runs.keys()].map((id) => this.cancel(id)));
  }

  private async stop(run: Run): Promise<void> {
    run.cancelled = true;
    run.child.kill('SIGTERM');
    if (await exitedWithin(run, this.timings.termWaitMs)) return;
    run.child.kill('SIGKILL');
    await exitedWithin(run, this.timings.killWaitMs);
  }
}
