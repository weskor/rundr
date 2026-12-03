#!/usr/bin/env bash
# The clippy gate: zero diagnostics across the crates that have code of ours (the app, the engines, the kernel, the ui foundation, the features and the testkit), every target (lib, bins, tests, examples), warnings as errors.
# It compiles, so it is not part of scripts/guardrails.sh. Extra cargo arguments (-j 1, --locked, ...) go before the `--`.
#
# Usage: scripts/guardrails/lint.sh [cargo args...]
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
exec cargo clippy -p rundr -p rundr-explain -p rundr-term -p rundr-automations -p rundr-kernel -p rundr-ui -p rundr-testkit -p rundr-feature-open-in -p rundr-feature-worktree --no-deps --all-targets "$@" -- -D warnings
