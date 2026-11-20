import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { loadDiff } from '../../../src/core/diff';
import { ExistingWalkthroughError, generate } from '../../../src/core/gen/generate';
import type { GenerateOptions, GenerateOutcome, GenerateProgressEvent } from '../../../src/core/gen/generate';
import { ModelCliError } from '../../../src/core/gen/llm';
import { isWalkthrough } from '../../../src/core/store';
import type { DiffModel, Walkthrough } from '../../../src/shared/types';
import { envelopeOf, goodAnswer, isAlive, makeBin, makeRepo, removeRoot, tempRoot, waitFor } from './helpers';
import type { Bin, Call, Repo, Scenario } from './helpers';

// Every test runs the real generator against the fake CLI and a real repository.
vi.setConfig({ testTimeout: 30_000, hookTimeout: 30_000 });

const EXISTING = '{"version":1,"kind":"walkthrough","title":"The walkthrough Wes already has"}\n  trailing bytes\n';
const BAD_REASON = 'step 2: hunk "H99" does not exist in the diff';

let root: string;
let repo: Repo;
let diff: DiffModel;
let good: string;
let bad: string;
let count = 0;

beforeAll(async () => {
  root = tempRoot();
  repo = makeRepo(root);
  diff = await loadDiff(repo.root, repo.base, repo.head);
  const answer = goodAnswer(diff);
  good = JSON.stringify(answer);
  const steps = answer.steps as Record<string, unknown>[];
  bad = JSON.stringify({ ...answer, steps: [steps[0], { ...steps[1], hunk: 'H99' }, steps[2]] });
});
afterAll(() => removeRoot(root));
afterEach(() => vi.unstubAllEnvs());

function fake(scenario: Scenario): Bin {
  const bin = makeBin(root);
  bin.setScenario(scenario);
  vi.stubEnv('PATH', bin.dir);
  return bin;
}

const answers = (...texts: string[]): Call[] => texts.map((text) => ({ mode: 'answer', text }));

/** A target path in a directory of its own, optionally holding `EXISTING`. */
function target(existing: boolean): string {
  count += 1;
  const path = join(root, `out-${count}`, 'walkthrough.json');
  if (existing) {
    mkdirSync(dirname(path));
    writeFileSync(path, EXISTING);
  }
  return path;
}

function run(out: string, over: Partial<GenerateOptions> = {}): Promise<GenerateOutcome> {
  return generate({ change: repo.change, out, force: false, timeoutMs: 20_000, ...over });
}

function failure(work: Promise<unknown>): Promise<unknown> {
  return work.then(() => null, (error: unknown) => error);
}

function written(path: string): Walkthrough {
  const value: unknown = JSON.parse(readFileSync(path, 'utf8'));
  expect(isWalkthrough(value)).toBe(true);
  return value as Walkthrough;
}

/** The existing file is byte-identical and nothing else (a temp file) was left beside it. */
function expectUntouched(path: string): void {
  expect(readFileSync(path).equals(Buffer.from(EXISTING))).toBe(true);
  expect(readdirSync(dirname(path))).toEqual(['walkthrough.json']);
}

