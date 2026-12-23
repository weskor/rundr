#!/usr/bin/env bash
# Renders what an area of the window looks like, headless, so a UI change is checked by looking at it. This is the documented way to check one (docs/development.md, "Checking a change").
# The scenes, poses and stories of an area (`rundr --list-areas`, the tables in app/src/scenes/areas.rs and crates/rundr-kernel/src/areas.rs) are drawn dark and light at 1280x800 into a folder under /var/tmp, with an
# index.md that lists every image; the path of the folder is the last line printed.
#   scripts/look.sh --watch <area>          (or --all, --changed) renders once, then again each time a file of the working tree changes (`git diff` and untracked files, polled each second, a
#                                           save settled for a second): one build and one render at a time, and each pass prints which renders changed since the last, by comparing their bytes.
#                                           The folder (--out, else a new one under /var/tmp) keeps the latest of every render, so one image viewer open on it shows the result. Ctrl-C stops it
#
#   scripts/look.sh <area> [<area> ...]     shell, changes, walkthrough, files, settings, automations, dialogs, terminal, ... (scripts/look.sh --areas)
#   scripts/look.sh --all                   every scene and every story
#   scripts/look.sh --changed               the areas whose files `git diff --name-only` (and the untracked files) name
#   scripts/look.sh --areas                 the areas, with the paths that select them
#
# Options:  --theme dark|light|both (default both)   --size WxH (default 1280x800)   --at SECONDS (default 2)   --out DIR (default a new /var/tmp/rundr-look.*)
#           --jobs N (default 4)   --no-build (use target/debug/rundr as it is)
#   scripts/look.sh --film <pose> [<pose> ...] [--times 0,50,100,...] [--theme ..] [--out DIR]
#                                           a FILM of each pose: the pose drawn at each time (milliseconds, default 0,50,100,150,250,400,800,1200) after its LAST input, one strip per pose and theme
#                                           (film-<pose>-<theme>.png): the frames side by side, each cropped to the box where the frames differ from the same scene with no input (`--pose-bare`) plus 40 pt, the time under
#                                           each; index.md lists them. The runner's own clock sets the times (`rundr --pose NAME --pose-after MS`), never the wall's: the same film twice is the same bytes.
#                                           A pose's `Wait(ms)` step puts time between two of its inputs (a key pressed once a tooltip is open). Poses: `scripts/look.sh --areas`, then `rundr --list-area AREA`.
# A pose (`pose scene@label`, a scene plus input by element key: hover, focus, a menu open) is rendered the same way, as `rundr --pose NAME`, with the pointer drawn where its script left it (scripts/pose-pointer.mjs)
# and keys as keycaps; a pose that says where the keyboard must be fails when the tree says another place (scripts/pose-check.mjs).
# Each render is its own process with its own temporary RUNDR_HOME, RUNDR_NO_SOUND=1 and RUNDR_NO_NOTIFY=1: nothing is written outside the output folder and the temp homes,
# no window opens, no core is reached. A failed render is listed in index.md and makes the exit status 1.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
root=$PWD
# shellcheck source=cargo-env.sh
. scripts/cargo-env.sh

# --watch: the same command again each time a file of the working tree changes (below). Handled first, so a pass is just this script without --watch.
watch=0 pass_args=() out_arg=""
while [ $# -gt 0 ]; do
  case "$1" in
    --watch) watch=1 ;;
    --out) out_arg=${2:?--out DIR}; shift ;;
    *) pass_args+=("$1") ;;
  esac
  shift
