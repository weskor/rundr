//! Reaching the terminals of a workspace for Automations, whether or not the window shows them, and only where it is safe to type.
//!
//! **Typing.** The window's terminal layer attaches only the panes in front, but the core lets any client attach to any live terminal, here or on another machine, and type into it. A message for
//! a terminal the window does not show goes through [`rundr_core::hc::Core::type_once`] on a worker: one more viewer at the terminal's *own* size (read from its record, so the program is not
//! resized: a terminal is as small as its smallest viewer), the bytes as input, no focus frame (so the core does not count the terminal as looked at), and gone again. Nothing on screen
//! changes: no tab is selected, nothing is resized, the keyboard stays where it is. What is typed is the text (in a bracketed paste where the program asked for one) and, as a separate step
//! that comes only after the screen was read again and shows the text on the input line, Enter.
//!
//! **When it waits, each reason named** (the engine's `View`, [`Rundr::auto_blocked`], and the screen, [`Rundr::auto_read`]): the terminal's machine is not connected (`not available on vps:
//! <the connection's own words>`), the core is not (`waiting for the connection to the core`), the agent's own report does not put it at its input line (working, a question or a permission, no
//! report at all, a report older than the terminal's output: [`report::ready`]), its screen shows a prompt, a pager, an editor or no known input line, or text is on the input line already
//! (`rundr_automations::screen`), or the person typed a moment ago. Nothing waits "to be in front".
//!
//! **The screen** is read from the window's own terminal where it shows the terminal, else by a watch-only viewer of the core's (`Core::observe_paint`) fed to a screen of the terminal's size.
//!
//! **A fresh agent** is a new tab of the workspace named after the automation, started the way every agent is (`launch::agent_argv`: the person's shell runs the program's `run` command from
//! `programs.json`, and stays when it exits), in the workspace's folder, on its machine, with the label `rundr.automation` on its terminal. The tab is added without selecting it, in the
//! workspace in front or not. It is **ready** when the core reports it as an agent: the program reported itself (OSC 7501), which the app reads as `program.agent` in the terminal's record
//! (the same detection the agents list uses). The engine types the message once it is, by the same checks, and gives up after `READY_AFTER` (the automation pauses, with the reason).

use std::collections::VecDeque;

use rundr_automations::deliver::{Reach, View};
use rundr_automations::engine::Input;
use rundr_automations::gate::{Cause, Why};
use rundr_automations::integration;
use rundr_automations::report::{self, Report};
use rundr_automations::screen::{Row, Screen};
use rundr_core::model::Tab;
use serde_json::{Value, json};

use rundr_automations::ask::Agent;
use crate::state::Rundr;
use crate::{launch, programs};

/// A window's snapshot of a terminal (or the one a core's first paint makes) as the plain screen the engine reads.
pub(crate) fn screen_of(s: rundr_term::Snapshot) -> Screen {
    Screen { cols: s.cols, rows: s.lines.into_iter().map(|l| Row { text: l.text, solid: l.solid }).collect(), alt: s.alt, paste: s.paste, cursor: s.cursor, scrolled: s.scrolled }
}

