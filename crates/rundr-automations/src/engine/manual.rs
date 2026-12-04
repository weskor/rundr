//! What the person does by hand that is not editing a definition: run one now (on a sample event, for real), duplicate one, switch every automation off or on, change the Settings, skip a
//! message that waits or ask for it now, and forget a workspace's overrides and state.

use super::{By, Engine, Output};
use crate::model::{Definition, Event, Ms, Scope, Settings, Source, Status, new_id};
use crate::run;

impl Engine {
    /// Runs an automation in a workspace now, for real: its action is carried out as if its trigger had happened (a message is typed into the agent, a notification shown, a command run), under the
    /// delivery rules and with the history entry a run has. `event`: the event it is run on (an event trigger needs one: a sample); a timer's needs none. The person's own press: it is refused
    /// while the automation waits for review (made by an agent, or changed outside rundr), is off for the workspace, is not available there, or **Run automations** is off.
    pub fn run_now(&mut self, by: By, id: &str, workspace: &str, event: Option<Event>, now: Ms) -> Result<Vec<Output>, String> {
        self.reload_if_changed();
        if !self.file.settings.run {
            return Err("Run automations is off: turn it on in Settings first".to_owned());
        }
        let def = self.definition(id).cloned().ok_or_else(|| format!("Automation not found: {id}"))?;
        if self.flagged.contains(id) {
            return Err(crate::definition::OUTSIDE.to_owned());
        }
        if let Some(a) = &def.approval {
            return Err(a.words());
        }
        let slot = self.slots.get(workspace).ok_or_else(|| "That workspace is not open".to_owned())?;
        if !Self::applies(&def, &slot.ws) {
            return Err("This automation does not apply to that workspace".to_owned());
        }
        if self.effective(&def, workspace).off {
            return Err("It is switched off for this workspace".to_owned());
        }
        if let Some(why) = Self::unavailable(&def, &slot.ws) {
            return Err(why);
        }
        if let Some(why) = &slot.blocked {
            return Err(why.clone());
        }
        if matches!(def.trigger, crate::model::Trigger::Event { .. }) && event.is_none() {
            return Err("An automation that waits for an event needs an event to run on: pick a sample".to_owned());
        }
        // Paused (by anyone: an agent's automation arrives so) or finished: a person resumes it first. The page does not offer it, and the palette's command is not listed, but the engine is the one that says no.
        if def.status != Status::Active || self.slots.get(workspace).and_then(|s| s.state.automations.get(id)).is_none_or(|rt| rt.status != Status::Active) {
            return Err("It is paused or finished: resume it before running it".to_owned());
        }
        let mut begin = self.make_begin(&def, workspace, event, None, false);
        // Only a person in a window may be asked a question by the script: the command line is not known to be one.
        begin.by = if by == By::Window { crate::run::Starter::Person } else { crate::run::Starter::Cli };
        let ticket = self.ticket(workspace, id);
        let mut out = Vec::new();
        self.feed_run(workspace, id, ticket, run::Event::Begin { begin: Box::new(begin), ticket, now }, now, &mut out);
        if let Some(w) = self.next_wake() {
            out.push(Output::Wake(w));
        }
        Ok(out)
    }

    /// A copy of an automation, paused, under the name "<name> copy", with no history and no approval of a shell command: the person edits it, then resumes it.
    pub fn duplicate(&mut self, id: &str, now: Ms) -> Result<super::Created, String> {
        self.reload_if_changed();
        let old = self.definition(id).cloned().ok_or_else(|| format!("Automation not found: {id}"))?;
        let copy = Definition {
            id: new_id(now),
            name: format!("{} copy", old.name),
            status: Status::Paused,
            source: Source::User,
            approval: None,
            shell_approved: None,
            time: crate::model::Times { created: now, updated: now },
            ..old
        };
        self.file.automations.push(copy.clone());
        if let Err(e) = self.save_file() {
            self.file.automations.pop();
            return Err(e.0);
        }
        let mut outputs = Vec::new();
        self.resync(now, &mut outputs);
        Ok(super::Created { definition: copy, outputs })
    }

    /// Replaces the Settings and applies them at once: with **Run automations** off every run in flight is let go and every timer waits; on again, timers resume at their next slot.
    pub fn apply_settings(&mut self, settings: Settings, now: Ms) -> Result<Vec<Output>, String> {
        self.reload_if_changed();
        let off = self.file.settings.run && !settings.run;
        let turned_on = !self.file.settings.run && settings.run;
        self.set_settings(settings)?;
        let mut out = Vec::new();
        if off {
            let ids: Vec<String> = self.file.automations.iter().map(|d| d.id.clone()).collect();
            for id in ids {
                self.cancel_runs(&id, now, &mut out);
            }
        }
        self.resync(now, &mut out);
        if turned_on {
            let ids: Vec<String> = self.file.automations.iter().map(|d| d.id.clone()).collect();
            for id in ids {
                self.replay_all(&id, now, &mut out);
            }
        }
        Ok(out)
    }

