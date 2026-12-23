#!/usr/bin/env bash
# Draws the README's pictures (docs/images) from scenes, headless, dark and light. Run it when the window looks different: scripts/readme-images.sh
# The scenes are synthetic: no core, no forge, nobody's names. Needs ImageMagick (`magick`) for the .webp files.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
# shellcheck source=cargo-env.sh
. scripts/cargo-env.sh
# shellcheck source=headless-env.sh
. scripts/headless-env.sh
command -v magick >/dev/null || { echo "readme-images: needs ImageMagick (magick)" >&2; exit 2; }
cargo build -q -p rundr --features dev
work=$(mktemp -d /var/tmp/rundr-readme.XXXXXX)
trap 'rm -rf "$work"' EXIT
mkdir -p docs/images
# name in docs/images, scene, size, the side panel's width (empty: the scene's own)
while read -r name scene size panel; do
    for theme in dark light; do
        mkdir "$work/home"
        RUNDR_HOME=$work/home RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 ${panel:+env RUNDR_PANEL_W="$panel"} \
            target/debug/rundr --scene "$scene" --theme "$theme" --size "$size" --scale 2 --snap "$work/shot.png" >/dev/null 2>&1 || { echo "readme-images: $scene failed" >&2; exit 1; }
        rm -rf "$work/home"
        magick "$work/shot.png" -strip -define webp:lossless=true "docs/images/$name-$theme.webp"
    done
done <<'SHOTS'
window side-agents 1440x860 700
walkthrough change-read 1280x800
repositories repositories-merged 1280x800
automations automations 1280x800
SHOTS
du -ch docs/images/*.webp | tail -1
