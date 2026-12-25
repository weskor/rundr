//! Helpers the tests of several crates share. This crate is a dev-dependency only (layer `testkit`); it holds the one guard that makes scratch folders, whose signal
//! handler needs `unsafe` (the foundation and the features forbid it, this crate does not).

pub mod clock;
pub mod command_args;
pub mod hunks;
pub mod machine_table;
pub mod repo;
pub mod tmp;
