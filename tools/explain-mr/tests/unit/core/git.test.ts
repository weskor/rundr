import { afterAll, describe, expect, it } from 'vitest';
import { cleanEnv, GitError, runGit, runTool } from '../../../src/core/git';
import { cleanup, tempDir } from './helpers';

const cwd = tempDir();
afterAll(cleanup);

async function failure(run: Promise<unknown>): Promise<GitError> {
  const err: unknown = await run.then(() => null, (e: unknown) => e);
  expect(err).toBeInstanceOf(GitError);
  return err as GitError;
}

describe('cleanEnv', () => {
  it('removes the variables that redirect git and sets the no-prompt, no-lock ones', () => {
    const env = cleanEnv({ PATH: '/bin', GIT_DIR: '/x/.git', GIT_WORK_TREE: '/x', GIT_INDEX_FILE: '/x/i', KEEP: '1' });
    expect(env.GIT_DIR).toBeUndefined();
    expect(env.GIT_WORK_TREE).toBeUndefined();
    expect(env.GIT_INDEX_FILE).toBeUndefined();
    expect(env).toMatchObject({
      PATH: '/bin', KEEP: '1', GIT_TERMINAL_PROMPT: '0', GIT_OPTIONAL_LOCKS: '0', GH_PROMPT_DISABLED: '1',
    });
  });

  it('does not change the object it was given', () => {
    const parent = { GIT_DIR: '/x/.git' };
    cleanEnv(parent);
    expect(parent).toEqual({ GIT_DIR: '/x/.git' });
  });
});

describe('runGit and runTool', () => {
  it('resolves with stdout as a buffer', async () => {
    const { stdout, truncated } = await runGit(['--version'], { cwd });
    expect(stdout.toString('utf8')).toMatch(/^git version /);
    expect(truncated).toBe(false);
  });

  it('rejects with the exit code and stderr', async () => {
    const err = await failure(runGit(['rev-parse', '--verify', 'HEAD'], { cwd }));
    expect(typeof err.code).toBe('number');
    expect(err.code).not.toBe(0);
    expect(err.stderr).not.toBe('');
  });

  it('rejects with ENOENT when the binary is missing', async () => {
    const err = await failure(runTool('emr-no-such-tool', ['x'], { cwd }));
    expect(err.code).toBe('ENOENT');
  });

  it('gives the child the cleaned environment', async () => {
    process.env.GIT_DIR = '/nowhere/.git';
    try {
      const script = 'printf "%s|%s|%s|%s" "$GIT_DIR" "$GIT_TERMINAL_PROMPT" "$GIT_OPTIONAL_LOCKS" "$GH_PROMPT_DISABLED"';
      const { stdout } = await runTool('sh', ['-c', script], { cwd });
      expect(stdout.toString('utf8')).toBe('|0|0|1');
    } finally {
      delete process.env.GIT_DIR;
    }
  });

  it('passes arguments as they are, with no shell in between', async () => {
    const { stdout } = await runTool('printf', ['%s\n', '$(id)', '; ls', '`id`'], { cwd });
    expect(stdout.toString('utf8')).toBe('$(id)\n; ls\n`id`\n');
  });

  it('writes input to stdin', async () => {
    const { stdout } = await runTool('cat', [], { cwd, input: 'from stdin' });
    expect(stdout.toString('utf8')).toBe('from stdin');
  });

  it('rejects when stdout passes the cap', async () => {
    const err = await failure(runTool('sh', ['-c', 'head -c 300000 /dev/zero'], { cwd, maxBytes: 1000 }));
    expect(err.code).toBe('EMAXBYTES');
  });

  it('cuts at the cap instead when asked to truncate', async () => {
    const result = await runTool('sh', ['-c', 'head -c 300000 /dev/zero'], { cwd, maxBytes: 1000, overflow: 'truncate' });
    expect(result.truncated).toBe(true);
    expect(result.stdout.length).toBe(1000);
  });

  it('stops when onData says so', async () => {
    const result = await runTool('sh', ['-c', 'echo one; sleep 5; echo two'], { cwd, onData: () => 'stop' });
    expect(result.truncated).toBe(true);
    expect(result.stdout.toString('utf8')).toBe('one\n');
  });

  it('kills the child and rejects on timeout', async () => {
    const started = Date.now();
    const err = await failure(runTool('sleep', ['5'], { cwd, timeoutMs: 100 }));
    expect(err.code).toBe('ETIMEDOUT');
    expect(Date.now() - started).toBeLessThan(4000);
  });
});
