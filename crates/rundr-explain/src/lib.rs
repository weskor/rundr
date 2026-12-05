//! The core of rundr's change review ("explain MR"): the data model, git access, diff parsing, sessions on disk,
//! coverage, notes export, repository search and the flag parser. A Rust port of the logic of
//! `tools/explain-mr/` (the Electron reference). No UI and no async: every call blocks, so the app runs them on a
//! worker thread. No dependency on rune.
//!
//! - [`model`]: serde structs that read and write the reference's JSON.
//! - [`git`]: every child process (`run_git`, `run_tool`): argument arrays, cleaned env, byte cap, timeout.
//! - [`diff`]: [`diff::parse`] and [`diff::load`] build a [`model::DiffIndex`]; hunk ids and refs are defined there.
//! - [`change`]: [`change::resolve`] (commit, range, PR) and [`change::for_space`] (a worktree's committed work).
//! - [`forge`]: the open pull or merge request of a branch, read through `gh` and `glab` (reads only), for the sidebar's request line; and, in its own
//!   module [`forge::post`] with its own allowlist, the one write: the person's own notes sent to a GitLab merge request as one review (draft notes, then one publish).
//! - [`paths`], [`store`]: `$RUNDR_HOME/explain/sessions/<repoKey>/<base12>..<head12>/` and its files.
//! - [`coverage`], [`notes`], [`search`], [`args`], [`lockfiles`]: as named.
//! - [`generator`] (the directory `gen/`: `gen` is a reserved word in edition 2024): the model call, prompt, checks and
//!   the run that writes `walkthrough.json`. [`cli`]: the `rundr explain generate | import` commands.
//! - [`commits`], [`blame`], [`credit`]: reviewing one commit of a range at a time: the commit list, where every added line of the
//!   range came from (`git blame`), and the reading each view credits to the other.
//! - [`discussion`]: where the request's review threads ([`forge::Discussions`], read-only) stand against the diff being read: on a row, on a
//!   file, on the request, or outdated (the line changed since the thread was made, or is not in the diff).
//! - [`kinds`]: the kind of a changed file (`source`, `tests`, `generated`, `docs`, `config`) and the breakdown of a change by kind.
//! - [`worktree`]: the uncommitted changes (HEAD against the working tree) as a change to read; the one reader here of the working tree, and strictly read-only.

pub mod args;
pub mod blame;
pub mod change;
pub mod cli;
pub mod commits;
pub mod coverage;
pub mod credit;
pub mod discussion;
pub mod diff;
pub mod find;
pub mod forge;
#[path = "gen/mod.rs"]
pub mod generator;
pub mod git;
pub mod instructions;
pub mod lineage;
pub mod kinds;
pub mod lockfiles;
pub mod linediff;
pub mod model;
pub mod notes;
pub mod offer;
pub mod paths;
pub mod search;
pub mod snapshot;
pub mod store;
pub mod whitespace;
pub mod worktree;
