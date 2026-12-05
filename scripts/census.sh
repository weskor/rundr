#!/usr/bin/env bash
# The census: what the app's own element trees say, over every scene and story (or an area's), dark and light, at 1280x800. No picture is made: each is
# `rundr --scene NAME --theme T --at 2 --tree out.json`, headless. It counts, by scope (`all`, and each area of `rundr --list-areas`):
#   - text runs under 4.5:1 and under 3:1 on what is painted under them, for dark and for light (a text under a disabled control is counted apart: WCAG exempts it)
#   - distinct type styles and distinct weights in the scenes (stories and fallback families left out)
#   - kinds of pressable thing whose box is under 24 pt on a side
#   - kinds of pressable or editable thing the accessibility tree gives no name
#   - the framework's warnings
# and prints the report with the worst pairs (scene and the element's path). The counts are RATCHETS, kept for each area only (`all` is reported, not kept): scripts/guardrails/census.txt
# holds `area/metric | n`; a number may only fall, and a worse one fails. One that could be lowered is reported and fails only with --strict (the integrator's run). What was measured
# (the trees, the text runs) is a floor: it may not fall except with --update. A tree that is missing or does not parse fails the run. How the contrast is measured: scripts/census.mjs.
#
#   scripts/census.sh <area> [<area> ...]   the area's scenes and stories: seconds. Checks that area's lines of census.txt
#   scripts/census.sh --changed             the areas whose files the working tree's diff touches (`git diff HEAD` and untracked files; the table of `--areas`): what `scripts/test.sh gate`
#                                           and `changed` run. Nothing when no area's files changed
#   scripts/census.sh --all                 every scene and story (about 400 items, 800 trees): a minute and a half on 4 jobs. Checks each area's lines and reports the total
#   scripts/census.sh ... --update          rewrites the lines of the areas run with their lower numbers (their floors with what was measured), adds the ones that are not there, refuses a rise
#   scripts/census.sh ... --update --allow-raise   also writes a rise: only when the way of measuring changed (say so in the commit)
#   scripts/census.sh ... --strict          a number that could be lowered (or a floor that could be raised) fails too
#   scripts/census.sh --areas               the areas
# Options: --jobs N (default 4)   --no-build (use target/debug/rundr as it is)   -v (every pair and style)   --keep (leave the trees in the folder printed)   --no-ratchet (report only)   --runs=FILE (every text run as JSON)
#
# `scripts/test.sh gate` and `changed` run `--changed`; `scripts/test.sh census` is `--all --strict` (a merge). Headless like scripts/look.sh: a temp RUNDR_HOME for each render,
# RUNDR_NO_SOUND=1, RUNDR_NO_NOTIFY=1, the tripwire armed.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
root=$PWD

jobs=4 build=1 all=0 keep=0 list=0 changed=0
scopes=() pass=()
while [ $# -gt 0 ]; do
  case "$1" in
    -h | --help) sed -n '2,/^set -u/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; exit 0 ;;
    --all) all=1 ;;
    --areas) list=1 ;;
    --changed) changed=1 ;;
    --jobs) jobs=${2:?--jobs N}; shift ;;
    --no-build) build=0 ;;
    --keep) keep=1 ;;
    --update | --allow-raise | --strict | -v | --no-ratchet | --runs=*) pass+=("$1") ;;
    -*) echo "census: unknown option $1" >&2; exit 2 ;;
    *) scopes+=("$1") ;;
  esac
  shift
done

# shellcheck source=tripwire.sh
. scripts/tripwire.sh
trip=$(mktemp -d /var/tmp/rundr-tripwire.XXXXXX) || exit 2
out=$(mktemp -d /var/tmp/rundr-census.XXXXXX) || exit 2
cleanup() { rm -rf "$trip"; [ "$keep" = 1 ] || rm -rf "$out"; }
trap cleanup EXIT
tripwire_arm "$trip" || exit 2

bin=${RUNDR_BIN:-$root/target/debug/rundr}
if [ "$build" = 1 ] && [ -z "${RUNDR_BIN:-}" ]; then
  cargo build -q -p rundr --features dev ${LOOK_CARGO_ARGS:-} || { echo "census: the build failed" >&2; exit 2; }
fi
[ -x "$bin" ] || { echo "census: $bin is not built (cargo build -p rundr --features dev)" >&2; exit 2; }
if [ "$list" = 1 ]; then "$bin" --list-areas | cut -f1,2; exit 0; fi

