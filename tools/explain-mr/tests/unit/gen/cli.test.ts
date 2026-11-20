import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { runCli, specArgs, USAGE } from '../../../src/cli/run';
import { loadDiff } from '../../../src/core/diff';
import { CLAUDE_PRINT_ARGS, findOnPath } from '../../../src/core/gen/llm';
import type { Walkthrough } from '../../../src/shared/types';
import { envelopeOf, goodAnswer, isAlive, makeBin, makeRepo, removeRoot, tempRoot, waitFor } from './helpers';
import type { Bin, Call, Repo, Scenario } from './helpers';

// The commands run in-process against the fake CLI and a real repository.
vi.setConfig({ testTimeout: 30_000, hookTimeout: 30_000 });

const EXISTING = '{"version":1,"kind":"summary","title":"The walkthrough Wes already has"}\n\n';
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
let repo: Repo;
let good: string;
let bad: string;
let count = 0;

beforeAll(async () => {
  root = tempRoot();
  repo = makeRepo(root);
  const answer = goodAnswer(await loadDiff(repo.root, repo.base, repo.head));
  good = JSON.stringify(answer);
  const steps = answer.steps as Record<string, unknown>[];
  bad = JSON.stringify({ ...answer, steps: [steps[0], { ...steps[1], excerpt: '+this line is in no hunk' }, steps[2]] });
});
afterAll(() => removeRoot(root));
afterEach(() => vi.unstubAllEnvs());

function fake(scenario: Scenario, options: { logGit?: boolean } = {}): Bin {
  const bin = makeBin(root, options);
  bin.setScenario(scenario);
  vi.stubEnv('PATH', bin.dir);
  return bin;
}

function without(claude: 'none' | 'broken'): Bin {
  const bin = makeBin(root, { claude });
  vi.stubEnv('PATH', bin.dir);
  return bin;
}

const answers = (...texts: string[]): Call[] => texts.map((text) => ({ mode: 'answer', text }));

function target(existing: boolean): string {
  count += 1;
  const path = join(root, `cli-out-${count}`, 'walkthrough.json');
  if (existing) {
    mkdirSync(dirname(path));
    writeFileSync(path, EXISTING);
  }
  return path;
}

function expectUntouched(path: string): void {
  expect(readFileSync(path).equals(Buffer.from(EXISTING))).toBe(true);
  expect(readdirSync(dirname(path))).toEqual(['walkthrough.json']);
}

interface Captured {
  code: number;
  stdout: string;
  stderr: string;
  /** Argument lists `open` handed to the launcher. */
  launched: string[][];
}

async function cli(args: string[], signal?: AbortSignal): Promise<Captured> {
  const captured: Captured = { code: -1, stdout: '', stderr: '', launched: [] };
  captured.code = await runCli(args, {
    stdout: (text) => {
      captured.stdout += text;
    },
    stderr: (text) => {
      captured.stderr += text;
    },
    signal,
    launch: async (launchArgs) => {
      captured.launched.push(launchArgs);
    },
  });
  return captured;
}

/** `generate --change=<session.json> --out=<out> --json` plus `extra`, the way the app calls it. */
function generateArgs(out: string, ...extra: string[]): string[] {
  return ['generate', `--change=${repo.changeFile}`, `--out=${out}`, '--json', ...extra];
}

function jsonLines(text: string): Record<string, unknown>[] {
  return text.split('\n').filter((line) => line !== '').map((line) => JSON.parse(line) as Record<string, unknown>);
}

/** The subcommand of a recorded git call: the first argument that is not an option or an option's value. */
function subcommand(args: string[]): string | undefined {
  for (let i = 0; i < args.length; i += 1) {
    if (args[i] === '-c' || args[i] === '-C') i += 1;
    else if (!args[i].startsWith('-')) return args[i];
  }
  return undefined;
}

