//! What the person (the window) and the command line do to the definitions: create, change, pause, resume, delete, approve, override, and the Settings switches. Each writes the
//! definitions file atomically and returns the outputs the change causes. An agent's creation or change arrives paused (see [`crate::definition::make`]); only the window's `resume` lifts the banner.

use super::{Engine, Output};
use crate::definition::{self, Maker, make};
use crate::model::{Action, Definition, Override, Paused, Request, Settings, Source, Status};
use crate::run;
use crate::timer;
use crate::workspace::Workspace;
use crate::model::Ms;

/// A definition that was made, and what making it set going.
pub struct Created {
    pub definition: Definition,
    pub outputs: Vec<Output>,
}

impl Engine {
    pub(crate) fn resync(&mut self, now: Ms, out: &mut Vec<Output>) {
        let list: Vec<Workspace> = self.slots.values().map(|s| s.ws.clone()).collect();
        self.sync_workspaces(now, list, out);
        let all: Vec<(String, Vec<String>)> = self.slots.iter().map(|(k, s)| (k.clone(), s.instances.keys().cloned().collect())).collect();
        for (ws, ids) in all {
            for id in ids {
                self.sync_active(&ws, &id, now, out);
            }
        }
        out.push(Output::Changed);
        if let Some(w) = self.next_wake() {
            out.push(Output::Wake(w));
        }
    }

    /// Makes an automation from a request. `directory`/`workspace_name`: the workspace the caller is in. The person's own start active (`paused`: unless asked for); an agent's arrive paused.
    pub fn create(&mut self, request: Request, source: Source, directory: Option<&str>, workspace_name: &str, paused: bool, now: Ms) -> Result<Created, String> {
        self.reload_if_changed();
        let maker = Maker { source, directory, workspace_name, default_tz: self.default_tz.as_deref(), now };
        let definition = make(request, &maker, &self.file.settings, paused)?;
        self.file.automations.push(definition.clone());
        if let Err(e) = self.save_file() {
            self.file.automations.pop();
            return Err(e.0);
        }
        let mut outputs = Vec::new();
        self.resync(now, &mut outputs);
        Ok(Created { definition, outputs })
    }

    /// Changes an automation: the same rules as creating it. Its history and its workspaces' memories stay; a changed command needs approval again.
    pub fn update(&mut self, id: &str, request: Request, source: Source, workspace_name: &str, now: Ms) -> Result<Created, String> {
        self.reload_if_changed();
        let at = self.file.automations.iter().position(|d| d.id == id).ok_or_else(|| format!("Automation not found: {id}"))?;
        let old = self.file.automations[at].clone();
        let maker = Maker { source, directory: old.directory.as_deref(), workspace_name, default_tz: self.default_tz.as_deref(), now };
        let mut definition = make(request, &maker, &self.file.settings, false)?;
        definition.id = old.id.clone();
        definition.time.created = old.time.created;
        // A shipped automation the person edited is still the shipped one: restoring the defaults must not add it a second time.
        if matches!(old.source, Source::Default { .. }) {
            definition.source = old.source.clone();
        }
        definition.shell_approved = match (&old.action, &definition.action) {
            (Action::Shell { command: a }, Action::Shell { command: b }) if a == b => old.shell_approved.clone(),
            _ => None,
        };
        // Saving keeps the status it had: an automation that waits for review or was paused stays so until the person resumes it; the editor's save is not a resume.
        definition.status = old.status;
        definition.approval = old.approval.clone();
        let was_flagged = self.flagged.remove(id);
        self.file.automations[at] = definition.clone();
        if let Err(e) = self.save_file() {
            self.file.automations[at] = old;
            if was_flagged {
                self.flagged.insert(id.to_owned());
            }
            return Err(e.0);
        }
        // A changed trigger starts its schedule again.
        for slot in self.slots.values_mut() {
            slot.instances.remove(id);
            if let Some(rt) = slot.state.automations.get_mut(id) {
                rt.next_due_at = None;
                if rt.status == Status::Done {
                    rt.status = definition.status;
                }
            }
        }
        let mut outputs = Vec::new();
        self.resync(now, &mut outputs);
        Ok(Created { definition, outputs })
    }

