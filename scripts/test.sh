#!/usr/bin/env bash
# The tests, in three tiers (and the perf budgets, a fourth command that the gate runs only for a changed `Cargo.lock`). One command, one exit code, one summary line for each part.
#
#   scripts/test.sh fast  [cargo args]   what a change is checked with: every unit test and every integration test that starts no process of `rundr` and waits no second or more.
#                                        `cargo test --workspace --lib --bins --tests -- --skip slow::`
#   scripts/test.sh full  [cargo args]   everything, `slow` included: the smoke test (every scene and story, dark and light), the spawned idle-window and grid cases, the generation
#                                        tests against a fake `claude`, the tests that wait out a kill grace
#   scripts/test.sh gate  [cargo args]   what must pass before a push, in one run: `full` once with TMPDIR at a fresh folder under /var/tmp, then that folder must be empty (a test that
#                                        leaves a folder behind fails the gate, and the names are printed); the guardrails (`scripts/guardrails.sh`; the cargo test of the Settings rows
#                                        is already in `full`), the census of what the branch changes (`scripts/census.sh --branch`: the areas the diff touches in full, and the scenes and stories of every other area
#                                        when the diff changes code, so a change to one feature is seen in the scenes of the others; the whole census, `--all`, when the branch changes `Cargo.lock`), the guardrails' own tests
#                                        (`scripts/guardrails/selftest.sh`) and clippy (`scripts/lint.sh`) with every warning an error.
#                                        Clippy runs at the same time as the tests on its own target folder (`target/clippy`) so it does not wait on their build; `--serial` (or
#                                        TEST_GATE_SERIAL=1) runs it after them on the shared target folder instead, for a machine where only one cargo may run at a time
#
#   scripts/test.sh changed [cargo args] the fast tier's tests of only the crates the working tree's diff touches (`git diff HEAD` and untracked files) and of every crate that depends on them (all kinds of dependency,
#                                        from `cargo metadata`), with what chose each printed first. `rundr` depends on everything, so the app's tests always run; what is saved is the sibling features and
#                                        the crates below the change. Cargo.toml, Cargo.lock and rust-toolchain.toml choose every crate; docs and scripts choose none. `--plan` prints the choice and the cargo
#                                        command and runs nothing; TEST_CHANGED_FILES="a b" chooses for those files instead of the diff. A quick check while working: `gate` is still what must pass before a push
#
#   scripts/test.sh mac   [cargo args]   `cargo check` of the whole workspace for macOS (aarch64-apple-darwin) from any host, on its own target folder (`target/mac`): a Mac-only build break
#                                        (`process_cwd` moved to another crate without its `libc`) fails here, not on a Mac (`scripts/mac.sh` says how it is possible without Apple's SDK, and what is not
#                                        seen: a check is not a link or a run). Cold about two minutes (Zig builds libghostty-vt for the Mac once), warm under ten seconds, so the gate runs it as its seventh part
#
#   scripts/test.sh census [options]     the census over everything (`scripts/census.sh --all --strict`): every scene, story and pose's element tree, dark and light, counted against each area's
#                                        ratchets of scripts/guardrails/census.txt, a number that could be lowered failing too; four minutes. `gate` runs less (`scripts/census.sh --branch`, no --strict: the
#                                        touched areas in full, the others by their scenes and stories; the whole census, without --strict, for a changed `Cargo.lock`), `changed` only the areas the working
#                                        tree's diff touches (`scripts/census.sh --changed`, seconds each: quick, and blind to the scenes of the others); this is the integrator's, before a merge.
#                                        The gate's census runs on the `-j N` given to this script (`TEST_GATE_CENSUS_JOBS=N` says otherwise), else on half the cores, 4 to 8 of them
#                                        TEST_GATE_CENSUS=1 runs the whole census in any gate, TEST_GATE_CENSUS=0 in none (the branch's own measure only)
#
#   scripts/test.sh perf  [options]      the frame, startup and engine budgets (`scripts/perf.sh`): a release build, every stress scene measured headless, 10 s of the engine idle; about two minutes
#                                        with its five runs of each, so the gate runs it only when the branch changes `Cargo.lock` (what the app is built from: Rune, a dependency), as its last part,
#                                        and only on a quiet machine: it waits up to TEST_GATE_PERF_WAIT seconds (300) after the release build, and fails if the machine stays busy.
#                                        TEST_GATE_PERF=1 runs it in any gate, TEST_GATE_PERF=0 in none (docs/architecture.md, "Performance")
#
# Which tests are `slow`: a test whose path has a module named `slow` in it (`stories::smoke_tests::slow::smoke_scenes_3`, `slow::idle::...`). The fast tier skips `slow::` by name, so a
# test that starts a process of `rundr` or waits is put in a `slow` module; there is no attribute to forget. Cargo arguments after the tier (`-j 2`, `-p rundr`) go to every cargo call.
# `TEST_TMP_BASE` (default /var/tmp) is where the fresh TMPDIR is made: never the small /tmp tmpfs. Needs bash, cargo and node (the guardrails).
# The tripwire (scripts/tripwire.sh) is armed for every tier: a `claude`, `omp`, `codex`, `opencode`, `gemini`, `aider`, `amp`, `cursor-agent`, `gh`, `glab` or `hc` that a test starts by name is a fake that logs and exits 97, and a
# non-empty log fails the tier (`FAIL  tripwire`, with each start: the tool, argv, folder, the starting process). No test starts a real agent or forge tool (docs/architecture.md, "Testing").
# Everything the script starts (clippy in the background, cargo, and what they start) is recorded (`scripts/procs.sh`) and stopped when it ends: done, failed, Ctrl-C or TERM.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2

