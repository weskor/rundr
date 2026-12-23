#!/usr/bin/env bash
# Signs the downloads in dist/ and writes dist/latest.json, which is what an installed rundr reads to find a newer version. Run it when every system's download is in dist/, before they go in a release.
#
#   scripts/sign-release.sh [--key FILE]
#
# --key FILE   the signing key (default ~/.config/rundr-release/update-signing.key). It never goes in the repository or to GitHub, and an installed copy takes nothing that it did not sign: lost, no
#              installed copy can be updated any more; leaked, someone else can make updates. Keep a copy in a password manager.
#
# What is signed is each archive (`.tar.zst`): its version, size and checksum. It uploads nothing. The first run builds Rune's signing tool in target/tools (it needs the network, once).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
die() { echo "sign-release: $1" >&2; exit "${2:-1}"; }
key=$HOME/.config/rundr-release/update-signing.key
case ${1:-} in
    --key) key=${2:?sign-release: --key needs a file} ;;
    '') ;;
    *) die "unknown option $1 (see the top of this file)" 2 ;;
esac
[ -f "$key" ] || die "no key at $key"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' app/Cargo.toml | head -1)
[[ $version =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]] || die "the version $version is not three numbers"
# Grows with the version: a copy refuses a release whose number is lower than the last one it saw.
sequence=$((BASH_REMATCH[1] * 1000000 + BASH_REMATCH[2] * 1000 + BASH_REMATCH[3]))
rev=$(sed -n 's/^rune-update = .*rev = "\([0-9a-f]*\)".*/\1/p' Cargo.toml)
tool=target/tools/$rev/bin/rune-update-sign
if [ ! -x "$tool" ]; then
    CARGO_TARGET_DIR=$PWD/target/tools/build cargo install -q --locked --git https://github.com/anomalyco/rune --rev "$rev" rune-update --bin rune-update-sign --features manifest-sign --root "target/tools/$rev"
fi
from=https://github.com/weskor/rundr/releases/download/v$version
targets=() missing=()
add() {
    if [ -f "dist/$2" ]; then targets+=(--target "$1=dist/$2@$from/$2"); else missing+=("$2"); fi
}
add linux-x64-zst "rundr-$version-linux-x86_64.tar.zst"
add macos-arm64-zst "rundr-$version-macos-arm64.tar.zst"
[ ${#targets[@]} -gt 0 ] || die "dist/ has no archive of $version: make them first (scripts/package.sh)"
notes=$(mktemp)
trap 'rm -f "$notes"' EXIT
awk -v v="$version" '/^## /{on = ($2 == v); next} on' CHANGELOG.md >"$notes"
"$tool" manifest --app rundr --artifact desktop --channel stable --version "$version" --sequence "$sequence" "${targets[@]}" --key-file "$key" --notes-file "$notes" --out dist/latest.json
echo "sign-release: dist/latest.json is rundr $version, signed"
# A system that is not in it is told nothing: its copies stay on the version they have.
[ ${#missing[@]} -eq 0 ] || echo "sign-release: not in it, because not in dist/: ${missing[*]}" >&2