# The perf area is the stress scenes (a diff of 10,000 lines, 5,000 files): fixtures for the frame budgets, not designs, so the census leaves them out; so is `frame-times`, which draws
# the clock's own milliseconds (two runs of the census would differ in its text).
areas_all=$("$bin" --list-areas | cut -f1 | grep -vx perf)
if [ "$changed" = 1 ]; then
  touched=$({ git diff HEAD --name-only; git ls-files -o --exclude-standard; } 2>/dev/null | sort -u)
  while IFS=$'\t' read -r a _ paths; do
    [ "$a" = perf ] && continue
    for pre in $paths; do
      if printf '%s\n' "$touched" | awk -v p="$pre" 'index($0, p) == 1 { found = 1 } END { exit !found }'; then
        scopes+=("$a")
        break
      fi
    done
  done < <("$bin" --list-areas)
  if [ ${#scopes[@]} -eq 0 ]; then
    echo "census: no area's files changed (scripts/census.sh --areas): nothing to measure"
    exit 0
  fi
  echo "census: the areas the diff touches: ${scopes[*]}" >&2
fi
if [ "$all" = 1 ]; then
  scopes=(all)
  while read -r a; do scopes+=("$a"); done <<<"$areas_all"
elif [ ${#scopes[@]} -eq 0 ]; then
  echo "census: name an area, or --all (scripts/census.sh --areas lists them)" >&2
  exit 2
fi

# area<TAB>kind<TAB>name for every item of the areas the scopes need; `all` is every item once.
: >"$out/areas.tsv"
items=$out/items
: >"$items"
for s in "${scopes[@]}"; do
  if [ "$s" = all ]; then
    "$bin" --list-area --all | grep -Ev '^scene (perf-|frame-times$)' >>"$items" || exit 2
  else
    lst=$("$bin" --list-area "$s" | grep -Ev '^scene (perf-|frame-times$)') || { echo "census: no area $s (scripts/census.sh --areas)" >&2; exit 2; }
    printf "%s\n" "$lst" | awk -v a="$s" '{ print a "\t" $1 "\t" $2 }' >>"$out/areas.tsv"
    printf "%s\n" "$lst" >>"$items"
  fi
done
sort -u "$items" -o "$items"

render_one() {
  # $1 kind, $2 name, $3 theme; env: bin out
  local kind=$1 name=$2 t=$3 home flag size=1280x800 suffix=
  # `t` of `dark860` is the narrow tree (860 pt wide, 700 high), which only the covered-controls count reads.
  case "$t" in *860) size=860x700 suffix=@860 t=${t%860} ;; esac
  home=$(mktemp -d /var/tmp/rundr-census-home.XXXXXX) || return 1
  case "$kind" in story) flag=--story ;; *) flag=--scene ;; esac
  RUNDR_HOME=$home RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 timeout 60 "$bin" $flag "$name" --theme "$t" --size "$size" --at 2 --tree "$out/trees/$kind@${name//[\/ ]/_}@$t$suffix.json" >/dev/null 2>&1 || echo "FAILED $kind $name $t"
  rm -rf "$home"
}
export -f render_one
export bin out
mkdir -p "$out/trees"
start=$(date +%s)
failures=$(while read -r kind name; do for t in dark light dark860; do printf '%s %s %s\n' "$kind" "$name" "$t"; done; done <"$items" | xargs -P "$jobs" -L 1 bash -c 'render_one "$@"' _)
made=$(ls "$out/trees" | wc -l)
echo "census: $made trees in $(($(date +%s) - start)) s" >&2
[ -z "$failures" ] || { printf '%s\n' "$failures" >&2; echo "census: some trees failed" >&2; exit 2; }
want=$(($(wc -l <"$items") * 3))
[ "$made" -eq "$want" ] || { echo "census: $made trees were written, $want were asked for: a render that writes no tree is a loss, not a smaller number" >&2; exit 2; }

rc=0
node scripts/census.mjs "$out/trees" "$out/areas.tsv" "${scopes[@]}" ${pass[@]+"${pass[@]}"} || rc=$?
if [ -n "$(tripwire_hits)" ]; then
  tripwire_report "census"
  echo "census: a render tried to start a real agent or forge tool (named above)" >&2
  exit 1
fi
[ "$keep" = 0 ] || echo "census: trees in $out/trees" >&2
exit "$rc"
