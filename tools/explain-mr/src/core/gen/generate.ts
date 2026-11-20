// One generator run: diff, prompt, model call, checks, at most one retry, then a write or none.
//
// What can reach the disk, and when (there are two `writeJsonAtomic` calls, both below):
//   - a checked walkthrough: only after `callModel` returned (a clean exit 0 with a non-error
//     envelope) and `validateWalkthrough` passed; over an existing file only with `force`;
//   - the fallback summary: only after two such clean answers both failed the checks (one when
//     the change has no hunk to quote), and only where no file exists; with a file present the
//     run ends as `kept-existing`, `force` or not.
// A model CLI failure of any kind throws out of `preflight` or `callModel`, before either call.

import { lstatSync } from 'node:fs';
import { join, resolve } from 'node:path';
import type { DiffModel, ResolvedChange, Walkthrough } from '../../shared/types';
import { loadDiff } from '../diff';
import { sessionDir } from '../paths';
import { writeJsonAtomic } from '../store';
import { buildSummary } from './fallback';
import { callModel, cancellable, ModelCliError, preflight } from './llm';
import { buildPrompt, buildRetryPrompt } from './prompt';
import { extractJson, validateWalkthrough } from './validate';
import type { Validation } from './validate';

export type GeneratePhase = 'resolve' | 'diff' | 'call' | 'validate' | 'retry' | 'write';

export interface GenerateProgressEvent {
  phase: GeneratePhase;
  detail?: string;
  /** 1 or 2, on `call`, `validate` and `retry`. */
  attempt?: number;
}

export interface GenerateOptions {
  change: ResolvedChange;
  /** Target file; default `<sessionDir>/walkthrough.json`. */
  out?: string;
  /** Allows a checked walkthrough to replace an existing file. Never allows anything else to. */
  force: boolean;
  model?: string;
  /** Per attempt. */
  timeoutMs: number;
  signal?: AbortSignal;
  onProgress?: (progress: GenerateProgressEvent) => void;
}

export interface GenerateOutcome {
  status: 'walkthrough' | 'summary' | 'kept-existing';
  path: string;
  /** Model calls made. */
  attempts: number;
  /** The failed checks of the last answer; empty for `walkthrough`. */
  reasons: string[];
}

/** A walkthrough file is already there and `force` was not given. The CLI exits 3 on it. */
export class ExistingWalkthroughError extends Error {
  readonly path: string;

  constructor(path: string) {
    super(`A walkthrough already exists at ${path}. Pass --force to replace it.`);
    this.name = 'ExistingWalkthroughError';
    this.path = path;
  }
}

/** True for anything at `path`, a summary, a dangling link or an unreadable entry included. */
function present(path: string): boolean {
  try {
    lstatSync(path);
    return true;
  } catch (error) {
    return !(error instanceof Error && 'code' in error && error.code === 'ENOENT');
  }
}

function check(answer: string, diff: DiffModel, includedRefs: ReadonlySet<string>): Validation {
  const parsed = extractJson(answer);
  if (parsed === undefined) return { ok: false, reasons: ['no JSON object was found in the answer'] };
  return validateWalkthrough(parsed, diff, includedRefs);
}

/**
 * Throws `ExistingWalkthroughError` before anything is spawned when the target exists and
 * `force` is false, and `ModelCliError` for every failure of the model CLI (cancel included).
 */
export async function generate(options: GenerateOptions): Promise<GenerateOutcome> {
  const { change, force, signal } = options;
  const progress = options.onProgress ?? ((): void => undefined);
  const path = resolve(options.out ?? join(sessionDir(change), 'walkthrough.json'));
  const stopIfCancelled = (): void => {
    if (signal?.aborted) throw new ModelCliError('cancelled', 'Generation was cancelled.');
  };

  if (present(path) && !force) throw new ExistingWalkthroughError(path);
  stopIfCancelled();

  progress({ phase: 'diff' });
  const diff = await cancellable(loadDiff(change.repoRoot, change.base, change.head), signal);
  const first = buildPrompt(change, diff);
  await preflight({ signal });

  // With no hunk to quote no answer can pass, so the one answer is asked for its summary only.
  const maxAttempts = first.includedRefs.size === 0 ? 1 : 2;
  let prompt = first.prompt;
  let attempts = 0;
  let reasons: string[] = [];
  let partial: { title?: string; summary?: string } = {};
  let model: string | null = null;

  while (attempts < maxAttempts) {
    attempts += 1;
    progress({ phase: 'call', attempt: attempts });
    const answer = await callModel({ prompt, model: options.model, timeoutMs: options.timeoutMs, signal });
    model = answer.model;

    progress({ phase: 'validate', attempt: attempts });
    const checked = check(answer.text, diff, first.includedRefs);
    if (checked.ok) {
      const walkthrough: Walkthrough = {
        version: 1,
        kind: 'walkthrough',
        ...checked.value,
        meta: { generatedAt: new Date().toISOString(), cli: 'claude', model, attempts, base: change.base, head: change.head },
      };
      stopIfCancelled();
      // Checked again right before the write: a file may have appeared while the model ran.
      if (present(path) && !force) throw new ExistingWalkthroughError(path);
      progress({ phase: 'write', detail: path });
      await writeJsonAtomic(path, walkthrough);
      return { status: 'walkthrough', path, attempts, reasons: [] };
    }

    reasons = checked.reasons;
    partial = { ...partial, ...checked.partial };
    if (attempts < maxAttempts) {
      progress({ phase: 'retry', attempt: attempts + 1, detail: `${reasons.length} failed ${reasons.length === 1 ? 'check' : 'checks'}` });
      prompt = buildRetryPrompt(first, answer.text, reasons);
    }
  }

  // Every answer came back cleanly and failed the checks. Invalid output replaces nothing.
  stopIfCancelled();
  if (present(path)) return { status: 'kept-existing', path, attempts, reasons };
  progress({ phase: 'write', detail: path });
  await writeJsonAtomic(path, buildSummary(change, diff, partial, reasons, { model, attempts }));
  return { status: 'summary', path, attempts, reasons };
}
