//! The one integration-test binary of `rundr-explain` (one link, not one for each file): the CLI, the generator against a fake `claude` and `omp`, coverage, notes and the store. A file of tests here is a module; `cargo test <file>` still filters by it.

mod common;
mod args;
mod cli;
mod cli_carried;
mod cli_omp;
mod commit_credit;
mod coverage;
mod credit;
mod discussion;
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
mod model;
mod must_pass;
mod notes;
mod paths;
mod store;

// Starts the `rundr-explain` binary itself (a process each): the fast tier skips what is in `slow` (`scripts/test.sh`).
mod slow {
    mod cli_process;
}
