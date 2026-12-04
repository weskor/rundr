#!/usr/bin/env bash
# Renders what an area of the window looks like, headless, so a UI change is checked by looking at it. This is the documented way to check one (README.md, "Checking a change").
# The scenes and stories of an area (`rundr --list-areas`, the table in app/src/scenes/areas.rs) are drawn dark and light at 1280x800 into a folder under /var/tmp, with an
# index.md that lists every image; the path of the folder is the last line printed.
#
#   scripts/look.sh <area> [<area> ...]     shell, changes, walkthrough, files, settings, automations, dialogs, terminal, ... (scripts/look.sh --areas)
#   scripts/look.sh --all                   every scene and every story
#   scripts/look.sh --changed               the areas whose files `git diff --name-only` (and the untracked files) name
#   scripts/look.sh --areas                 the areas, with the paths that select them
#
# Options:  --theme dark|light|both (default both)   --size WxH (default 1280x800)   --at SECONDS (default 2)   --out DIR (default a new /var/tmp/rundr-look.*)
#           --jobs N (default 4)   --no-build (use target/debug/rundr as it is)
# Each render is its own process with its own temporary RUNDR_HOME, RUNDR_NO_SOUND=1 and RUNDR_NO_NOTIFY=1: nothing is written outside the output folder and the temp homes,
# no window opens, no core is reached. A failed render is listed in index.md and makes the exit status 1.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
root=$PWD

theme=both size=1280x800 at=2 out="" jobs=4 build=1 all=0 changed=0 list=0
areas=()
while [ $# -gt 0 ]; do
  case "$1" in
    -h | --help) sed -n '2,/^set -u/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; exit 0 ;;
    --all) all=1 ;;
    --changed) changed=1 ;;
    --areas) list=1 ;;
    --theme) theme=${2:?--theme dark|light|both}; shift ;;
    --size) size=${2:?--size WxH}; shift ;;
    --at) at=${2:?--at SECONDS}; shift ;;
    --out) out=${2:?--out DIR}; shift ;;
    --jobs) jobs=${2:?--jobs N}; shift ;;
    --no-build) build=0 ;;
    -*) echo "look: unknown option $1" >&2; exit 2 ;;
    *) areas+=("$1") ;;
  esac
  shift
done
case "$theme" in dark | light | both) ;; *) echo "look: --theme is dark, light or both" >&2; exit 2 ;; esac
case "$size" in [0-9]*x[0-9]*) ;; *) echo "look: --size is WxH, as 1280x800" >&2; exit 2 ;; esac

# The tripwire (scripts/tripwire.sh): a `claude`, `omp`, `gh`, ... that logs and exits 97 is first on PATH for everything below; a non-empty log fails the run.
# shellcheck source=tripwire.sh
. scripts/tripwire.sh
trip=$(mktemp -d /var/tmp/rundr-tripwire.XXXXXX) || exit 2
trap 'rm -rf "$trip"' EXIT
tripwire_arm "$trip" || exit 2

bin=${RUNDR_BIN:-$root/target/debug/rundr}
if [ "$build" = 1 ] && [ -z "${RUNDR_BIN:-}" ]; then
  cargo build -q -p rundr --features dev ${LOOK_CARGO_ARGS:-} || { echo "look: the build failed" >&2; exit 2; }
fi
[ -x "$bin" ] || { echo "look: $bin is not built (cargo build -p rundr --features dev)" >&2; exit 2; }

if [ "$list" = 1 ]; then
  "$bin" --list-areas
  exit 0
fi

if [ "$changed" = 1 ]; then
  files=$( { git diff --name-only HEAD 2>/dev/null; git ls-files --others --exclude-standard 2>/dev/null; } | sort -u)
  if [ -z "$files" ]; then
    echo "look: nothing changed" >&2
    exit 0
  fi
  # `--list-areas` prints `area<TAB>path prefixes...`; an area is picked when a changed file starts with one of its prefixes.
  while IFS=$'\t' read -r name paths; do
    for p in $paths; do
      if printf '%s\n' "$files" | grep -q "^$p"; then areas+=("$name"); break; fi
    done
  done < <("$bin" --list-areas | cut -f1,3)
  if [ ${#areas[@]} -eq 0 ]; then
    echo "look: no changed file belongs to an area (scripts/look.sh --areas); nothing to look at" >&2
    exit 0
  fi
fi

if [ "$all" = 0 ] && [ ${#areas[@]} -eq 0 ]; then
  echo "look: name an area, or --all, or --changed (scripts/look.sh --areas lists them)" >&2
  exit 2
fi

# The items: `scene NAME` / `story NAME`, once each however many areas name them.
items=$(
  if [ "$all" = 1 ]; then
    "$bin" --list-area --all
  else
    for a in "${areas[@]}"; do "$bin" --list-area "$a" || exit 1; done
  fi | sort -u
) || { echo "look: unknown area (scripts/look.sh --areas)" >&2; exit 2; }
[ -n "$items" ] || { echo "look: no scenes for that area (scripts/look.sh --areas lists the areas)" >&2; exit 2; }

[ -n "$out" ] || out=$(mktemp -d /var/tmp/rundr-look.XXXXXX)
mkdir -p "$out"
case "$theme" in both) themes="dark light" ;; *) themes=$theme ;; esac

render_one() {
  # $1 kind, $2 name, $3 theme; env: bin size at out
  local kind=$1 name=$2 t=$3 home flag err
  home=$(mktemp -d /var/tmp/rundr-look-home.XXXXXX) || return 1
  case "$kind" in story) flag=--story ;; *) flag=--scene ;; esac
  if RUNDR_HOME=$home RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 "$bin" $flag "$name" --theme "$t" --size "$size" --at "$at" --snap "$out/$kind-$name-$t.png" >"$out/.log-$kind-$name-$t" 2>&1; then
    rm -f "$out/.log-$kind-$name-$t"
    echo "ok $kind $name $t"
  else
    echo "FAIL $kind $name $t"
  fi
  rm -rf "$home"
}
export -f render_one
export bin size at out

jobs_list=$(while read -r kind name; do for t in $themes; do printf '%s %s %s\n' "$kind" "$name" "$t"; done; done <<<"$items")
results=$(printf '%s\n' "$jobs_list" | xargs -P "$jobs" -L 1 bash -c 'render_one "$@"' _) || true

failed=$(printf '%s\n' "$results" | grep -c '^FAIL' || true)
{
  echo "# look: ${areas[*]:-all} ($size, $theme)"
  echo
  printf '%s\n' "$results" | sort -k2,2 -k3,3 -k4,4 | while read -r status kind name t; do
    if [ "$status" = ok ]; then echo "- $kind $name ($t): [$kind-$name-$t.png]($kind-$name-$t.png)"; else echo "- $kind $name ($t): FAILED, see .log-$kind-$name-$t"; fi
  done
} >"$out/index.md"

total=$(printf '%s\n' "$results" | grep -c . || true)
echo "look: $((total - failed)) of $total renders, $failed failed; index $out/index.md" >&2
echo "$out"
if [ -n "$(tripwire_hits)" ]; then
  tripwire_report "render"
  echo "look: a render tried to start a real agent or forge tool (named above)" >&2
  exit 1
fi
[ "$failed" = 0 ]
