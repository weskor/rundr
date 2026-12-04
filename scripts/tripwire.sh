#!/usr/bin/env bash
# The tripwire: no test, scene, example or script may start a real agent or forge tool. Sourced by scripts/test.sh, scripts/look.sh and scripts/perf.sh (tested by scripts/guardrails/selftest.sh).
#
#   tripwire_arm <dir>     makes <dir>/bin, with an executable for every name below, and <dir>/log; puts <dir>/bin first on PATH (exported) for everything the caller runs afterwards.
#                          Each executable appends ONE line to the log (name, argv, cwd, parent pid, separated by the unit separator, \037) and the parent's command to <dir>/log.parents, and exits 97: it starts nothing.
#   tripwire_hits          the log's lines (empty: nothing tried)
#   tripwire_report <what> prints "a <what> tried to start a real `claude`: ..." for each line, returns 1 when the log is not empty
#
# What it catches: a program started by NAME (a `Command::new("claude")`, a shell's `claude`, a fake core's fallback to the real PATH). What it cannot catch: a program started by a path
# that names the real binary (`~/.local/bin/claude`): there is none in the tests (docs/architecture.md, "Testing"), and the fake core refuses what is not a stub, a test-owned file or a listed
# system program (`rundr-core/src/fake/program.rs`).
#
# The list: the agents (`claude`, `omp`, `codex`, `opencode`, `gemini`, `aider`, `amp`, `cursor-agent`), the forge tools (`gh`, `glab`), `hc` (a test that needs a program called `hc` makes one of its own, `core_bin.rs`; the real
# one starts a herdr-core when none runs), and what would reach the person's desktop (`xdg-open`, `open`, `notify-send`, `osascript`, and the alert sound's players). Editors are not here: a test never starts one
# (`open_in::Launcher` is replaced), and `open_in` looks for them on `PATH`, which a fake of the name would change.
tripwire_names="claude omp codex opencode gemini aider amp cursor-agent gh glab hc xdg-open open notify-send osascript afplay paplay pw-play ffplay mpg123 mpv"

tripwire_arm() {
  local dir=$1 name
  mkdir -p "$dir/bin" || return 1
  : >"$dir/log"
  : >"$dir/log.parents"
  for name in $tripwire_names; do
    {
      printf '#!/bin/sh\n'
      printf '# the tripwire for `%s`: logs one line and exits 97, starts nothing. The line is written first (a test may kill this process at once); the parent command is looked up after.\n' "$name"
      printf 'printf "%%s\\037%%s\\037%%s\\037%%s\\n" %q "$*" "$PWD" "$PPID" >>%q\n' "$name" "$dir/log"
      printf 'ps -o args= -p "$PPID" 2>/dev/null | cut -c1-200 | sed "s/^/$PPID\\t/" >>%q\n' "$dir/log.parents"
      printf 'exit 97\n'
    } >"$dir/bin/$name"
    chmod 755 "$dir/bin/$name"
  done
  export RUNDR_TRIPWIRE_LOG="$dir/log"
  export PATH="$dir/bin:$PATH"
}

tripwire_hits() {
  [ -n "${RUNDR_TRIPWIRE_LOG:-}" ] && [ -s "$RUNDR_TRIPWIRE_LOG" ] && cat "$RUNDR_TRIPWIRE_LOG"
  return 0
}

tripwire_report() {
  local what=${1:-test} hits name args cwd ppid parent
  hits=$(tripwire_hits)
  [ -z "$hits" ] && return 0
  while IFS=$'\037' read -r name args cwd ppid; do
    parent=$(awk -F'\t' -v p="$ppid" '$1 == p {print $2; exit}' "$RUNDR_TRIPWIRE_LOG.parents" 2>/dev/null)
    [ -n "$parent" ] || parent=$(ps -o args= -p "$ppid" 2>/dev/null | cut -c1-200)
    [ -n "$parent" ] || parent="gone"
    echo "      a $what tried to start a real \`$name\`: argv [${args% }] in $cwd, started by pid $ppid ($parent)" >&2
  done <<<"$hits"
  return 1
}