describe('generate: a good answer', () => {
  it('writes a checked walkthrough after one call', async () => {
    const bin = fake({ calls: answers(good) });
    const out = target(false);
    const phases: GenerateProgressEvent[] = [];
    const outcome = await run(out, { onProgress: (progress) => phases.push(progress) });

    expect(outcome).toEqual({ status: 'walkthrough', path: out, attempts: 1, reasons: [] });
    expect(bin.records().map((entry) => entry.kind)).toEqual(['help', 'auth', 'print']);
    expect(phases.map((progress) => progress.phase)).toEqual(['diff', 'call', 'validate', 'write']);
    expect(readdirSync(dirname(out))).toEqual(['walkthrough.json']);

    const walkthrough = written(out);
    expect(walkthrough.kind).toBe('walkthrough');
    expect(walkthrough.title).toBe('Retry failed jobs');
    expect(walkthrough.steps).toHaveLength(3);
    expect(walkthrough.meta).toMatchObject({ cli: 'claude', model: 'claude-fake-1', attempts: 1, base: repo.base, head: repo.head });
    expect(walkthrough.meta).not.toHaveProperty('fallbackReasons');
    const hunks = diff.files.flatMap((file) => file.hunks);
    for (const step of walkthrough.steps) {
      const hunk = hunks.find((candidate) => candidate.id === step.hunkId);
      expect(hunk?.ref).toBe(step.hunkRef);
      expect(step.excerpt).toBe(hunk?.lines.slice(step.lineStart, step.lineEnd + 1).map((line) => `${line.marker}${line.text}`).join('\n'));
    }
  });

  it('sends the diff in the prompt, without the lockfile and deleted hunks, and reads a fenced answer', async () => {
    const bin = fake({ calls: answers(`Here it is:\n\`\`\`json\n${good}\n\`\`\`\n`) });
    const outcome = await run(target(false), { model: 'sonnet' });
    expect(outcome.status).toBe('walkthrough');
    const [call] = bin.prints();
    expect(call.argv.at(-1)).toBe('--model=sonnet');
    expect(call.stdin).toContain("+import { retry } from './retry';");
    expect(call.stdin).toContain('+      await retry(() => job.run(), 3);');
    expect(call.stdin).toContain('package-lock.json [lockfile, hunks not shown]');
    expect(call.stdin).toContain('src/old.ts [deleted file, hunks not shown]');
    expect(call.stdin).not.toContain('lockfileVersion');
    expect(call.stdin).not.toContain('legacy = true');
    expect(call.stdin).toContain('Three tries, then the error is thrown.');
  });

  it('writes to <sessionDir>/walkthrough.json when no target is given', async () => {
    fake({ calls: answers(good) });
    const home = join(root, 'data-home');
    vi.stubEnv('EXPLAIN_MR_HOME', home);
    const outcome = await generate({ change: repo.change, force: false, timeoutMs: 20_000 });
    const expected = join(home, 'sessions', repo.change.repoKey, `${repo.base.slice(0, 12)}..${repo.head.slice(0, 12)}`, 'walkthrough.json');
    expect(outcome).toMatchObject({ status: 'walkthrough', path: expected });
    expect(written(expected).kind).toBe('walkthrough');
    // The second run finds it there and refuses without force.
    expect(await failure(generate({ change: repo.change, force: false, timeoutMs: 20_000 }))).toBeInstanceOf(ExistingWalkthroughError);
  });
});

