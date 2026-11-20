import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { delimiter, join } from 'node:path';
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { ChangeError, EMPTY_TREE, parseOrigin, resolveChange, validatePr, validateRev } from '../../../src/core/change';
import { cleanup, commitAll, git, makeRepo, tempDir, write } from './helpers';

// Every process the code under test starts is found through PATH. A shim directory at the
// front of it holds `git` (logs its arguments, then runs the real git), `gh` and `glab`
// (log, then print the JSON file named by EMR_FORGE_JSON, or fail). The log is the proof of
// what was spawned.
const savedPath = process.env.PATH ?? '';
let shimDir: string;
let log: string;
let repo: string;
let c1: string;
let c2: string;
let c3: string;
let blob: string;
let pwned: string;

function realGit(): string {
  for (const dir of savedPath.split(delimiter)) {
    if (dir !== '' && existsSync(join(dir, 'git'))) return join(dir, 'git');
  }
  throw new Error('git is not on PATH');
}

/** One entry per spawned process: the command and its first non-option argument, e.g. "git rev-parse". */
function spawned(): string[] {
  if (!existsSync(log)) return [];
  return readFileSync(log, 'utf8').split('\n').filter((line) => line !== '').map((line) => {
    const tokens = line.split(' ');
    let i = 1;
    while (i < tokens.length && tokens[i].startsWith('-')) i += tokens[i] === '-c' ? 2 : 1;
    return `${tokens[0]} ${tokens[i] ?? ''}`;
  });
}

function logLines(): string[] {
  return existsSync(log) ? readFileSync(log, 'utf8').split('\n').filter((line) => line !== '') : [];
}

async function rejection(spec: Parameters<typeof resolveChange>[0]): Promise<unknown> {
  return resolveChange(spec).then(() => null, (err: unknown) => err);
}

beforeAll(() => {
  repo = makeRepo();
  write(repo, 'a.txt', 'one\n');
  c1 = commitAll(repo, 'first');
  write(repo, 'a.txt', 'one\ntwo\n');
  c2 = commitAll(repo, 'second\n\nBody text.');
  git(repo, 'checkout', '-q', '-b', 'side', c1);
  write(repo, 'b.txt', 'side\n');
  c3 = commitAll(repo, 'side work');
  git(repo, 'checkout', '-q', 'main');
  blob = git(repo, 'rev-parse', `${c2}:a.txt`);
  // Untracked, so it does not move HEAD: the "; rm -rf x" payload must leave it alone.
  writeFileSync(join(repo, 'x'), 'still here\n');

  shimDir = tempDir();
  log = join(shimDir, 'spawn.log');
  pwned = join(shimDir, 'pwned');
  const record = (name: string): string => `#!/bin/sh\nprintf '%s\\n' "${name} $*" >> "$EMR_SPAWN_LOG"\n`;
  const forge = 'if [ -n "$EMR_FORGE_JSON" ]; then cat "$EMR_FORGE_JSON"; else echo "no forge in tests" >&2; exit 1; fi\n';
  writeFileSync(join(shimDir, 'git'), `${record('git')}exec '${realGit()}' "$@"\n`, { mode: 0o755 });
  writeFileSync(join(shimDir, 'gh'), record('gh') + forge, { mode: 0o755 });
  writeFileSync(join(shimDir, 'glab'), record('glab') + forge, { mode: 0o755 });
  process.env.PATH = `${shimDir}${delimiter}${savedPath}`;
  process.env.EMR_SPAWN_LOG = log;
});

beforeEach(() => {
  rmSync(log, { force: true });
  delete process.env.EMR_FORGE_JSON;
});

afterAll(() => {
  process.env.PATH = savedPath;
  delete process.env.EMR_SPAWN_LOG;
  delete process.env.EMR_FORGE_JSON;
  cleanup();
});

