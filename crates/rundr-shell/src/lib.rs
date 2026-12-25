//! What the window knows and decides, without a window: the state machines and the pure rules of rundr's own shell, over the herdr-core client (`rundr-core`).
//! Nothing here draws, and nothing here names the UI framework; the driver of each is in `app/src/`.
//!
//! - The window: [`boot`] (its start), [`regions`] and [`nav`] (where the keyboard is and was), [`overlays`], [`narrow`], [`drag`] and [`geometry`] (panes and tabs on screen), [`goodbye`] (quitting).
//! - The core: [`link`] (the connection, each machine's layout, what the core was told) and [`known`] (the terminals that run and their folders).
//! - The sidebar: [`spaces`], [`space_folders`], [`agents`], [`activity`], [`view_data`].
//! - Terminals and their folders: [`start`] and [`starts`] (a pane that is starting one), [`closing`] (undo a close), [`folders`], [`process_cwd`], [`ports`], [`worktree`] (new worktrees).
//! - [`machine_add`] (adding a machine), [`sound`] (the alert sounds).

pub mod activity;
pub mod agents;
pub mod boot;
#[cfg(test)]
mod boot_tests;
pub mod closing;
pub mod drag;
pub mod folders;
pub mod geometry;
pub mod goodbye;
pub mod known;
pub mod link;
pub mod machine_add;
pub mod narrow;
pub mod nav;
pub mod overlays;
pub mod ports;
pub mod process_cwd;
pub mod regions;
pub mod sound;
pub mod space_folders;
pub mod spaces;
pub mod start;
#[cfg(test)]
mod start_tests;
pub mod starts;
#[cfg(test)]
mod starts_tests;
pub mod view_data;
pub mod worktree;