describe('generate: failed checks', () => {
  it('bad then good: one retry whose prompt carries the reasons and the previous answer', async () => {
    const bin = fake({ calls: answers(bad, good) });
    const out = target(false);
    const phases: GenerateProgressEvent[] = [];
    const outcome = await run(out, { onProgress: (progress) => phases.push(progress) });

    expect(outcome).toEqual({ status: 'walkthrough', path: out, attempts: 2, reasons: [] });
    expect(phases.map((progress) => progress.phase)).toEqual(['diff', 'call', 'validate', 'retry', 'call', 'validate', 'write']);
    expect(phases.filter((progress) => progress.phase === 'call').map((progress) => progress.attempt)).toEqual([1, 2]);
    const [first, second] = bin.prints();
    expect(bin.prints()).toHaveLength(2);
    expect(first.stdin).not.toContain('second and last attempt');
    expect(second.stdin).toContain('second and last attempt');
    expect(second.stdin.split('\n')).toContain(`- ${BAD_REASON}`);
    expect(second.stdin).toContain(bad);
    expect(second.stdin).toContain("+import { retry } from './retry';");
    expect(written(out).meta.attempts).toBe(2);
  });

  it('an answer with no JSON object is a failed check and goes to the retry', async () => {
    const bin = fake({ calls: answers('I am sorry, I cannot summarise this change.', good) });
    const outcome = await run(target(false));
    expect(outcome).toMatchObject({ status: 'walkthrough', attempts: 2 });
    expect(bin.prints()[1].stdin.split('\n')).toContain('- no JSON object was found in the answer');
  });

  it("bad twice with no existing file writes a kind: 'summary', with no third call", async () => {
    const bin = fake({ calls: answers(bad, bad, good) });
    const out = target(false);
    const outcome = await run(out);

    expect(outcome).toEqual({ status: 'summary', path: out, attempts: 2, reasons: [BAD_REASON] });
    expect(bin.prints()).toHaveLength(2);
    const summary = written(out);
    expect(summary.kind).toBe('summary');
    // The model's own title and summary parsed, so they are used.
    expect(summary.title).toBe('Retry failed jobs');
    expect(summary.summary).toBe('The queue retries a failing job up to three times.');
    expect(summary.nodes).toEqual([]);
    expect(summary.edges).toEqual([]);
    expect(summary.steps).toEqual([]);
    expect(summary.meta).toMatchObject({ cli: 'claude', model: 'claude-fake-1', attempts: 2, base: repo.base, head: repo.head, fallbackReasons: [BAD_REASON] });
  });

  it('bad twice with nothing usable in the answers falls back to the change itself', async () => {
    fake({ calls: answers('no json here', '{"steps": []}') });
    const out = target(false);
    const outcome = await run(out);
    expect(outcome.status).toBe('summary');
    const summary = written(out);
    expect(summary.title).toBe(repo.change.title);
    expect(summary.summary).toContain('Jobs that fail are now retried before the queue gives up.');
    expect(summary.summary).toContain('- Retry failed jobs');
    expect(summary.summary).toContain('- added src/retry.ts (+11 -0)');
    expect(summary.meta).toMatchObject({ cli: 'none', model: null, attempts: 2 });
  });

  it('bad twice with an existing file keeps it byte-identical, even with force: kept-existing', async () => {
    const bin = fake({ calls: answers(bad, bad) });
    const out = target(true);
    const outcome = await run(out, { force: true });
    expect(outcome).toEqual({ status: 'kept-existing', path: out, attempts: 2, reasons: [BAD_REASON] });
    expect(bin.prints()).toHaveLength(2);
    expectUntouched(out);
  });

  it('bad twice: a file that appeared during the run is kept too, the summary is not written over it', async () => {
    fake({ calls: answers(bad, bad) });
    const out = target(false);
    const outcome = await run(out, {
      onProgress: (progress) => {
        if (progress.phase !== 'validate' || progress.attempt !== 2) return;
        mkdirSync(dirname(out), { recursive: true });
        writeFileSync(out, EXISTING);
      },
    });
    expect(outcome.status).toBe('kept-existing');
    expectUntouched(out);
  });

  it('a change with no hunk to quote gets one call and then the summary', async () => {
    const bin = fake({ calls: answers('{"title":"Nothing to walk through","summary":"No lines to show.","nodes":[],"edges":[],"steps":[]}') });
    const out = target(false);
    const outcome = await run(out, { change: { ...repo.change, base: repo.head } });
    expect(outcome).toMatchObject({ status: 'summary', attempts: 1 });
    expect(bin.prints()).toHaveLength(1);
    expect(bin.prints()[0].stdin).toContain('leave "nodes", "edges" and "steps" as empty lists');
    expect(written(out)).toMatchObject({ kind: 'summary', title: 'Nothing to walk through', summary: 'No lines to show.' });
  });
});

describe('generate: an existing walkthrough', () => {
  it('without force it throws before anything is spawned', async () => {
    const bin = fake({ calls: answers(good) });
    const out = target(true);
    const error = await failure(run(out));
    expect(error).toBeInstanceOf(ExistingWalkthroughError);
    expect(error).toMatchObject({ path: out });
    expect(bin.records()).toEqual([]);
    expectUntouched(out);
  });

  it('with force a checked walkthrough replaces it', async () => {
    fake({ calls: answers(good) });
    const out = target(true);
    const outcome = await run(out, { force: true });
    expect(outcome.status).toBe('walkthrough');
    expect(written(out).title).toBe('Retry failed jobs');
    expect(readdirSync(dirname(out))).toEqual(['walkthrough.json']);
  });

  it('a file that appears while the model runs is not replaced without force', async () => {
    fake({ calls: answers(good) });
    const out = target(false);
    const error = await failure(run(out, {
      onProgress: (progress) => {
        if (progress.phase !== 'validate') return;
        mkdirSync(dirname(out), { recursive: true });
        writeFileSync(out, EXISTING);
      },
    }));
    expect(error).toBeInstanceOf(ExistingWalkthroughError);
    expectUntouched(out);
  });
});

