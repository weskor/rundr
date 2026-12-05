#!/usr/bin/env bash
# The cheap guardrails: run them all before pushing. One line per check, details only for a check that fails, exit status non-zero when any fails.
#
#   file-size       .rs files over 800 lines (tests: 1500) warn, over 1500 (tests: 3000) fail unless ratcheted
#   dialog-size     every dialog takes a DialogSize preset (or is the sheet), never its own width or height
#   tables-check    commands <-> palette <-> shortcut editor, keys.json <-> keys.macos.json, Settings fields <-> Settings rows (cargo test),
#                   scenes <-> the tests that draw them, vendor/opencode/REV <-> Cargo.toml / Cargo.lock, one anomalyco/rune rev
#   theme-tokens    no colour literal in app/src, crates/rundr-ui and crates/features outside the token modules (rundr-ui's theme.rs, app/src/look.rs) and test code
#   tokens          no border, radius, shadow, duration, type style or hex literal chosen at the call site in app/src, crates/rundr-ui and crates/features outside the tokens module
#                   (rundr-ui's tokens/, theme.rs, app/src/look.rs) and test code; `border_weak` is gone: every kind is a ratchet that only shrinks
#   motion          the window is instant unless a place is listed: no commit is made animated by hand and no curve, spring or easing is written at a call site (zero); the elements that
#                   animate (a transition, a motion, a flight, a track, a loop) and the commits that ask for it are a ratchet per file with the reason each moves, and only shrink
#   no-direct-spawn a process is started only in the files that are a seam
#   no-blocking-ui  what the window's thread runs (view builders, handlers, polls, hosts) never waits for a socket, herdr-core, a process or the disk except in a listed seam (a ratchet);
#                   the engine's commands go through `autos_send` and come back as an event
#   forbidden       todo!, unimplemented!, dbg!, #[ignore] without a reason, println! outside CLI code, personal paths, *.ts.net hostnames
#   no-desk         nothing reads or names `.desk/` (git-excluded): a test's input is a fixture next to its code; documents that only mention it are listed
#   machines        behaviour with phases is an explicit state machine: every module in machines.txt has a State, an Event, a step and a transition-table test, a module
#                   that looks like a machine is listed, and the bool flags in a phase's name (pending, loading, running, ...) are a ratchet that only shrinks
#   contrast        every text role is readable on every surface it is used on, in all 47 themes dark and light, from the theme tokens (cargo run --example theme_tokens, no
#                   rendering): body 4.5, muted 3, faint 2, status 3, diff inks, selection, the search-hit wash and the hairlines at stated least ratios; a ratchet
#   leftovers       what the shared pieces of rundr-ui replaced and what still calls the old way (a word in a raw hue, own time words, own empty and failed states, own page header, own copy
#                   of a command, an accent fill, widgets::keycaps(label), a state drawn by hand): a ratchet that only shrinks, with what replaces each (`leftovers -v` lists file and line)
#   arch            the crate graph keeps its layers (cargo metadata): crates depend only downward, zero feature -> feature and feature -> app dependencies, forbid(unsafe_code) in
#                   the kernel, ui and feature crates, scripts/lint.sh lints every workspace crate (only a vendored OpenCode crate may be left out of it), and app/src's root files,
#                   lines and Rundr's fields are ratchets that only shrink, so is the number of methods of every host trait (a new one has at most 20), and every path
#                   a docs/*.md file names in backticks exists
#
# Every check is a ratchet: today's violations are in scripts/guardrails/<check>-exceptions.txt with their numbers; a worse number or a new
# violation fails, and so does a number that could be lowered ("ratchet can be lowered"), so the files only shrink.
# Not in here (it compiles, minutes): scripts/lint.sh, the clippy command (the whole workspace, every target, warnings are errors).
#
# Usage: scripts/guardrails.sh [-v] [--no-cargo] [--update [--allow-raise]] [check ...]
#   -v           list every failure and every warning, not just the first 40 failures
#   --no-cargo   skip the one step that runs cargo (the Settings-rows test of tables-check); the line says it was skipped
#   --update     rewrite the exceptions files of the checks run with the lower numbers (adding a line or raising a number needs --allow-raise)
#   cargo arguments for the cargo steps (-j 1, ...) come from GUARDRAILS_CARGO_ARGS.
# Needs bash, coreutils, Node >= 18 (and cargo for the cargo steps); no Python. scripts/guardrails/selftest.sh tests the checks themselves. The suite's own leak check (no test leaves a folder in
# TMPDIR) is a part of `scripts/test.sh gate`, on the run it already makes.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
dir=scripts/guardrails
all=(file-size dialog-size tables-check theme-tokens tokens motion no-direct-spawn no-blocking-ui forbidden no-desk machines arch contrast leftovers)

flags=()
chosen=()
for a in "$@"; do
  case "$a" in
    -h | --help)
      sed -n '2,35p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    --no-cargo) export GUARDRAILS_NO_CARGO=1 ;;
    -v | --verbose | --update | --allow-raise) flags+=("$a") ;;
    -*)
      echo "guardrails: unknown option $a" >&2
      exit 2
      ;;
    *)
      known=0
      for c in "${all[@]}"; do [ "$c" = "$a" ] && known=1; done
      if [ "$known" = 0 ]; then
        echo "guardrails: unknown check $a (checks: ${all[*]})" >&2
        exit 2
      fi
      chosen+=("$a")
      ;;
  esac
done
[ ${#chosen[@]} -eq 0 ] && chosen=("${all[@]}")

if ! command -v node >/dev/null 2>&1; then
  echo "guardrails: node (>= 18) is needed and is not on PATH" >&2
  exit 127
fi
major=$(node -p 'process.versions.node.split(".")[0]')
if [ "$major" -lt 18 ]; then
  echo "guardrails: node >= 18 is needed (found $(node --version))" >&2
  exit 127
fi

failed=()
for c in "${chosen[@]}"; do
  if ! node "$dir/$c.mjs" ${flags[@]+"${flags[@]}"}; then
    failed+=("$c")
  fi
done

if [ ${#failed[@]} -gt 0 ]; then
  echo "guardrails: ${#failed[@]} of ${#chosen[@]} failed: ${failed[*]}"
  exit 1
fi
echo "guardrails: all ${#chosen[@]} checks passed"