tier=${1:-}
case "$tier" in
  perf) shift; exec scripts/perf.sh "$@" ;;
  census) shift; exec scripts/census.sh --all --strict "$@" ;;
  mac) shift; exec scripts/mac.sh "$@" ;;
  fast | full | gate | changed) shift ;;
  -h | --help | "")
    sed -n '2,/^set -u/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'
    [ -n "$tier" ] || exit 2
    exit 0
    ;;
  *)
    echo "test.sh: the tier is fast, changed, full, gate, census, perf or mac (not $tier)" >&2
    exit 2
    ;;
esac
serial=${TEST_GATE_SERIAL:-0}
cargo_args=()
for a in "$@"; do
  case "$a" in
    --serial) serial=1 ;;
    *) cargo_args+=("$a") ;;
  esac
done
# shellcheck source=cargo-env.sh
. scripts/cargo-env.sh
case "${TEST_GATE_CENSUS:-auto}" in
  0 | 1 | auto) ;;
  *)
    echo "test.sh: TEST_GATE_CENSUS is 0, 1 or auto (not ${TEST_GATE_CENSUS})" >&2
    exit 2
    ;;
esac
case "${TEST_GATE_PERF:-auto}" in
  0 | 1 | auto) ;;
  *)
    echo "test.sh: TEST_GATE_PERF is 0, 1 or auto (not ${TEST_GATE_PERF})" >&2
    exit 2
    ;;
esac

# `changed`: the fast tier's tests of the crates the working tree's diff touches and of the crates that depend on them (scripts/changed-crates.mjs, from `cargo metadata`).
plan=0
if [ "$tier" = changed ]; then
  args=()
  for a in ${cargo_args[@]+"${cargo_args[@]}"}; do
    case "$a" in --plan) plan=1 ;; *) args+=("$a") ;; esac
  done
  cargo_args=(${args[@]+"${args[@]}"})
  command -v node >/dev/null || { echo "test.sh: changed needs node" >&2; exit 2; }
  # shellcheck disable=SC2086
  choice=$(node scripts/changed-crates.mjs ${TEST_CHANGED_FILES:-}) || { echo "test.sh: changed: could not read the workspace (cargo metadata)" >&2; exit 2; }
  chosen=()
  while IFS=$'\t' read -r crate kind reason; do
    [ -n "$crate" ] || continue
    if [ "$kind" = test ]; then
      chosen+=("$crate")
      printf 'changed: %-30s %s\n' "$crate" "$reason"
    else
      printf 'changed: %-30s %s (vendored: not a test target; the crates that use it are)\n' "$crate" "$reason"
    fi
  done <<<"$choice"
  if [ ${#chosen[@]} -eq 0 ]; then
    echo "changed: no crate's files changed (docs and scripts have no crate tests: scripts/guardrails.sh checks them); no test to run"
    LOOK_CARGO_ARGS="${cargo_args[*]:-}" exec scripts/census.sh --changed --jobs 4
  fi
  # `--features rundr/dev` (the developer build: the fake core and the rest) names a package that must be selected, and rundr depends on every crate, so it is always one.
  case " ${chosen[*]} " in *" rundr "*) ;; *) chosen+=(rundr); echo "changed: rundr                          (selected for the developer build's features)" ;; esac
  echo "changed: ${#chosen[@]} crates, the tests of the fast tier (scripts/test.sh fast runs every crate's)"
  [ "$plan" = 0 ] || { echo "changed: plan only (--plan): cargo test$(printf ' -p %s' "${chosen[@]}") --features rundr/dev --lib --bins --tests -- --skip slow::"; exit 0; }
