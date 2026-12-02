//! Reaching the terminals of a workspace for Automations, whether or not the window shows them.
//!
//! **Typing.** The window's terminal layer attaches only the panes in front, but the core lets any client attach to any live terminal, here or on another machine, and type into it. A message for
//! a terminal the window does not show goes through [`rundr_core::hc::Core::type_once`] on a worker: one more viewer at the terminal's *own* size (read from its record, so the program is not
//! resized: a terminal is as small as its smallest viewer), the bytes as input, no focus frame (so the core does not count the terminal as looked at), and gone again. Nothing on screen
//! changes: no tab is selected, nothing is resized, the keyboard stays where it is. The terminal's own rules are the engine's: never while the person typed in it in the last ten seconds
//! (tracked per terminal, [`Rundr::auto_person_typed`]), never while its agent waits for an answer (`blocked`: an Enter could answer a permission question), at most one message a minute.
//!
//! **What still waits, each named** (the engine's `View`, [`Rundr::auto_blocked`]): the terminal's machine is not connected (`not available on vps: <the connection's own words>`), the core is
//! not (`waiting for the connection to the core`), its agent waits for an answer, or the person typed a moment ago. Nothing waits "to be in front".
//!
//! **A fresh agent** is a new tab of the workspace named after the automation, started the way every agent is (`launch::agent_argv`: the person's shell runs the program's `run` command from
//! `programs.json`, and stays when it exits), in the workspace's folder, on its machine, with the label `rundr.automation` on its terminal. The tab is added without selecting it, in the
//! workspace in front or not. It is **ready** when the core reports it as an agent: the program reported itself (OSC 7501), which the app reads as `program.agent` in the terminal's record
//! (the same detection the agents list uses). The engine types the message once it is, and gives up after `READY_AFTER` (the automation pauses, with the reason).

use std::collections::VecDeque;

use rundr_automations::deliver::{Reach, View};
use rundr_automations::engine::Input;
use rundr_core::model::Tab;
use serde_json::{Value, json};

use crate::requests::ask::Agent;
use crate::state::Rundr;
use crate::{launch, programs};

impl Rundr {
    /// Why the machine of `address` cannot be typed into now, in the words the app has for it: the machine's list entry, and the connection's own error where its layout cannot be read.
    fn auto_machine_why(&self, machine: &str) -> Option<String> {
        let listed = self.machines.iter().find(|m| m["name"] == machine).and_then(|m| m["state"].as_str()).filter(|s| *s != "connected").map(str::to_owned);
        match (self.require_document(Some(machine)), listed) {
            (Err(why), _) => Some(format!("not available on {machine}: {why}")),
            (Ok(()), Some(state)) => Some(format!("not available on {machine}: it is {state}")),
            (Ok(()), None) => None,
        }
    }

    /// Why `a` cannot be typed into now, if it cannot (see the module's words).
    pub(super) fn auto_blocked(&self, a: &Agent) -> Option<String> {
        if let Some((machine, _)) = a.address.split_once('/')
            && let Some(why) = self.auto_machine_why(machine)
        {
            return Some(why);
        }
        if self.core.is_none() && !crate::scenes::seams_allowed() {
            return Some("waiting for the connection to the core".to_owned());
        }
        if self.live.get(&a.address).and_then(|r| r["status"].as_str()) == Some("blocked") {
            return Some(format!("{} is waiting for your answer", a.name));
        }
        None
    }

    /// How many tabs automations started for a fresh agent are still open in the space, from the core's own records (the label `rundr.automation` and a terminal that still lives).
    pub(super) fn auto_fresh_open(&self, space: &str) -> usize {
        let on = self.machine_of(space);
        let label = rundr_core::mirror::local(space, on.as_deref());
        self.live
            .values()
            .filter(|r| r["state"] == "live" && r.pointer("/labels/rundr.automation").and_then(Value::as_str).is_some_and(|a| !a.is_empty()) && r.pointer("/labels/herdr.space").and_then(Value::as_str) == Some(label))
            .count()
    }

