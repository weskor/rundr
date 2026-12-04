//! What the engine puts in the definitions by itself: the shipped defaults (once each) and the migration of the old per-space "Tell the agent" switches (once).

use serde::{Deserialize, Serialize};

use super::{Engine, Output};
use crate::defaults;
use crate::model::{Action, Definition, Mode, Ms, Scope, Source, Status, Times, Trigger};
use crate::workspace::Workspace;

/// The prompt of a migrated automation: the old one-line message, `[rundr] !565: check failed: "test" (stage test). See Overview.`
pub const TELL_PROMPT: &str = "[rundr] {request}: {clause}. See Overview.";

/// What a space's old switches said.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tell {
    pub workspace: Workspace,
    pub on: bool,
    pub enter: bool,
}

impl Engine {
    /// Ships the defaults that were never shipped into this file, paused. A default the person deleted does not come back.
    pub fn seed_defaults(&mut self, now: Ms) -> Result<Vec<Output>, String> {
        self.reload_if_changed();
        let mut added = false;
        for d in defaults::all() {
            if self.file.seeded.iter().any(|k| k == d.key) {
                continue;
            }
            self.file.seeded.push(d.key.to_owned());
            if !self.has_default(d.key) {
                self.file.automations.push(defaults::definition(&d, now));
            }
            added = true;
        }
        if !added {
            return Ok(Vec::new());
        }
        self.save_file().map_err(|e| e.0)?;
        let mut out = Vec::new();
        self.resync(now, &mut out);
        Ok(out)
    }

    /// Puts back the shipped defaults that are not in the definitions now, the ones the person deleted too (paused, as they always arrive): the empty state's "Add the shipped automations".
    /// A default that is there is left as the person has it.
    pub fn restore_defaults(&mut self, now: Ms) -> Result<Vec<Output>, String> {
        self.reload_if_changed();
        let mut added = false;
        for d in defaults::all() {
            if self.has_default(d.key) {
                continue;
            }
            if !self.file.seeded.iter().any(|k| k == d.key) {
                self.file.seeded.push(d.key.to_owned());
            }
            self.file.automations.push(defaults::definition(&d, now));
            added = true;
        }
        if !added {
            return Ok(Vec::new());
        }
        self.save_file().map_err(|e| e.0)?;
        let mut out = Vec::new();
        self.resync(now, &mut out);
        Ok(out)
    }

    /// Whether the old "Tell the agent" switches were already migrated.
    pub fn migrated_tell(&self) -> bool {
        self.file.migrated.iter().any(|m| m == "tell")
    }

    /// The old per-space switches become one automation per space that had **Tell the agent** on: `forge` `*`, the one-line text it typed, the same mode (Enter or not), active, in that
    /// workspace only. Once: a second call changes nothing, and neither does deleting the automation afterwards.
    pub fn migrate_tell(&mut self, tells: &[Tell], now: Ms) -> Result<Vec<Output>, String> {
        self.reload_if_changed();
        if self.migrated_tell() {
            return Ok(Vec::new());
        }
        for tell in tells.iter().filter(|t| t.on) {
            self.file.automations.push(Definition {
                id: crate::model::new_id(now),
                name: "Tell the agent".to_owned(),
                trigger: Trigger::Event { server: "forge".to_owned(), event: "*".to_owned(), args: None },
                action: Action::Prompt { prompt: TELL_PROMPT.to_owned(), to: None },
                expires: None,
                expires_at: None,
                scope: Scope::Workspace,
                directory: Some(tell.workspace.directory.clone()),
                session_id: None,
                tz: "UTC".to_owned(),
                mode: if tell.enter { Mode::Enter } else { Mode::Wait },
                catch_up: true,
                max_runs: None,
                wait_turn: false,
                tell_parent: false,
                status: Status::Active,
                source: Source::Migrated,
                approval: None,
                shell_approved: None,
                time: Times { created: now, updated: now },
            });
        }
        self.file.migrated.push("tell".to_owned());
        self.save_file().map_err(|e| e.0)?;
        let mut out = Vec::new();
        self.resync(now, &mut out);
        Ok(out)
    }
}