    /// "Skip this event": a message of the automation that waits for its moment in `workspace` is passed over. The run ends as **skipped** (`skipped by you`), its event is consumed (it is not
    /// delivered later and not replayed), and nothing else about the automation changes.
    pub fn skip_waiting(&mut self, id: &str, workspace: &str, now: Ms) -> Result<Vec<Output>, String> {
        let ticket = self
            .slots
            .get(workspace)
            .and_then(|s| s.instances.get(id))
            .and_then(|i| i.runs.iter().find(|(_, r)| matches!(r, run::State::Delivering { .. })).map(|(t, _)| *t))
            .ok_or_else(|| "Nothing of it waits to be delivered".to_owned())?;
        let mut out = Vec::new();
        self.feed_run(workspace, id, ticket, run::Event::Skipped { ticket, why: "skipped by you: this event was passed over while it waited".to_owned(), withdraw: true }, now, &mut out);
        if let Some(w) = self.next_wake() {
            out.push(Output::Wake(w));
        }
        Ok(out)
    }

    /// "Deliver now": the person asks for what waits in `workspace` (the minute between messages and the wait after a failed typing do not hold it any more; what they typed in the terminal
    /// a moment ago still does). The app looks at the terminals at once and answers.
    pub fn deliver_now(&mut self, workspace: &str, now: Ms) -> Vec<Output> {
        let mut out = Vec::new();
        self.feed_delivery(workspace, crate::deliver::Event::Hurry, now, &mut out);
        if self.slots.get(workspace).is_some_and(|s| s.waits()) && !out.iter().any(|o| matches!(o, Output::NeedView { workspace: w } if w == workspace)) {
            out.push(Output::NeedView { workspace: workspace.to_owned() });
        }
        out
    }

    /// What forgetting a workspace removes, for the question the person is asked first: `(its own automations, its overrides)`.
    pub fn forgettable(&self, workspace: &str) -> (usize, usize) {
        let directory = self.workspace_directory(workspace);
        let own = self.file.automations.iter().filter(|d| d.scope == Scope::Workspace && d.directory.as_deref().map(|x| x.trim_end_matches('/')) == directory.as_deref()).count();
        (own, self.file.overrides.iter().filter(|o| o.workspace == workspace).count())
    }

    fn workspace_directory(&self, workspace: &str) -> Option<String> {
        self.slots.get(workspace).map(|s| s.ws.directory.trim_end_matches('/').to_owned()).or_else(|| workspace.split_once(':').map(|(_, d)| d.trim_end_matches('/').to_owned()))
    }

    /// Deletes everything rundr keeps of a workspace: the automations that belong only to it, its overrides of the global ones, its saved state and its history. The global automations stay.
    pub fn forget_workspace(&mut self, workspace: &str, now: Ms) -> Result<Vec<Output>, String> {
        self.reload_if_changed();
        let directory = self.workspace_directory(workspace);
        let own: Vec<String> = self.file.automations.iter().filter(|d| d.scope == Scope::Workspace && d.directory.as_deref().map(|x| x.trim_end_matches('/')) == directory.as_deref()).map(|d| d.id.clone()).collect();
        let mut out = Vec::new();
        for id in own {
            out.extend(self.delete(&id, now)?);
        }
        if self.file.overrides.iter().any(|o| o.workspace == workspace) {
            self.file.overrides.retain(|o| o.workspace != workspace);
            self.save_file().map_err(|e| e.0)?;
        }
        self.store.forget_workspace(workspace).map_err(|e| e.0)?;
        // What it remembered is gone, and so is what waited to be delivered; it is still open, so it starts again with nothing remembered.
        let tickets: Vec<u64> = self.tickets.iter().filter(|(_, t)| t.workspace == workspace).map(|(k, _)| *k).collect();
        for ticket in tickets {
            self.feed_delivery(workspace, crate::deliver::Event::Withdraw { ticket }, now, &mut out);
        }
        self.tickets.retain(|_, t| t.workspace != workspace);
        if let Some(slot) = self.slots.get_mut(workspace) {
            slot.state.automations.clear();
            slot.instances.clear();
        }
        self.resync(now, &mut out);
        // Resyncing may have written the empty state it just made: nothing of the workspace is kept on disk (it is written again when something happens in it).
        self.store.forget_workspace(workspace).map_err(|e| e.0)?;
        Ok(out)
    }
}
