//! rundr's change review ("explain MR"), over the change `rundr-git` reads: the walkthrough and its generator, what has been read of a change, notes, and the session
//! files they are kept in. No UI and no async: every call blocks, so the app runs them on a worker thread. No dependency on rune.
//!
//! - [`model`]: serde structs that read and write the JSON on disk. [`paths`], [`store`]: `$RUNDR_HOME/explain/sessions/<repoKey>/<base12>..<head12>/` and its files.
//! - [`generator`] (the directory `gen/`: `gen` is a reserved word in edition 2024): the model call, prompt, checks and
//!   the run that writes `walkthrough.json`. [`instructions`]: the person's own for it. [`offer`]: which models can make one. [`cli`], [`args`]: the `rundr explain generate | import` commands.
//! - [`lineage`]: a walkthrough that outlives its range.
//! - [`coverage`], [`notes`]: what has been read, and notes on lines. [`credit`]: reading one commit of a range counts for the range, and the other way.
//! - [`discussion`]: where the request's review threads (`rundr_forge::Discussions`, read-only) stand against the diff being read: on a row, on a
//!   file, on the request, or outdated (the line changed since the thread was made, or is not in the diff).
//! - [`kinds`]: the kind of a changed file (`source`, `tests`, `generated`, `docs`, `config`) and the breakdown of a change by kind.

pub mod args;
pub mod cli;
pub mod coverage;
pub mod credit;
pub mod discussion;
#[path = "gen/mod.rs"]
pub mod generator;
pub mod instructions;
pub mod kinds;
pub mod lineage;
pub mod model;
pub mod notes;
pub mod offer;
pub mod paths;
pub mod store;
