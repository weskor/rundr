#!/usr/bin/env bash
# The clippy gate is `scripts/lint.sh` (the whole workspace, every target, warnings as errors, vendored OpenCode crates left out); this name stays for what still calls it.
set -euo pipefail
exec "$(dirname "${BASH_SOURCE[0]}")/../lint.sh" "$@"