done
if [ "$watch" = 1 ]; then
  case " ${pass_args[*]:-} " in *" --areas "* | *" -h "* | *" --help "*) echo "look: --watch renders; it does not go with --areas or --help" >&2; exit 2 ;; esac
  [ ${#pass_args[@]} -gt 0 ] || { echo "look: --watch needs an area (scripts/look.sh --areas), --all or --changed" >&2; exit 2; }
  out=${out_arg:-$(mktemp -d /var/tmp/rundr-look.XXXXXX)} || exit 2
  mkdir -p "$out"
  wk=$(mktemp -d /var/tmp/rundr-look-watch.XXXXXX) || exit 2
  trap 'rm -rf "$wk"; exit 0' EXIT INT TERM
  # What the working tree is: the changed and untracked files, each with its modification time and size. A signature unchanged for a second means a save has finished.
  sig() {
    { git diff --name-only HEAD; git ls-files --others --exclude-standard; } 2>/dev/null | sort -u | while IFS= read -r f; do
      [ -e "$f" ] && { stat -c '%n %Y %s' "$f" 2>/dev/null || stat -f '%N %m %z' "$f"; } || echo "$f gone"
    done | cksum
  }
  echo "look: watching the working tree every second (Ctrl-C stops); renders in $out" >&2
  last="" n=0
  while :; do
    s=$(sig)
    if [ "$s" != "$last" ]; then
      while :; do sleep 1; s2=$(sig); [ "$s2" = "$s" ] && break; s=$s2; done
      last=$s
      n=$((n + 1))
      pass=$wk/pass$n
      echo "look: pass $n at $(date +%H:%M:%S): building and rendering" >&2
      if bash "$0" ${pass_args[@]+"${pass_args[@]}"} --out "$pass" >/dev/null; then ok=1; else ok=0; fi
      # Which renders are not what the last pass left: compared by their bytes, and only those are replaced.
      changed=() same=0 total=0
      for f in "$pass"/*.png; do
        [ -e "$f" ] || continue
        b=${f##*/}
        total=$((total + 1))
        if [ -f "$out/$b" ] && cmp -s "$f" "$out/$b"; then
          same=$((same + 1))
        else
          if [ -f "$out/$b" ]; then changed+=("changed  $out/$b"); else changed+=("new      $out/$b"); fi
          mv -f "$f" "$out/$b"
        fi
      done
      [ ! -f "$pass/index.md" ] || cp -f "$pass/index.md" "$out/index.md"
      rm -rf "$pass"
      if [ "$total" = 0 ]; then
        echo "look: pass $n drew nothing (the build failed, or no area covers the change: the messages are above); waiting for the next change" >&2
      else
        [ "$ok" = 1 ] || echo "look: pass $n: some renders failed (index.md lists them)" >&2
        if [ ${#changed[@]} -eq 0 ]; then
          echo "look: pass $n: no render changed ($same of $total identical)" >&2
        else
          echo "look: pass $n: ${#changed[@]} of $total renders changed:" >&2
          printf '  %s\n' "${changed[@]}" >&2
        fi
      fi
      last=$(sig)
    fi
    sleep 1
  done
fi
set -- ${pass_args[@]+"${pass_args[@]}"} ${out_arg:+--out "$out_arg"}

theme=both size=1280x800 at=2 out="" jobs=4 build=1 all=0 changed=0 list=0 film=0 times=0,50,100,150,250,400,800,1200
areas=()
while [ $# -gt 0 ]; do
  case "$1" in
    -h | --help) sed -n '2,/^set -u/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; exit 0 ;;
    --all) all=1 ;;
    --film) film=1 ;;
    --times) times=${2:?--times MS,MS,...}; shift ;;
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
# shellcheck source=headless-env.sh
. scripts/headless-env.sh
trip=$(mktemp -d /var/tmp/rundr-tripwire.XXXXXX) || exit 2
trap 'rm -rf "$trip"' EXIT
tripwire_arm "$trip" || exit 2

bin=${RUNDR_BIN:-$root/target/debug/rundr}
if [ "$build" = 1 ] && [ -z "${RUNDR_BIN:-}" ]; then
  cargo build -q -p rundr --features dev ${LOOK_CARGO_ARGS:-} || { echo "look: the build failed" >&2; exit 2; }
fi
[ -x "$bin" ] || { echo "look: $bin is not built (cargo build -p rundr --features dev)" >&2; exit 2; }

