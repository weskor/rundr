//! The one integration-test binary of `rundr-explain` (one link, not one for each file): the CLI, the generator against a fake `claude` and `omp`, the forge readers and writers against a fake `glab` and `gh`, coverage, notes and the store. A file of tests here is a module; `cargo test <file>` still filters by it. `tests/fixtures/` is read through CARGO_MANIFEST_DIR.
//!
//! Four files are binaries of their own (`tests/change.rs`, `forge.rs`, `forge_glab.rs`, `git.rs`): they change the process's environment while a test runs (`PATH` pointed at a directory
//! with `git` alone, `GIT_DIR`, `EMR_*`) and are safe only because every test of their binary takes the same lock before it starts a process. Merged with 48 files of tests that start processes
//! without it they would race; apart, nothing changed for them.

mod common;
mod args;
mod base;
mod blame;
mod change_facts;
mod cli;
mod cli_carried;
mod cli_omp;
mod commit_credit;
mod commits;
mod coverage;
mod credit;
mod diff;
mod discussion;
mod find;
mod for_space;
mod forge_discussions;
mod forge_events;
mod forge_joblog;
mod forge_open;
mod forge_watch;
mod gen_catalogue;
mod gen_custom;
mod gen_digest;
mod gen_env;
mod gen_excerpts;
mod gen_fallback;
mod gen_generate;
mod gen_instructions;
mod gen_llm;
mod gen_loopback;
mod gen_omp;
mod gen_prompt;
mod gen_rest;
mod gen_rich;
mod gen_scratch;
mod gen_unseen;
mod gen_validate;
mod kinds;
mod lineage;
mod lockfiles;
mod model;
mod must_pass;
mod notes;
mod search;
mod snapshot;
mod store;
mod temp_guard;
mod worktree;

// Starts the `rundr-explain` binary itself (a process each): the fast tier skips what is in `slow` (`scripts/test.sh`).
mod slow {
    mod cli_process;
}
