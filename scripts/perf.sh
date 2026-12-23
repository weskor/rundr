#!/usr/bin/env bash
# The frame budgets: every stress scene measured headless, and each number held against its budget. One command, one exit code.
#
#   scripts/perf.sh [options] [scene ...]     measure the stress scenes (all by default; `rundr --list-area --all | grep perf-`) and the startup, print the table, fail over budget
#
#   --no-build        use target/release/rundr as it is (otherwise `cargo build --release -p rundr --features dev`: the measurement is a developer build's)
#   --runs N          measure each scene N times (default 5). A frame costs the SECOND LOWEST of its N runs (the same script gives the same frames, a preemption or a cold cache only adds time, and one run that came cheap must not decide the max), the statistics are of those: the p95
#                     and the max of 20 passes of the gate move less than 3 % (docs/architecture.md, "Performance"). The start and the engine keep the lowest of their runs (the engine's at most 2: each watches 10 s)
#   --out DIR         keep the runs' JSON here (default a new /var/tmp/rundr-perf.* that is removed at the end); a folder given is kept, with no half-written file in it
#   --update          lower the budgets that the numbers beat (a ratchet: only down); never raises. A scene newly over its target is added at its number only with --reason "why"
#   --report-only DIR read the JSON of an earlier run in DIR (no build, no run)
#   --startup-only    only `rundr --measure-startup` (the process's start to the first complete frame against the fake core)
#   PERF_IDLE_SECONDS how long the engine is watched idle (default 10)
#   PERF_QUIET_WAIT   seconds to wait, after the build and before the first measurement, for a quiet machine: a one-minute load under a quarter of the cores (never under 1). 0 (the default) does
#                     not look. A machine still busy after them is exit 3 and nothing is measured: with another build beside it one binary measured 15.3 where it had measured 12.3. The gate says 300
#
# What is measured: the CPU work of a frame (`rundr --scene NAME --measure --per-frame`, crates/rundr-perf): the script's input, update (poll, view, commit, layout, text, paint) and the encode of the
# renderer's commands into an offscreen target, on this thread's CPU clock. NOT the GPU, not presenting. The budget (scripts/perf/budgets.json) is a RATIO to a calibration loop the same
# process runs, so a slower or busier machine does not fail it falsely; the absolute milliseconds are the report. Each run is its own process with a temporary RUNDR_HOME and TMPDIR (both under
# the run's own work folder), no sound, no notification, no window and no core, and writes its JSON to the file `--measure-out` names (the measuring modes write nowhere else). docs/architecture.md, "Performance", has the rules and what a budget means.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
root=$PWD
# What is measured is a release build as a person makes it: never incremental, whatever this was started with (`scripts/cargo-env.sh` says why the variable may be 1 around it).
export CARGO_INCREMENTAL=0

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

# Everything this script makes lives in `work` (the tripwire, each run's RUNDR_HOME, the TMPDIR of every measuring process) or in `out`; it is all removed when the script ends: done, failed, Ctrl-C (INT) or TERM
# (`scripts/procs.sh`: the processes it started are stopped by their recorded pids, with what they started, first). A folder given with --out is kept, with no half-written file in it.
# shellcheck source=procs.sh
. scripts/procs.sh
work=$(mktemp -d /var/tmp/rundr-perf-work.XXXXXX) || exit 2
mkdir "$work/tmp" || exit 2
pids=$work/pids # the pid of every measuring process, one per line (written by the process itself, before it runs)
: >"$pids"
mine=0 inflight=""
cleanup() {
  local pid n
  # The measuring processes were asked to stop (procs_guard); the folders go once they have, so none writes into a folder that is gone.
  for pid in $(cat "$pids" 2>/dev/null); do
    for n in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do kill -0 "$pid" 2>/dev/null || break; sleep 0.2; done
    kill -0 "$pid" 2>/dev/null && kill -KILL "$pid" 2>/dev/null
  done
  [ -n "$inflight" ] && rm -f "$inflight" "$inflight.part" "$inflight.script" "${inflight%.json}.err"
  inflight=""
  rm -rf "$work"
  [ "$mine" = 1 ] && rm -rf "$out"
  return 0
}
procs_guard cleanup

# The tripwire (scripts/tripwire.sh): a `claude`, `omp`, `gh`, ... that logs and exits 97 is first on PATH for everything below; a non-empty log fails the run.
# shellcheck source=tripwire.sh
. scripts/tripwire.sh
# shellcheck source=headless-env.sh
. scripts/headless-env.sh
tripwire_arm "$work/tripwire" || exit 2

if [ -z "$out" ]; then
  out=$(mktemp -d /var/tmp/rundr-perf.XXXXXX) || exit 2
  mine=1
else
  mkdir -p "$out" || exit 2
fi

bin=${RUNDR_BIN:-$root/target/release/rundr}
if [ "$build" = 1 ] && [ -z "${RUNDR_BIN:-}" ]; then
  track cargo build --release -q -p rundr --features dev ${PERF_CARGO_ARGS:-} || { echo "perf: the release build failed" >&2; exit 2; }
fi
engine_bin=${RUNDR_ENGINE_BIN:-$root/target/release/examples/measure}
if [ "$build" = 1 ] && [ -z "${RUNDR_BIN:-}" ]; then
  track cargo build --release -q -p rundr-service --example measure ${PERF_CARGO_ARGS:-} || { echo "perf: the engine measurement did not build" >&2; exit 2; }
