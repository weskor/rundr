import { rmSync } from 'node:fs';
import { join } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { GitError } from '../../../src/core/git';
import { grep, listFiles, readFileAt } from '../../../src/core/search';
import { cleanup, commitAll, lines, makeRepo, write } from './helpers';

let repo: string;
let base: string;
let head: string;

beforeAll(() => {
  repo = makeRepo();
  write(repo, 'src/a.ts', 'const Alpha = 1;\nalpha beta\ncall(x.y)\n');
  write(repo, 'dir/we:ird.txt', 'needle here\n');
  write(repo, 'removed.txt', 'only at base\n');
  write(repo, 'bin.dat', Buffer.from([1, 2, 0, 3, 0, 110, 101, 101, 100, 108, 101]));
  write(repo, 'many.txt', lines('zqx', 50));
  write(repo, 'big.txt', `${'0123456789abcde\n'.repeat(160_000)}`);
  base = commitAll(repo, 'base');
  rmSync(join(repo, 'removed.txt'));
  write(repo, 'src/b.ts', 'export const b = 2;\n');
  head = commitAll(repo, 'head');
  // In the working tree only: nothing below may ever find it.
  write(repo, 'untracked.txt', 'needle in the working tree\n');
});
afterAll(cleanup);

describe('listFiles', () => {
  it('lists every file at the commit, changed or not', async () => {
    expect([...(await listFiles(repo, head))].sort()).toEqual(['big.txt', 'bin.dat', 'dir/we:ird.txt', 'many.txt', 'src/a.ts', 'src/b.ts']);
    expect(await listFiles(repo, base)).toContain('removed.txt');
    expect(await listFiles(repo, head)).not.toContain('untracked.txt');
  });

  it('caches per repository and commit', async () => {
    const first = await listFiles(repo, head);
    expect(await listFiles(repo, head)).toBe(first);
    expect(await listFiles(repo, base)).not.toBe(first);
  });

  it('takes a full commit id only', async () => {
    await expect(listFiles(repo, 'HEAD')).rejects.toThrow();
    await expect(listFiles(repo, '--name-status')).rejects.toThrow();
  });
});

describe('readFileAt', () => {
  it('reads a file at head', async () => {
    expect(await readFileAt(repo, head, 'src/b.ts')).toEqual({ text: 'export const b = 2;\n', binary: false, truncated: false });
  });

  it('reads a file with a colon in its path', async () => {
    expect((await readFileAt(repo, head, 'dir/we:ird.txt')).text).toBe('needle here\n');
  });

  it('reads a deleted file at base and refuses it at head', async () => {
    expect((await readFileAt(repo, base, 'removed.txt')).text).toBe('only at base\n');
    await expect(readFileAt(repo, head, 'removed.txt')).rejects.toThrow(/not a file/);
  });

  it.each([['../outside.txt'], ['src/../src/a.ts'], ['/etc/passwd'], ['untracked.txt'], ['src'], ['']])('refuses the path %j', async (path) => {
    await expect(readFileAt(repo, head, path)).rejects.toThrow();
  });

  it('refuses a revision that is not a full commit id', async () => {
    await expect(readFileAt(repo, 'HEAD', 'src/a.ts')).rejects.toThrow();
  });

  it('reports a binary file without its bytes', async () => {
    expect(await readFileAt(repo, head, 'bin.dat')).toEqual({ text: '', binary: true, truncated: false });
  });

  it('cuts a large file at 2 MB and says so', async () => {
    const big = await readFileAt(repo, head, 'big.txt');
    expect(big.truncated).toBe(true);
    expect(big.binary).toBe(false);
    expect(big.text.length).toBe(2 * 1024 * 1024);
  });
});

describe('grep', () => {
  it('finds a fixed string, with line and column, in a path that contains a colon', async () => {
    const result = await grep(repo, head, 'needle', { regex: false, ignoreCase: false });
    expect(result).toEqual({ matches: [{ path: 'dir/we:ird.txt', line: 1, col: 1, text: 'needle here' }], truncated: false });
  });

  it('takes a fixed string literally', async () => {
    const fixed = await grep(repo, head, 'call(x.y', { regex: false, ignoreCase: false });
    expect(fixed.matches).toEqual([{ path: 'src/a.ts', line: 3, col: 1, text: 'call(x.y)' }]);
    expect((await grep(repo, head, 'x.y', { regex: false, ignoreCase: false })).matches).toHaveLength(1);
    expect((await grep(repo, head, 'x?y', { regex: false, ignoreCase: false })).matches).toEqual([]);
  });

  it('matches an extended regular expression', async () => {
    const result = await grep(repo, head, 'Al+pha|b = [0-9]+;$', { regex: true, ignoreCase: false });
    expect(result.matches.map((m) => [m.path, m.line, m.col])).toEqual([['src/a.ts', 1, 7], ['src/b.ts', 1, 14]]);
  });

  it('rejects with git\'s message for a pattern that is not a regular expression', async () => {
    await expect(grep(repo, head, '(', { regex: true, ignoreCase: false })).rejects.toBeInstanceOf(GitError);
  });

  it('is case sensitive unless told otherwise', async () => {
    const exact = await grep(repo, head, 'alpha', { regex: false, ignoreCase: false });
    expect(exact.matches.map((m) => [m.line, m.col])).toEqual([[2, 1]]);
    const loose = await grep(repo, head, 'ALPHA', { regex: false, ignoreCase: true });
    expect(loose.matches.map((m) => [m.line, m.col])).toEqual([[1, 7], [2, 1]]);
  });

  it('stops at the cap and flags the result as truncated', async () => {
    const capped = await grep(repo, head, 'zqx', { regex: false, ignoreCase: false, max: 10 });
    expect(capped.truncated).toBe(true);
    expect(capped.matches).toHaveLength(10);
    expect(capped.matches[9]).toEqual({ path: 'many.txt', line: 10, col: 1, text: 'zqx 10' });
  });

  it('is not truncated when the matches fit exactly', async () => {
    const all = await grep(repo, head, 'zqx', { regex: false, ignoreCase: false, max: 50 });
    expect(all.truncated).toBe(false);
    expect(all.matches).toHaveLength(50);
    const one = await grep(repo, head, 'zqx', { regex: false, ignoreCase: false, max: 49 });
    expect(one.truncated).toBe(true);
    expect(one.matches).toHaveLength(49);
  });

  it('returns nothing for no match, an empty query, and never reads the working tree or binary files', async () => {
    expect(await grep(repo, head, 'no-such-text-anywhere', { regex: false, ignoreCase: false })).toEqual({ matches: [], truncated: false });
    expect(await grep(repo, head, '', { regex: false, ignoreCase: false })).toEqual({ matches: [], truncated: false });
    const needle = await grep(repo, head, 'needle', { regex: false, ignoreCase: false });
    expect(needle.matches.map((m) => m.path)).toEqual(['dir/we:ird.txt']);
  });

  it('takes a query that starts with "-" as text, not as an option', async () => {
    expect(await grep(repo, head, '--untracked', { regex: false, ignoreCase: false })).toEqual({ matches: [], truncated: false });
  });
});
