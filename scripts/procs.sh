# Background helpers of a script, stopped when it ends however it ends. Sourced by scripts/test.sh (and tested by scripts/guardrails/selftest.sh).
#
#   procs_guard <cleanup>   on exit, on Ctrl-C (INT) and on TERM: stop every tracked process with everything it started, then run <cleanup>
#   track <command...>      run the command in the background, record it and wait for it; its exit code is the command's. Redirections go on the call.
#   track_bg <command...>   the same without the wait: `$tracked` is the pid, for `wait "$tracked"` later
#   untrack <pid>           the process ended and was waited for
#
# A process is stopped with its descendants (a shell script's `sleep`, cargo's rustc), leaves first, so nothing is left behind to hold a terminal or a lock.
tracked_pids=()
tracked=""

# descend <pid>: the pid's descendants, then the pid
descend() {
  local child
  for child in $(pgrep -P "$1" 2>/dev/null); do descend "$child"; done
  echo "$1"
}

stop_tracked() {
  local pid all=()
  for pid in ${tracked_pids[@]+"${tracked_pids[@]}"}; do
    # shellcheck disable=SC2207
    all+=($(descend "$pid"))
  done
  tracked_pids=()
  [ ${#all[@]} -eq 0 ] || kill "${all[@]}" 2>/dev/null
  return 0
}

track_bg() {
  "$@" &
  tracked=$!
  tracked_pids+=("$tracked")
}

untrack() {
  local keep=() pid
  for pid in ${tracked_pids[@]+"${tracked_pids[@]}"}; do
    [ "$pid" = "$1" ] || keep+=("$pid")
  done
  tracked_pids=(${keep[@]+"${keep[@]}"})
}

track() {
  track_bg "$@"
  local pid=$tracked rc
  wait "$pid"
  rc=$?
  untrack "$pid"
  return "$rc"
}

procs_guard() {
  trap 'stop_tracked; '"$1" EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM
}