describe('explain-mr generate: exit 0', () => {
  it('writes the walkthrough, prints one JSON result on stdout and JSON progress lines on stderr', async () => {
    const bin = fake({ calls: answers(good) });
    const out = target(false);
    const { code, stdout, stderr } = await cli(generateArgs(out));

    expect(code).toBe(0);
    expect(stdout.endsWith('\n')).toBe(true);
    expect(jsonLines(stdout)).toEqual([{ status: 'walkthrough', path: out, attempts: 1, reasons: [] }]);
    expect(jsonLines(stderr).map((line) => line.phase)).toEqual(['resolve', 'diff', 'call', 'validate', 'write']);
    expect((JSON.parse(readFileSync(out, 'utf8')) as Walkthrough).kind).toBe('walkthrough');
    expect(bin.prints()).toHaveLength(1);
  });

  it('resolves --repo with --ref as one commit or as a range, through git', async () => {
    const bin = fake({ calls: answers(good) }, { logGit: true });
    const single = target(false);
    const one = await cli(['generate', `--repo=${repo.root}`, `--ref=${repo.head}`, `--out=${single}`, '--json']);
    expect(one.code).toBe(0);
    expect((JSON.parse(readFileSync(single, 'utf8')) as Walkthrough).meta).toMatchObject({ base: repo.base, head: repo.head });

    const ranged = target(false);
    const two = await cli(['generate', `--repo=${repo.root}`, `--ref=${repo.base}..${repo.head}`, `--out=${ranged}`, '--title=A title from the flag', '--json']);
    expect(two.code).toBe(0);
    expect(bin.prints()[1].stdin).toContain('A title from the flag');
    // The git recorder sees every call, so "only rev-parse" in the rule 6 test below means something.
    expect(bin.gitCalls().map(subcommand)).toContain('diff');
  });

  it('bad twice with no existing file: status summary, the reasons, exit 0', async () => {
    fake({ calls: answers(bad, bad) });
    const out = target(false);
    const { code, stdout } = await cli(generateArgs(out));
    expect(code).toBe(0);
    const [result] = jsonLines(stdout);
    expect(result).toMatchObject({ status: 'summary', path: out, attempts: 2 });
    expect(result.reasons).toEqual(['step 2: excerpt is not a run of consecutive lines of H4; copy the lines exactly, in order, with their markers, skipping none']);
    const summary = JSON.parse(readFileSync(out, 'utf8')) as Walkthrough;
    expect(summary).toMatchObject({ kind: 'summary', nodes: [], edges: [], steps: [] });
    expect(summary.meta.fallbackReasons).toEqual(result.reasons);
  });

  it('without --json it prints a sentence and plain errors', async () => {
    fake({ calls: answers(good) });
    const out = target(false);
    const ok = await cli(['generate', `--change=${repo.changeFile}`, `--out=${out}`]);
    expect(ok).toMatchObject({ code: 0, stdout: `Walkthrough written to ${out} (1 model call).\n` });
    const again = await cli(['generate', `--change=${repo.changeFile}`, `--out=${out}`]);
    expect(again.code).toBe(3);
    expect(again.stdout).toBe('');
    expect(again.stderr.split('\n').at(-2)).toBe(`explain-mr: A walkthrough already exists at ${out}. Pass --force to replace it.`);
  });

  it('--help prints the usage', async () => {
    expect(await cli(['--help'])).toMatchObject({ code: 0, stdout: USAGE, stderr: '' });
    expect(await cli(['generate', '--help'])).toMatchObject({ code: 0, stdout: USAGE });
    expect(USAGE).not.toContain('--cli');
  });
});

