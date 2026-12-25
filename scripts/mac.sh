#!/usr/bin/env bash
# `cargo check` of the whole workspace for macOS (aarch64-apple-darwin), from any host, so a Mac-only build break (a `cfg(target_os = "macos")` item, a dependency a crate moved
# without declaring: `process_cwd` went to another crate without its `libc` and nobody but a Mac found it) fails here and not on Wes's machine. Run it as `scripts/test.sh mac`.
#
#   scripts/test.sh mac [cargo args]     both runs below; the cargo arguments (`-j 2`) go to each
#
# What makes it possible without Apple's SDK:
#   CARGO_FEATURE_PURE=1   `blake3`'s build script (a dependency of the engine's store and of the generator) compiles C and assembly for the target unless its `pure` feature is on, and
#                          there is no C toolchain for a Mac here: the variable is what cargo sets for the script when the feature is on, so the script skips them (a check never links).
#   ZIG (`.cargo/config.toml`, `scripts/zig`)
#                          `ghostty-sys`'s build script runs Zig, which cross-compiles libghostty-vt for `aarch64-macos` by itself (Zig ships the Mac libc headers); bindgen then reads
#                          its header without the SDK. Needs Zig 0.16 (`mise install`, or RUNDR_ZIG).
#   CC_aarch64_apple_darwin (`scripts/zig-cc-mac`)
#                          the build scripts that use `cc-rs` (`psm`, under the stack-growing crates) assemble a file for the target; the host's `cc` does not know `-arch`. Zig is the Mac's C compiler.
# What cannot be checked here: nothing is left out of the workspace's crates, but a check is not a link and not a run: a missing framework, a symbol of the SDK a crate calls and the
# SDK does not have, and what only a Mac's own libraries do are not seen. The vendored OpenCode crates are checked as dependencies of rundr, not as targets of their own.
#
# Its own target folder (`target/mac`), so it does not thrash the host build: the host's `cargo check` and `cargo test` do not share a fingerprint with it.
# Two runs: the build a person gets (`cargo check -p rundr` and every other crate with its default features), then the developer build (`rundr`'s `dev` feature: the fake core, the
# measurement, the stress scenes) with every target (tests, examples and benches: they are compiled for the Mac too, not run).
set -eu
cd "$(dirname "${BASH_SOURCE[0]}")/.."
# shellcheck source=cargo-env.sh
. scripts/cargo-env.sh
export CARGO_TARGET_DIR=${MAC_TARGET_DIR:-target/mac}
export CARGO_FEATURE_PURE=1
export CC_aarch64_apple_darwin=$PWD/scripts/zig-cc-mac
target=aarch64-apple-darwin
rustup target list --installed 2>/dev/null | grep -qx "$target" || { echo "mac: the Rust target $target is not installed (rustup target add $target)" >&2; exit 2; }
started=$(date +%s)
cargo check --workspace --exclude opencode-ui --exclude opencode-code-view --exclude opencode-kit --exclude opencode-i18n --exclude rune-parts --target "$target" "$@"
cargo check --workspace --exclude opencode-ui --exclude opencode-code-view --exclude opencode-kit --exclude opencode-i18n --exclude rune-parts --all-targets --features rundr/dev --target "$target" "$@"
echo "mac: the workspace checks for $target ($(($(date +%s) - started)) s)"
