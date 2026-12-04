//! A workspace ("space" in the window): the folder an automation runs in, for the engine. The state and the history of an automation are kept per workspace, under its key.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// What the engine knows of one workspace, given by the app each time something about the workspaces changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    /// Where its automations' state is filed: `local:<folder>` or `<machine>:<folder>`. The same folder is the same workspace after a restart, whatever the space's id.
    pub key: String,
    pub name: String,
    /// The checkout's top folder, as automations name it in `directory`.
    pub directory: String,
    pub repo: String,
    pub branch: String,
    /// Another machine's workspace: rundr reads merge requests and git history here only for this computer.
    pub machine: Option<String>,
    /// Whether it is the workspace in front (its terminals are the attached ones).
    pub front: bool,
}

impl Workspace {
    pub fn key_of(machine: Option<&str>, directory: &str) -> String {
        format!("{}:{}", machine.unwrap_or("local"), directory.trim_end_matches('/'))
    }

    /// Why an automation that needs `what` (a source or a tool of this computer) is not available here.
    pub fn unavailable(&self, what: &str) -> Option<String> {
        self.machine.as_ref().map(|m| format!("not available on {m}: rundr reads {what} on this computer only"))
    }
}

/// A short, file-name-safe id of a workspace key.
pub fn file_id(key: &str) -> String {
    Sha256::digest(key.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}