fi
[ -x "$bin" ] || { echo "perf: $bin is not built (cargo build --release -p rundr --features dev)" >&2; exit 2; }

quiet_wait=${PERF_QUIET_WAIT:-0}
case "$quiet_wait" in
  '' | *[!0-9]*)
    echo "perf: PERF_QUIET_WAIT is a number of seconds (not $quiet_wait)" >&2
    exit 2
    ;;
esac
if [ "$quiet_wait" -gt 0 ]; then
  cores=$(nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 4)
  load1() { if [ -r /proc/loadavg ]; then cut -d' ' -f1 /proc/loadavg; else sysctl -n vm.loadavg 2>/dev/null | awk '{ print $2 }'; fi; }
  # No load to read (neither /proc/loadavg nor sysctl): it cannot be waited for, and the line below says so.
  quiet() { local l; l=$(load1); [ -z "$l" ] || awk -v l="$l" -v cores="$cores" 'BEGIN { max = cores / 4; if (max < 1) max = 1; exit !(l < max) }'; }
  waited=0
  until quiet || [ "$waited" -ge "$quiet_wait" ]; do
    sleep 10
    waited=$((waited + 10))
  done
  quiet || { echo "perf: the machine is too busy to measure a frame (one-minute load $(load1) on $cores cores after $waited s): nothing was measured" >&2; exit 3; }
  echo "perf: waited $waited s for a quiet machine (one-minute load $(load1 | grep . || echo unknown) on $cores cores)"
fi

# measure DEADLINE NAME PROGRAM [ARGS]: one measuring process, in its own RUNDR_HOME and TMPDIR under `work`, its JSON written to $out/NAME.json (--measure-out) and its words to $out/NAME.err. The process
# records its own pid in `pids` before it runs. Its exit code is the process's.
measure() {
  local deadline=$1 name=$2 rc
  shift 2
  local home=$work/home.$name
  mkdir "$home" || return 2
  inflight=$out/$name.json
  RUNDR_HOME=$home TMPDIR=$work/tmp RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1 RUNDR_PERF_PIDS=$pids \
    track timeout "$deadline" sh -c 'echo $$ >>"$RUNDR_PERF_PIDS"; exec "$@"' sh "$@" --measure-out "$inflight" >"$out/$name.err" 2>&1
  rc=$?
  rm -f "$inflight.part" "$inflight.script"
  inflight=""
  rm -rf "$home"
  return "$rc"
}

scenes_given=1
if [ ${#scenes[@]} -eq 0 ]; then
  scenes_given=0
  while IFS= read -r name; do scenes+=("$name"); done < <("$bin" --list-area --all 2>/dev/null | awk '$1 == "scene" && $2 ~ /^perf-/ {print $2}')
fi

fail=0
if [ "$startup_only" = 0 ]; then
  for scene in "${scenes[@]}"; do
    for n in $(seq 1 "$runs"); do
      if ! measure 120 "$scene.$n" "$bin" --scene "$scene" --measure --per-frame; then
        echo "perf: $scene run $n failed: $(tail -3 "$out/$scene.$n.err" | tr '\n' ' ')" >&2
        fail=1
      fi
    done
  done
fi

for n in $(seq 1 "$runs"); do
  if ! measure 60 "startup.$n" "$bin" --measure-startup; then
    echo "perf: the startup run $n failed: $(tail -3 "$out/startup.$n.err" | tr '\n' ' ')" >&2
    fail=1
  fi
done

# The engine (`rundr automation serve`): time to be up on a core with its workspaces, and what it costs idle (crates/rundr-service/examples/measure.rs: the fake core in the same process).
if [ "$scenes_given" = 0 ] && [ -x "${engine_bin:-}" ]; then
  for n in $(seq 1 $(( runs < 2 ? runs : 2 ))); do
    if ! measure 90 "engine.$n" "$engine_bin" "${PERF_IDLE_SECONDS:-10}"; then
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

# What this run made is gone, and nothing of it is anywhere else: the folders it recorded, the half-written files of a kept --out, and anything named for the pid of one of its measuring
# processes (`rundr-measure-<pid>.json`) in the system's temp folder or /var/tmp. By recorded paths and pids, so another run's folders are not mistaken for this one's.
recorded=$(cat "$pids")
cleanup
left=()
[ -e "$work" ] && left+=("$work")
[ "$mine" = 1 ] && [ -e "$out" ] && left+=("$out")
[ "$mine" = 0 ] && while IFS= read -r f; do left+=("$f"); done < <(find "$out" -maxdepth 1 \( -name '*.part' -o -name '*.script' \) 2>/dev/null)
for pid in $recorded; do
  for dir in "${TMPDIR:-/tmp}" /tmp /var/tmp; do
    while IFS= read -r f; do left+=("$f"); done < <(find "$dir" -maxdepth 1 -regex ".*/[^/]*[-._]$pid\([-._].*\)?" 2>/dev/null)
  done
done
if [ ${#left[@]} -eq 0 ]; then
  printf '%-4s  %-10s %s\n' ok tmp-clean "the run left nothing in the temp folders"
else
  printf '%-4s  %-10s %s\n' FAIL tmp-clean "the run left ${#left[@]} entries (named below)" >&2
  printf '      left: %s\n' "${left[@]}" >&2
  fail=1
fi
exit "$fail"
