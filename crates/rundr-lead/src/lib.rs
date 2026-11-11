//! The lead: one long-living agent that orchestrates work, and the plumbing around it. No UI.
//!
//! - [`workspace`]: `$RUNDR_HOME/lead/`: the generated `AGENTS.md`/`CLAUDE.md` (the lead's operating manual)
//!   and the agent-owned memory files. [`workspace::scaffold`] on every lead start.
//! - [`registry`]: `work.json`, the work items. The CLI writes it ([`registry::update`], locked and atomic);
//!   everything else reads it ([`registry::load`], [`registry::mtime`] to watch it).
//! - [`work`]: [`work::start`] (worktree + worker terminal + item) and [`work::done`].
//! - [`forge`]: the live review of an item ([`forge::review`], blocking, off the UI thread), its unresolved
//!   threads ([`forge::feedback`]) and [`forge::merge`]. GitHub through `gh`, GitLab through `glab`; the
//!   parsing is in [`github`] and [`gitlab`], pure.
//! - [`review`]: the [`review::Review`] value, [`review::ReviewState`], [`review::transition`] between two
//!   polls and [`review::event_text`], the line the lead is sent.
//!
//! Everything external (`git`, `hc`, `gh`, `glab`) is run through [`exec`]: no prompts, a deadline, and an
//! error that names the tool when it is missing.

pub mod agent;
pub mod diff;
pub mod exec;
pub mod feedback;
pub mod forge;
pub mod github;
pub mod gitlab;
pub mod grants;
pub mod project;
pub mod project_settings;
pub mod registry;
pub mod remote;
pub mod review;
mod time;
pub mod work;
pub mod workspace;
pub mod worktree;

pub use agent::Agent;
pub use feedback::{Note, Thread, ThreadSide, format_threads};
pub use project::Project;
pub use registry::{Registry, WorkItem};
pub use remote::Forge;
pub use review::{Approval, CheckState, Checks, Event, Mergeable, Review, ReviewState, event_text, transition};
