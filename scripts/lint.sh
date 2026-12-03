#!/usr/bin/env bash
# Clippy over everything the workspace builds, tests and examples included, with every warning an error:
#
#   scripts/lint.sh [cargo args...]      e.g.  scripts/lint.sh -j 6
#
# `--no-deps` keeps clippy to rundr's own crates (the vendored `vendor/opencode` crates are path dependencies, so cargo still reports their compiler
# warnings; a fix there is a patch under `vendor/opencode/patches/`, see `vendor/opencode/PATCHES.md`). Code that only another platform builds
# is checked there: `CARGO_FEATURE_PURE=1 cargo check -p rundr -p rundr-core -p rundr-term -p rundr-explain -p rundr-automations -p rundr-kernel -p rundr-ui -p rundr-testkit -p rundr-feature-open-in -p rundr-feature-worktree --all-targets --target aarch64-apple-darwin`.
set -eu
cd "$(dirname "${BASH_SOURCE[0]}")/.."
exec cargo clippy -p rundr -p rundr-core -p rundr-explain -p rundr-term -p rundr-automations -p rundr-kernel -p rundr-ui -p rundr-testkit -p rundr-feature-open-in -p rundr-feature-worktree --no-deps --all-targets "$@" -- -D warnings