describe('explain-mr generate: must-pass rules', () => {
  it('must-pass rule 1: without --force an existing walkthrough is exit 3 and the fake CLI records zero invocations', async () => {
    const bin = fake({ calls: answers(good) });
    const out = target(true);
    const { code, stdout, stderr } = await cli(generateArgs(out));

    expect(code).toBe(3);
    expect(stdout).toBe('');
    expect(bin.records()).toEqual([]);
    expectUntouched(out);
    expect(jsonLines(stderr).at(-1)).toEqual({
      phase: 'error', code: 3, reason: 'exists', message: `A walkthrough already exists at ${out}. Pass --force to replace it.`,
    });
  });

  it('must-pass rule 1: only --force replaces it, and then only with a checked walkthrough', async () => {
    fake({ calls: answers(good) });
    const out = target(true);
    const { code, stdout } = await cli(generateArgs(out, '--force'));
    expect(code).toBe(0);
    expect(jsonLines(stdout)[0]).toMatchObject({ status: 'walkthrough' });
    expect((JSON.parse(readFileSync(out, 'utf8')) as Walkthrough).title).toBe('Retry failed jobs');
  });

  const hang: Call = { mode: 'hang' };
  const neverOverwrites: [string, number, string, () => Bin][] = [
    ['a spawn failure', 2, 'spawn', () => without('broken')],
    ['a timeout', 2, 'timeout', () => fake({ calls: [hang] })],
    ['a non-zero exit', 2, 'exit', () => fake({ calls: [{ mode: 'exit', code: 1, stderr: 'boom\n' }] })],
    ['exit 0 with invalid output', 0, 'kept-existing', () => fake({ calls: answers(bad, bad) })],
    ['an error envelope', 2, 'envelope', () => fake({ calls: [{ mode: 'error-envelope', message: 'Credit balance is too low' }] })],
    ['empty output', 2, 'empty', () => fake({ calls: [{ mode: 'empty' }] })],
    ['exit 0 with a good answer after the timeout', 2, 'timeout', () => fake({ calls: [{ mode: 'hang', onSigterm: { stdout: envelopeOf(good) } }] })],
    ['no CLI on PATH', 2, 'not-found', () => without('none')],
  ];

  it.each(neverOverwrites)('must-pass rule 2: with --force, %s is exit %i and the existing walkthrough is byte-identical', async (name, exitCode, outcome, setup) => {
    setup();
    const out = target(true);
    // Only the hanging fakes need a short per-attempt timeout.
    const timeout = name.includes('timeout') ? '--timeout=1.5' : '--timeout=30';
    const { code, stdout, stderr } = await cli(generateArgs(out, '--force', timeout));

    expect(code).toBe(exitCode);
    expectUntouched(out);
    if (exitCode === 0) {
      expect(jsonLines(stdout)[0]).toMatchObject({ status: outcome, path: out, attempts: 2 });
    } else {
      expect(stdout).toBe('');
      expect(jsonLines(stderr).at(-1)).toMatchObject({ phase: 'error', code: 2, reason: outcome });
    }
  });

  it('exit 0 after the timeout: the fake really did print a good answer and exit 0', async () => {
    const bin = fake({ calls: [{ mode: 'hang', onSigterm: { stdout: envelopeOf(good) } }] });
    const out = target(true);
    expect((await cli(generateArgs(out, '--force', '--timeout=1.5'))).code).toBe(2);
    expect(bin.records().map((entry) => entry.kind)).toEqual(['help', 'auth', 'print', 'sigterm']);
    expectUntouched(out);
  });

  it('no CLI on PATH: exit 2, the existing walkthrough is intact, and claude resolves nowhere', async () => {
    const bin = without('none');
    expect(process.env.PATH).toBe(bin.dir);
    expect(readdirSync(bin.dir).sort()).toEqual(['git', 'node', 'scenario.json']);
    expect(findOnPath('claude', process.env.PATH)).toBeNull();
    expect(findOnPath('git', process.env.PATH)).toBe(join(bin.dir, 'git'));

    const out = target(true);
    const forced = await cli(generateArgs(out, '--force'));
    expect(forced.code).toBe(2);
    expect(jsonLines(forced.stderr).at(-1)).toMatchObject({ phase: 'error', code: 2, reason: 'not-found' });
    expectUntouched(out);

    const fresh = target(false);
    expect((await cli(generateArgs(fresh))).code).toBe(2);
    expect(existsSync(fresh)).toBe(false);
  });

  it('must-pass rule 3: the fake CLI dumps its env and none of the named API keys arrive', async () => {
    const bin = fake({ calls: answers(good) });
    for (const [name, value] of Object.entries(SECRETS)) vi.stubEnv(name, value);
    expect((await cli(generateArgs(target(false)))).code).toBe(0);

    const records = bin.records();
    expect(records.map((entry) => entry.kind)).toEqual(['help', 'auth', 'print']);
    for (const entry of records) {
      for (const [name, value] of Object.entries(SECRETS)) {
        expect(entry.env).not.toHaveProperty(name);
        expect(Object.values(entry.env)).not.toContain(value);
      }
    }
    // The parent still has them: they were stripped for the child, not unset.
    expect(process.env.ANTHROPIC_API_KEY).toBe(SECRETS.ANTHROPIC_API_KEY);
  });

  it('must-pass rule 5: claude -p runs with --tools followed by an empty argument, and the prompt only on stdin', async () => {
    const bin = fake({ calls: answers(good) });
    expect((await cli(generateArgs(target(false)))).code).toBe(0);
    const [call] = bin.prints();
    expect(call.argv[0]).toBe('-p');
    expect(call.argv.indexOf('--tools')).toBeGreaterThan(-1);
    expect(call.argv[call.argv.indexOf('--tools') + 1]).toBe('');
    expect(call.argv).toEqual([...CLAUDE_PRINT_ARGS]);
    expect(call.stdin).toContain('<<DATA-');
    expect(call.argv.join('\n')).not.toContain('DATA');
    expect(call.cwd.startsWith(repo.root)).toBe(false);
    expect(call.cwdEntries).toEqual([]);
  });

  it('must-pass rule 5: a claude whose --help lacks --tools aborts with exit 2 before any prompt', async () => {
    const bin = fake({ help: 'without-tools', calls: answers(good) });
    const out = target(false);
    const { code, stderr } = await cli(generateArgs(out));
    expect(code).toBe(2);
    expect(jsonLines(stderr).at(-1)).toMatchObject({ phase: 'error', code: 2, reason: 'no-tools-flag' });
    expect(bin.prints()).toEqual([]);
    expect(existsSync(out)).toBe(false);
  });

  it('an API-key login is exit 2 with a message naming claude login', async () => {
    const bin = fake({ auth: 'api-key', calls: answers(good) });
    const { code, stderr } = await cli(generateArgs(target(false)));
    expect(code).toBe(2);
    const error = jsonLines(stderr).at(-1);
    expect(error).toMatchObject({ phase: 'error', code: 2, reason: 'not-subscription' });
    expect(String(error?.message)).toContain('claude login');
    expect(bin.prints()).toEqual([]);
  });

  describe('--ref is validated', () => {
    const marker = (name: string): string => join(root, `pwned-${name}`);
    const refs: [string, (r: Repo) => string][] = [
      ['-x', () => '-x'],
      ['--upload-pack=…', () => `--upload-pack=touch ${marker('upload-pack')}`],
      ['a..b..c', (r) => `${r.base}..${r.head}..${r.base}`],
      ['$(id)', () => '$(id)'],
      ['$(touch …)', () => `$(touch ${marker('subshell')})`],
      ['; rm', () => `; rm -rf ${marker('rm')}`],
      [';touch', () => `HEAD;touch\${IFS}${marker('semicolon')}`],
      ['a blob SHA', (r) => r.blob],
      ['a blob SHA as a range end', (r) => `${r.base}..${r.blob}`],
      ['an unknown ref', () => 'no-such-branch'],
      ['a range ending in an option', (r) => `${r.base}..--output=${marker('range')}`],
    ];

    it.each(refs)('must-pass rule 6: --ref=%s is exit 1 with no spawn other than git rev-parse', async (_name, ref) => {
      const bin = fake({ calls: answers(good) }, { logGit: true });
      const out = target(false);
      const { code, stdout, stderr } = await cli(['generate', `--repo=${repo.root}`, `--ref=${ref(repo)}`, `--out=${out}`, '--json']);

      expect(code).toBe(1);
      expect(stdout).toBe('');
      expect(jsonLines(stderr).at(-1)).toMatchObject({ phase: 'error', code: 1 });
      expect(bin.records()).toEqual([]);
      for (const call of bin.gitCalls()) expect(subcommand(call)).toBe('rev-parse');
      expect(existsSync(out)).toBe(false);
      expect(readdirSync(root).filter((name) => name.startsWith('pwned-'))).toEqual([]);
    });

    it('must-pass rule 6: a revision that has to be asked about reaches git only as a rev-parse operand', async () => {
      const bin = fake({ calls: answers(good) }, { logGit: true });
      expect((await cli(['generate', `--repo=${repo.root}`, '--ref=$(id)', '--json'])).code).toBe(1);
      const calls = bin.gitCalls();
      expect(calls.length).toBeGreaterThan(0);
      const asked = calls.filter((call) => call.includes('$(id)^{commit}'));
      expect(asked).toHaveLength(1);
      expect(asked[0].slice(asked[0].indexOf('rev-parse'))).toEqual(['rev-parse', '--verify', '--end-of-options', '$(id)^{commit}']);
    });
  });
});