    pub fn delete(&mut self, id: &str, now: Ms) -> Result<Vec<Output>, String> {
        self.reload_if_changed();
        let before = self.file.automations.len();
        self.file.automations.retain(|d| d.id != id);
        if self.file.automations.len() == before {
            return Err(format!("Automation not found: {id}"));
        }
        self.file.overrides.retain(|o| o.automation != id);
        self.flagged.remove(id);
        self.save_file().map_err(|e| e.0)?;
        let mut out = Vec::new();
        let tickets: Vec<u64> = self.tickets.iter().filter(|(_, t)| t.automation == id).map(|(k, _)| *k).collect();
        let workspaces: Vec<String> = self.slots.keys().cloned().collect();
        for ws in workspaces {
            for ticket in &tickets {
                self.feed_delivery(&ws, crate::deliver::Event::Withdraw { ticket: *ticket }, now, &mut out);
            }
            if let Some(slot) = self.slots.get_mut(&ws) {
                slot.instances.remove(id);
                slot.state.automations.remove(id);
            }
            self.save_state(&ws);
        }
        self.tickets.retain(|_, t| t.automation != id);
        out.push(Output::Changed);
        Ok(out)
    }

    /// Pauses an automation: in every workspace (`workspace: None`: the definition) or in one.
    pub fn pause(&mut self, id: &str, workspace: Option<&str>, now: Ms) -> Result<Vec<Output>, String> {
        self.reload_if_changed();
        let mut out = Vec::new();
        match workspace {
            None => {
                let def = self.file.automations.iter_mut().find(|d| d.id == id).ok_or_else(|| format!("Automation not found: {id}"))?;
                if def.status == Status::Paused {
                    return Ok(out);
                }
                def.status = Status::Paused;
                def.time.updated = now;
                self.save_file().map_err(|e| e.0)?;
            }
            Some(ws) => {
                let rt = self.runtime_mut(ws, id).ok_or_else(|| format!("Automation not found in this workspace: {id}"))?;
                if rt.status != Status::Active {
                    return Ok(out);
                }
                rt.status = Status::Paused;
                rt.paused = Some(Paused::User);
                self.save_state(ws);
            }
        }
        self.cancel_runs(id, now, &mut out);
        self.resync(now, &mut out);
        Ok(out)
    }

    /// Why the command line may not resume an automation: it waits for the person's review (an agent made it, or it was changed outside rundr), or it is a shell action whose exact command was never approved.
    /// Only the window's page resumes those: it shows what they do first.
    /// Reads the definitions file again when another process wrote it (what every command does first), for a caller that asks about a definition before the command.
    pub fn refresh_definitions(&mut self) {
        self.reload_if_changed();
    }

    pub fn resume_refusal_for_cli(&self, id: &str) -> Option<String> {
        let def = self.definition(id)?;
        if self.flagged.contains(id) {
            return Some(format!("{id}: {}. An automation changed outside rundr is resumed in rundr's Automations page, where its trigger, action and mode are shown first", definition::OUTSIDE));
        }
        if def.approval.is_some() {
            return Some(format!("{id} was made by an agent and waits for you: review and resume it in rundr's Automations page (an agent cannot approve its own automation)"));
        }
        if let Action::Shell { command } = &def.action
            && def.shell_approved.as_deref() != Some(command.as_str())
        {
            return Some("a shell action is approved only in rundr's Automations page".to_owned());
        }
        None
    }

