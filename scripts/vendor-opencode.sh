#!/usr/bin/env bash
# Rebuilds vendor/opencode/ from anomalyco/opencode-rune at one revision: the crates `opencode-ui` and `opencode-code-view`, the two files of
# `opencode-kit` that they use, and the two JSON files `opencode-ui` includes, as they are there, then rundr's patches (vendor/opencode/patches/*.patch,
# listed in vendor/opencode/PATCHES.md) on top. Nothing under vendor/opencode/crates is edited by hand without a patch file saying so.
#
#   scripts/vendor-opencode.sh [REV]            rewrite vendor/opencode from REV (default: vendor/opencode/REV)
#   scripts/vendor-opencode.sh --check [REV]    rebuild it in a scratch folder and fail if the tree in the repository differs
#
# `opencode-i18n` and `opencode-search` are not vendored: they are git dependencies in the root Cargo.toml, pinned to the same revision. Keep them equal to REV.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
vendor="$here/vendor/opencode"
repo=https://github.com/anomalyco/opencode-rune

check=0
if [ "${1:-}" = "--check" ]; then
    check=1
    shift
fi
rev="${1:-$(tr -d '[:space:]' < "$vendor/REV")}"

scratch="$(mktemp -d "${TMPDIR:-/var/tmp}/vendor-opencode.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT

git clone --quiet "$repo" "$scratch/src"
git -C "$scratch/src" checkout --quiet "$rev"

build() { # build DIR: what is taken from upstream and the patches applied, in DIR
    local out="$1" up="$scratch/src"
    mkdir -p "$out/crates/opencode-kit/src" "$out/apps/desktop/assets"
    cp -r "$up/crates/opencode-ui" "$up/crates/opencode-code-view" "$out/crates/"
    cp "$up/crates/opencode-kit/src/path.rs" "$up/crates/opencode-kit/src/plain_error.rs" "$out/crates/opencode-kit/src/"
    cp "$up/apps/desktop/assets/theme.json" "$up/apps/desktop/assets/themes.json" "$out/apps/desktop/assets/"
    cp "$up/LICENSE" "$out/LICENSE"
    for patch in "$vendor"/patches/*.patch; do
        patch --quiet -p1 -d "$out" < "$patch"
    done
}

if [ "$check" = 1 ]; then
    build "$scratch/out"
    for part in crates apps LICENSE; do
        diff -r "$scratch/out/$part" "$vendor/$part"
    done
    echo "vendor/opencode is what $rev and its patches make."
else
    rm -rf "$vendor/crates" "$vendor/apps" "$vendor/LICENSE"
    build "$vendor"
    echo "$rev" > "$vendor/REV"
    echo "vendor/opencode rebuilt from $rev."
fi
