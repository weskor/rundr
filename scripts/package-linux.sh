#!/usr/bin/env bash
# The Linux download (`scripts/package.sh`) built in an Ubuntu 24.04 container, so it starts on other computers whatever this one's glibc is, and costs no GitHub minutes.
#
#   scripts/package-linux.sh [-j N]
#
# Needs docker or podman. The container has only the system packages; Rust, Zig, Node and cargo's downloads are this computer's, and the build has a folder of its own (`/target/package-linux`), so the
# second run is quick. The sources are at `/rundr` in it, so the program carries no path of this computer. It writes there and in the folder dist, and starts nothing of yours.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
jobs=8
case ${1:-} in
    -j) jobs=${2:?package-linux: -j needs a number} ;;
    '') ;;
    *) echo "package-linux: unknown option $1 (see the top of this file)" >&2; exit 2 ;;
esac
engine=$(command -v docker || command -v podman) || { echo "package-linux: needs docker or podman" >&2; exit 2; }
image=rundr-package:ubuntu-24.04
"$engine" build -q -t "$image" - >/dev/null <<'IMAGE'
FROM ubuntu:24.04
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential pkg-config clang libclang-dev git ca-certificates zstd \
    libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-dev libxcb1-dev \
    libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev && rm -rf /var/lib/apt/lists/*
IMAGE
real() { dirname "$(readlink -f "$1")"; }
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rust=$(rustc --print sysroot)
zig=$(real "$(mise which zig 2>/dev/null || command -v zig)")
node=$(real "$(mise which node 2>/dev/null || command -v node)")
# docker's files are the caller's by --user; podman without root maps the caller to root by itself.
user=(--user "$(id -u):$(id -g)")
[ "$(basename "$engine")" = docker ] || user=()
cargo fetch --locked
mkdir -p target/package-linux dist
common=$(cd "$(git rev-parse --git-common-dir)" && pwd)
"$engine" run --rm --network none "${user[@]}" \
    -v "$PWD:/rundr" -w /rundr -v "$common:$common:ro" \
    -v "$cargo_home/registry:/cargo/registry" -v "$cargo_home/git:/cargo/git" \
    -v "$rust:/rust:ro" -v "$zig:/zig:ro" -v "$node:/node:ro" \
    -e HOME=/tmp -e CARGO_HOME=/cargo -e CARGO_NET_OFFLINE=true -e CARGO_TARGET_DIR=/rundr/target/package-linux -e CARGO_BUILD_JOBS="$jobs" -e RUNDR_ZIG=/zig/zig \
    -e PATH=/rust/bin:/node:/usr/local/bin:/usr/bin:/bin \
    "$image" scripts/package.sh
