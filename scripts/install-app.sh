#!/usr/bin/env bash
# Builds rundr and installs it as an application of this computer, with its name and icon.
#
#   scripts/install-app.sh [--binary PATH] [--to DIR] [--mac | --linux]
#
# macOS: `~/Applications/rundr.app`. Only a program inside an app bundle may post notifications of its own: from a bare binary they are Script Editor's, and a press opens Script Editor. The bundle is
#        signed for this computer only (`codesign --sign -`); RUNDR_SIGN_ID names a certificate to sign with instead (then with the hardened runtime and a timestamp, as notarising asks).
# Linux: `~/.local/share/applications/rundr.desktop` and its icon, starting the binary where it was built. The window's app id is `rundr`, so docks and the notification server find the icon by it.
#
# --binary PATH   install this binary; do not build
# --to DIR        the folder instead of `~/Applications` or `~/.local/share`
# --notices FILE  put this file (the licences of what is built in) in the bundle's Resources (`scripts/package.sh`)
# --mac, --linux  lay out that system's files on another one (to look at them: a bundle made off a Mac is not signed)
#
# It never starts or stops rundr: a running one goes on with the build it has until it is quit.
set -eu
cd "$(dirname "${BASH_SOURCE[0]}")/.."
id=dev.rundr.app
die() { echo "install-app: $1" >&2; exit "${2:-1}"; }
binary='' to='' notices='' system=linux
[ "$(uname -s)" = Darwin ] && system=mac
while [ $# -gt 0 ]; do
    case $1 in
        --binary) [ $# -ge 2 ] || die "--binary needs a path" 2; binary=$2; shift ;;
        --to) [ $# -ge 2 ] || die "--to needs a folder" 2; to=$2; shift ;;
        --notices) [ $# -ge 2 ] || die "--notices needs a file" 2; notices=$2; shift ;;
        --mac) system=mac ;;
        --linux) system=linux ;;
        *) die "unknown option $1 (see the top of this file)" 2 ;;
    esac
    shift
done
if [ -z "$binary" ]; then
    CARGO_INCREMENTAL=0 cargo build --release -p rundr
    binary=${CARGO_TARGET_DIR:-target}/release/rundr
fi
[ -f "$binary" ] && [ -x "$binary" ] || die "no program at $binary"
binary=$(cd "$(dirname "$binary")" && pwd)/$(basename "$binary")
icons=app/assets/app-icon

if [ "$system" = linux ]; then
    to=${to:-${XDG_DATA_HOME:-$HOME/.local/share}}
    mkdir -p "$to/applications" "$to/icons/hicolor/512x512/apps" "$to/icons/hicolor/scalable/apps"
    cp "$icons/rundr.png" "$to/icons/hicolor/512x512/apps/rundr.png"
    cp "$icons/rundr.svg" "$to/icons/hicolor/scalable/apps/rundr.svg"
    # A quoted Exec word: the entry format escapes \ " ` $ inside it, and % is a field code.
    # shellcheck disable=SC2016
    exec_word=$(printf '%s' "$binary" | sed -e 's/[\\"`$]/\\\\&/g' -e 's/%/%%/g')
    printf '%s\n' '[Desktop Entry]' 'Type=Application' 'Name=rundr' 'Comment=Agents, terminals and their changes' "Exec=\"$exec_word\"" 'Icon=rundr' 'Terminal=false' \
        'Categories=Development;' 'StartupWMClass=rundr' >"$to/applications/rundr.desktop"
    echo "install-app: $to/applications/rundr.desktop starts $binary"
    exit 0
fi

to=${to:-$HOME/Applications}
app=$to/rundr.app
if [ -e "$app" ] && ! grep -qs "<string>$id</string>" "$app/Contents/Info.plist"; then die "$app is there and is not this rundr: move it away first"; fi
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' app/Cargo.toml | head -1)
mkdir -p "$to"
# Made beside its place and then moved in: a running program whose file is written over is killed by macOS.
new=$(mktemp -d "$to/.rundr-new.XXXXXX")
trap 'rm -rf "$new"' EXIT
mkdir -p "$new/rundr.app/Contents/MacOS" "$new/rundr.app/Contents/Resources"
cp "$binary" "$new/rundr.app/Contents/MacOS/rundr"
cp "$icons/rundr.icns" "$new/rundr.app/Contents/Resources/rundr.icns"
cp LICENSE "$new/rundr.app/Contents/Resources/LICENSE"
[ -z "$notices" ] || cp "$notices" "$new/rundr.app/Contents/Resources/THIRD_PARTY_LICENSES.txt"
cat >"$new/rundr.app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleDisplayName</key><string>rundr</string>
  <key>CFBundleExecutable</key><string>rundr</string>
  <key>CFBundleIconFile</key><string>rundr</string>
  <key>CFBundleIdentifier</key><string>$id</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>rundr</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
</dict>
</plist>
PLIST
if command -v codesign >/dev/null; then
    if [ -n "${RUNDR_SIGN_ID:-}" ]; then
        codesign --force --options runtime --timestamp --sign "$RUNDR_SIGN_ID" "$new/rundr.app"
    else
        codesign --force --sign - "$new/rundr.app"
    fi
else
    echo "install-app: no codesign here: the bundle is not signed, and macOS will not run it as it is" >&2
fi
[ ! -e "$app" ] || mv "$app" "$new/old.app"
mv "$new/rundr.app" "$app"
echo "install-app: $app is installed. Open it from Finder or Spotlight; macOS asks once whether rundr may send notifications"
