//! herdr-core client: connection, protocol and the spaces/tabs/panes model.
//!
//! A port of herdr-app's GPUI-free logic (copied and trimmed, not depended
//! on), so rundr is just another herdr-core client and shares layout
//! documents with herdr-app through the same core. No UI dependencies.
//!
//! - [`hc`]: one framed connection to the core through `hc connect` (JSON-RPC
//!   on channel 0, terminal byte streams on their own channels), the event
//!   stream's line decoder ([`hc::EventLines`]), and the compatibility rules
//!   (`GENERATION`, `USES`, [`hc::check`] of the core's hello).
//! - [`layout`]: the tree of blocks and containers (terminal, mod, tab,
//!   agent; row, column, stack) with its look/size/float properties and the
//!   tree operations (find, split, remove, swap). Pure data, serde-compatible
//!   with herdr-app's layout files; mod blocks round-trip untouched.
//! - [`model`]: the shared world: spaces, each with tabs holding a layout
//!   tree, focus and zoom, agent attention (done vs seen, rollups, alerts).
//! - [`mirror`]: machine-owned layout [`mirror::Document`]s (what `doc.get` /
//!   `doc.set` carry, name `herdr-app`) and this screen's private
//!   [`mirror::View`] (active tab, focus, seen state).
//! - [`mirror_sync`]: latest-state compare-and-set flushing of one document
//!   per machine ([`mirror_sync::Slot`] bookkeeping, [`mirror_sync::round`] to
//!   read or write through a [`hc::Core`]).
//! - [`layout_sync`]: the per-node UI state (sizes, hidden, stack picks,
//!   floats) that is kept apart from the shared layout file, and the
//!   normalising/diffing helpers used when saving it.
//! - [`core_bin`]: finds the `hc` binary (PATH, `HERDR_CORE_DIRS`,
//!   `~/.local/bin` and the other usual install places, the login shell's
//!   PATH) and checks that it says `hc …`. [`hc::Core::connect`] uses it.
//! - [`terminal`]: a terminal's record, typed ([`terminal::TerminalRecord`]), and [`listing`]: what the core's list of them means.
//! - [`spawn`]: starts programs without a console window on Windows.
//! - [`scope`]: takes the updater's helper out of the systemd service rundr was started as (Linux).
//! - [`git`]: the one runner of `git` (with a deadline, no optional locks) and what it says about a terminal's folder: branch, distance from upstream, which repository.
//!
//! What the window makes of all this (its state machines, the sidebar's lists) is `rundr-shell`.

pub mod calls;
pub mod closed;
pub mod core_bin;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
#[cfg(test)]
mod fake_tests;
pub mod git;
pub mod hc;
pub mod launch;
pub mod layout;
pub mod layout_sync;
pub mod listing;
pub mod machine_state;
pub mod mirror;
pub mod mirror_sync;
pub mod model;
pub mod programs;
#[cfg(target_os = "linux")]
pub mod scope;
pub mod setup;
pub mod spawn;
pub mod terminal;
pub mod titles;
