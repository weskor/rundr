//! What rundr reads of a git repository: a change (two commits), its diff, its commits and where its lines come from, the uncommitted changes, snapshots, and
//! the files at a commit. Reads only: nothing here changes a repository. No UI and no async: every call blocks, so a caller runs them on a worker.
//!
//! - [`git`]: every child process (`run_git`, `run_tool`): argument arrays (never a shell), cleaned env, byte cap, timeout.
//! - [`model`]: a change, its commits, and a diff as files, hunks and lines.
//! - [`change`]: [`change::resolve`] (commit, range, PR), [`change::for_space`] (a worktree's committed work), and where `origin` points.
//! - [`diff`]: [`diff::parse`] and [`diff::load`] build a [`model::DiffIndex`]; hunk ids and refs are defined there. [`linediff`], [`whitespace`], [`lockfiles`], [`attrs`]: as named.
//! - [`commits`], [`blame`]: the commits of a range, and which of them every added line came from.
//! - [`worktree`]: the uncommitted changes (HEAD against the working tree) as a change to read; the one reader of the working tree. [`snapshot`]: a state of it kept to compare with.
//! - [`search`], [`find`]: a file or the file list at a commit, and the search over files.

pub mod attrs;
pub mod blame;
pub mod change;
pub mod commits;
pub mod diff;
pub mod find;
pub mod git;
pub mod linediff;
pub mod lockfiles;
pub mod model;
pub mod paths;
pub mod search;
pub mod snapshot;
pub mod whitespace;
pub mod worktree;