/// Whether a terminal's record is a known agent program that never reported a status (so the core does not call it an agent): an agent CLI without the status integration.
pub(crate) fn silent_record(record: &Value) -> bool {
    let known = programs::startable();
    record["program"]["agent"] != true && record["program"]["key"].as_str().is_some_and(|key| known.iter().any(|(k, _)| k == key))
}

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

    /// What the host knows of `a`'s report: the program's word and the kind of a block, when the word last changed, and when the terminal last gave output that was the agent's (only for a terminal
    /// the window shows).
    pub(crate) fn auto_report(&self, a: &Agent) -> Report {
        let record = self.live.get(&a.address);
        let text = |pointer: &str| record.and_then(|r| r.pointer(pointer)).and_then(Value::as_str).map(str::to_owned);
        Report {
            name: a.name.clone(),
            word: text("/status"),
            kind: text("/report/kind"),
            since: record.and_then(|r| r["status_ms"].as_i64()),
            output: self.autos.outputs.get(&a.address).and_then(|o| o.agent()),
        }
    }

    /// Why the agent's own report does not put `a` at its input line, with what to do about it where it never reported: [`report::unready`], and for a program that has not said anything, the one
    /// sentence of [`integration::hint`] (rundr has no installer; where a setting exists it is named).
    pub(crate) fn auto_report_why(&self, a: &Agent) -> Option<Why> {
        let report = self.auto_report(a);
        let why = report::unready(&report)?;
        if why.cause == Cause::Unknown && report.word.is_none() {
            let key = self.live.get(&a.address).and_then(|r| r["program"]["key"].as_str()).unwrap_or_default();
            return Some(why.hinted(Some(integration::hint(key, &a.name))));
        }
        Some(why)
    }

    /// Why `a` cannot be typed into now, if it cannot: its machine is not connected, there is no core, or its own report does not put it at its input line ([`Rundr::auto_report_why`]). The screen is
    /// the second check, made by the delivery machine when it is about to type.
    pub(crate) fn auto_blocked(&self, a: &Agent) -> Option<Why> {
        if let Some((machine, _)) = a.address.split_once('/')
            && let Some(why) = self.auto_machine_why(machine)
        {
            return Some(Why::new(Cause::Away, why));
        }
        if self.core.is_none() && !crate::scenes::seams_allowed() {
            return Some(Why::new(Cause::Away, "waiting for the connection to the core"));
        }
        self.auto_report_why(a)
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
    /// terminal is ready when it is), and how many fresh-agent tabs are open against how many may be. A terminal that runs an agent program but reports no status (an agent CLI without the status
    /// integration) is listed too, as one that cannot be typed into, so the row says why instead of "no agent terminal".
    pub(super) fn auto_view(&self, space: &str) -> View {
        let agents = self.ask_agents(space);
        let silent = self.auto_silent(space);
        let focused = self.model.space(space).and_then(|sp| sp.active_tab()).and_then(|tab| tab.focused_pane());
        let all: Vec<&Agent> = agents.iter().chain(&silent).collect();
        let default = all
            .iter()
            .find(|a| focused.as_deref().is_some_and(|p| self.pane_key(p) == a.key))
            .or_else(|| (all.len() == 1).then(|| &all[0]))
            .map(|a| a.address.clone());
        let mut reach: Vec<Reach> = agents.iter().map(|a| Reach { address: a.address.clone(), name: a.name.clone(), blocked: self.auto_blocked(a) }).collect();
        let ready = reach.iter().filter(|r| r.blocked.is_none()).map(|r| r.address.clone()).collect();
        reach.extend(silent.iter().map(|a| Reach {
            address: a.address.clone(),
            name: a.name.clone(),
            blocked: Some(self.auto_report_why(a).unwrap_or_else(|| Why::new(Cause::Unknown, format!("{} has not reported a status, so rundr cannot tell that it is at its input line", a.name)))),
        }));
        let cap = self.automations.as_ref().map(|a| a.engine.settings().fresh_tabs_max);
        View { agents: reach, default, ready, fresh_open: self.auto_fresh_open(space), fresh_cap: cap }
    }

    /// The terminal a message waiting in `workspace` waits for, as far as the window can tell: the one a message with no named terminal goes to, else the first that cannot be typed into, else the first agent.
    pub(crate) fn auto_waiting_terminal(&self, workspace: &str) -> Option<String> {
        let view = self.auto_view(&self.auto_space(workspace)?);
        view.default.clone().or_else(|| view.agents.iter().find(|r| r.blocked.is_some()).or(view.agents.first()).map(|r| r.address.clone()))
    }

    /// The terminals of `space` that run a known agent program and have never reported a status: not agents as far as the window can tell (`ask_agents` lists the ones that did).
    fn auto_silent(&self, space: &str) -> Vec<Agent> {
        self.ask_agents_where(space, silent_record)
    }

    /// Types `bytes` into `terminal` of the workspace and answers the engine with whether it worked. A terminal the window has attached is typed into through that attachment (as the keyboard
    /// does, without counting as the person typing); any other is typed into by a viewer of its own on a worker, and the answer comes back through the poll. What the program echoes is not its
    /// own output ([`report::Output::explained`]).
    pub(super) fn auto_type(&mut self, workspace: String, terminal: String, bytes: Vec<u8>, queue: &mut VecDeque<Input>) {
        let space = self.auto_space(&workspace);
        let agent = space.as_deref().and_then(|space| self.ask_agents(space).into_iter().find(|a| a.address == terminal));
        let Some((space, agent)) = space.zip(agent) else {
            queue.push_back(Input::Sent { workspace, now: rundr_feature_automations_ui::autos_now(self), result: Err("the terminal went away".to_owned()) });
            return;
        };
        let at = rundr_feature_automations_ui::autos_now(self);
        self.autos.outputs.entry(terminal.clone()).or_default().explained(at);
        // The window's own attachment, or no core at all (a scene or a test: the typing is recorded, as `type_into` does).
        if agent.attached || self.core.is_none() {
            let result = if self.type_into(&agent.key, &bytes) {
                self.tell.sent(&space, bytes, std::time::Instant::now());
                Ok(())
            } else {
                Err("the terminal went away".to_owned())
            };
            queue.push_back(Input::Sent { workspace, now: rundr_feature_automations_ui::autos_now(self), result });
            return;
        }
        let Some(core) = self.core.clone() else { return };
        let size = self.live.get(&terminal).map(|r| (r["cols"].as_u64().unwrap_or(0) as u16, r["rows"].as_u64().unwrap_or(0) as u16)).filter(|(c, r)| *c > 0 && *r > 0);
        let Some((cols, rows)) = size else {
            queue.push_back(Input::Sent { workspace, now: rundr_feature_automations_ui::autos_now(self), result: Err("its size is not known yet".to_owned()) });
            return;
        };
        let facts = crate::terms::display_facts(&crate::look::terminal_config(&self.settings, self.dark()));
        self.auto_work("rundr-automation-type", move || {
            let result = core.type_once(&terminal, cols, rows, facts, &bytes).map_err(|e| format!("{e:#}"));
            Box::new(move |now| Input::Sent { workspace, now, result })
        });
    }

    /// Reads the visible screen of `terminal` of the workspace, read-only, and answers the engine with it. A terminal the window shows is read from the window's own copy of it (no core call, no
    /// resize); any other by a watch-only viewer of the core's on a worker (`observe`: it can neither type nor resize) whose first paint is fed to a screen of the terminal's own size, which
    /// gives the text, whether the program is on the alternate screen, whether it asked for bracketed paste and where its cursor is.
    pub(super) fn auto_read(&mut self, workspace: String, terminal: String, queue: &mut VecDeque<Input>) {
        let space = self.auto_space(&workspace);
        let agent = space.as_deref().and_then(|space| self.ask_agents(space).into_iter().chain(self.auto_silent(space)).find(|a| a.address == terminal));
        let Some(agent) = agent else {
            queue.push_back(Input::Screen { workspace, now: rundr_feature_automations_ui::autos_now(self), terminal, result: Err("the terminal went away".to_owned()) });
            return;
        };
        if agent.attached || self.core.is_none() {
            let result = self.terms.get(&agent.key).map(|slot| screen_of(slot.term.snapshot())).ok_or_else(|| "the window has no copy of its screen".to_owned());
            queue.push_back(Input::Screen { workspace, now: rundr_feature_automations_ui::autos_now(self), terminal, result });
            return;
        }
        let Some(core) = self.core.clone() else { return };
        let size = self.live.get(&terminal).map(|r| (r["cols"].as_u64().unwrap_or(0) as u16, r["rows"].as_u64().unwrap_or(0) as u16)).filter(|(c, r)| *c > 0 && *r > 0);
        let Some((cols, rows)) = size else {
            queue.push_back(Input::Screen { workspace, now: rundr_feature_automations_ui::autos_now(self), terminal, result: Err("its size is not known yet".to_owned()) });
            return;
        };
        let facts = crate::terms::display_facts(&crate::look::terminal_config(&self.settings, self.dark()));
        self.auto_work("rundr-automation-read", move || {
            let result = core.observe_paint(&terminal, cols, rows, facts).map(|paint| screen_of(rundr_term::snapshot_of(&paint, cols, rows))).map_err(|e| format!("{e:#}"));
            Box::new(move |now| Input::Screen { workspace, now, terminal, result })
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