fi

# The tests run the developer build (`rundr`'s `dev` feature: the fake core, the measurement, the stress scenes); a release build has none of it.
if [ "$tier" = changed ]; then
  packages=()
  for c in "${chosen[@]}"; do packages+=(-p "$c"); done
  packages+=(--features rundr/dev)
else
  packages=(--workspace --exclude opencode-ui --exclude opencode-code-view --exclude opencode-kit --exclude opencode-i18n --exclude rune-parts --features rundr/dev)
fi
base=${TEST_TMP_BASE:-/var/tmp}
root=$(mktemp -d "$base/rundr-test.XXXXXX") || exit 2
tmp=$root/tmp
mkdir "$tmp" || exit 2
# shellcheck source=procs.sh
. scripts/procs.sh
lint_pid=""
cleanup() { rm -rf "$root"; }
# Whatever this script started (clippy in the background, cargo and everything under them) is stopped when it ends: done, failed or interrupted.
procs_guard cleanup

# The tripwire (scripts/tripwire.sh): a `claude`, `omp`, `gh`, ... that logs and exits 97 is first on PATH for everything this script runs; a non-empty log fails the tier.
# shellcheck source=tripwire.sh
. scripts/tripwire.sh
# shellcheck source=headless-env.sh
. scripts/headless-env.sh
tripwire_arm "$root/tripwire" || exit 2

started=$(date +%s)
parts=()
failed=0
say() { # status name detail
  parts+=("$1|$2")
  [ "$1" = ok ] || failed=1
  printf '%-4s  %-10s %s\n' "$1" "$2" "$3"
}

if [ "$tier" = fast ] || [ "$tier" = changed ]; then
  select=(--lib --bins --tests)
  filter=(-- --skip slow::)
  # The app alone has no library: cargo refuses `--lib` where no chosen package has one.
  if [ "$tier" = changed ] && [ "${chosen[*]}" = rundr ]; then select=(--bins --tests); fi
else
  select=()
  filter=()
fi

if [ "$tier" = gate ] && [ "$serial" != 1 ]; then
  # Clippy on its own target folder, started now, so the tests' build and run do not wait for it.
  track_bg bash -c 'CARGO_TARGET_DIR=target/clippy scripts/lint.sh "$@" >"$0/lint.log" 2>&1; echo $? >"$0/lint.rc"' "$root" ${cargo_args[@]+"${cargo_args[@]}"}
  lint_pid=$tracked
fi

# Built with the ordinary TMPDIR: the compiler's own scratch files are not the tests'. Then run with TMPDIR at the fresh folder: every test makes its folders through the temp dir.
if ! track cargo test "${packages[@]}" ${select[@]+"${select[@]}"} --no-fail-fast --no-run ${cargo_args[@]+"${cargo_args[@]}"} >"$root/build.log" 2>&1; then
  tail -40 "$root/build.log" >&2
  say FAIL tests "the build failed"
  echo "$tier: FAILED in $(($(date +%s) - started)) s"
  exit 1
fi
run_started=$(date +%s)
TMPDIR=$tmp track cargo test "${packages[@]}" ${select[@]+"${select[@]}"} --no-fail-fast ${cargo_args[@]+"${cargo_args[@]}"} ${filter[@]+"${filter[@]}"} >"$root/test.log" 2>&1
test_rc=$?
passed=$(grep '^test result:' "$root/test.log" | awk '{p += $4} END {print p + 0}')
failed_n=$(grep '^test result:' "$root/test.log" | awk '{f += $6} END {print f + 0}')
binaries=$(grep -c '^     Running ' "$root/test.log")
secs=$(($(date +%s) - run_started))
if [ "$test_rc" = 0 ]; then
  say ok tests "$tier: $passed passed in $binaries binaries, $secs s"
