// The `explain-mr` commands, free of process globals so tests can run them in-process.
// main.ts binds them to the real streams, the signal trap and the Electron launcher.
//
// Exit codes: 0 a walkthrough or fallback summary was written, or the existing one was kept;
// 1 usage or change-resolution error; 2 model CLI failure (cancel included); 3 a walkthrough
// exists and --force was not given.
//
// stderr carries one JSON object per line: progress `{ phase, detail?, attempt? }`, and with
// --json a last `{ phase: "error", code, reason, message }` on a non-zero exit. stdout carries
// the result: with --json exactly one line `{ status, path, attempts, reasons }`.

import { parseChangeArgs } from '../core/args';
import { ChangeError, resolveChange } from '../core/change';
import { ExistingWalkthroughError, generate } from '../core/gen/generate';
import type { GenerateOutcome, GenerateProgressEvent } from '../core/gen/generate';
import { cancellable, ModelCliError } from '../core/gen/llm';
import { readChangeFile } from '../core/store';
import type { ChangeSpec } from '../shared/types';

export const USAGE = `explain-mr generate --repo=<path> (--ref=<commit | a..b | a...b> | --pr=<digits>)
                    [--title=<t>] [--description=<d>] [--model=<m>]
                    [--timeout=<seconds per attempt, default 300>] [--out=<file>] [--force] [--json]
explain-mr generate --change=<session.json> [--model=<m>] [--timeout=<s>] [--out=<file>] [--force] [--json]
explain-mr open     --repo=<path> (--ref=<commit | a..b | a...b> | --pr=<digits>)

Exit codes: 0 written, or the existing walkthrough kept; 1 usage or change error;
2 model CLI failure; 3 a walkthrough exists and --force was not given.
`;

export interface CliIo {
  stdout: (text: string) => void;
  stderr: (text: string) => void;
  /** Aborted by SIGTERM or SIGINT: the run stops, the model's process group is killed, exit 2. */
  signal?: AbortSignal;
  /** Starts the app as `electron <appDir> -- <args>`; rejects with a readable message. */
  launch: (args: string[]) => Promise<void>;
}

type ErrorCode = 1 | 2 | 3;

const DEFAULT_TIMEOUT_S = 300;
const MAX_TIMEOUT_S = 3600;
const TIMEOUT = /^[0-9]{1,5}(\.[0-9]{1,3})?$/;
const MODEL = /^[A-Za-z0-9][A-Za-z0-9._:/@[\]-]{0,99}$/;

interface GenerateFlags {
  model?: string;
  timeoutMs: number;
  out?: string;
  force: boolean;
  json: boolean;
  /** What is left for `parseChangeArgs`. */
  rest: string[];
}

/** Takes the generator's own flags out of `args`. Values are written `--flag=value`. */
function readGenerateFlags(args: string[]): GenerateFlags | { error: string } {
  const flags: GenerateFlags = { timeoutMs: DEFAULT_TIMEOUT_S * 1000, force: false, json: false, rest: [] };
  for (const arg of args) {
    if (arg === '--force') {
      flags.force = true;
    } else if (arg === '--json') {
      flags.json = true;
    } else if (arg === '--model' || arg === '--timeout' || arg === '--out') {
      return { error: `${arg} needs a value, written as ${arg}=<value>.` };
    } else if (arg.startsWith('--model=')) {
      const model = arg.slice('--model='.length);
      if (!MODEL.test(model)) return { error: `--model=${JSON.stringify(model)} is not a model name.` };
      flags.model = model;
    } else if (arg.startsWith('--timeout=')) {
      const text = arg.slice('--timeout='.length);
      const seconds = TIMEOUT.test(text) ? Number(text) : 0;
      if (seconds <= 0 || seconds > MAX_TIMEOUT_S) {
        return { error: `--timeout takes seconds, more than 0 and at most ${MAX_TIMEOUT_S}.` };
      }
      flags.timeoutMs = Math.round(seconds * 1000);
    } else if (arg.startsWith('--out=')) {
      const out = arg.slice('--out='.length);
      if (out === '') return { error: '--out needs the path of the file to write.' };
      flags.out = out;
    } else if (arg === '--') {
      return { error: 'Unknown argument "--".' };
    } else {
      flags.rest.push(arg);
    }
  }
  return flags;
}