describe('generate: model CLI failures write nothing', () => {
  const failures: [string, Call, ModelCliError['reason']][] = [
    ['a non-zero exit', { mode: 'exit', code: 1, stderr: 'boom\n' }, 'exit'],
    ['an error envelope', { mode: 'error-envelope', message: 'Credit balance is too low' }, 'envelope'],
    ['empty output', { mode: 'empty' }, 'empty'],
    ['output that is not the envelope', { mode: 'raw', stdout: 'not json\n' }, 'envelope'],
    ['a timeout', { mode: 'hang' }, 'timeout'],
  ];

  it.each(failures)('%s on the first call, with force: the existing file is byte-identical', async (_name, call, reason) => {
    const bin = fake({ calls: [call] });
    const out = target(true);
    const error = await failure(run(out, { force: true, timeoutMs: call.mode === 'hang' ? 1_500 : 20_000 }));
    expect(error).toBeInstanceOf(ModelCliError);
    expect(error).toMatchObject({ reason });
    expect(bin.prints()).toHaveLength(1);
    expectUntouched(out);
  });

  it.each(failures)('%s on the retry: no fallback summary, nothing written', async (_name, call, reason) => {
    const bin = fake({ calls: [{ mode: 'answer', text: bad }, call] });
    const out = target(false);
    const error = await failure(run(out, { timeoutMs: call.mode === 'hang' ? 1_500 : 20_000 }));
    expect(error).toMatchObject({ name: 'ModelCliError', reason });
    expect(bin.prints()).toHaveLength(2);
    expect(existsSync(out)).toBe(false);
    expect(existsSync(dirname(out))).toBe(false);
  });

  it('exit 0 with a good answer after the timeout fired is still a failure', async () => {
    const bin = fake({ calls: [{ mode: 'hang', onSigterm: { stdout: envelopeOf(good) } }] });
    const out = target(true);
    expect(await failure(run(out, { force: true, timeoutMs: 1_500 }))).toMatchObject({ reason: 'timeout' });
    expect(bin.records().map((entry) => entry.kind)).toEqual(['help', 'auth', 'print', 'sigterm']);
    expectUntouched(out);
  });

  it('a CLI that cannot be started is a spawn failure', async () => {
    const bin = makeBin(root, { claude: 'broken' });
    vi.stubEnv('PATH', bin.dir);
    const out = target(true);
    expect(await failure(run(out, { force: true }))).toMatchObject({ name: 'ModelCliError', reason: 'spawn' });
    expectUntouched(out);
  });

  it('no CLI on PATH is not-found and leaves the existing walkthrough intact', async () => {
    const bin = makeBin(root, { claude: 'none' });
    vi.stubEnv('PATH', bin.dir);
    expect(readdirSync(bin.dir).sort()).toEqual(['git', 'node', 'scenario.json']);
    const out = target(true);
    expect(await failure(run(out, { force: true }))).toMatchObject({ name: 'ModelCliError', reason: 'not-found' });
    expectUntouched(out);
    const fresh = target(false);
    expect(await failure(run(fresh))).toMatchObject({ reason: 'not-found' });
    expect(existsSync(fresh)).toBe(false);
  });

  it('a CLI without --tools or without a subscription login never gets a prompt', async () => {
    const noTools = fake({ help: 'without-tools', calls: answers(good) });
    const out = target(true);
    expect(await failure(run(out, { force: true }))).toMatchObject({ reason: 'no-tools-flag' });
    expect(noTools.prints()).toEqual([]);
    expectUntouched(out);

    const apiKey = fake({ auth: 'api-key', calls: answers(good) });
    expect(await failure(run(out, { force: true }))).toMatchObject({ reason: 'not-subscription' });
    expect(apiKey.prints()).toEqual([]);
    expectUntouched(out);
  });

  it('a cancel during the call kills the grandchild, throws cancelled and writes nothing', async () => {
    const pidFile = join(root, 'cancel-grandchild.pid');
    fake({ calls: [{ mode: 'hang', grandchild: { pidFile } }] });
    const out = target(true);
    const controller = new AbortController();
    const outcome = failure(run(out, { force: true, timeoutMs: 60_000, signal: controller.signal }));
    expect(await waitFor(() => existsSync(pidFile), 20_000)).toBe(true);
    const pid = Number(readFileSync(pidFile, 'utf8'));
    controller.abort();
    expect(await outcome).toMatchObject({ name: 'ModelCliError', reason: 'cancelled' });
    expect(await waitFor(() => !isAlive(pid), 3_000)).toBe(true);
    expectUntouched(out);
  });
});
