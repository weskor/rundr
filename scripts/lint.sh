#!/usr/bin/env bash
# Clippy over the whole workspace, tests and examples included, with every warning an error:
#
#   scripts/lint.sh [cargo args...]      e.g.  scripts/lint.sh -j 6
#
# Every workspace crate is linted (`--workspace`) except the vendored OpenCode crates, which are not ours (`vendor/opencode`: a fix there is a patch under `vendor/opencode/patches/`, see
# `vendor/opencode/PATCHES.md`). A crate added to the workspace is covered without touching this file; `scripts/guardrails.sh arch` fails when this command stops covering one, or leaves out
# a crate that is not a vendored one. `--no-deps` keeps clippy off the dependencies. Code that only another platform builds is checked there: `CARGO_FEATURE_PURE=1 cargo check -p rundr -p rundr-core
# -p rundr-term -p rundr-explain -p rundr-automations -p rundr-kernel -p rundr-ui -p rundr-testkit -p rundr-feature-open-in -p rundr-feature-worktree --all-targets --target aarch64-apple-darwin`.
set -eu
cd "$(dirname "${BASH_SOURCE[0]}")/.."
# The developer build (`rundr`'s `dev` feature: the fake core, the measurement, the stress scenes), every target; then the build a person gets, which has none of it.
cargo clippy --workspace --exclude opencode-ui --exclude opencode-code-view --exclude opencode-kit --no-deps --all-targets --features rundr/dev "$@" -- -D warnings
exec cargo clippy -p rundr --no-deps --bins "$@" -- -D warnings
