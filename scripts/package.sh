#!/usr/bin/env bash
# Makes the download of this system's rundr, in dist/: what `.github/workflows/release.yml` uploads for a tag.
#
#   scripts/package.sh [--binary PATH] [--any-glibc]
#
# Linux: rundr-VERSION-linux-ARCH.tar.zst, with `bin` and `share` at its top, as the updater (which takes the same file) wants it: unpacked in a folder of its own, `bin/rundr --install-linux` installs it. It is refused when the binary asks for a newer glibc than Ubuntu
#        24.04's (2.39), because it would not start on most computers: build it with scripts/package-linux.sh. --any-glibc makes it all the same, to look at.
# macOS: rundr-VERSION-macos-ARCH.dmg, and the same app as rundr-VERSION-macos-ARCH.tar.zst for the updater. With RUNDR_SIGN_ID (a "Developer ID Application" certificate in the keychain) app and image are signed with it, and with RUNDR_NOTARY_PROFILE too (a profile of
#        `xcrun notarytool store-credentials`; RUNDR_NOTARY_KEYCHAIN when it is not in the login keychain) Apple checks them and its ticket is stapled on. Without the two, the image is for looking at only: macOS stops others from opening it.
#
# --binary PATH   package this binary; do not build (one built without RUNDR_RELEASE=1 never looks for updates)
# The updates are signed afterwards, for all systems at once: scripts/sign-release.sh.
# It uploads nothing but to Apple's check, and starts rundr only for its `--version`.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
die() { echo "package: $1" >&2; exit "${2:-1}"; }
binary='' any_glibc=0
while [ $# -gt 0 ]; do
    case $1 in
        --binary) [ $# -ge 2 ] || die "--binary needs a path" 2; binary=$2; shift ;;
        --any-glibc) any_glibc=1 ;;
        *) die "unknown option $1 (see the top of this file)" 2 ;;
    esac
    shift
done
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' app/Cargo.toml | head -1)
grep -q "^## $version\b" CHANGELOG.md || die "CHANGELOG.md has no section for $version"
if [ -z "$binary" ]; then
    # What makes it a copy that updates itself (crates/features/updates/src/engine.rs), and on a Mac whose signature an update must carry: the team in the certificate's name.
    export RUNDR_RELEASE=1
    team=$(printf '%s' "${RUNDR_SIGN_ID:-}" | sed -n 's/.*(\([A-Z0-9]\{10\}\))$/\1/p')
    [ -z "$team" ] || export RUNDR_MAC_TEAM=$team
    CARGO_INCREMENTAL=0 cargo build --release --locked -p rundr
    binary=${CARGO_TARGET_DIR:-target}/release/rundr
fi
[ "$("$binary" --version)" = "rundr $version" ] || die "$binary is not rundr $version"

mkdir -p dist
work=$(mktemp -d dist/.work.XXXXXX)
trap 'rm -rf "$work"' EXIT
node scripts/third-party.mjs >"$work/licences.txt"
arch=$(uname -m)

if [ "$(uname -s)" = Linux ]; then
    needs=$(objdump -T "$binary" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1)
    if [ "$(printf '%s\n' GLIBC_2.39 "$needs" | sort -V | tail -1)" != GLIBC_2.39 ] && [ "$any_glibc" = 0 ]; then die "the binary needs $needs, newer than Ubuntu 24.04's 2.39: build it with scripts/package-linux.sh"; fi
    name=rundr-$version-linux-$arch
    top=$work/$name
    mkdir -p "$top/bin" "$top/share/licenses/rundr"
    install -m 755 "$binary" "$top/bin/rundr"
    scripts/install-app.sh --linux --binary "$binary" --to "$top/share" >/dev/null
    # The entry starts what is on PATH, not the binary where it was built.
    sed -i 's|^Exec=.*|Exec=rundr|' "$top/share/applications/rundr.desktop"
    cp LICENSE "$top/share/licenses/rundr/LICENSE"
    cp "$work/licences.txt" "$top/share/licenses/rundr/THIRD_PARTY_LICENSES.txt"
    out=dist/$name.tar.zst
    tar --owner=0 --group=0 --sort=name -C "$top" -cf - bin share | zstd -q -19 -T0 -f -o "$out"
else
    name=rundr-$version-macos-$arch
    mkdir "$work/image"
    scripts/install-app.sh --mac --binary "$binary" --notices "$work/licences.txt" --to "$work/image" >/dev/null
    app=$work/image/rundr.app
    out=dist/$name.dmg
    # Apple's answer for a file, and its ticket on it; a refusal prints Apple's reasons.
    notarise() {
        local sent=$1 ticket=$2 said id
        said=$(xcrun notarytool submit "$sent" --keychain-profile "$RUNDR_NOTARY_PROFILE" ${RUNDR_NOTARY_KEYCHAIN:+--keychain "$RUNDR_NOTARY_KEYCHAIN"} --wait --timeout 45m --output-format json) || die "notarytool: $said"
        id=$(printf '%s' "$said" | plutil -extract id raw -o - -)
        if [ "$(printf '%s' "$said" | plutil -extract status raw -o - -)" != Accepted ]; then
            xcrun notarytool log "$id" --keychain-profile "$RUNDR_NOTARY_PROFILE" ${RUNDR_NOTARY_KEYCHAIN:+--keychain "$RUNDR_NOTARY_KEYCHAIN"} >&2 || true
            die "Apple did not accept $sent"
        fi
        xcrun stapler staple -q "$ticket"
    }
    if [ -n "${RUNDR_SIGN_ID:-}" ]; then codesign --verify --strict "$app"; fi
    if [ -n "${RUNDR_SIGN_ID:-}" ] && [ -n "${RUNDR_NOTARY_PROFILE:-}" ]; then
        ditto -c -k --keepParent "$app" "$work/app.zip"
        notarise "$work/app.zip" "$app" # the app by itself too: it is dragged out of the image, and may be opened first with no network
    fi
    # What the updater downloads: the same app, with Apple's ticket on it when there is one.
    COPYFILE_DISABLE=1 tar -C "$work/image" -cf - rundr.app | zstd -q -19 -T0 -f -o "dist/$name.tar.zst"
    ln -s /Applications "$work/image/Applications"
    hdiutil create -quiet -ov -volname rundr -srcfolder "$work/image" -format UDZO "$out"
    if [ -n "${RUNDR_SIGN_ID:-}" ]; then codesign --force --timestamp --sign "$RUNDR_SIGN_ID" "$out"; fi
    if [ -n "${RUNDR_SIGN_ID:-}" ] && [ -n "${RUNDR_NOTARY_PROFILE:-}" ]; then
        notarise "$out" "$out"
        spctl --assess --type open --context context:primary-signature "$out"
    else
        echo "package: not notarised (RUNDR_SIGN_ID and RUNDR_NOTARY_PROFILE): macOS stops others from opening it" >&2
    fi
fi
echo "package: $out ($(du -h "$out" | cut -f1 | tr -d ' '))"
