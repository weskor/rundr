//! The engine of a scene or a test, in this process: what `rundr automation serve` does with herdr-core, done here against the scene's own terminals.
//!
//! A scene has no core and no engine process, so its client holds an engine of its own ([`rundr_automations::client::Client::attach_local`]) and this is the other half of it: it gives that engine the
//! agents' looks and the time, and carries out what it asks the way the scene can (a prepare with nothing read from a forge, a screen from the window's own copy, a send as the scene's stand-in for
//! `terminal.send`, which the agent standing in behind the terminal shows), answering it, until it asks no more. The same machines run as in the engine process (they are `rundr-automations`'s); what
//! is not run here is the process, the socket, the lease and the core.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;

use rundr_automations::deliver::{First, Spawned};
use rundr_automations::engine::{Input, Output};
use rundr_automations::model::Ms;
use rundr_automations::report::Rest;
use rundr_automations::script::Space;
use rundr_automations::sources::agent;
use rundr_automations::work;
use rundr_core::calls::If;
use rundr_service::exec::RunContext;
use rundr_service::reach::{Records, Space as Reach};
use serde_json::Value;

use crate::state::Rundr;

impl Rundr {
    /// One turn of the scene's engine: the agents are looked at, the time passes, and what the engine asks is done until it asks no more. True when something visible changed.
    pub(crate) fn local_pump(&mut self, now: Ms) -> bool {
        let Some(a) = self.automations.as_ref() else { return false };
        if !a.client.is_local() {
            return false;
        }
        let key_of: HashMap<String, String> = a.key_of.clone();
        let mut queue: VecDeque<Input> = VecDeque::new();
        let looks = self.local_looks(&key_of);
        if !looks.is_empty() {
            queue.push_back(Input::Agents { now, looks });
        }
        let a = self.automations.as_mut().expect("opened");
        let tick = a.wake.is_some_and(|w| w <= now) || a.client.delivering();
        if tick {
            a.wake = None;
            queue.push_back(Input::Tick { now });
        }
        let mut outs = a.client.take_pending();
        if let Some(engine) = a.client.local_engine() {
            outs.extend(engine.refresh(now));
        }
        let mut changed = false;
        for out in outs {
            changed |= self.local_do(out, now, &mut queue);
        }
        while let Some(input) = queue.pop_front() {
            let Some(engine) = self.automations.as_mut().and_then(|a| a.client.local_engine()) else { return changed };
            let outs = engine.handle(input);
            for out in outs {
                changed |= self.local_do(out, now, &mut queue);
            }
        }
        changed
    }

    /// Gives the scene's engine `inputs` now (a read of a request, a held message's answer) and carries out what it asks.
    pub(crate) fn local_feed(&mut self, inputs: Vec<Input>) -> bool {
        let now = rundr_feature_automations_ui::autos_now(self);
        let mut queue: VecDeque<Input> = inputs.into();
        let mut changed = false;
        while let Some(input) = queue.pop_front() {
            let Some(engine) = self.automations.as_mut().and_then(|a| a.client.local_engine()) else { return changed };
            let outs = engine.handle(input);
            for out in outs {
                changed |= self.local_do(out, now, &mut queue);
            }
        }
        changed
    }

    /// The agents of every space, as the engine's agent machine reads them.
    fn local_looks(&self, key_of: &HashMap<String, String>) -> Vec<(String, agent::Seen)> {
        self.agent_rows()
            .into_iter()
            .filter_map(|row| {
                let workspace = key_of.get(&row.space)?.clone();
                let name = self.live.get(&row.address).and_then(|r| r["program"]["name"].as_str()).unwrap_or("agent").to_owned();
                let since = self.tracker.changed.get(&row.address).map_or(0, |s| s.at as Ms);
                Some((workspace, agent::Seen { address: row.address, name, status: row.status, since }))
            })
            .collect()
    }

    /// What the engine sees of a workspace's terminals, from the window's records (the same view the engine process makes from the core's).
    fn local_view(&self, space: &str) -> rundr_automations::deliver::View {
        let terminals: Vec<String> = self.ask_agents(space).into_iter().chain(self.ask_agents_where(space, crate::automations::silent_record)).map(|a| a.address).collect();
        let records = Records { live: self.live.iter().map(|(k, v)| (k.clone(), v.clone())).collect() };
        let cap = self.automations.as_ref().map(|a| a.client.settings().fresh_tabs_max);
        rundr_service::reach::view(&Reach { id: space.to_owned(), terminals }, &records, &crate::automations::cli::programs(), true, cap)
    }

