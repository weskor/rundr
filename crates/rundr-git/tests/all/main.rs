//! The one integration-test binary of `rundr-git` (one link, not one for each file). A file of tests here is a module; `cargo test <file>` still filters by it.
//!
//! Two files are binaries of their own (`tests/change.rs`, `git.rs`): they change the process's environment while a test runs (`PATH`, `GIT_DIR`) and are safe only because every test of
//! their binary takes the same lock before it starts a process.

use rundr_testkit::repo as common;

mod base;
mod blame;
mod change_facts;
mod commits;
mod diff;
mod find;
mod for_space;
mod lockfiles;
mod search;
mod snapshot;
mod temp_guard;
mod worktree;
