#!/usr/bin/env bash
# Draws the app's icon files from `app/assets/app-icon/rundr.svg`: `rundr.icns` (the Mac's) and `rundr.png` (512 px, a Linux launcher's); the 16 px size is
# `rundr-small.svg`, the same bull without its ear and with a plain eye, which the full drawing blurs at that size. Run it after a change to the SVG and commit them all.
# Needs `rsvg-convert` (librsvg) and `python3`; an .icns is a list of PNGs, so no Mac is needed.
set -eu
cd "$(dirname "${BASH_SOURCE[0]}")/../app/assets/app-icon"
tmp=$(mktemp -d /var/tmp/rundr-icon.XXXXXX)
trap 'rm -rf "$tmp"' EXIT
rsvg-convert -w 16 -h 16 rundr-small.svg -o "$tmp/16.png"
for px in 32 64 128 256 512 1024; do rsvg-convert -w "$px" -h "$px" rundr.svg -o "$tmp/$px.png"; done
cp "$tmp/512.png" rundr.png
python3 - "$tmp" rundr.icns <<'PY'
import pathlib, struct, sys
kinds = [("icp4", 16), ("icp5", 32), ("ic11", 32), ("ic12", 64), ("ic07", 128), ("ic13", 256), ("ic08", 256), ("ic14", 512), ("ic09", 512), ("ic10", 1024)]
body = b""
for kind, px in kinds:
    png = pathlib.Path(sys.argv[1], f"{px}.png").read_bytes()
    body += kind.encode() + struct.pack(">I", len(png) + 8) + png
pathlib.Path(sys.argv[2]).write_bytes(b"icns" + struct.pack(">I", len(body) + 8) + body)
PY
echo "app-icon: rundr.icns and rundr.png are drawn"
