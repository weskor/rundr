#!/usr/bin/env bash
# Holds the story playground's list to its order file: `rundr --list-stories` must print exactly the names in app/src/stories/ORDER (one a line; blank lines and
# `#` comments are ignored), in that order. A story cannot be added, renamed, moved or dropped without the file saying so.
#
#   scripts/check-stories.sh [PATH-TO-RUNDR]     default: target/debug/rundr (build it first: cargo build -p rundr)
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bin="${1:-$here/target/debug/rundr}"
order="$here/app/src/stories/ORDER"

if [ ! -x "$bin" ]; then
    echo "check-stories: $bin is not built" >&2
    exit 2
fi

wanted="$(grep -v '^[[:space:]]*\(#\|$\)' "$order" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')"
listed="$("$bin" --list-stories)"

if [ "$wanted" != "$listed" ]; then
    echo "check-stories: --list-stories and app/src/stories/ORDER differ:" >&2
    diff <(printf '%s\n' "$wanted") <(printf '%s\n' "$listed") >&2 || true
    exit 1
fi
echo "check-stories: $(printf '%s\n' "$listed" | wc -l | tr -d ' ') stories, in order"