describe('explain-mr generate: usage errors are exit 1 and start nothing', () => {
  const usage: [string, (out: string) => string[]][] = [
    ['an unknown command', () => ['explain']],
    ['an unknown flag', (out) => generateArgs(out, '--cli=omp')],
    ['a timeout that is not a number', (out) => generateArgs(out, '--timeout=soon')],
    ['a timeout of zero', (out) => generateArgs(out, '--timeout=0')],
    ['a timeout without a value', (out) => generateArgs(out, '--timeout')],
    ['a model name that is an option', (out) => generateArgs(out, '--model=--dangerously-skip-permissions')],
    ['an empty --out', () => ['generate', `--change=${repo.changeFile}`, '--out=', '--json']],
    ['a bare --', (out) => generateArgs(out, '--', '--force')],
    ['--change together with --ref', (out) => generateArgs(out, `--ref=${repo.head}`)],
    ['a change file that does not exist', (out) => ['generate', `--change=${join(root, 'missing.json')}`, `--out=${out}`, '--json']],
    ['a change file that is not a change', (out) => ['generate', `--change=${join(repo.root, 'package-lock.json')}`, `--out=${out}`, '--json']],
    ['a PR number that is not digits', (out) => ['generate', `--repo=${repo.root}`, '--pr=12;id', `--out=${out}`, '--json']],
    ['no change at all', (out) => ['generate', `--out=${out}`, '--json']],
    ['a repository that is not one', (out) => ['generate', `--repo=${root}`, `--ref=${repo.head}`, `--out=${out}`, '--json']],
  ];

  it.each(usage)('%s', async (_name, args) => {
    const bin = fake({ calls: answers(good) });
    const out = target(true);
    const { code, stdout } = await cli(args(out));
    expect(code).toBe(1);
    expect(stdout).toBe('');
    expect(bin.records()).toEqual([]);
    expectUntouched(out);
  });
});

