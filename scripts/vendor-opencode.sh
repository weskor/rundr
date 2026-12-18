#!/usr/bin/env bash
# Rebuilds vendor/opencode/ from anomalyco/opencode-rune at one revision: the crates `opencode-ui` and `opencode-code-view`, the two files of
# `opencode-kit` that they use (and `path/`, the folder `path.rs` declares a module in), and the two JSON files `opencode-ui` includes, as they are there, less what vendor/opencode/DROPPED lists (the diff viewer of `opencode-code-view`: rundr draws a change with Rune's kit `DiffView`), then rundr's patches (vendor/opencode/patches/*.patch,
# listed in vendor/opencode/PATCHES.md) on top. Nothing under vendor/opencode/crates is edited by hand without a patch file saying so.
#
#   scripts/vendor-opencode.sh [REV]            rewrite vendor/opencode from REV (default: vendor/opencode/REV)
#   scripts/vendor-opencode.sh --check [REV]    rebuild it in a scratch folder and fail if the tree in the repository differs
#   OPENCODE_RUNE_REPO=/path/to/clone           clone from there instead of GitHub (offline); `--check` then also asks GitHub for REV: a clone can hold a commit never published
#
# `opencode-i18n`, `opencode-search` and `rune-parts` are not vendored: they are git dependencies in the root Cargo.toml, pinned to the revision in vendor/opencode/GIT_REV, which need not be REV (vendor/opencode/PATCHES.md says why).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
vendor="$here/vendor/opencode"
public="https://github.com/anomalyco/opencode-rune"
repo="${OPENCODE_RUNE_REPO:-$public}"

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
if [ "$check" = 1 ] && [ "$repo" != "$public" ]; then
    # A local clone can hold a commit that was never published: the same revision must be on the public repository too.
    git -C "$scratch/src" fetch --quiet --depth 1 "$public" "$rev" || { echo "vendor-opencode: $rev is not on $public" >&2; exit 1; }
fi

build() { # build DIR: what is taken from upstream and the patches applied, in DIR
    local out="$1" up="$scratch/src"
    mkdir -p "$out/crates/opencode-kit/src" "$out/apps/desktop/assets"
    cp -r "$up/crates/opencode-ui" "$up/crates/opencode-code-view" "$out/crates/"
    cp "$up/crates/opencode-kit/src/path.rs" "$up/crates/opencode-kit/src/plain_error.rs" "$out/crates/opencode-kit/src/"
    cp -r "$up/crates/opencode-kit/src/path" "$out/crates/opencode-kit/src/path"
    cp "$up/apps/desktop/assets/theme.json" "$up/apps/desktop/assets/themes.json" "$out/apps/desktop/assets/"
    cp "$up/LICENSE" "$out/LICENSE"
    # What vendor/opencode/DROPPED lists (a path a line, relative to vendor/opencode/; `#` lines are comments) is not taken: removed here, before the patches.
    while read -r path; do
        case "$path" in ''|'#'*) continue ;; esac
        rm -rf "${out:?}/$path"
    done < "$vendor/DROPPED"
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