describe('validateRev', () => {
  it.each([
    ['-x'],
    ['--upload-pack=touch /tmp/pwned'],
    ['a..b..c'],
    ['a...b..c'],
    ['a....b'],
    ['; rm -rf x'],
    ['a b'],
    ['a\tb'],
    ['a\u0001b'],
    ['a\u007fb'],
    ['..b'],
    ['a..'],
    ['a...'],
    ['a..-b'],
    [''],
  ])('refuses %j', (rev) => {
    expect(typeof validateRev(rev)).toBe('string');
  });

  it.each([['HEAD'], ['main'], ['479b583'], ['a..b'], ['a...b'], ['HEAD~2'], ['v1.2.3'], ['feature/x..main'], ['$(id)']])(
    'has no complaint about the text of %j',
    (rev) => {
      expect(validateRev(rev)).toBeNull();
    },
  );
});

describe('resolveChange: --ref is validated (must-pass rule 6)', () => {
  // Refused on their text alone: nothing may be spawned at all.
  const byText: [string, () => string][] = [
    ['-x', () => '-x'],
    ['--upload-pack=touch <file>', () => `--upload-pack=touch ${pwned}`],
    ['a..b..c', () => 'a..b..c'],
    ['; rm -rf x', () => '; rm -rf x'],
  ];
  // Fine as text, refused because they do not name a commit: only `git rev-parse` may run.
  const byLookup: [string, () => string][] = [
    ['$(id)', () => '$(id)'],
    ['a blob SHA', () => blob],
    ['an unknown ref', () => 'no-such-ref'],
  ];

  it.each(byText)('rejects %s before any spawn', async (_name, payload) => {
    const rev = payload();
    const err = await rejection(rev.includes('..') ? { repo, range: rev } : { repo, commit: rev });
    expect(err).toBeInstanceOf(ChangeError);
    expect(spawned()).toEqual([]);
    expect(existsSync(pwned)).toBe(false);
    expect(readFileSync(join(repo, 'x'), 'utf8')).toBe('still here\n');
  });

  it.each(byLookup)('rejects %s having spawned nothing but git rev-parse', async (_name, payload) => {
    const err = await rejection({ repo, commit: payload() });
    expect(err).toBeInstanceOf(ChangeError);
    const calls = spawned();
    expect(calls.length).toBeGreaterThan(0);
    expect(calls.every((c) => c === 'git rev-parse')).toBe(true);
    expect(existsSync(pwned)).toBe(false);
    expect(readFileSync(join(repo, 'x'), 'utf8')).toBe('still here\n');
  });

  it.each([...byText, ...byLookup])('rejects %s as either side of a range, with nothing but git rev-parse', async (_name, payload) => {
    for (const range of [`${c1}..${payload()}`, `${payload()}...${c2}`]) {
      const err = await rejection({ repo, range });
      expect(err).toBeInstanceOf(ChangeError);
    }
    expect(spawned().every((c) => c === 'git rev-parse')).toBe(true);
    expect(existsSync(pwned)).toBe(false);
    expect(readFileSync(join(repo, 'x'), 'utf8')).toBe('still here\n');
  });

  it('rejects a range given as a commit and a commit given as a range', async () => {
    expect(await rejection({ repo, commit: `${c1}..${c2}` })).toBeInstanceOf(ChangeError);
    expect(await rejection({ repo, range: c2 })).toBeInstanceOf(ChangeError);
    expect(spawned()).toEqual([]);
  });

  it('rejects a directory that is not a repository', async () => {
    expect(await rejection({ repo: tempDir(), commit: 'HEAD' })).toBeInstanceOf(ChangeError);
    expect(await rejection({ repo: join(shimDir, 'missing'), commit: 'HEAD' })).toBeInstanceOf(ChangeError);
  });
});

