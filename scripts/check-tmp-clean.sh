#!/usr/bin/env bash
# Runs the whole test suite of the workspace (`cargo test --workspace --no-fail-fast`: every crate, and in each its unit tests, every integration test target and its doc tests) with
# TMPDIR pointing at a fresh, empty folder, and fails when anything is left in it afterwards, naming the leftovers. Every test makes its temp folders through
# `std::env::temp_dir()`, so TMPDIR is where they all go; nothing in the shared /tmp is looked at. Anything that is left was made by a test that did not remove it (the names say
# which: `rundr-<tag>-...` from the app's tests, `rundr-explain-...` from the library's, `explain-mr-...` from the generator, `rundr-scene-...` from a scene's scratch store).
#
#   scripts/check-tmp-clean.sh [cargo args...]      e.g.  scripts/check-tmp-clean.sh -j 6
#
# The fresh folder is made under /var/tmp (CHECK_TMP_BASE overrides it), never the small /tmp tmpfs, and is removed when the script ends.
# Exit status: 0 the suite passed and left nothing; 1 something was left; 2 the build or the suite failed.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2

base=${CHECK_TMP_BASE:-/var/tmp}
root=$(mktemp -d "$base/rundr-check-tmp.XXXXXX") || exit 2
trap 'rm -rf "$root"' EXIT
tmp=$root/tmp
mkdir "$tmp" || exit 2

# Built with the ordinary TMPDIR: the compiler's own scratch files are not the tests'.
cargo test --workspace --no-fail-fast --no-run ${1+"$@"} || { echo "check-tmp-clean: the build failed" >&2; exit 2; }

status=0
TMPDIR=$tmp cargo test --workspace --no-fail-fast ${1+"$@"} || { echo "check-tmp-clean: the suite failed" >&2; status=2; }

# Entries directly in TMPDIR: each is a folder or file a test made and did not remove.
left=$(find "$tmp" -mindepth 1 -maxdepth 1 | sort)
if [ -n "$left" ]; then
  echo "check-tmp-clean: the tests left $(printf '%s\n' "$left" | wc -l | tr -d ' ') entries in TMPDIR ($tmp):" >&2
  printf '%s\n' "$left" | while IFS= read -r entry; do
    files=$(find "$entry" 2>/dev/null | wc -l | tr -d ' ')
    echo "  ${entry#"$tmp"/}  ($files files; first: $(find "$entry" -mindepth 1 2>/dev/null | head -3 | sed "s|^$entry/||" | tr '\n' ' '))" >&2
  done
  exit 1
fi
[ "$status" = 0 ] && echo "check-tmp-clean: the suite passed and left nothing in TMPDIR"
exit "$status"
