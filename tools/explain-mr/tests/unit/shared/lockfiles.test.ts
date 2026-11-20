import { describe, expect, it } from 'vitest';
import { isLockfile } from '../../../src/shared/lockfiles';

const NAMES = [
  'Cargo.lock', 'package-lock.json', 'npm-shrinkwrap.json', 'pnpm-lock.yaml', 'yarn.lock', 'bun.lock',
  'bun.lockb', 'Gemfile.lock', 'poetry.lock', 'uv.lock', 'Pipfile.lock', 'composer.lock', 'go.sum',
  'flake.lock', 'Podfile.lock', 'Package.resolved', 'mix.lock', 'pubspec.lock', 'deno.lock',
];

describe('isLockfile', () => {
  it.each(NAMES)('matches %s at the root and in a subdirectory', (name) => {
    expect(isLockfile(name)).toBe(true);
    expect(isLockfile(`apps/web/${name}`)).toBe(true);
  });

  it('matches on the basename only', () => {
    expect(isLockfile('Cargo.lock/notes.md')).toBe(false);
    expect(isLockfile('docs/my-Cargo.lock')).toBe(false);
    expect(isLockfile('src/yarn.lock.ts')).toBe(false);
  });

  it('is case sensitive and ignores ordinary files', () => {
    expect(isLockfile('cargo.lock')).toBe(false);
    expect(isLockfile('package.json')).toBe(false);
    expect(isLockfile('src/lock.rs')).toBe(false);
    expect(isLockfile('')).toBe(false);
  });

  it('does not match names inherited from Object.prototype', () => {
    expect(isLockfile('constructor')).toBe(false);
    expect(isLockfile('src/toString')).toBe(false);
  });
});
