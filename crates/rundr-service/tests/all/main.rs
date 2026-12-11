//! The headless engine over a fake core (`rundr_core::fake`, measured against a real herdr-core 0.1.22 and checked by `send_conformance`): the rules that must hold with no window, each proved by what
//! the engine hands the core, what it writes to the store and what it tells the person.

mod common;
mod board;
mod by_hand;
mod catch_up;
mod closed_window;
mod ensure;
mod fresh_agent;
mod handover;
mod loop_e2e;
mod one_engine;
mod one_poller;
mod request_ids;
mod show;
mod show_exits;
mod wake;