describe('explain-mr generate: cancel', () => {
  it('an aborted signal kills the model, exits 2 and leaves the existing walkthrough', async () => {
    const pidFile = join(root, 'cli-cancel.pid');
    const bin = fake({ calls: [{ mode: 'hang', grandchild: { pidFile } }] });
    const out = target(true);
    const controller = new AbortController();
    const running = cli(generateArgs(out, '--force'), controller.signal);
    expect(await waitFor(() => existsSync(pidFile), 20_000)).toBe(true);
    controller.abort();

    const { code, stderr } = await running;
    expect(code).toBe(2);
    expect(jsonLines(stderr).at(-1)).toMatchObject({ phase: 'error', code: 2, reason: 'cancelled' });
    expect(await waitFor(() => !isAlive(Number(readFileSync(pidFile, 'utf8'))), 3_000)).toBe(true);
    expect(existsSync(bin.prints()[0].cwd)).toBe(false);
    expectUntouched(out);
  });
});

describe('explain-mr open', () => {
  it('launches the app with the change as --flag=value arguments and exits 0', async () => {
    const commit = await cli(['open', `--repo=${repo.root}`, `--ref=${repo.head}`]);
    expect(commit).toMatchObject({ code: 0, launched: [[`--repo=${repo.root}`, `--ref=${repo.head}`]] });
    const range = await cli(['open', `--repo=${repo.root}`, `--ref=${repo.base}...${repo.head}`, '--title=Retry failed jobs']);
    expect(range.launched).toEqual([[`--repo=${repo.root}`, `--ref=${repo.base}...${repo.head}`, '--title=Retry failed jobs']]);
    const pr = await cli(['open', `--repo=${repo.root}`, '--pr=12']);
    expect(pr).toMatchObject({ code: 0, launched: [[`--repo=${repo.root}`, '--pr=12']] });
  });

  it('builds the arguments from the parsed change, never from raw text', () => {
    expect(specArgs({ repo: '/r', commit: 'abc' })).toEqual(['--repo=/r', '--ref=abc']);
    expect(specArgs({ repo: '/r', range: 'a..b', description: 'Why' })).toEqual(['--repo=/r', '--ref=a..b', '--description=Why']);
    expect(specArgs({ repo: '/r', pr: '7' })).toEqual(['--repo=/r', '--pr=7']);
  });

  it('refuses a bad change with exit 1 and launches nothing', async () => {
    for (const args of [
      ['open', `--repo=${repo.root}`, '--ref=-x'],
      ['open', `--repo=${repo.root}`, '--pr=12a'],
      ['open', `--repo=${repo.root}`],
      ['open', `--change=${repo.changeFile}`],
      ['open', `--repo=${repo.root}`, `--ref=${repo.head}`, '--force'],
      ['open', '--', `--repo=${repo.root}`, `--ref=${repo.head}`],
    ]) {
      const result = await cli(args);
      expect(result.code).toBe(1);
      expect(result.launched).toEqual([]);
      expect(result.stderr.startsWith('explain-mr: ')).toBe(true);
    }
  });

  it('reports a launcher that fails as exit 1', async () => {
    let stderr = '';
    const code = await runCli(['open', `--repo=${repo.root}`, `--ref=${repo.head}`], {
      stdout: () => undefined,
      stderr: (text) => {
        stderr += text;
      },
      launch: () => Promise.reject(new Error('The Electron binary was not found.')),
    });
    expect(code).toBe(1);
    expect(stderr).toBe('explain-mr: The Electron binary was not found.\n');
  });
});