else
  grep -E '^(test .* FAILED|failures:|---- .* stdout ----|error: |thread .* panicked)' -A3 "$root/test.log" | head -60 >&2
  say FAIL tests "$tier: $failed_n failed of $((passed + failed_n)), $secs s (rerun a failing test by its name)"
fi

# The census: a number that rose, a floor that fell, a tree that is missing or does not parse. The gate measures what the branch adds, committed or not (`scripts/census.sh --branch`): the areas the diff
# touches in full and, for a diff of code, the scenes and stories of every other area (a change to one feature draws in the scenes of others); the whole census (`--all`) when the branch changes `Cargo.lock`,
# as the frame budgets below run for it. `changed` is quick: the working tree's own diff, the touched areas only (`--changed`).
if [ "$tier" = gate ] || [ "$tier" = changed ]; then
  census_mode=--changed
  if [ "$tier" = gate ]; then
    census_mode=--branch
    case "${TEST_GATE_CENSUS:-auto}" in
      0) ;;
      1) census_mode=--all ;;
      auto)
        # Without the base to compare with, whether Cargo.lock changed is not known: the whole census is the safe answer.
        census_base=$(git merge-base HEAD "${RUNDR_RATCHET_BASE:-origin/main}" 2>/dev/null)
        if [ -z "$census_base" ] || ! git diff --quiet "$census_base" -- Cargo.lock; then census_mode=--all; fi
        ;;
      *) ;;
    esac
  fi
  # The jobs: the `-j N` (or `--jobs N`) of the cargo arguments, else half the cores, 4 to 8.
  census_jobs=${TEST_GATE_CENSUS_JOBS:-}
  if [ -z "$census_jobs" ]; then
    prev=
    for a in ${cargo_args[@]+"${cargo_args[@]}"}; do
      case "$a" in
        -j[0-9]*) census_jobs=${a#-j} ;;
        --jobs=[0-9]*) census_jobs=${a#--jobs=} ;;
      esac
      case "$prev" in -j | --jobs) census_jobs=$a ;; esac
      prev=$a
    done
  fi
  if [ -z "$census_jobs" ]; then
    census_jobs=$(($(nproc 2>/dev/null || echo 8) / 2))
    [ "$census_jobs" -ge 4 ] || census_jobs=4
    [ "$census_jobs" -le 8 ] || census_jobs=8
  fi
  if LOOK_CARGO_ARGS="${cargo_args[*]:-}" scripts/census.sh "$census_mode" --jobs "$census_jobs" >"$root/census.log" 2>&1; then
    say ok census "$(grep -E '^census: (the areas|no area|every area)' "$root/census.log" | tail -1 | sed 's/^census: //')"
  else
    grep -E '^(WORSE|NEW|FELL|census:)' "$root/census.log" | head -40 >&2
    say FAIL census "the census failed (scripts/census.sh $census_mode shows it)"
  fi
fi