describe('resolveChange: accepted revisions', () => {
  it('resolves one commit against its parent', async () => {
    const change = await resolveChange({ repo, commit: c2 });
    expect(change).toMatchObject({
      repoRoot: repo, base: c1, head: c2, title: 'second', description: 'Body text.', pr: null, forge: null,
    });
    expect(change.commits).toEqual([{ sha: c2, subject: 'second', body: 'Body text.' }]);
    expect(change.repoKey).toMatch(/^[\w.-]+-[0-9a-f]{8}$/);
    expect(change.label.endsWith(` ${c2.slice(0, 7)}`)).toBe(true);
    expect(spawned()).toContain('git rev-parse');
  });

  it('accepts a short id and a relative name, and returns full ids', async () => {
    expect((await resolveChange({ repo, commit: c2.slice(0, 8) })).head).toBe(c2);
    const change = await resolveChange({ repo, commit: 'main~1' });
    expect(change.head).toBe(c1);
    expect(change.base).toBe(EMPTY_TREE);
    expect(change.commits.map((c) => c.sha)).toEqual([c1]);
  });

  it('a..b diffs a to b', async () => {
    const change = await resolveChange({ repo, range: `${c1}..${c2}` });
    expect(change).toMatchObject({ base: c1, head: c2 });
    expect(change.commits.map((c) => c.subject)).toEqual(['second']);
    expect(change.label.endsWith(` ${c1.slice(0, 7)}..${c2.slice(0, 7)}`)).toBe(true);
  });

  it('a..b with names keeps the left side as the base', async () => {
    expect(await resolveChange({ repo, range: 'main..side' })).toMatchObject({ base: c2, head: c3 });
  });

  it('a...b diffs the merge base to b', async () => {
    const change = await resolveChange({ repo, range: 'main...side' });
    expect(change).toMatchObject({ base: c1, head: c3, title: 'side work' });
    expect(change.commits.map((c) => c.sha)).toEqual([c3]);
  });

  it('lets the given title and description win', async () => {
    const change = await resolveChange({ repo, commit: c2, title: 'My title', description: 'My words' });
    expect(change).toMatchObject({ title: 'My title', description: 'My words' });
  });

  it('gives the same repository key from a subdirectory', async () => {
    write(repo, 'sub/dir/keep.txt', 'untracked\n');
    const fromSub = await resolveChange({ repo: join(repo, 'sub', 'dir'), commit: c2 });
    const fromRoot = await resolveChange({ repo, commit: c2 });
    expect(fromSub.repoRoot).toBe(repo);
    expect(fromSub.repoKey).toBe(fromRoot.repoKey);
  });
});

