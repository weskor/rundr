//! Dependency lockfiles: their hunks stay in the diff but are outside every coverage total.
//! Port of `tools/explain-mr/src/shared/lockfiles.ts`.

const LOCKFILES: [&str; 19] = [
    "Cargo.lock",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    "Gemfile.lock",
    "poetry.lock",
    "uv.lock",
    "Pipfile.lock",
    "composer.lock",
    "go.sum",
    "flake.lock",
    "Podfile.lock",
    "Package.resolved",
    "mix.lock",
    "pubspec.lock",
    "deno.lock",
];

/// True when the path's basename is a dependency lockfile. Paths use `/` as git prints them.
pub fn is_lockfile(path: &str) -> bool {
    let base = path.rsplit('/').next().unwrap_or(path);
    LOCKFILES.contains(&base)
}