if [ "$tier" = gate ]; then
  left=$(find "$tmp" -mindepth 1 -maxdepth 1 | sort)
  if [ -z "$left" ]; then
    say ok tmp-clean "the run left nothing in TMPDIR"
  else
    printf '%s\n' "$left" | while IFS= read -r entry; do
      echo "      left: ${entry#"$tmp"/}  ($(find "$entry" 2>/dev/null | wc -l | tr -d ' ') files; first: $(find "$entry" -mindepth 1 2>/dev/null | head -3 | sed "s|^$entry/||" | tr '\n' ' '))" >&2
    done
    say FAIL tmp-clean "the tests left $(printf '%s\n' "$left" | wc -l | tr -d ' ') entries in TMPDIR (named above: rundr-<tag> the app's tests, rundr-repo-* the repositories of the git tests, rundr-explain-* the generator's, explain-mr-* the generator's, rundr-scene-* a scene's scratch store)"
  fi

  if out=$(scripts/guardrails.sh --no-cargo 2>&1); then
    say ok guardrails "$(printf '%s\n' "$out" | tail -1)"
  else
    printf '%s\n' "$out" | grep -v '^ok ' >&2
    say FAIL guardrails "$(printf '%s\n' "$out" | tail -1)"
  fi

  if out=$(scripts/guardrails/selftest.sh 2>&1); then
    say ok selftest "$(printf '%s\n' "$out" | grep assertions | tail -1 | sed 's/^ *//')"
  else
    printf '%s\n' "$out" | grep -v '^ok ' | head -40 >&2
    say FAIL selftest "$(printf '%s\n' "$out" | grep assertions | tail -1)"
  fi

  if [ "$serial" = 1 ]; then
    scripts/lint.sh ${cargo_args[@]+"${cargo_args[@]}"} >"$root/lint.log" 2>&1
    echo $? >"$root/lint.rc"
  else
    wait "$lint_pid" 2>/dev/null
    untrack "$lint_pid"
  fi
  lint_pid=""
  if [ "$(cat "$root/lint.rc" 2>/dev/null)" = 0 ]; then
    say ok lint "clippy, every target, warnings are errors"
  else
    grep -E '^(warning|error)' -A6 "$root/lint.log" | head -60 >&2
    say FAIL lint "clippy failed (scripts/lint.sh shows it)"
  fi

  # The workspace for macOS, checked (not linked), on its own target folder: the build break only a Mac sees (docs: scripts/mac.sh).
  if track scripts/mac.sh ${cargo_args[@]+"${cargo_args[@]}"} >"$root/mac.log" 2>&1; then
    say ok mac "the workspace checks for aarch64-apple-darwin ($(tail -1 "$root/mac.log" | sed 's/.*(\([0-9]*\) s).*/\1/') s)"
  else
    grep -E '^(warning: unused|error)' -A8 "$root/mac.log" | head -60 >&2
    tail -5 "$root/mac.log" >&2
    say FAIL mac "the workspace does not check for aarch64-apple-darwin (scripts/test.sh mac shows it)"
  fi

  # The frame, startup and engine budgets, when the branch changes what the app is built from (`Cargo.lock`, committed or not, against the base the census reads): a frame that got slower is a change
  # no test sees (Rune at fd4e8ec passed every part above and was 7 % over the unified review's budget). After everything else and only if everything else passed, so nothing of this script runs
  # beside the measurement; `scripts/perf.sh` builds, then waits for a quiet machine (PERF_QUIET_WAIT), then measures: with another build beside it the same binary measured 15.3 where it had
  # measured 12.3. A machine that stays busy fails the part, and so does a base that is not here: not measured is not passed.
  if [ "$failed" = 0 ] && [ "${TEST_GATE_PERF:-auto}" != 0 ]; then
    perf_base=$(git merge-base HEAD "${RUNDR_RATCHET_BASE:-origin/main}" 2>/dev/null)
    if [ "${TEST_GATE_PERF:-auto}" = auto ] && [ -z "$perf_base" ]; then
      say FAIL perf "cannot tell whether Cargo.lock changed: ${RUNDR_RATCHET_BASE:-origin/main} is not here to compare with (fetch it, or say TEST_GATE_PERF=1 or 0)"
    elif [ "${TEST_GATE_PERF:-auto}" = 1 ] || ! git diff --quiet "$perf_base" -- Cargo.lock; then
      PERF_QUIET_WAIT=${TEST_GATE_PERF_WAIT:-300} PERF_CARGO_ARGS="${cargo_args[*]:-}" track scripts/perf.sh >"$root/perf.log" 2>&1
      case $? in
        0) say ok perf "the frame, startup and engine budgets hold ($(grep -E '^perf: waited' "$root/perf.log" | tail -1 | sed 's/^perf: //'))" ;;
        3) say FAIL perf "$(grep -E '^perf: the machine is too busy' "$root/perf.log" | tail -1 | sed 's/^perf: //'): run the gate again when it is quiet" ;;
        *)
          grep -E 'OVER|^perf:|^error' "$root/perf.log" | head -20 >&2
          say FAIL perf "a budget does not hold, or the measurement did not run (scripts/test.sh perf shows it)"
          ;;
      esac
    fi
  fi
fi

say_tripwire() {
  if [ -z "$(tripwire_hits)" ]; then
    say ok tripwire "no test tried to start a real agent or forge tool"
  else
    tripwire_report test
    say FAIL tripwire "a test tried to start a real agent or forge tool (named above; the log is $RUNDR_TRIPWIRE_LOG until this script ends)"
  fi
}
say_tripwire

total=$(($(date +%s) - started))
if [ "$failed" = 0 ]; then
  echo "$tier: all ${#parts[@]} part(s) passed in $total s"
  exit 0
fi
echo "$tier: FAILED in $total s: $(printf '%s\n' "${parts[@]}" | grep '^FAIL' | cut -d'|' -f2 | tr '\n' ' ')"
exit 1
