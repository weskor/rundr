// `launchSpec()`: the change named after `--` on the Electron command line.

import { describe, expect, it } from 'vitest';
import { launchSpecFromArgv } from '../../../src/main/launch';

const ELECTRON = ['/opt/electron/electron', '--inspect=0', '/app'];

describe('launchSpecFromArgv', () => {
  it('reads a range, a commit and a PR number from the arguments after --', () => {
    expect(launchSpecFromArgv([...ELECTRON, '--', '--repo=/src/rundr', '--ref=main..feature'], '/work')).toEqual({
      spec: { repo: '/src/rundr', range: 'main..feature' },
      error: null,
    });
    expect(launchSpecFromArgv([...ELECTRON, '--', '--repo=/src/rundr', '--ref=479b583'], '/work')).toEqual({
      spec: { repo: '/src/rundr', commit: '479b583' },
      error: null,
    });
    expect(launchSpecFromArgv([...ELECTRON, '--', '--repo=/src/nudge', '--pr=12', '--title=Fix it'], '/work')).toEqual({
      spec: { repo: '/src/nudge', pr: '12', title: 'Fix it' },
      error: null,
    });
  });

  it('makes a relative repo absolute against the directory the command was typed in', () => {
    expect(launchSpecFromArgv([...ELECTRON, '--', '--repo=nudge', '--pr=13'], '/home/wes/workspace').spec).toEqual({
      repo: '/home/wes/workspace/nudge',
      pr: '13',
    });
  });

  it('asks for nothing when there is no -- or nothing after it', () => {
    expect(launchSpecFromArgv(ELECTRON, '/work')).toEqual({ spec: null, error: null });
    expect(launchSpecFromArgv([...ELECTRON, '--'], '/work')).toEqual({ spec: null, error: null });
    // Flags before the marker are Electron's own, not a change.
    expect(launchSpecFromArgv(['/opt/electron/electron', '--repo=/x', '--ref=a..b', '/app'], '/work')).toEqual({
      spec: null,
      error: null,
    });
  });

  it.each([
    ['a PR number that is not digits', ['--repo=/r', '--pr=12;id']],
    ['a revision that starts with a dash', ['--repo=/r', '--ref=--upload-pack=x']],
    ['both --ref and --pr', ['--repo=/r', '--ref=a..b', '--pr=1']],
    ['an unknown argument', ['--repo=/r', '--ref=a..b', '--force']],
    ['no change at all', ['--repo=/r']],
  ])('reports %s and opens nothing', (_name, args) => {
    const launch = launchSpecFromArgv([...ELECTRON, '--', ...args], '/work');
    expect(launch.spec).toBeNull();
    expect(launch.error).toEqual(expect.any(String));
    expect(launch.error).not.toBe('');
  });

  it('refuses --change, which is for the generate command', () => {
    const launch = launchSpecFromArgv([...ELECTRON, '--', '--change=/s/session.json'], '/work');
    expect(launch.spec).toBeNull();
    expect(launch.error).toContain('--change is for the generate command');
  });
});