    /// A fresh agent in a scene: a new tab of the space (named after the automation, not selected) over a terminal that is a name only.
    fn local_spawn(&mut self, workspace: &str, automation: &str, name: &str, program: &str) -> Result<Spawned, String> {
        let space = self.auto_space(workspace).ok_or("the workspace went away")?;
        let argv = crate::programs::run_argv(program).ok_or_else(|| format!("{program:?} is not an agent rundr knows how to start"))?;
        let on = self.machine_of(&space);
        let (ctx, pane) = (self.model.fresh_id_on("tb", on.as_deref()), self.model.fresh_id_on("p", on.as_deref()));
        let address = self.spawn_with(Some(argv), self.folder_for(&space), &space, &ctx, on.as_deref(), serde_json::json!({ "rundr.automation": automation }))?;
        let keep = self.model.space(&space).and_then(|p| p.active.clone());
        self.model.add_tab(&space, rundr_core::model::Tab::new(&ctx, name, &pane, &address));
        if let Some(p) = self.model.space_mut(&space) {
            p.active = keep;
        }
        Ok(Spawned { address, first: First::None })
    }

    fn local_do(&mut self, out: Output, now: Ms, queue: &mut VecDeque<Input>) -> bool {
        match out {
            Output::Changed => return true,
            Output::Wake(at) => {
                if let Some(a) = self.automations.as_mut() {
                    a.wake = Some(a.wake.map_or(at, |w| w.min(at)));
                }
            }
            Output::NeedView { workspace } => {
                if let Some(space) = self.auto_space(&workspace) {
                    let view = self.local_view(&space);
                    queue.push_back(Input::View { workspace, now, view });
                }
            }
            Output::Read { workspace, terminal } => {
                let space = self.auto_space(&workspace);
                let key = space.as_deref().and_then(|s| self.ask_agents(s).into_iter().chain(self.ask_agents_where(s, crate::automations::silent_record)).find(|a| a.address == terminal)).map(|a| a.key);
                let result = key.and_then(|k| self.terms.get(&k)).map(|slot| slot.term.snapshot().lines.into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n")).ok_or_else(|| "the window has no copy of its screen".to_owned());
                queue.push_back(Input::Screen { workspace, now, terminal, result });
            }
            Output::Send { workspace, terminal, text, at, .. } => {
                let only_if = match at {
                    Rest::Idle => Some(If::Idle),
                    Rest::Done => None,
                };
                let result = self.scene_send(&terminal, &text, only_if);
                queue.push_back(Input::Sent { workspace, now, result });
            }
            Output::SendHeld { workspace, terminal, text, at, .. } => {
                let only_if = at.and_then(|rest| match rest {
                    Rest::Idle => Some(If::Idle),
                    Rest::Done => None,
                });
                let result = self.scene_send(&terminal, &text, only_if);
                queue.push_back(Input::HeldSent { workspace, terminal, now, result });
            }
            Output::ReadHeld { workspace, terminal } => queue.push_back(Input::HeldScreen { workspace, terminal, now, result: Ok(String::new()) }),
            Output::DropRecord { .. } => {}
            Output::WaitTurn { workspace, automation, terminal, .. } => queue.push_back(Input::TurnEnded { workspace, automation, terminal, now, result: Err("there is no core to wait on".to_owned()) }),
            Output::Spawn { workspace, automation, name, program, .. } => {
                let result = self.local_spawn(&workspace, &automation, &name, &program);
                queue.push_back(Input::Started { workspace, now, result });
            }
            Output::Notify { .. } | Output::Acted { .. } => return true,
            Output::Prepare { ticket, workspace, begin, allowlist, away_minutes, now: at } => {
                let begin = *begin;
                let info = Space { name: workspace.name.clone(), repo: workspace.repo.clone(), branch: workspace.branch.clone(), away_minutes };
                let ctx = RunContext::new(PathBuf::from(&workspace.directory), allowlist, Value::Null, Value::Null);
                let result = work::prepare(&begin, info, Rc::new(ctx), at);
                queue.push_back(Input::Prepared { ticket, now, result });
            }
            Output::RunShell { ticket, .. } => queue.push_back(Input::Shelled { ticket, now, exit: Some(126), output: "a scene runs no commands".to_owned() }),
        }
        false
    }
}
