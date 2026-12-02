//! The sources of events, each presented as a server (see [`crate::events`]): the merge request watcher ([`forge`]), the agents of the workspaces ([`agent`], a state machine per
//! agent) and the git facts the app already polls ([`git`], a state machine per workspace). They only turn what the app observed into [`crate::model::Event`]s; none starts a poll,
//! a process or a thread.

pub mod agent;
pub mod forge;
pub mod git;

#[cfg(test)]
mod agent_tests;
#[cfg(test)]
mod git_tests;
