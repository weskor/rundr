//! The kernel a feature crate is built on (layer `kernel` of `docs/architecture.md`, under `rundr-ui`, `crates/features/*` and `app/`).
//!
//! - [`command`]: what a command is (its name, arguments, where it is listed): the descriptors `app/src/commands.rs` and every feature's `register` use.
//! - [`registry`]: what a feature lists itself in, once, from its own `register` function: its commands and its palette entries (the window's tables stop growing by hand).
//! - [`host`]: the traits a feature's own Host trait extends: [`host::Background`] (work off the UI thread, then draw again) and [`host::ShellHost`] (a toast, the test seams).
//!
//! A feature crate depends on this and on no other feature; the window implements the host traits on its state and calls the registration functions.

#![forbid(unsafe_code)]

pub mod command;
pub mod host;
pub mod registry;
