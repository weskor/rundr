//! Listing: an automation as one workspace sees it (OpenCode's `Automation.Info`), for the lists of the window and the command line.

use super::Engine;
use crate::model::{Action, Definition, Info, InfoTimes, Mode, Paused, Runtime, Scope, Status, iso};
use crate::workspace::Workspace;

/// What one workspace shows of an automation beside its definition: the action and mode with that workspace's override applied, what a run in flight says, and why it is not available there.
pub struct Shown<'a> {
    pub action: Action,
    pub mode: Mode,
    pub note: Option<&'a str>,
    pub unavailable: Option<String>,
    /// While a message waits for its moment: why.
    pub waiting: Option<String>,
}

impl Shown<'static> {
    /// The definition as it stands: no override, nothing in flight, available.
    pub fn plain(def: &Definition) -> Shown<'static> {
        Shown { action: def.action.clone(), mode: def.mode, note: None, unavailable: None, waiting: None }
    }
}

/// `def` as one workspace sees it. `rt`: what it remembers there (none: it has not run).
pub fn info_of(def: &Definition, rt: Option<&Runtime>, workspace: &str, directory: &str, shown: Shown<'_>) -> Info {
    let Shown { action, mode, note, unavailable, waiting } = shown;
    let status = if def.status == Status::Paused { Status::Paused } else { rt.map_or(def.status, |r| r.status) };
    let paused = match (def.status, rt.and_then(|r| r.paused.clone())) {
        (_, Some(p)) => Some(p),
        (Status::Paused, None) => Some(Paused::User),
        _ => None,
    };
    let last_output = note.map(str::to_owned).or_else(|| rt.and_then(|r| r.last_output.clone())).or_else(|| def.approval.as_ref().map(|a| a.words()));
    Info {
        id: def.id.clone(),
        name: def.name.clone(),
        directory: if def.scope == Scope::All { directory.to_owned() } else { def.directory.clone().unwrap_or_else(|| directory.to_owned()) },
        session_id: def.session_id.clone(),
        trigger: def.trigger.clone(),
        tz: def.tz.clone(),
        action,
        expires: def.expires_at.map(iso),
        status,
        next_due_at: rt.and_then(|r| r.next_due_at).map(iso),
        run_count: rt.map_or(0, |r| r.run_count),
        last_run_at: rt.and_then(|r| r.last_run_at).map(iso),
        last_outcome: rt.and_then(|r| r.last_outcome),
        last_output,
        state: rt.and_then(|r| r.state.clone()),
        time: InfoTimes { created: iso(def.time.created), updated: iso(def.time.updated) },
        scope: def.scope,
        mode,
        workspace: workspace.to_owned(),
        paused,
        approval: def.approval.clone(),
        unavailable,
        waiting,
    }
}

impl Engine {
    /// Why the message of automation `id` waits in `workspace`, with what kind of reason it is ([`crate::gate::Cause`]: what the page offers depends on it), while one does.
    pub fn waiting_why(&self, workspace: &str, id: &str) -> Option<crate::gate::Why> {
        let slot = self.slots.get(workspace)?;
        let inst = slot.instances.get(id)?;
        inst.runs.values().find_map(|r| if let crate::run::State::Delivering { why: Some(why), .. } = r { Some(why.clone()) } else { None }).or_else(|| inst.remote_waiting.clone())
    }

    /// The automations that apply to a workspace, oldest first, each with what it remembers there.
    pub fn list(&self, workspace: &str) -> Vec<Info> {
        let Some(slot) = self.slots.get(workspace) else { return Vec::new() };
        let mut defs: Vec<&Definition> = self.file.automations.iter().filter(|d| Self::applies(d, &slot.ws)).collect();
        defs.sort_by_key(|d| d.time.created);
        defs.into_iter()
            .map(|def| {
                let eff = self.effective(def, workspace);
                let rt = slot.state.automations.get(&def.id);
                let note = slot.instances.get(&def.id).and_then(|i| i.note.as_deref());
                let waiting = slot.instances.get(&def.id).and_then(|i| i.runs.values().find_map(|r| if let crate::run::State::Delivering { why: Some(why), .. } = r { Some(why.words.clone()) } else { None }).or_else(|| i.remote_waiting.as_ref().map(|w| w.words.clone())));
                let mut unavailable = Self::unavailable(def, &slot.ws);
                if unavailable.is_none() && eff.off {
                    unavailable = Some("switched off for this workspace".to_owned());
                }
                if unavailable.is_none() {
                    unavailable = slot.blocked.clone();
                }
                let mut info = info_of(def, rt, workspace, &slot.ws.directory, Shown { action: eff.action, mode: eff.mode, note, unavailable, waiting });
                if self.flagged.contains(&def.id) {
                    crate::definition::mark_outside(&mut info);
                }
                info
            })
            .collect()
    }

    /// The workspaces the engine knows now.
    pub fn workspaces(&self) -> Vec<Workspace> {
        self.slots.values().map(|s| s.ws.clone()).collect()
    }

    /// Why a workspace's own state cannot be read, if it cannot.
    pub fn blocked(&self, workspace: &str) -> Option<&str> {
        self.slots.get(workspace).and_then(|s| s.blocked.as_deref())
    }
}
