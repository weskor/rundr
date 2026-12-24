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
//! - [`spawn`]: starts programs without a console window on Windows.
//! - [`scope`]: takes the updater's helper out of the systemd service rundr was started as (Linux).
//! - [`git`]: the one runner of `git` (with a deadline, no optional locks) and what it says about a terminal's folder: branch, distance from upstream, which repository.
//! - [`geometry`]: pane geometry from the rects a layout reported: the neighbour in a direction, where a dragged pane would land, how a divider drag resizes two siblings (pure).
//!
//! # API changes vs herdr-app
//!
//! - `hc::core_min()` reads `distribution/core-version` inside this crate
//!   (same value, 0.1.11).
//! - `core_bin` keeps `path`, `use_core`, `version`, `find(configured)`,
//!   `fill_path` (macOS) and gains `home()`. `path()` now locates the core on
//!   first use (herdr-app returned `hc` until `use_core`/`find` ran).
//!   Removed: `install`, `update`, `update_to` (download logic) and
//!   `install_cli_link` (herdr-app's own CLI link). `find` no longer has
//!   settings.json to consult, so `configured` is a plain parameter.
//! - `model::space_json` (the mods' space shape) is removed.
//! - `layout`: only doc comments changed (no settings.json fallback).
//! - Everything else (`hc::Core::{connect, call, call_timeout, run, subscribe,
//!   attach, input, resize, focus, credit, detach, send, closed}`,
//!   `hc::{Stream, Attached, EventLines, Pushed, RpcError, Mismatch}`,
//!   `mirror`, `mirror_sync`, `layout_sync`) keeps its names and signatures.
//!
//! The smoke example (`cargo run -p rundr-core --example smoke`, run with an
//! isolated `HC_SESSION`) exercises connect, subscribe, run, attach and the
//! document round-trip against a real core.

pub mod activity;
pub mod agents;
pub mod boot;
pub mod core_bin;
pub mod drag;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
#[cfg(test)]
mod boot_tests;
#[cfg(test)]
mod fake_tests;
pub mod git;
pub mod folders;
pub mod geometry;
pub mod goodbye;
pub mod calls;
pub mod closed;
pub mod closing;
pub mod hc;
pub mod launch;
pub mod listing;
pub mod layout;
#[cfg(target_os = "linux")]
pub mod scope;
pub mod layout_sync;
pub mod machine_add;
pub mod machine_state;
pub mod mirror;
pub mod mirror_sync;
pub mod space_folders;
pub mod spaces;
pub mod narrow;
pub mod nav;
pub mod model;
pub mod ports;
pub mod process_cwd;
pub mod programs;
pub mod overlays;
pub mod regions;
pub mod sound;
pub mod spawn;
pub mod start;
#[cfg(test)]
mod start_tests;
pub mod starts;
#[cfg(test)]
mod starts_tests;
pub mod titles;
pub mod view_data;
pub mod worktree;
