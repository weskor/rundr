//! The kernel a feature crate is built on (layer `kernel` of `docs/architecture.md`, under `rundr-ui`, `crates/features/*` and `app/`).
//!
//! - [`command`]: what a command is (its name, arguments, where it is listed): the descriptors `app/src/commands.rs` and every feature's `register` use.
//! - [`clock`]: the clock the paced tools read (a test moves time).
//! - [`when`]: the one way a time is written (pure: "3 min ago", "2 min 4 s"; the crate `rundr-when`, re-exported), which `rundr_ui::when` re-exports and the model uses.
//! - [`registry`]: what a feature lists itself in, once, from its own `register` function: its commands, palette entries, scenes, stories and `look.sh` area (the window's tables stop growing by hand).
//! - [`poses`]: a scene and the input that brings it to a hover, focus, pressed or open state (`rundr --pose scene@label`), declared beside the scenes of its area.
//! - [`host`]: the traits a feature's own Host trait extends: [`host::Background`] (work off the UI thread, then draw again) and [`host::ShellHost`] (a toast, the test seams), [`host::SceneHost`] (what a scene arranges of the window), [`host::Opener`] (an address that may be opened goes to the system's opener).
//! - [`args`]: the window's command line: a word or an option nobody reads is refused, so a slip cannot start the real app.
//!
//! A feature crate depends on this and on no other feature; the window implements the host traits on its state and calls the registration functions.

#![forbid(unsafe_code)]

pub mod args;
pub mod areas;
pub mod clock;
pub mod command;
pub mod host;
pub mod poses;
pub mod registry;
pub mod scene_text;
pub mod window_command;
pub mod window_commands;
/// The one way a time is written: `rundr-when`, re-exported here for the crates above the kernel.
pub use rundr_when as when;
