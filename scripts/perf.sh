#!/usr/bin/env bash
# The frame budgets: every stress scene measured headless, and each number held against its budget. One command, one exit code.
#
#   scripts/perf.sh [options] [scene ...]     measure the stress scenes (all by default; `rundr --list-area --all | grep perf-`) and the startup, print the table, fail over budget
#
#   --no-build        use target/release/rundr as it is (otherwise `cargo build --release -p rundr --features dev`: the measurement is a developer build's)
#   --runs N          measure each scene N times (default 5). A frame costs the SECOND LOWEST of its N runs (the same script gives the same frames, a preemption or a cold cache only adds time, and one run that came cheap must not decide the max), the statistics are of those: the p95
#                     and the max of 20 passes of the gate move less than 3 % (docs/architecture.md, "Performance"). The start and the engine keep the lowest of their runs (the engine's at most 2: each watches 10 s)
#   --out DIR         keep the runs' JSON here (default a new /var/tmp/rundr-perf.* that is removed at the end)
#   --update          lower the budgets that the numbers beat (a ratchet: only down); never raises. A scene newly over its target is added at its number only with --reason "why"
#   --report-only DIR read the JSON of an earlier run in DIR (no build, no run)
#   --startup-only    only `rundr --measure-startup` (the process's start to the first complete frame against the fake core)
#   PERF_IDLE_SECONDS how long the engine is watched idle (default 10)
#
# What is measured: the CPU work of a frame (`rundr --scene NAME --measure --per-frame`, crates/rundr-perf): the script's input, update (poll, view, commit, layout, text, paint) and the encode of the
# renderer's commands into an offscreen target, on this thread's CPU clock. NOT the GPU, not presenting. The budget (scripts/perf/budgets.json) is a RATIO to a calibration loop the same
# process runs, so a slower or busier machine does not fail it falsely; the absolute milliseconds are the report. Each run is its own process with a temporary RUNDR_HOME, no sound, no
# notification, no window and no core. docs/architecture.md, "Performance", has the rules and what a budget means.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
root=$PWD

build=1 reason="" runs=5 out="" update=0 report_only="" startup_only=0
scenes=()
while [ $# -gt 0 ]; do
  case "$1" in
    -h | --help) sed -n '2,/^set -u/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; exit 0 ;;
    --no-build) build=0 ;;
    --runs) runs=${2:?--runs N}; shift ;;
    --out) out=${2:?--out DIR}; shift ;;
    --update) update=1 ;;
    --reason) reason=${2:?--reason WORDS}; shift ;;
    --report-only) report_only=${2:?--report-only DIR}; shift ;;
    --startup-only) startup_only=1 ;;
    -*) echo "perf: unknown option $1" >&2; exit 2 ;;
    *) scenes+=("$1") ;;
  esac
  shift
done

if [ -n "$report_only" ]; then
  if [ "$update" = 1 ]; then exec node scripts/perf/report.mjs "$report_only" --update; fi
  exec node scripts/perf/report.mjs "$report_only"
fi

# The tripwire (scripts/tripwire.sh): a `claude`, `omp`, `gh`, ... that logs and exits 97 is first on PATH for everything below; a non-empty log fails the run.
# shellcheck source=tripwire.sh
. scripts/tripwire.sh
trip=$(mktemp -d /var/tmp/rundr-tripwire.XXXXXX) || exit 2
tripwire_arm "$trip" || exit 2

bin=${RUNDR_BIN:-$root/target/release/rundr}
if [ "$build" = 1 ] && [ -z "${RUNDR_BIN:-}" ]; then
  cargo build --release -q -p rundr --features dev ${PERF_CARGO_ARGS:-} || { echo "perf: the release build failed" >&2; exit 2; }
fi
engine_bin=${RUNDR_ENGINE_BIN:-$root/target/release/examples/measure}
if [ "$build" = 1 ] && [ -z "${RUNDR_BIN:-}" ]; then
  cargo build --release -q -p rundr-service --example measure ${PERF_CARGO_ARGS:-} || { echo "perf: the engine measurement did not build" >&2; exit 2; }
fi
[ -x "$bin" ] || { echo "perf: $bin is not built (cargo build --release -p rundr --features dev)" >&2; exit 2; }

mine=0
if [ -z "$out" ]; then
  out=$(mktemp -d /var/tmp/rundr-perf.XXXXXX) || exit 2
  mine=1
else
  mkdir -p "$out"
fi
cleanup() { [ "$mine" = 1 ] && rm -rf "$out"; rm -rf "$trip"; }
trap cleanup EXIT

scenes_given=1
if [ ${#scenes[@]} -eq 0 ]; then
  scenes_given=0
  while IFS= read -r name; do scenes+=("$name"); done < <("$bin" --list-area --all 2>/dev/null | awk '$1 == "scene" && $2 ~ /^perf-/ {print $2}')
fi

fail=0
if [ "$startup_only" = 0 ]; then
  for scene in "${scenes[@]}"; do
    for n in $(seq 1 "$runs"); do
      home=$(mktemp -d /var/tmp/rundr-home.XXXXXX)
      if ! RUNDR_HOME=$home RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 timeout 120 "$bin" --scene "$scene" --measure --per-frame >"$out/$scene.$n.json" 2>"$out/$scene.$n.err"; then
        echo "perf: $scene run $n failed: $(tail -3 "$out/$scene.$n.err" | tr '\n' ' ')" >&2
        fail=1
      fi
      rm -rf "$home"
    done
  done
fi

for n in $(seq 1 "$runs"); do
  home=$(mktemp -d /var/tmp/rundr-home.XXXXXX)
  if ! RUNDR_HOME=$home RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 timeout 60 "$bin" --measure-startup >"$out/startup.$n.json" 2>"$out/startup.$n.err"; then
    echo "perf: the startup run $n failed: $(tail -3 "$out/startup.$n.err" | tr '\n' ' ')" >&2
    fail=1
  fi
  rm -rf "$home"
done

# The engine (`rundr automation serve`): time to be up on a core with its workspaces, and what it costs idle (crates/rundr-service/examples/measure.rs: the fake core in the same process).
if [ "$scenes_given" = 0 ] && [ -x "${engine_bin:-}" ]; then
  for n in $(seq 1 $(( runs < 2 ? runs : 2 ))); do
    if ! timeout 90 "$engine_bin" "${PERF_IDLE_SECONDS:-10}" >"$out/engine.$n.json" 2>"$out/engine.$n.err"; then
      echo "perf: the engine run $n failed: $(tail -3 "$out/engine.$n.err" | tr '\n' ' ')" >&2
      fail=1
    fi
  done
fi

args=("$out")
[ "$update" = 1 ] && args+=(--update)
[ -n "$reason" ] && args+=(--reason "$reason")
node scripts/perf/report.mjs "${args[@]}" || fail=1
if [ -n "$(tripwire_hits)" ]; then
  tripwire_report "perf run"
  echo "FAIL  tripwire   a perf run tried to start a real agent or forge tool (named above)" >&2
  fail=1
else
  echo "ok    tripwire   no perf run tried to start a real agent or forge tool"
fi
exit "$fail"
