#!/usr/bin/env bash
# The census: what the app's own element trees say, over every scene and story (or an area's), dark and light, at 1280x800. No picture is made: each is
# `rundr --scene NAME --theme T --at 2 --tree out.json`, headless. It counts, by scope (`all`, and each area of `rundr --list-areas`):
#   - text runs under 4.5:1 and under 3:1 on what is painted under them, for dark and for light (a text under a disabled control is counted apart: WCAG exempts it)
#   - distinct type styles and distinct weights in the scenes (stories and fallback families left out)
#   - kinds of pressable thing whose box is under 24 pt on a side
#   - kinds of pressable or editable thing the accessibility tree gives no name
#   - the framework's warnings, and apart from them the places where its layout says content is wider than its box (`layout-overflows`)
# The POSES of an area (`rundr --list-area` prints them as `pose scene@label`: a scene plus input by element key, `crates/rundr-kernel/src/poses.rs`) are rendered the same way (`rundr --pose NAME`) and measured apart,
# in `pose-` lines of their own (so the scenes' numbers do not move): the same text, small-target, cover and name counts of their trees, and `pose-focus-unseen`: a pose in which the keyboard's visible focus
# is on an element with no indicator a person can see (the pose is drawn again with the window not in front, and without the steps that move the keyboard, and the pixels within 4 pt of the element
# must differ: scripts/census-focus.mjs). A pose that says where the keyboard must be (`Focus`) fails the run when the tree says another place (scripts/pose-check.mjs). A pose has a tree at 860 pt wide only where
# the elements it names are on screen there (the run says how many are not).
# and prints the report with the worst pairs (scene and the element's path). The counts are RATCHETS, kept for each area only (`all` is reported, not kept): scripts/guardrails/census.txt
# holds `area/metric | n`; a number may only fall, and a worse one fails. One that could be lowered is reported and fails only with --strict (the integrator's run). What was measured
# (the trees, the text runs) is a floor: it may not fall except with --update. A tree that is missing or does not parse fails the run. How the contrast is measured: scripts/census.mjs.
#
#   scripts/census.sh <area> [<area> ...]   the area's scenes and stories: seconds. Checks that area's lines of census.txt
#   scripts/census.sh --changed             the areas whose files the working tree's diff touches (`git diff HEAD` and untracked files; the table of `--areas`), each in full (scenes, stories, poses): what
#                                           `scripts/test.sh changed` runs. Quick on purpose, and blind to what a change does in the scenes of other areas. Nothing when no area's files changed
#   scripts/census.sh --branch              everything the branch adds, committed or not (the diff against `git merge-base HEAD origin/main`, $RUNDR_RATCHET_BASE in its place when set): what
#                                           `scripts/test.sh gate` runs, so that a commit is measured before it is pushed and not only an edit before it is committed. The areas the diff touches are
#                                           measured in full; when it also changes what the binary draws or how the census counts (`crates/`, `app/`, `vendor/`, `Cargo.toml`, `Cargo.lock`, `scripts/census*`,
#                                           `scripts/guardrails/census.txt`) the SCENES AND STORIES of every other area are measured too, not their poses (their `pose-` lines are not checked, called fallen
#                                           or rewritten): a change to the review feature draws in the scenes of `shell`. A diff of docs or of other scripts measures nothing more. scripts/census-scope.mjs chooses
#                                           and says which rule applied; the line `census: the areas the diff touches, in full: ...` names both lists. The poses of an untouched area are not seen
#   scripts/census.sh --all                 every scene, story and pose (about 640 items, 1,900 trees): four minutes on 8 jobs. Checks each area's lines and reports the total
#   scripts/census.sh ... --update          rewrites the lines of the areas run with their lower numbers (their floors with what was measured), adds the ones that are not there, refuses a rise
#   scripts/census.sh ... --update --allow-raise   also writes a rise: only when the way of measuring changed (say so in the commit)
#   scripts/census.sh ... --strict          a number that could be lowered (or a floor that could be raised) fails too
#   scripts/census.sh --areas               the areas
# Options: --jobs N (default 4)   --no-build (use target/debug/rundr as it is)   -v (every pair and style)   --keep (leave the trees in the folder printed)   --no-ratchet (report only)   --runs=FILE (every text run as JSON)
#
# `scripts/test.sh gate` runs `--branch` (`--all` when the branch changes `Cargo.lock`), `changed` runs `--changed`; `scripts/test.sh census` is `--all --strict` (a merge). Headless like scripts/look.sh: a temp RUNDR_HOME for each render,
# RUNDR_NO_SOUND=1, RUNDR_NO_NOTIFY=1, the tripwire armed.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
root=$PWD
# shellcheck source=cargo-env.sh
. scripts/cargo-env.sh