    /// Resumes a paused automation (the window's own press: it also lifts the approval banner of an agent's). A missed `at` runs once; a repeating timer resumes at its next slot; an event
    /// that was held because it could not be delivered runs again.
    pub fn resume(&mut self, id: &str, workspace: Option<&str>, now: Ms) -> Result<Vec<Output>, String> {
        self.reload_if_changed();
        let mut out = Vec::new();
        match workspace {
            None => {
                let def = self.file.automations.iter_mut().find(|d| d.id == id).ok_or_else(|| format!("Automation not found: {id}"))?;
                def.status = Status::Active;
                def.approval = None;
                // The person looked at it and resumed it: what was changed outside rundr is theirs now (the next save seals it).
                self.flagged.remove(id);
                def.time.updated = now;
                self.save_file().map_err(|e| e.0)?;
                // A definition-level resume is every workspace's: what paused one of them for a reason stays.
            }
            Some(ws) => {
                let rt = self.runtime_mut(ws, id).ok_or_else(|| format!("Automation not found in this workspace: {id}"))?;
                if rt.status == Status::Paused {
                    rt.status = Status::Active;
                    rt.paused = None;
                    rt.failures = 0;
                    let held = rt.held.take();
                    self.save_state(ws);
                    if let Some(held) = held && let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(id)) {
                        inst.queue.push_front(held.event);
                    }
                }
            }
        }
        self.resync(now, &mut out);
        let all: Vec<(String, String)> = self.slots.iter().flat_map(|(k, s)| s.instances.keys().map(move |i| (k.clone(), i.clone()))).filter(|(_, i)| i == id).collect();
        for (ws, id) in all {
            self.pump(&ws, &id, now, &mut out);
        }
        self.replay_all(id, now, &mut out);
        Ok(out)
    }

    pub(crate) fn cancel_runs(&mut self, id: &str, now: Ms, out: &mut Vec<Output>) {
        let all: Vec<(String, Vec<u64>)> = self.slots.iter().filter_map(|(k, s)| s.instances.get(id).map(|i| (k.clone(), i.runs.keys().copied().collect::<Vec<u64>>()))).filter(|(_, t)| !t.is_empty()).collect();
        for (ws, tickets) in all {
            for ticket in tickets {
                self.feed_run(&ws, id, ticket, run::Event::Cancel, now, out);
            }
        }
    }

    /// Approves a shell action's exact command (the person, in the window: never an agent or the command line).
    pub fn approve_shell(&mut self, id: &str, now: Ms) -> Result<(), String> {
        self.reload_if_changed();
        let def = self.file.automations.iter_mut().find(|d| d.id == id).ok_or_else(|| format!("Automation not found: {id}"))?;
        let Action::Shell { command } = &def.action else { return Err("only a shell action needs approval".into()) };
        def.shell_approved = Some(command.clone());
        def.time.updated = now;
        self.save_file().map_err(|e| e.0)
    }

    /// Replaces the Settings switches.
    pub fn set_settings(&mut self, settings: Settings) -> Result<(), String> {
        self.reload_if_changed();
        let before = std::mem::replace(&mut self.file.settings, settings);
        self.save_file().inspect_err(|_| self.file.settings = before).map_err(|e| e.0)
    }

    /// A workspace's own version of a global automation: off, or its own instruction, script, target or mode. The global one stays as it is.
    pub fn set_override(&mut self, ov: Override, now: Ms) -> Result<Vec<Output>, String> {
        self.reload_if_changed();
        let def = self.definition(&ov.automation).ok_or_else(|| format!("Automation not found: {}", ov.automation))?;
        if let Some(a) = &ov.action
            && a.kind() != def.action.kind()
        {
            return Err(format!("an override keeps the kind of the action: a {} stays a {}", def.action.kind(), def.action.kind()));
        }
        if matches!(ov.action, Some(Action::Shell { .. })) {
            return Err("a shell command is not overridden per workspace".into());
        }
        if let Some(a) = &ov.action {
            let request = Request { name: def.name.clone(), trigger: def.trigger.clone(), action: a.clone(), expires: None, directory: None, session_id: None, scope: None, mode: None, catch_up: None, max_runs: None, wait_turn: None, tell_parent: None };
            crate::definition::validate(&request)?;
        }
        let automation = ov.automation.clone();
        self.file.overrides.retain(|o| !(o.automation == ov.automation && o.workspace == ov.workspace));
        let empty = !ov.disabled && ov.action.is_none() && ov.to.is_none() && ov.mode.is_none();
        if !empty {
            self.file.overrides.push(ov);
        }
        self.save_file().map_err(|e| e.0)?;
        let mut out = Vec::new();
        self.resync(now, &mut out);
        self.replay_all(&automation, now, &mut out);
        Ok(out)
    }

    /// Whether the definitions already hold the default with this key.
    pub fn has_default(&self, key: &str) -> bool {
        self.file.automations.iter().any(|d| matches!(&d.source, Source::Default { key: k } if k == key))
    }

    /// Adds a finished definition as it is (defaults, the migration): its id and status are the caller's.
    pub fn insert(&mut self, definition: Definition, now: Ms) -> Result<Vec<Output>, String> {
        self.reload_if_changed();
        self.file.automations.push(definition);
        if let Err(e) = self.save_file() {
            self.file.automations.pop();
            return Err(e.0);
        }
        let mut out = Vec::new();
        self.resync(now, &mut out);
        Ok(out)
    }
}

impl Engine {
    /// A timer's plan, for `rundr automations validate`.
    pub fn plan_words(definition: &Definition, now: Ms) -> Option<String> {
        let plan = timer::plan_of(&definition.trigger, &definition.tz, definition.expires_at, definition.catch_up, now)?;
        let tz = crate::time::zone(Some(&definition.tz), None).ok()?;
        let next = match plan {
            timer::Plan::Once { at, .. } => Some(at),
            timer::Plan::Every { first, .. } => Some(first),
            timer::Plan::Cron { cron, tz, .. } => cron.next(&tz, now),
        }?;
        Some(crate::time::civil_text(next, &tz))
    }
}