function describe(outcome: GenerateOutcome): string {
  const calls = `${outcome.attempts} model ${outcome.attempts === 1 ? 'call' : 'calls'}`;
  if (outcome.status === 'walkthrough') return `Walkthrough written to ${outcome.path} (${calls}).`;
  const head = outcome.status === 'summary'
    ? `The answer failed the checks after ${calls}, so a plain summary was written to ${outcome.path}.`
    : `The answer failed the checks after ${calls}. The existing walkthrough at ${outcome.path} was kept.`;
  return [head, ...outcome.reasons.map((reason) => `  - ${reason}`)].join('\n');
}

async function runGenerate(args: string[], io: CliIo): Promise<number> {
  const json = args.includes('--json');
  const fail = (code: ErrorCode, reason: string, message: string): number => {
    io.stderr(json ? `${JSON.stringify({ phase: 'error', code, reason, message })}\n` : `explain-mr: ${message}\n`);
    return code;
  };
  const flags = readGenerateFlags(args);
  if ('error' in flags) return fail(1, 'usage', flags.error);
  const parsed = parseChangeArgs(flags.rest);
  if ('error' in parsed) return fail(1, 'usage', parsed.error);

  const onProgress = (progress: GenerateProgressEvent): void => io.stderr(`${JSON.stringify(progress)}\n`);
  try {
    onProgress({ phase: 'resolve' });
    const change = 'changeFile' in parsed
      ? readChangeFile(parsed.changeFile)
      : await cancellable(resolveChange(parsed.spec), io.signal);
    const outcome = await generate({
      change,
      out: flags.out,
      force: flags.force,
      model: flags.model,
      timeoutMs: flags.timeoutMs,
      signal: io.signal,
      onProgress,
    });
    io.stdout(`${json ? JSON.stringify(outcome) : describe(outcome)}\n`);
    return 0;
  } catch (error) {
    if (error instanceof ExistingWalkthroughError) return fail(3, 'exists', error.message);
    if (error instanceof ModelCliError) return fail(2, error.reason, error.detail);
    if (error instanceof ChangeError) return fail(1, 'change', error.message);
    return fail(1, 'error', error instanceof Error ? error.message : String(error));
  }
}

/** The app's arguments for a change, every value in `--flag=value` form. */
export function specArgs(spec: ChangeSpec): string[] {
  const args = [`--repo=${spec.repo}`];
  if ('pr' in spec) args.push(`--pr=${spec.pr}`);
  else args.push(`--ref=${'range' in spec ? spec.range : spec.commit}`);
  if (spec.title !== undefined) args.push(`--title=${spec.title}`);
  if (spec.description !== undefined) args.push(`--description=${spec.description}`);
  return args;
}

async function runOpen(args: string[], io: CliIo): Promise<number> {
  const fail = (message: string): number => {
    io.stderr(`explain-mr: ${message}\n`);
    return 1;
  };
  if (args.includes('--')) return fail('Unknown argument "--".');
  const parsed = parseChangeArgs(args);
  if ('error' in parsed) return fail(parsed.error);
  if ('changeFile' in parsed) return fail('open takes --repo with --ref or --pr, not --change.');
  try {
    await io.launch(specArgs(parsed.spec));
    return 0;
  } catch (error) {
    return fail(error instanceof Error ? error.message : String(error));
  }
}

/** Runs one command line (without `node` and the script path) and returns the exit code. */
export async function runCli(argv: string[], io: CliIo): Promise<number> {
  const [command, ...args] = argv;
  if (command === undefined || argv.includes('--help') || argv.includes('-h')) {
    io.stdout(USAGE);
    return 0;
  }
  if (command === 'generate') return runGenerate(args, io);
  if (command === 'open') return runOpen(args, io);
  io.stderr(`explain-mr: unknown command ${JSON.stringify(command)}.\n\n${USAGE}`);
  return 1;
}
