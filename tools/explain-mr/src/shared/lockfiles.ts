const LOCKFILES: Record<string, true> = {
  'Cargo.lock': true,
  'package-lock.json': true,
  'npm-shrinkwrap.json': true,
  'pnpm-lock.yaml': true,
  'yarn.lock': true,
  'bun.lock': true,
  'bun.lockb': true,
  'Gemfile.lock': true,
  'poetry.lock': true,
  'uv.lock': true,
  'Pipfile.lock': true,
  'composer.lock': true,
  'go.sum': true,
  'flake.lock': true,
  'Podfile.lock': true,
  'Package.resolved': true,
  'mix.lock': true,
  'pubspec.lock': true,
  'deno.lock': true,
};

/** True when the path's basename is a dependency lockfile. Paths use `/` as git prints them. */
export function isLockfile(path: string): boolean {
  return Object.hasOwn(LOCKFILES, path.slice(path.lastIndexOf('/') + 1));
}
