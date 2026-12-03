//! Port of `tests/unit/shared/lockfiles.test.ts`.
use rundr_explain::lockfiles::is_lockfile;

const NAMES: [&str; 19] = [
    "Cargo.lock", "package-lock.json", "npm-shrinkwrap.json", "pnpm-lock.yaml", "yarn.lock", "bun.lock", "bun.lockb",
    "Gemfile.lock", "poetry.lock", "uv.lock", "Pipfile.lock", "composer.lock", "go.sum", "flake.lock", "Podfile.lock",
    "Package.resolved", "mix.lock", "pubspec.lock", "deno.lock",
];

#[test]
fn matches_every_name_at_the_root_and_in_a_subdirectory() {
    for name in NAMES {
        assert!(is_lockfile(name), "{name}");
        assert!(is_lockfile(&format!("apps/web/{name}")), "{name}");
    }
}

#[test]
fn matches_on_the_basename_only() {
    assert!(!is_lockfile("Cargo.lock/notes.md"));
    assert!(!is_lockfile("docs/my-Cargo.lock"));
    assert!(!is_lockfile("src/yarn.lock.ts"));
}

#[test]
fn is_case_sensitive_and_ignores_ordinary_files() {
    assert!(!is_lockfile("cargo.lock"));
    assert!(!is_lockfile("package.json"));
    assert!(!is_lockfile("src/lock.rs"));
    assert!(!is_lockfile(""));
}