    /// What the engine sees of a workspace's terminals: every agent and whether it can be typed into now, which one a message goes to when it names none, which are agents (a fresh one's
    /// terminal is ready when it is), and how many fresh-agent tabs are open against how many may be.
    pub(super) fn auto_view(&self, space: &str) -> View {
        let agents = self.ask_agents(space);
        let focused = self.model.space(space).and_then(|sp| sp.active_tab()).and_then(|tab| tab.focused_pane());
        let default = agents
            .iter()
            .find(|a| focused.as_deref().is_some_and(|p| self.pane_key(p) == a.key))
            .or_else(|| (agents.len() == 1).then(|| &agents[0]))
            .map(|a| a.address.clone());
        let reach: Vec<Reach> = agents.iter().map(|a| Reach { address: a.address.clone(), blocked: self.auto_blocked(a) }).collect();
        let ready = reach.iter().filter(|r| r.blocked.is_none()).map(|r| r.address.clone()).collect();
        let cap = self.automations.as_ref().map(|a| a.engine.settings().fresh_tabs_max);
        View { agents: reach, default, ready, fresh_open: self.auto_fresh_open(space), fresh_cap: cap }
    }

    /// Types `bytes` into `terminal` of the workspace and answers the engine with whether it worked. A terminal the window has attached is typed into through that attachment (as the keyboard
    /// does, without counting as the person typing); any other is typed into by a viewer of its own on a worker, and the answer comes back through the poll.
    pub(super) fn auto_type(&mut self, workspace: String, terminal: String, bytes: Vec<u8>, queue: &mut VecDeque<Input>) {
        let space = self.auto_space(&workspace);
        let agent = space.as_deref().and_then(|space| self.ask_agents(space).into_iter().find(|a| a.address == terminal));
        let Some((space, agent)) = space.zip(agent) else {
            queue.push_back(Input::Sent { workspace, now: self.autos_now(), result: Err("the terminal went away".to_owned()) });
            return;
        };
        // The window's own attachment, or no core at all (a scene or a test: the typing is recorded, as `type_into` does).
        if agent.attached || self.core.is_none() {
            let result = if self.type_into(&agent.key, &bytes) {
                self.tell.sent(&space, bytes, std::time::Instant::now());
                Ok(())
            } else {
                Err("the terminal went away".to_owned())
            };
            queue.push_back(Input::Sent { workspace, now: self.autos_now(), result });
            return;
        }
        let Some(core) = self.core.clone() else { return };
        let size = self.live.get(&terminal).map(|r| (r["cols"].as_u64().unwrap_or(0) as u16, r["rows"].as_u64().unwrap_or(0) as u16)).filter(|(c, r)| *c > 0 && *r > 0);
        let Some((cols, rows)) = size else {
            queue.push_back(Input::Sent { workspace, now: self.autos_now(), result: Err("its size is not known yet".to_owned()) });
            return;
        };
        let facts = crate::terms::display_facts(&crate::theme::terminal_config(&self.settings, self.dark()));
        self.auto_work("rundr-automation-type", move || {
            let result = core.type_once(&terminal, cols, rows, facts, &bytes).map_err(|e| format!("{e:#}"));
            Box::new(move |now| Input::Sent { workspace, now, result })
        });
    }

    /// Starts a fresh agent of `program` for the automation in a new tab of the space (named after it; `first`: the message it starts with, where the run presses Enter) and answers with its
    /// terminal's address. The tab is added without being selected, and the space is not brought to the front, whichever it is.
    pub(super) fn auto_new_agent(&mut self, space: &str, name: &str, automation: &str, program: &str, first: Option<&str>) -> Result<String, String> {
        let argv = programs::run_argv(program).ok_or_else(|| format!("{program:?} is not an agent rundr knows how to start"))?;
        let folder = self.folder_for(space);
        let on = self.machine_of(space);
        let (ctx, pane) = (self.model.fresh_id_on("tb", on.as_deref()), self.model.fresh_id_on("p", on.as_deref()));
        let run = launch::agent_argv(Some(argv.clone()), first, on.as_deref()).or(Some(argv));
        let addr = self.spawn_with(run, folder, space, &ctx, on.as_deref(), json!({ "rundr.automation": automation }))?;
        let keep = self.model.space(space).and_then(|p| p.active.clone());
        self.model.add_tab(space, Tab::new(&ctx, name, &pane, &addr));
        if let Some(p) = self.model.space_mut(space) {
            p.active = keep;
        }
        Ok(addr)
    }
}
