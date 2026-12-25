//! Shared by the integration tests: the throwaway repositories of `rundr_testkit::repo`, a fake model CLI and the changes the generator is run on.
#![allow(dead_code, unused_imports)] // each test uses its own part of this module

pub mod fake;
pub mod fixtures;

pub use rundr_testkit::hunks;
pub use rundr_testkit::repo::*;
