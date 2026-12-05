//! The board: a queue of tasks the person hands to agents, modelled on Vercel Board (docs/board.md). One log of events, and everything read is a fold of it; a task is a thread with a state.
//! Pure: `Board::plan` and `Board::due` read no clock and touch no disk, and `Board::fold` takes what the owner of the log has appended; `store`, `snapshot_file` and `places_file` are the files the
//! engine writes and a window reads; `cli` is the grammar and the lines of `rundr board`, with no process in it.

#![forbid(unsafe_code)]

mod actor;
mod board;
pub mod cli;
mod command;
mod event;
mod fsutil;
pub mod machine;
mod offer;
mod places;
pub mod places_file;
mod plan;
pub mod plain;
pub mod read;
pub mod snapshot_file;
pub mod store;

pub use actor::{Actor, ActorKind, ENGINE_ID};
pub use board::{Board, Held};
pub use command::{CODES, Claim, Command, Hold, Message, Outcome, Refusal, Reply, Snapshot, TaskRow, Thread};
pub use event::{Client, Event, Id, MESSAGE_VERSION, Ms};
pub use machine::TaskState;
pub use places::{Overlap, Place, Places};
pub use read::{Loaded, MAX_BYTES, Trouble};
pub use plan::{ANSWER_LOST, LEASE_DEFAULT, LEASE_MAX, LEASE_MIN};

/// The number of the board's rules, kept up when a rule that decides what a writer is offered changes (2: the offer rule of `offer.rs`, which tasks `claim --ready` hands out). The engine writes it into its lease
/// record; a command line that asks for a task to be handed out refuses an engine whose number is lower (one from before has none: 0), since it would hand out by the old rule.
pub const RULES: u32 = 2;

#[cfg(test)]
mod board_tests;
#[cfg(test)]
mod claim_request_tests;
#[cfg(test)]
mod cli_tests;
#[cfg(test)]
mod machine_tests;
#[cfg(test)]
mod store_tests;
