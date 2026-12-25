//! The forge readers against a fake `glab` and `gh` ([`shim`]). `tests/fixtures/` is read through CARGO_MANIFEST_DIR.
//!
//! Two files are binaries of their own (`tests/forge.rs`, `forge_glab.rs`): they change the process's environment while a test runs and are safe only because every test of their binary takes
//! the same lock before it starts a process.

use rundr_testkit::repo as common;

mod shim;
mod forge_discussions;
mod forge_events;
mod forge_joblog;
mod forge_open;
mod forge_watch;
