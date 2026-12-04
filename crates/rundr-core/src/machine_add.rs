//! Adding a machine: what `hc machine add` came to ([`Answer`]) and where one machine being added stands ([`target`], an explicit state machine).

pub mod target;

/// What `hc machine add` came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Added,
    /// It needs the person: the same command is opened in a terminal.
    Terminal,
    Failed(String),
}