jobs=4 build=1 all=0 keep=0 list=0 changed=0 branch=0 from=HEAD
scopes=() pass=()
while [ $# -gt 0 ]; do
  case "$1" in
    -h | --help) sed -n '2,/^set -u/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; exit 0 ;;
    --all) all=1 ;;
    --areas) list=1 ;;
    --changed) changed=1 ;;
    --branch) changed=1 branch=1; from=$(git merge-base HEAD "${RUNDR_RATCHET_BASE:-origin/main}" 2>/dev/null || echo HEAD) ;;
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
# shellcheck source=headless-env.sh
. scripts/headless-env.sh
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
scenes_only=()
if [ "$changed" = 1 ]; then
  touched=$({ git diff "$from" --name-only; git ls-files -o --exclude-standard; } 2>/dev/null | sort -u)
  # scripts/census-scope.mjs chooses: the areas the files touch in full and, for --branch, the scenes and stories of the others (what the diff can change in their trees).
  "$bin" --list-areas >"$out/list-areas.tsv"
  choice=$(printf '%s\n' "$touched" | node scripts/census-scope.mjs "$out/list-areas.tsv" $([ "$branch" = 1 ] && echo --branch)) || { echo "census: scripts/census-scope.mjs failed" >&2; exit 2; }
  full=()
  while IFS=$'\t' read -r kind v; do
    case "$kind" in full) full+=("$v") ;; scenes) scenes_only+=("$v") ;; rule) rule=$v ;; esac
  done <<<"$choice"
  scopes=(${full[@]+"${full[@]}"} ${scenes_only[@]+"${scenes_only[@]}"})
  if [ ${#scopes[@]} -eq 0 ]; then
    echo "census: no area's files changed (scripts/census.sh --areas): nothing to measure ($rule)"
    exit 0
  fi
  if [ ${#scenes_only[@]} -eq 0 ]; then
    echo "census: the areas the diff touches: ${full[*]} ($rule)" >&2
  else
    echo "census: the areas the diff touches, in full: ${full[*]:-none}; and the scenes and stories (not the poses) of the other ${#scenes_only[@]} areas ($rule)" >&2
  fi
  [ ${#scenes_only[@]} -eq 0 ] || pass+=("--scenes-only=$(IFS=,; echo "${scenes_only[*]}")")
fi
if [ "$all" = 1 ]; then
  scopes=(all)
  while read -r a; do scopes+=("$a"); done <<<"$areas_all"
  echo "census: every area, in full (scenes, stories and poses)" >&2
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
    # An area measured by its scenes only (--branch, the areas the diff does not touch) leaves its poses out: they are rendered most often and cost the most.
    case " ${scenes_only[*]:-} " in *" $s "*) lst=$(printf '%s\n' "$lst" | grep -v '^pose ' || true) ;; esac
    [ -n "$lst" ] || continue
    printf "%s\n" "$lst" | awk -v a="$s" '{ print a "\t" $1 "\t" $2 }' >>"$out/areas.tsv"
    printf "%s\n" "$lst" >>"$items"
  fi
done
sort -u "$items" -o "$items"

render_one() {
  # $1 kind, $2 name, $3 theme; env: bin out
  local kind=$1 name=$2 t=$3 home flag size=1280x800 suffix= snap=() file
  # `t` of `dark860` is the narrow tree (860 pt wide, 700 high), which only the covered-controls count reads.
  case "$t" in *860) size=860x700 suffix=@860 t=${t%860} ;; esac
  home=$(mktemp -d /var/tmp/rundr-census-home.XXXXXX) || return 1
  file=${name//[\/ ]/_}
  file=${file//@/+}
  # A pose is rendered once more (its image, for `focus-unseen`, dark and light) and its `--at` is its own (the rewrite of `--pose`).
  case "$kind" in story) flag=--story ;; pose) flag=--pose; [ -n "$suffix" ] || snap=(--snap "$out/shown/$file@$t.png") ;; *) flag=--scene ;; esac
  local tabs=(); [ "$kind" != pose ] || [ ! -s "$out/tabs/$file" ] || tabs=(--pose-tabs "$(cat "$out/tabs/$file")")
  RUNDR_HOME=$home RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 timeout 60 "$bin" $flag "$name" --theme "$t" --size "$size" --at 2 --tree "$out/trees/$kind@$file@$t$suffix.json" "${snap[@]}" "${tabs[@]}" >"$home/log" 2>&1 || {
    # At 860 pt the window is narrow (its sidebar is a drawer): an element a pose names may not be on screen there. That pose has no narrow tree, and the run says which: only when its log says the key is
    # not on screen (rune's `no element with key` or `is not shown`); a crash, a timeout or any other failure fails the run.
    if [ "$kind" = pose ] && [ -n "$suffix" ] && grep -Eq 'no element with key|is not shown' "$home/log"; then : >"$out/skipped/$file@$t"; rm -f "$out/trees/$kind@$file@$t$suffix.json"; else echo "FAILED $kind $name $t: $(tail -n 2 "$home/log" | tr '\n' ' ')"; fi
  }
  # A pose that says where the keyboard must be is checked against its tree (scripts/pose-check.mjs): a stale Tab count fails the run.
  if [ "$kind" = pose ] && [ -z "$suffix" ] && ! why=$(node scripts/pose-check.mjs "$out/trees/$kind@$file@$t.json" "$home/pose-expect.json" 2>&1); then echo "FAILED pose $name $t: $why"; fi
  rm -rf "$home"
}
# The same pose with the window not in front (no focus ring is drawn): $1 the pose's name as in its tree file (`scene+label`), $2 theme.
blur_one() {
  local home name=${1/+/@} tabs=()
  [ ! -s "$out/tabs/$1" ] || tabs=(--pose-tabs "$(cat "$out/tabs/$1")")
  home=$(mktemp -d /var/tmp/rundr-census-home.XXXXXX) || return 1
  RUNDR_HOME=$home RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 timeout 60 "$bin" --pose "$name" "${tabs[@]}" --pose-blur --theme "$2" --size 1280x800 --snap "$out/blurred/$1@$2.png" >/dev/null 2>&1 || echo "FAILED blur $name $2"
  rm -rf "$home"
}
# The same, without the steps that move the keyboard (for a lit menu row, which stays lit in a window that is not in front): into plain/.
plain_one() {
  local home name=${1/+/@} tabs=()
  [ ! -s "$out/tabs/$1" ] || tabs=(--pose-tabs "$(cat "$out/tabs/$1")")
  home=$(mktemp -d /var/tmp/rundr-census-home.XXXXXX) || return 1
  RUNDR_HOME=$home RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 timeout 60 "$bin" --pose "$name" "${tabs[@]}" --pose-nofocus --theme "$2" --size 1280x800 --snap "$out/plain/$1@$2.png" >/dev/null 2>&1 || echo "FAILED plain $name $2"
  rm -rf "$home"
}
# How many Tabs the `Focus` step of a pose takes (scripts/pose-tabs.sh: the runner presses Tab until the key has the keyboard): one probe a pose, kept in tabs/ (empty: no Focus step) for its renders.
tabs_one() {
  local name=$1 file=${1//[\/ ]/_} n
  file=${file//@/+}
  n=$(RUNDR_BIN=$bin "$root/scripts/pose-tabs.sh" "$name" 2>&1) || { echo "FAILED tabs $name: $n"; return 0; }
  printf '%s' "$n" >"$out/tabs/$file"
}
export -f render_one blur_one plain_one tabs_one
export bin out root
mkdir -p "$out/trees" "$out/shown" "$out/blurred" "$out/plain" "$out/skipped" "$out/tabs"
start=$(date +%s)
failures=$(grep '^pose ' "$items" | awk '{ print $2 }' | xargs -P "$jobs" -L 1 bash -c 'tabs_one "$@"' _)
[ -n "$failures" ] || failures=$(while read -r kind name; do for t in dark light dark860; do printf '%s %s %s\n' "$kind" "$name" "$t"; done; done <"$items" | xargs -P "$jobs" -L 1 bash -c 'render_one "$@"' _)
made=$(ls "$out/trees" | wc -l)
if [ -z "$failures" ] && [ -n "$(ls "$out/shown")" ]; then
  # focus-unseen: the poses that leave the keyboard visibly on an element are drawn again without the window's keyboard, and the pixels round the element are compared (scripts/census-focus.mjs).
  plan=$(node scripts/census-focus.mjs plan "$out/trees" | tr '\t' ' ')
  [ -z "$plan" ] || failures=$(printf '%s\n' "$plan" | xargs -P "$jobs" -L 1 bash -c 'blur_one "$@"' _)
  if [ -z "$failures" ]; then
    again=$(node scripts/census-focus.mjs again "$out/trees" "$out/shown" "$out/blurred" | tr '\t' ' ')
    [ -z "$again" ] || failures=$(printf '%s\n' "$again" | xargs -P "$jobs" -L 1 bash -c 'plain_one "$@"' _)
  fi
  [ -n "$failures" ] || node scripts/census-focus.mjs check "$out/trees" "$out/shown" "$out/blurred" "$out/plain" || exit 2
fi
node scripts/census-focus.mjs tabs "$out/tabs" "$out/trees" || exit 2
echo "census: $made trees in $(($(date +%s) - start)) s" >&2
[ "$(ls "$out/skipped" | wc -l)" = 0 ] || { echo "census: $(ls "$out/skipped" | wc -l) poses have no tree at 860 pt wide (an element they name is not on screen in the narrow window):" >&2; ls "$out/skipped" | sed 's/^/census:   /' >&2; }
[ -z "$failures" ] || { printf '%s\n' "$failures" >&2; echo "census: some trees failed" >&2; exit 2; }
skipped=$(ls "$out/skipped" | wc -l)
want=$(($(wc -l <"$items") * 3 - skipped))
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
