#!/usr/bin/env bash
# How many Tabs the `Focus` step of a pose takes: `scripts/pose-tabs.sh POSE [--bin PATH] [--theme dark|light] [--size WxH]` prints the number (nothing for a pose with no `Focus` step) and fails, saying why,
# when the keyboard never reaches the key in `rundr_kernel::poses::TAB_CAP` Tabs. One headless run of the probe (`rundr --pose POSE --pose-probe`), a temp RUNDR_HOME, nothing else started.
# A render then takes the number as `--pose-tabs N`: scripts/look.sh and scripts/census.sh do.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
pose=${1:?pose name, scene@label}; shift
bin=${RUNDR_BIN:-$PWD/target/debug/rundr} theme=dark size=1280x800
while [ $# -gt 0 ]; do
  case "$1" in --bin) bin=$2; shift ;; --theme) theme=$2; shift ;; --size) size=$2; shift ;; *) echo "pose-tabs: unknown option $1" >&2; exit 2 ;; esac
  shift
done
home=$(mktemp -d /var/tmp/rundr-pose-tabs.XXXXXX) || exit 2
trap 'rm -rf "$home"' EXIT
RUNDR_HOME=$home RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 timeout 120 "$bin" --pose "$pose" --pose-probe --theme "$theme" --size "$size" --tree "$home/probe.json" >"$home/log" 2>&1 || { echo "pose-tabs: the probe of $pose failed: $(tail -3 "$home/log")" >&2; exit 1; }
node scripts/pose-tabs.mjs "$home/probe.json" "$home/pose-expect.json" || { echo "pose-tabs: $pose" >&2; exit 1; }