# --film: every pose of the arguments, every theme, at every time: one strip each (scripts/film-strip.mjs).
render_film() {
  # $1 pose, $2 theme; env: bin size out root times
  local pose=$1 t=$2 home n frames=() bares=() tabs=() ms file="film-${1/@/-}-$2"
  home=$(mktemp -d /var/tmp/rundr-look-home.XXXXXX) || return 1
  : >"$out/.log-$file"
  if n=$(RUNDR_BIN=$bin "$root/scripts/pose-tabs.sh" "$pose" --theme "$t" 2>>"$out/.log-$file"); then
    [ -z "$n" ] || tabs=(--pose-tabs "$n")
    for ms in ${times//,/ }; do
      frame="$home/frame-$ms.png"
      RUNDR_HOME=$home RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 "$bin" --pose "$pose" --pose-after "$ms" --theme "$t" --size "$size" --snap "$frame" --tree "$home/tree.json" "${tabs[@]}" >>"$out/.log-$file" 2>&1 \
        && node "$root/scripts/pose-pointer.mjs" "$frame" "$home/tree.json" "$home/pose-script.json" >>"$out/.log-$file" 2>&1 || { echo "FAIL film $pose $t"; rm -rf "$home"; return; }
      frames+=("$frame")
      bare="$home/bare-$ms.png"
      RUNDR_HOME=$home RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 "$bin" --pose "$pose" --pose-after "$ms" --pose-bare --theme "$t" --size "$size" --snap "$bare" "${tabs[@]}" >>"$out/.log-$file" 2>&1 || { echo "FAIL film $pose $t"; rm -rf "$home"; return; }
      bares+=("$bare")
    done
    # The input must have landed: the last frame is held to what the pose expects (scripts/pose-check.mjs), as a still is.
    if node "$root/scripts/pose-check.mjs" "$home/tree.json" "$home/pose-expect.json" >>"$out/.log-$file" 2>&1 \
      && node "$root/scripts/film-strip.mjs" "$out/$file.png" "$home/tree.json" "$times" "${frames[@]}" -- "${bares[@]}" >>"$out/.log-$file" 2>&1; then
      rm -f "$out/.log-$file"
      echo "ok film $pose $t"
    else
      echo "FAIL film $pose $t"
    fi
  else
    echo "FAIL film $pose $t"
  fi
  rm -rf "$home"
}
if [ "$film" = 1 ]; then
  [ ${#areas[@]} -gt 0 ] || { echo "look: --film needs poses (scene@label; rundr --list-area AREA lists them)" >&2; exit 2; }
  case "$times" in *[!0-9,]* | "") echo "look: --times is milliseconds, as 0,100,400" >&2; exit 2 ;; esac
  [ -n "$out" ] || out=$(mktemp -d /var/tmp/rundr-look.XXXXXX)
  mkdir -p "$out"
  export -f render_film
  export bin size out root times
  [ "$theme" = both ] && themes="dark light" || themes=$theme
  results=$(for p in "${areas[@]}"; do for t in $themes; do printf '%s %s\n' "$p" "$t"; done; done | xargs -P "$jobs" -L 1 bash -c 'render_film "$@"' _) || true
  failed=$(printf '%s\n' "$results" | grep -c '^FAIL' || true)
  {
    echo "# look --film: ${areas[*]} ($size, $theme; ms after the last input: $times)"
    echo
    printf '%s\n' "$results" | sort -k3,3 -k4,4 | while read -r status _ pose t; do
      f="film-${pose/@/-}-$t"
      if [ "$status" = ok ]; then echo "- $pose ($t): [$f.png]($f.png)"; else echo "- $pose ($t): FAILED, see .log-$f"; fi
    done
  } >"$out/index.md"
  total=$(printf '%s\n' "$results" | grep -c . || true)
  echo "look: $((total - failed)) of $total films, $failed failed; index $out/index.md" >&2
  echo "$out"
  if [ -n "$(tripwire_hits)" ]; then tripwire_report "film"; echo "look: a render tried to start a real agent or forge tool (named above)" >&2; exit 1; fi
  [ "$failed" = 0 ]
  exit
fi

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
  case "$kind" in story) flag=--story ;; pose) flag=--pose ;; *) flag=--scene ;; esac
  # A pose is also written as a tree, which says where its pointer ended; the pointer is drawn into the render (a still of a hover must show where the pointer is).
  local tree=() tabs=() log="$out/.log-$kind-$name-$t"
  : >"$log"
  [ "$kind" != pose ] || tree=(--tree "$home/tree.json")
  # A pose's `Focus` step has no declared count: the runner finds it (scripts/pose-tabs.sh), and a pose whose key the keyboard never reaches fails here.
  if [ "$kind" = pose ]; then
    n=$(RUNDR_BIN=$bin "$root/scripts/pose-tabs.sh" "$name" --theme "$t" 2>>"$log") || { echo "FAIL $kind $name $t"; rm -rf "$home"; return; }
    [ -z "$n" ] || tabs=(--pose-tabs "$n")
  fi
  if RUNDR_HOME=$home RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 "$bin" $flag "$name" --theme "$t" --size "$size" --at "$at" --snap "$out/$kind-$name-$t.png" "${tree[@]}" "${tabs[@]}" >>"$log" 2>&1 \
    && { [ "$kind" != pose ] || { node "$root/scripts/pose-check.mjs" "$home/tree.json" "$home/pose-expect.json" && node "$root/scripts/pose-pointer.mjs" "$out/$kind-$name-$t.png" "$home/tree.json" "$home/pose-script.json"; } >>"$out/.log-$kind-$name-$t" 2>&1; }; then
    rm -f "$out/.log-$kind-$name-$t"
    echo "ok $kind $name $t"
  else
    echo "FAIL $kind $name $t"
  fi
  rm -rf "$home"
}
export -f render_one
export bin size at out root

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
