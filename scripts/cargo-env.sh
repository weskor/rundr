# Sourced by the scripts that build the dev and test profiles (test.sh, look.sh, census.sh, lint.sh, mac.sh), after they have gone to the repository's root.
#
# cargo turns incremental compilation off where `CI` is set, and an agent's shell sets `CI=true` (omp does). Every rebuild an agent ran then compiled each changed crate from nothing:
# 4.9 s after a touched file of `app/src` where a person's terminal takes 1.5 s, 7.5 s and 2.2 s after one in `rundr-ui`, 7.1 s and 1.9 s for the app's unit-test binary (measured the
# same minute). `incremental = true` in the profile does not undo it; only this variable (or `build.incremental`) does, and both reach every profile, release too. So it is set here, for
# the builds these scripts make, and `scripts/perf.sh` says 0 for its release build whatever it was started with. Who has said something keeps their say: the real CI says 0
# (`.github/workflows/gate.yml`). A cargo run by hand in an agent's shell: `CARGO_INCREMENTAL=1 cargo build -p rundr --features dev` (never with `--release`).
[ -n "${CARGO_INCREMENTAL:-}" ] || export CARGO_INCREMENTAL=1
