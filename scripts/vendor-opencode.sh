#!/usr/bin/env bash
# Rebuilds vendor/opencode/ from anomalyco/opencode-rune: at REV, the crates `opencode-ui` and `opencode-code-view`, the two files of
# `opencode-kit` that they use (and `path/`, the folder `path.rs` declares a module in), and the two JSON files `opencode-ui` includes, as they are there, less what vendor/opencode/DROPPED lists (the diff viewer of `opencode-code-view`: rundr draws a change with Rune's kit `DiffView`), then rundr's patches (vendor/opencode/patches/*.patch,
# listed in vendor/opencode/PATCHES.md) on top. Nothing under vendor/opencode/crates is edited by hand without a patch file saying so.
# `opencode-i18n` is taken too, as it is at vendor/opencode/GIT_REV (the revision the git dependencies are on, which need not be REV: vendor/opencode/PATCHES.md says why), with its
# English catalogs only: the build puts every locale's messages in the binary and rundr never switches the language, so the other 62 (about 12 MiB of the binary) are not taken.
#
#   scripts/vendor-opencode.sh [REV]            rewrite vendor/opencode from REV (default: vendor/opencode/REV) and from vendor/opencode/GIT_REV
#   scripts/vendor-opencode.sh --check [REV]    rebuild it in a scratch folder and fail if the tree in the repository differs
#   OPENCODE_RUNE_REPO=/path/to/clone           clone from there instead of GitHub (offline); `--check` then also asks GitHub for REV and GIT_REV: a clone can hold a commit never published
#
# The revision `opencode-i18n` was taken at is written to vendor/opencode/I18N_REV; `scripts/guardrails.sh tables-check` fails when it is not GIT_REV (a moved GIT_REV with the catalog left behind).
# `opencode-search` is not vendored: it is a git dependency in the root Cargo.toml, pinned to the revision in vendor/opencode/GIT_REV. `rune-parts` is a plain copy from there, in vendor/rune-parts/.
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
git_rev="$(tr -d '[:space:]' < "$vendor/GIT_REV")"

scratch="$(mktemp -d "${TMPDIR:-/var/tmp}/vendor-opencode.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT

git clone --quiet "$repo" "$scratch/src"
git -C "$scratch/src" checkout --quiet "$rev"
if [ "$check" = 1 ] && [ "$repo" != "$public" ]; then
    # A local clone can hold a commit that was never published: the same revision must be on the public repository too.
    git -C "$scratch/src" fetch --quiet --depth 1 "$public" "$rev" || { echo "vendor-opencode: $rev is not on $public" >&2; exit 1; }
    git -C "$scratch/src" fetch --quiet --depth 1 "$public" "$git_rev" || { echo "vendor-opencode: $git_rev is not on $public" >&2; exit 1; }
fi

build() { # build DIR: what is taken from upstream and the patches applied, in DIR
    local out="$1" up="$scratch/src"
    mkdir -p "$out/crates/opencode-kit/src" "$out/apps/desktop/assets"
    cp -r "$up/crates/opencode-ui" "$up/crates/opencode-code-view" "$out/crates/"
    cp "$up/crates/opencode-kit/src/path.rs" "$up/crates/opencode-kit/src/plain_error.rs" "$out/crates/opencode-kit/src/"
    cp -r "$up/crates/opencode-kit/src/path" "$out/crates/opencode-kit/src/path"
    cp "$up/apps/desktop/assets/theme.json" "$up/apps/desktop/assets/themes.json" "$out/apps/desktop/assets/"
    cp "$up/LICENSE" "$out/LICENSE"
    # `opencode-i18n` as it is at GIT_REV, and of each layer of its catalogs (`locales/<layer>/<id>.json`) only English; `locales/locales.json`, the list of locales, is cut by a patch.
    git -C "$up" archive "$git_rev" crates/opencode-i18n | tar -x -C "$out"
    find "$out/crates/opencode-i18n/locales" -mindepth 2 -type f ! -name 'en.json' -delete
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
    [ "$(tr -d '[:space:]' < "$vendor/I18N_REV")" = "$git_rev" ] || { echo "vendor-opencode: vendor/opencode/I18N_REV is not GIT_REV ($git_rev)" >&2; exit 1; }
    echo "vendor/opencode is what $rev, opencode-i18n at $git_rev and the patches make."
else
    rm -rf "$vendor/crates" "$vendor/apps" "$vendor/LICENSE"
    build "$vendor"
    echo "$rev" > "$vendor/REV"
    echo "$git_rev" > "$vendor/I18N_REV"
    echo "vendor/opencode rebuilt from $rev (opencode-i18n from $git_rev)."
fi
