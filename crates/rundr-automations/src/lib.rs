//! rundr's automations: "when something happens, have an agent react". The engine, with no UI: the types and the store, the sources of events (the merge request
//! watcher, the agents, git, timers), the confined script that decides, the prompt with its untrusted block, and the rules of delivery. The app feeds it events and carries out
//! what it asks (type into a terminal, start an agent, show a notification, run a script on a worker thread); the engine decides, with a clock it is given.
//!
//! The model is OpenCode's (`packages/schema/src/automation.ts` and `packages/core/src/automation.ts`, MIT, see `THIRD_PARTY_NOTICES.md`): the same field names, trigger and action
//! tags, status and outcome words. What differs, and why, is in `docs/automations.md`.
//!
//! No dependency on the app, rune or any UI crate.
#![forbid(unsafe_code)]

pub mod ask;
pub mod cli;
pub mod conditions;
pub mod defaults;
pub mod definition;
pub mod deliver;
pub mod engine;
pub mod events;
pub mod explicit;
pub mod gate;
pub mod held;
pub mod helpers;
pub mod integration;
pub mod legacy;
pub mod model;
pub mod preview;
pub mod prompt;
pub mod report;
pub mod run;
pub mod scene_agent;
pub mod screen;
pub mod script;
pub mod shell;
pub mod sources;
pub mod store;
pub mod text;
pub mod time;
pub mod timer;
pub mod work;
pub mod workspace;
pub mod why;
pub mod why_layout;


#[cfg(test)]
mod deliver_table;
#[cfg(test)]
mod deliver_tests;
#[cfg(test)]
mod explicit_table;
#[cfg(test)]
mod explicit_tests;
#[cfg(test)]
mod gate_tests;
#[cfg(test)]
mod held_table;
#[cfg(test)]
mod held_tests;
#[cfg(test)]
mod report_tests;
#[cfg(test)]
mod run_tests;
#[cfg(test)]
mod screen_tests;
#[cfg(test)]
mod timer_tests;
#[cfg(test)]
mod why_tests;