describe('PR numbers', () => {
  it.each([['12a'], ['-1'], ['12;id'], [''], ['1 2'], ['1234567890'], ['$(id)']])('refuses %j before any spawn', async (pr) => {
    expect(typeof validatePr(pr)).toBe('string');
    expect(await rejection({ repo, pr })).toBeInstanceOf(ChangeError);
    expect(spawned()).toEqual([]);
  });

  it('accepts digits', () => {
    expect(validatePr('12')).toBeNull();
    expect(validatePr('123456789')).toBeNull();
  });

  it('needs an origin remote on a known forge', async () => {
    const bare = makeRepo();
    write(bare, 'f.txt', 'f\n');
    commitAll(bare, 'only');
    expect(await rejection({ repo: bare, pr: '3' })).toBeInstanceOf(ChangeError);
    git(bare, 'remote', 'add', 'origin', 'https://example.invalid/acme/widget.git');
    expect(await rejection({ repo: bare, pr: '3' })).toBeInstanceOf(ChangeError);
    expect(spawned().some((c) => c.startsWith('gh') || c.startsWith('glab') || c === 'git fetch')).toBe(false);
  });

  it('reads a GitHub PR through gh -R owner/name and uses the merge base, with no fetch when the commits are here', async () => {
    const local = makeRepo();
    git(local, 'fetch', '-q', repo, 'main:refs/keep/main', 'side:refs/keep/side');
    git(local, 'remote', 'add', 'origin', 'git@github.com:acme/widget.git');
    const json = join(shimDir, 'pr.json');
    writeFileSync(json, JSON.stringify({ title: 'Add side', body: 'PR body', baseRefOid: c2, headRefOid: c3 }));
    process.env.EMR_FORGE_JSON = json;

    const change = await resolveChange({ repo: local, pr: '7' });
    expect(change).toMatchObject({ base: c1, head: c3, pr: 7, forge: 'github', title: 'Add side', description: 'PR body' });
    expect(change.label.endsWith(' #7')).toBe(true);
    expect(change.commits.map((c) => c.sha)).toEqual([c3]);
    expect(logLines()).toContain('gh pr view 7 -R acme/widget --json title,body,baseRefOid,headRefOid');
    expect(spawned()).not.toContain('git fetch');

    const titled = await resolveChange({ repo: local, pr: '7', title: 'Mine' });
    expect(titled).toMatchObject({ title: 'Mine', description: 'PR body' });
  });

  it('reads a GitLab MR through glab', async () => {
    const local = makeRepo();
    git(local, 'fetch', '-q', repo, 'main:refs/keep/main', 'side:refs/keep/side');
    git(local, 'remote', 'add', 'origin', 'https://gitlab.com/group/sub/widget.git');
    const json = join(shimDir, 'mr.json');
    writeFileSync(json, JSON.stringify({ title: 'MR title', description: 'MR body', sha: c3, diff_refs: { base_sha: c1, head_sha: c3, start_sha: c2 } }));
    process.env.EMR_FORGE_JSON = json;

    const change = await resolveChange({ repo: local, pr: '4' });
    expect(change).toMatchObject({ base: c1, head: c3, pr: 4, forge: 'gitlab', title: 'MR title', description: 'MR body' });
    expect(logLines()).toContain('glab mr view 4 -R group/sub/widget -F json');
  });

  it('fetches missing commits as objects only: no new refs, no FETCH_HEAD', async () => {
    const parent = tempDir();
    const clone = join(parent, 'clone');
    git(parent, 'clone', '-q', '--no-local', '--single-branch', '--branch', 'main', repo, clone);
    // The forge URL is what the code sees; git itself is sent to the local repository.
    git(clone, 'config', 'remote.origin.url', 'https://github.com/acme/widget.git');
    git(clone, 'config', `url.${repo}.insteadOf`, 'https://github.com/acme/widget.git');
    const refsBefore = git(clone, 'for-each-ref');
    expect(() => git(clone, 'cat-file', '-e', `${c3}^{commit}`)).toThrow();

    const json = join(shimDir, 'pr-fetch.json');
    writeFileSync(json, JSON.stringify({ title: 'Add side', body: '', baseRefOid: c2, headRefOid: c3 }));
    process.env.EMR_FORGE_JSON = json;
    const change = await resolveChange({ repo: clone, pr: '7' });

    expect(change).toMatchObject({ base: c1, head: c3, pr: 7 });
    expect(spawned()).toContain('git fetch');
    expect(git(clone, 'for-each-ref')).toBe(refsBefore);
    expect(existsSync(join(clone, '.git', 'FETCH_HEAD'))).toBe(false);
    expect(git(clone, 'status', '--porcelain')).toBe('');
  });

  it('reports a failing forge CLI as a change error', async () => {
    const local = makeRepo();
    git(local, 'fetch', '-q', repo, 'main:refs/keep/main');
    git(local, 'remote', 'add', 'origin', 'https://github.com/acme/widget.git');
    const err = await rejection({ repo: local, pr: '7' });
    expect(err).toBeInstanceOf(ChangeError);
    expect((err as ChangeError).message).toContain('no forge in tests');
  });
});

describe('parseOrigin', () => {
  it.each([
    ['https://github.com/acme/widget.git', { forge: 'github', repoArg: 'acme/widget' }],
    ['https://github.com/acme/widget', { forge: 'github', repoArg: 'acme/widget' }],
    ['git@github.com:acme/widget.git', { forge: 'github', repoArg: 'acme/widget' }],
    ['ssh://git@github.com/acme/widget.git', { forge: 'github', repoArg: 'acme/widget' }],
    ['https://user:secret@github.com/acme/widget.git', { forge: 'github', repoArg: 'acme/widget' }],
    ['https://github.example.com/acme/widget.git', { forge: 'github', repoArg: 'github.example.com/acme/widget' }],
    ['git@gitlab.com:group/sub/widget.git', { forge: 'gitlab', repoArg: 'group/sub/widget' }],
    ['https://gitlab.example.com/group/widget.git', { forge: 'gitlab', repoArg: 'https://gitlab.example.com/group/widget' }],
  ])('reads %s', (url, expected) => {
    expect(parseOrigin(url)).toEqual(expected);
  });

  it.each([
    ['/srv/git/widget.git'],
    ['file:///srv/git/widget.git'],
    ['https://example.com/acme/widget.git'],
    ['https://github.com/acme'],
    ['https://github.com/acme/widget/extra'],
    ['git@github.com:-R/widget.git'],
    ['git@github.com:acme/wid get.git'],
    ['https://github.com/acme/$(id).git'],
    [''],
  ])('refuses %j', (url) => {
    expect(parseOrigin(url)).toBeNull();
  });
});
