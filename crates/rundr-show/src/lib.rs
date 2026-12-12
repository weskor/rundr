//! What an agent shows a person in the Agent panel (docs/agent-panel.md): JSON held to a catalog of components rundr owns, and the answer a person gives back.
//!
//! * [`check`] turns a spec into a [`Checked`] tree or into every [`Issue`] it has, each with the element and the prop it is about: nothing half-valid is ever drawn, and an agent can act on
//!   what it is told. The catalog ([`CATALOG`]) is one table: the check reads the names it allows from it and [`docs`] writes what an agent reads from it, so the two cannot drift.
//! * An [`Answer`] is what a press or a submit sends back: the control, its value and the value of every other control. It is checked against the spec it answers ([`Answer::check`]) by whoever
//!   takes it, since the one who sends it is only a process of the same user.
//! * [`machine`] is one terminal's content (empty, shown, answered, ended); [`Panels`] is the table of them the engine keeps, and [`Snapshot`] is what it writes for a window, which checks
//!   every spec again before it draws ([`Entry::checked`]).
//! * [`cli`] is `rundr show`'s grammar, lines and exit codes; [`waiting`] is one `--wait` as a machine.
//!
//! Pure: no clock, no socket, no disk. Everything in a spec is untrusted text: a label is one line with no control or direction-override characters, Markdown may have line breaks and nothing
//! else of the kind, and no prop carries a colour, a size or a font.

#![forbid(unsafe_code)]

mod answer;
mod catalog;
pub mod cli;
pub mod machine;
mod panels;
mod spec;
pub mod waiting;

pub use answer::{Answer, Did, Given, clean_typed};
pub use catalog::{CATALOG, Component, Kind, Prop, docs};
pub use machine::{Refusal, Shown, State};
pub use panels::{Entry, MAX_PANELS, MIN_SHOW_GAP_MS, Panels, SNAPSHOT_VERSION, Snapshot, TOO_FAST, Wait};
pub use spec::{
    Checked, Choice, Gap, Issue, MAX_BYTES, MAX_DEPTH, MAX_DETAIL, MAX_ELEMENTS, MAX_INPUT, MAX_ISSUES, MAX_LABEL, MAX_MARKDOWN, MAX_OPTIONS, MAX_VALUE, Node, Part, Tone, check, check_value,
};

/// A time, in milliseconds since the Unix epoch: the owner of a table reads the clock, this crate never does.
pub type Ms = u64;

#[cfg(test)]
mod answer_tests;
#[cfg(test)]
mod cli_tests;
#[cfg(test)]
mod machine_tests;
#[cfg(test)]
mod panels_tests;
#[cfg(test)]
mod spec_tests;
#[cfg(test)]
mod waiting_tests;
