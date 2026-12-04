//! What exists to measure the window and to look at it with, and nothing a person's build has. The `dev` feature of `rundr` turns it on (the tests and `scripts/look.sh`, `scripts/perf.sh` build with it); a
//! release build without it has no fake core, no `rundr-perf`, no stress scene and no frame-time overlay: `scripts/guardrails.sh arch` keeps it so ("dev-only").
//!
//! This module is the one seam the window's own code calls: the same names with and without the feature, so a call site is not a `cfg`.

#[cfg(feature = "dev")]
mod on;
#[cfg(feature = "dev")]
pub use on::*;

#[cfg(not(feature = "dev"))]
mod off;
#[cfg(not(feature = "dev"))]
pub use off::*;
