import { describe, expect, it } from 'vitest';
import { hasChangeArgs, parseChangeArgs } from '../../../src/core/args';

const CWD = '/work/here';
const parse = (...argv: string[]) => parseChangeArgs(argv, CWD);
const errorOf = (...argv: string[]): string | null => {
  const result = parse(...argv);
  return 'error' in result ? result.error : null;
};

describe('parseChangeArgs', () => {
  it('reads --flag=value for a commit', () => {
    expect(parse('--repo=/r', '--ref=479b583')).toEqual({ spec: { repo: '/r', commit: '479b583' } });
  });

  it('turns a --ref with ".." or "..." into a range', () => {
    expect(parse('--repo=/r', '--ref=main..topic')).toEqual({ spec: { repo: '/r', range: 'main..topic' } });
    expect(parse('--repo=/r', '--ref=main...topic')).toEqual({ spec: { repo: '/r', range: 'main...topic' } });
  });

  it('reads --pr, --title and --description', () => {
    expect(parse('--repo=/r', '--pr=12', '--title=A title', '--description=Two\nlines = fine')).toEqual({
      spec: { repo: '/r', pr: '12', title: 'A title', description: 'Two\nlines = fine' },
    });
  });

  it('accepts the space-separated form for --repo, --ref and --pr', () => {
    expect(parse('--repo', '/r', '--ref', 'a..b')).toEqual({ spec: { repo: '/r', range: 'a..b' } });
    expect(parse('--repo', '/r', '--pr', '7')).toEqual({ spec: { repo: '/r', pr: '7' } });
  });

  it('does not take a value that starts with "-" in the space-separated form', () => {
    expect(errorOf('--repo=/r', '--ref', '-x')).toMatch(/--ref needs a value/);
    expect(errorOf('--ref', '--repo=/r')).toMatch(/--ref needs a value/);
    expect(errorOf('--repo=/r', '--pr')).toMatch(/--pr needs a value/);
  });

  it('wants --title and --description written with "="', () => {
    expect(errorOf('--repo=/r', '--ref=a', '--title', 'T')).toMatch(/--title needs a value/);
    expect(errorOf('--repo=/r', '--ref=a', '--description', 'D')).toMatch(/--description needs a value/);
  });

  it('defaults the repository to the working directory and makes it absolute', () => {
    expect(parse('--ref=HEAD')).toEqual({ spec: { repo: CWD, commit: 'HEAD' } });
    expect(parse('--repo=sub/repo', '--ref=HEAD')).toEqual({ spec: { repo: '/work/here/sub/repo', commit: 'HEAD' } });
    const fromProcess = parseChangeArgs(['--ref=HEAD']);
    expect(fromProcess).toEqual({ spec: { repo: process.cwd(), commit: 'HEAD' } });
  });

  it('reads --change on its own', () => {
    expect(parse('--change=/data/session.json')).toEqual({ changeFile: '/data/session.json' });
    expect(parse('--change=rel/session.json')).toEqual({ changeFile: '/work/here/rel/session.json' });
  });

  it.each([['--repo=/r'], ['--ref=a'], ['--pr=1'], ['--title=t'], ['--description=d']])('refuses --change together with %s', (other) => {
    expect(errorOf('--change=/s.json', other)).toMatch(/--change cannot be combined/);
    expect(errorOf(other, '--change=/s.json')).toMatch(/--change cannot be combined/);
  });

  it('needs exactly one of --ref and --pr', () => {
    expect(errorOf('--repo=/r')).not.toBeNull();
    expect(errorOf()).not.toBeNull();
    expect(errorOf('--repo=/r', '--ref=a', '--pr=1')).toMatch(/not both/);
  });

  it.each([['-x'], ['--upload-pack=touch /tmp/pwned'], ['a..b..c'], ['; rm -rf x'], ['a b'], ['a..'], ['']])(
    'refuses the revision %j',
    (rev) => {
      expect(errorOf('--repo=/r', `--ref=${rev}`)).not.toBeNull();
    },
  );

  it.each([['12a'], ['-1'], ['12;id'], [''], ['1234567890']])('refuses the PR number %j', (pr) => {
    expect(errorOf('--repo=/r', `--pr=${pr}`)).not.toBeNull();
  });

  it('refuses a repeated flag, an empty path and anything it does not know', () => {
    expect(errorOf('--ref=a', '--ref=b')).toMatch(/more than once/);
    expect(errorOf('--repo=', '--ref=a')).not.toBeNull();
    expect(errorOf('--change=')).not.toBeNull();
    expect(errorOf('--repo=/r', '--ref=a', '--force')).toMatch(/Unknown argument/);
    expect(errorOf('generate', '--repo=/r', '--ref=a')).toMatch(/Unknown argument/);
  });

  it('reads only what follows a bare "--", as Electron is started', () => {
    const argv = ['/usr/lib/electron/electron', '/app', '--no-sandbox', '--', '--repo=/r', '--pr=12'];
    expect(parseChangeArgs(argv, CWD)).toEqual({ spec: { repo: '/r', pr: '12' } });
    expect(hasChangeArgs(argv)).toBe(true);
  });
});

describe('hasChangeArgs', () => {
  it('is false when no change flag was given', () => {
    expect(hasChangeArgs([])).toBe(false);
    expect(hasChangeArgs(['/usr/lib/electron/electron', '/app', '--'])).toBe(false);
    expect(hasChangeArgs(['--repo=/r', '--', '--inspect'])).toBe(false);
  });

  it('is true for either form of a change flag', () => {
    expect(hasChangeArgs(['--pr', '3'])).toBe(true);
    expect(hasChangeArgs(['--change=/s.json'])).toBe(true);
  });
});
