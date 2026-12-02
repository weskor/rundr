#!/usr/bin/env bash
# The clippy gate: zero diagnostics across the four crates that have code of ours, every target (lib, bins, tests, examples), warnings as errors.
# It compiles, so it is not part of scripts/guardrails.sh. Extra cargo arguments (-j 1, --locked, ...) go before the `--`.
#
# Usage: scripts/guardrails/lint.sh [cargo args...]
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
exec cargo clippy -p rundr -p rundr-explain -p rundr-term -p rundr-automations --no-deps --all-targets "$@" -- -D warnings
