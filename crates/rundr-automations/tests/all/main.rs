//! The one integration-test binary of `rundr-automations`: the engine, its schema, the script limits, the stores and the CLI. A file of tests here is a module; `cargo test <file>` still filters by it.

mod client_window;
mod common;
mod conditions_schema;
mod engine_automations;
mod engine_defaults;
mod engine_held;
mod engine_journal;
mod engine_once;
mod engine_queue;
mod engine_reach;
mod engine_review;
mod engine_safety;
mod forge_source;
mod legacy_text;
mod manual_run;
mod one_writer;
mod prompt;
mod script_limits;
mod store_cli;
mod time_zones;
