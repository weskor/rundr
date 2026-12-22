//! Feeding the machines: inputs become events of the timer, run, delivery and source machines, and their effects become outputs, commits and records.

use std::collections::BTreeSet;

use super::{Act, Engine, Handed, Input, Instance, Output, Slot};
use crate::deliver;
use crate::events;
use crate::held;
use crate::model::{Definition, Delivered, Event, Held, Ms, Outcome, Paused, Run, Runtime, Status, Trigger, TurnEnd};
use crate::run::{self, Begin, Commit, HANDLED_KEPT, HISTORY_TEXT_MAX, Record};
use crate::sources::{agent, git};
use crate::time::MINUTE;
use crate::timer::{self, Ended};
use crate::workspace::Workspace;

/// What of an event's data the history keeps: each string at most this many characters, each list at most this many entries.
const HISTORY_DATA_STRING: usize = 200;
const HISTORY_DATA_ITEMS: usize = 10;

/// Events queued for one automation while its run is busy: the oldest are dropped past this.
const QUEUE_MAX: usize = 20;

/// What one line of a workspace's history says.
struct Entry<'a> {
    key: &'a str,
    outcome: Outcome,
    output: &'a str,
    sent: Option<&'a str>,
    exit: Option<i32>,
    /// The run the line is about, for the event it was made by.
    begin: Option<&'a Begin>,
    /// What the core said when the message went in, and whether it was held for the person (nothing was sent).
    delivered: Option<Delivered>,
    held: bool,
}

fn is_timer(def: &Definition) -> bool {
    matches!(def.trigger, Trigger::At { .. } | Trigger::Every { .. } | Trigger::Cron { .. })
}

fn cut(text: &str) -> String {
    text.chars().take(HISTORY_TEXT_MAX).collect()
}

impl Engine {
    /// Gives the engine something to do. Every input carries the time, so no clock is read here and a test drives it with its own.
    pub fn handle(&mut self, input: Input) -> Vec<Output> {
        let mut out = Vec::new();
        // A read-only copy takes the workspaces and nothing else: what happens is the running engine's.
        if self.reader && !matches!(input, Input::Workspaces { .. }) {
            return out;
        }
        match input {
            Input::Workspaces { now, list } => {
                self.clock = now;
                self.sync_workspaces(now, list, &mut out);
            }
            _ if self.error.is_some() => {}
            Input::Forge { workspace, now, events } => {
                self.clock = now;
                self.route(&workspace, events, now, &mut out);
            }
            Input::Read { workspace, now, read, viewer } => {
                self.clock = now;
                self.watch_read(&workspace, now, *read, viewer, &mut out);
            }
            Input::Empty { workspace, now } => {
                self.clock = now;
                self.watch_empty(&workspace);
            }
            Input::Agents { now, looks } => {
                self.clock = now;
                for (workspace, seen) in looks {
                    let state = self.agents.entry(seen.address.clone()).or_insert(agent::State::Unseen);
                    let effects = agent::step(state, agent::Event::Look { now, seen });
                    let events: Vec<Event> = effects.into_iter().map(|agent::Effect::Emit(e)| e).collect();
                    if !events.is_empty() {
                        self.route(&workspace, events, now, &mut out);
                    }
                }
            }
            Input::Git { workspace, now, facts } => {
                self.clock = now;
                let Some(slot) = self.slots.get_mut(&workspace) else { return out };
                let event = match facts {
                    Some(facts) => git::Event::Look { now, facts },
                    None => git::Event::Forget,
                };
                let events: Vec<Event> = git::step(&mut slot.git, event).into_iter().map(|git::Effect::Emit(e)| e).collect();
                if !events.is_empty() {
                    self.route(&workspace, events, now, &mut out);
                }
            }
            Input::Tick { now } => {
                self.clock = now;
                self.tick(now, &mut out);
            }
            Input::Asked { id, ticket, now, prompt } => {
                self.clock = now;
                self.asked(id, ticket, prompt, now, &mut out);
            }
            Input::Prepared { ticket, now, result } => {
                self.clock = now;
                self.answer(ticket, run::Event::Prepared { ticket, now, result }, now, &mut out);
            }
            Input::Shelled { ticket, now, exit, output } => {
                self.clock = now;
                self.answer(ticket, run::Event::Shelled { ticket, now, exit, output }, now, &mut out);
            }
            Input::View { workspace, now, view } => {
                self.clock = now;
                if let Some(slot) = self.slots.get_mut(&workspace) {
                    slot.wake = None;
                }
                self.queue_look(&workspace, &view, now, &mut out);
                self.feed_delivery(&workspace, deliver::Event::Look { now, view }, now, &mut out);
            }
            Input::Sent { workspace, now, result } => {
                self.clock = now;
                self.settle_flights(&workspace, crate::model::FlightKind::Send, result.is_err());
                self.feed_delivery(&workspace, deliver::Event::Sent { now, result }, now, &mut out);
            }
            Input::Held { workspace, terminal, now, action } => {
                self.clock = now;
                let id_of = |engine: &Self, uid: &str| engine.hold_item(&workspace, &terminal, uid);
                let event = match action {
                    super::HeldAction::Send => Some(held::Event::Send),
                    super::HeldAction::SendAsked(asked) => self.held_is(&workspace, &terminal, &asked).then_some(held::Event::Send),
                    super::HeldAction::Edit => Some(held::Event::Edit { only: None }),
                    super::HeldAction::EditAsked(asked) => self.held_is(&workspace, &terminal, &asked).then_some(held::Event::Edit { only: None }),
                    super::HeldAction::EditDone(text) => Some(held::Event::EditDone { text }),
                    super::HeldAction::EditCancel => Some(held::Event::EditCancel),
                    super::HeldAction::Discard => Some(held::Event::Discard),
                    super::HeldAction::DiscardAsked(asked) => self.held_is(&workspace, &terminal, &asked).then_some(held::Event::Discard),
                    super::HeldAction::EditOne(uid) => id_of(self, &uid).map(|id| held::Event::Edit { only: Some(id) }),
                    super::HeldAction::SendOne(uid) => id_of(self, &uid).map(|id| held::Event::SendOne { id }),
                    super::HeldAction::Remove(uid) => id_of(self, &uid).map(|id| held::Event::Remove { id }),
                    super::HeldAction::Move(uid, up) => id_of(self, &uid).map(|id| held::Event::Move { id, up }),
                };
                if let Some(event) = event {
                    self.held_step(&workspace, &terminal, event, now, &mut out);
                }
            }
            Input::Queue { workspace, terminal, now, text, origin, record } => {
                self.clock = now;
                self.queue(&workspace, &terminal, &text, origin, record, now, &mut out);
            }
            Input::HeldScreen { workspace, terminal, now, result } => {
                self.clock = now;
                // A screen that could not be read is a screen that asks: nothing is sent on a guess.
                let asks = result.map_or(true, |text| crate::screen::guard(&text).is_some());
                self.held_step(&workspace, &terminal, held::Event::Screen { asks }, now, &mut out);
            }
            Input::HeldSent { workspace, terminal, now, result } => {
                self.clock = now;
                let event = match result {
                    Ok(delivered) => held::Event::Delivered { delivered },
                    Err(why) => held::Event::Refused { why: why.words },
                };
                self.held_step(&workspace, &terminal, event, now, &mut out);
            }
            Input::TurnEnded { workspace, automation, terminal, now, result } => {
                self.clock = now;
                self.turn_ended(&workspace, &automation, &terminal, now, result, &mut out);
            }
            Input::Screen { workspace, now, terminal, result } => {
                self.clock = now;
                self.feed_delivery(&workspace, deliver::Event::Screen { now, terminal, result }, now, &mut out);
            }
            Input::Started { workspace, now, result } => {
                self.clock = now;
                self.settle_flights(&workspace, crate::model::FlightKind::Spawn, result.is_err());
                self.feed_delivery(&workspace, deliver::Event::Started { now, result }, now, &mut out);
            }
            Input::Present { workspace, now } => {
                self.clock = now;
                if let Some(slot) = self.slots.get_mut(&workspace) {
                    slot.present = Some(now);
                }
            }
        }
        if let Some(w) = self.next_wake() {
            out.push(Output::Wake(w));
        }
        out
    }

    fn answer(&mut self, ticket: u64, event: run::Event, now: Ms, out: &mut Vec<Output>) {
        let Some(t) = self.tickets.get(&ticket) else { return };
        let (workspace, automation) = (t.workspace.clone(), t.automation.clone());
        self.feed_run(&workspace, &automation, ticket, event, now, out);
    }

    // ---- workspaces ------------------------------------------------------------------------------------------------------------------------

    pub(crate) fn sync_workspaces(&mut self, now: Ms, list: Vec<Workspace>, out: &mut Vec<Output>) {
        let keys: BTreeSet<String> = list.iter().map(|w| w.key.clone()).collect();
        let gone: Vec<String> = self.slots.keys().filter(|k| !keys.contains(*k)).cloned().collect();
        for key in gone {
            self.slots.remove(&key);
            self.tickets.retain(|_, t| t.workspace != key);
            out.push(Output::Changed);
        }
        for ws in list {
            let key = ws.key.clone();
            match self.slots.get_mut(&key) {
                Some(slot) => {
                    if slot.ws != ws {
                        slot.ws = ws.clone();
                        slot.state.name = ws.name.clone();
                        out.push(Output::Changed);
                    }
                }
                None => {
                    let (state, blocked) = match self.store.load_state(&key, &ws.name) {
                        Ok(s) => (s, None),
                        Err(e) => (crate::model::WorkspaceState { version: crate::model::VERSION, workspace: key.clone(), name: ws.name.clone(), automations: Default::default(), held: Vec::new(), inflight: Vec::new(), gates: Default::default() }, Some(e.0)),
                    };
                    let holds = Self::load_holds(&state, &mut self.next_hold);
                    self.slots.insert(key.clone(), Slot { ws: ws.clone(), state, blocked, holds, deliver: deliver::State::new(), present: None, git: git::State::Unseen, instances: Default::default(), wake: None, read: None, recovery_pending: true, phases: Default::default() });
                    out.push(Output::Changed);
                }
            }
            if self.error.is_some() {
                continue;
            }
            if self.recovers {
                self.recover(&key, now, out);
            }
            let defs: Vec<Definition> = self.file.automations.iter().filter(|d| Self::applies(d, &ws)).cloned().collect();
            let mine: BTreeSet<String> = defs.iter().map(|d| d.id.clone()).collect();
            if let Some(slot) = self.slots.get_mut(&key) {
                slot.instances.retain(|id, _| mine.contains(id));
            }
            for def in defs {
                self.ensure_instance(&key, &def, now, out);
            }
        }
    }

    pub(crate) fn ensure_instance(&mut self, ws: &str, def: &Definition, now: Ms, out: &mut Vec<Output>) {
        let Some(slot) = self.slots.get_mut(ws) else { return };
        let fresh = !slot.state.automations.contains_key(&def.id);
        if fresh {
            // Always active here: a paused definition pauses every workspace by itself (see `Engine::active`), and what a workspace's own pause is stays its own.
            let mut rt = Runtime::fresh(Status::Active);
            // (a definition an agent made starts with its banner as the last output; see `info_of`)
            if let Some(a) = &def.approval {
                rt.last_output = Some(a.words());
            }
            slot.state.automations.insert(def.id.clone(), rt);
        }
        if slot.instances.contains_key(&def.id) {
            return;
        }
        slot.instances.insert(def.id.clone(), Instance::new());
        if fresh {
            self.save_state(ws);
            out.push(Output::Changed);
        }
        if self.reader {
            return;
        }
        if is_timer(def) {
            // A new instance of a repeating timer starts its phase now; a one-off whose time has gone before this workspace had it is not run late for it.
            let created = if fresh { now } else { def.time.created };
            let Some(plan) = timer::plan_of(&def.trigger, &def.tz, def.expires_at, def.catch_up && self.file.settings.catch_up, created) else { return };
            let (status, due) = {
                let rt = &self.slots[ws].state.automations[&def.id];
                (rt.status, rt.next_due_at)
            };
            if status == Status::Done {
                return;
            }
            if fresh && let timer::Plan::Once { at, .. } = &plan && *at <= now {
                if let Some(rt) = self.runtime_mut(ws, &def.id) {
                    rt.status = Status::Done;
                    rt.last_outcome = Some(Outcome::Skipped);
                    rt.last_output = Some("skipped: its time had passed before this space had it".to_owned());
                }
                self.save_state(ws);
                return;
            }
            let effects = {
                let inst = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(&def.id));
                match inst {
                    Some(inst) => timer::step(&mut inst.timer, timer::Event::Load { now, plan, due }),
                    None => return,
                }
            };
            self.apply_timer(ws, &def.id, effects, now, out);
            self.sync_active(ws, &def.id, now, out);
        }
    }

    /// Pauses or resumes the timer to match whether the automation should run (paused by anyone, off here, unavailable).
    pub(crate) fn sync_active(&mut self, ws: &str, id: &str, now: Ms, out: &mut Vec<Output>) {
        let Some(def) = self.definition(id).cloned() else { return };
        let Some(slot) = self.slots.get(ws) else { return };
        let active = self.active(&def, slot);
        let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(id)) else { return };
        if !active {
            // Not listening any more: its cursor stays where it was, and the next read after it listens again replays from there.
            inst.listening = false;
        }
        let paused = matches!(inst.timer, timer::State::Paused { .. });
        let event = if active && paused {
            timer::Event::Resume { now }
        } else if !active && !paused && !matches!(inst.timer, timer::State::Idle | timer::State::Finished(_)) {
            timer::Event::Pause
        } else {
            return;
        };
        let effects = timer::step(&mut inst.timer, event);
        self.apply_timer(ws, id, effects, now, out);
    }

    // ---- events ----------------------------------------------------------------------------------------------------------------------------

    /// Hands events of the workspace to the automations whose trigger they match.
    pub(crate) fn route(&mut self, ws: &str, events: Vec<Event>, now: Ms, out: &mut Vec<Output>) {
        let Some(slot) = self.slots.get(ws) else { return };
        let defs: Vec<Definition> = self.file.automations.iter().filter(|d| Self::applies(d, &slot.ws) && matches!(d.trigger, Trigger::Event { .. })).cloned().collect();
        for event in events {
            for def in &defs {
                if !events::matches(&def.trigger, &event) {
                    continue;
                }
                let Some(slot) = self.slots.get(ws) else { return };
                if !self.active(def, slot) {
                    continue;
                }
                let Some(rt) = slot.state.automations.get(&def.id) else { continue };
                let Some(inst) = slot.instances.get(&def.id) else { continue };
                if rt.handled.contains(&event.id) || inst.queue.iter().any(|q| q.id == event.id) || inst.runs.values().any(|r| r.begin().is_some_and(|b| b.event.as_ref().is_some_and(|e| e.id == event.id))) {
                    continue;
                }
                if let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(&def.id)) {
                    inst.queue.push_back(event.clone());
                    while inst.queue.len() > QUEUE_MAX {
                        inst.queue.pop_front();
                    }
                }
                self.pump(ws, &def.id, now, out);
            }
        }
    }

    /// Starts the next queued event of an automation when its run is idle.
    pub(crate) fn pump(&mut self, ws: &str, id: &str, now: Ms, out: &mut Vec<Output>) {
        loop {
            let Some(def) = self.definition(id).cloned() else { return };
            let Some(slot) = self.slots.get(ws) else { return };
            if !self.active(&def, slot) {
                return;
            }
            let Some(inst) = slot.instances.get(id) else { return };
            // A one-shot automation that waits for its turn to end takes nothing new.
            if inst.finishing {
                return;
            }
            // Plain prompts have no state to keep in order, so several may be in flight and join in one message; a script or a command runs one at a time.
            let parallel = matches!(self.effective(&def, ws).action, crate::model::Action::Prompt { .. });
            if inst.queue.is_empty() || !(inst.runs.is_empty() || (parallel && inst.runs.len() < QUEUE_MAX)) {
                return;
            }
            let event = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(id)).and_then(|i| i.queue.pop_front());
            let Some(event) = event else { return };
            let rt = &self.slots[ws].state.automations[id];
            if rt.handled.contains(&event.id) {
                continue;
            }
            if def.expires_at.is_some_and(|x| now > x) {
                if let Some(rt) = self.runtime_mut(ws, id) {
                    rt.status = Status::Done;
                    rt.last_outcome = Some(Outcome::Expired);
                    rt.last_output = Some("expired".to_owned());
                }
                if let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(id)) {
                    inst.queue.clear();
                }
                self.save_state(ws);
                out.push(Output::Changed);
                return;
            }
            let begin = self.make_begin(&def, ws, Some(event), None, false);
            let ticket = self.ticket(ws, id);
            self.feed_run(ws, id, ticket, run::Event::Begin { begin: Box::new(begin), ticket, now }, now, out);
        }
    }

    pub(crate) fn make_begin(&self, def: &Definition, ws: &str, event: Option<Event>, slot: Option<Ms>, late: bool) -> Begin {
        let eff = self.effective(def, ws);
        let rt = self.slots.get(ws).and_then(|s| s.state.automations.get(&def.id));
        let shell = match &eff.action {
            crate::model::Action::Shell { command } => {
                if !self.file.settings.allow_shell {
                    Err("shell actions are off: turn on \"Allow shell actions in automations\" in Settings".to_owned())
                } else if def.shell_approved.as_deref() != Some(command.as_str()) {
                    Err("this command has not been approved: open the automation and approve it".to_owned())
                } else {
                    Ok(())
                }
            }
            _ => Ok(()),
        };
        Begin {
            id: def.id.clone(),
            name: def.name.clone(),
            event,
            slot,
            late,
            action: eff.action,
            mode: eff.mode,
            to: eff.to,
            creator: def.session_id.clone(),
            state: rt.and_then(|r| r.state.clone()),
            runs: rt.map_or(0, |r| r.run_count),
            failures: rt.map_or(0, |r| r.failures),
            shell,
            wait_turn: def.wait_turn,
            tell_parent: def.tell_parent,
            by: run::Starter::Trigger,
        }
    }

    // ---- the run machine -------------------------------------------------------------------------------------------------------------------

    /// Feeds the run of `ticket`. A run that ends (back to idle) is forgotten, and the next queued event of the automation is started.
    pub(crate) fn feed_run(&mut self, ws: &str, id: &str, ticket: u64, event: run::Event, now: Ms, out: &mut Vec<Output>) {
        let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(id)) else { return };
        if matches!(event, run::Event::Begin { .. }) {
            inst.runs.insert(ticket, run::State::Idle);
        }
        let Some(state) = inst.runs.get_mut(&ticket) else { return };
        let begin = state.begin().cloned();
        let effects = run::step(state, event);
        let idle = state.is_idle();
        // How the run ended: settled (its event was handled, passed over or held for the person), or only let go (paused, deleted: the event was neither accepted nor held).
        let settled = effects.iter().any(|e| matches!(e, run::Effect::Commit(_) | run::Effect::Record { .. } | run::Effect::Pause { .. }));
        let let_go = !settled && effects.iter().any(|e| matches!(e, run::Effect::Withdraw { .. }));
        for effect in effects {
            self.apply_run(ws, id, begin.as_ref(), effect, now, out);
        }
        if idle {
            self.tickets.remove(&ticket);
            self.handed.remove(&ticket);
            if let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(id)) {
                inst.runs.remove(&ticket);
                if inst.runs.is_empty() {
                    inst.note = None;
                }
            }
            self.pump(ws, id, now, out);
            if let_go {
                // The event was not accepted: the cursor goes back to where the last accepted one left it, and the next read replays it.
                self.revert_watch(ws, id);
            } else {
                self.flush_watch(ws, id);
            }
        }
    }

    fn apply_run(&mut self, ws: &str, id: &str, begin: Option<&Begin>, effect: run::Effect, now: Ms, out: &mut Vec<Output>) {
        match effect {
            run::Effect::Prepare { ticket, begin } => {
                let Some(slot) = self.slots.get(ws) else { return };
                let away = slot.present.map(|t| ((now - t).max(0) / MINUTE) as u64);
                out.push(Output::Prepare { ticket, workspace: slot.ws.clone(), begin, allowlist: self.file.settings.allowlist.clone(), away_minutes: away, now });
            }
            run::Effect::Offer { ticket, text, clause, enter, dest, wait_turn } => {
                self.feed_delivery(ws, deliver::Event::Offer { offer: deliver::Offer { ticket, text, clause, enter, dest, wait_turn }, now }, now, out);
            }
            run::Effect::Withdraw { ticket } => self.feed_delivery(ws, deliver::Event::Withdraw { ticket }, now, out),
            run::Effect::RunShell { ticket, command } => {
                if let Some(slot) = self.slots.get(ws) {
                    out.push(Output::RunShell { ticket, workspace: slot.ws.clone(), command });
                }
            }
            run::Effect::Commit(commit) => self.apply_commit(ws, id, begin, commit, now, out),
            run::Effect::Record { record, failed } => self.apply_record(ws, id, begin, (record, failed), now, out),
            run::Effect::Pause { reason, keep } => self.pause_with(ws, id, reason, keep.then_some(begin).flatten(), now, out),
            run::Effect::Note(text) => {
                if let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(id)) {
                    inst.note = Some(text).filter(|t| !t.is_empty());
                }
                out.push(Output::Changed);
            }
        }
    }

    fn settle_timer(&mut self, ws: &str, id: &str, ended: Ended, now: Ms, out: &mut Vec<Output>) {
        let Some(def) = self.definition(id) else { return };
        if !is_timer(def) {
            return;
        }
        let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(id)) else { return };
        let effects = timer::step(&mut inst.timer, timer::Event::Settled { now, ended });
        self.apply_timer(ws, id, effects, now, out);
    }

    fn record_history(&mut self, ws: &str, id: &str, now: Ms, e: Entry<'_>) {
        let name = self.definition(id).map(|d| d.name.clone()).unwrap_or_default();
        let event = e.begin.and_then(|b| b.event.as_ref());
        let kind = event.map(|ev| ev.kind());
        let data = event.map(|ev| crate::text::clean_value(&ev.data, HISTORY_DATA_STRING, HISTORY_DATA_ITEMS));
        let to = self.handed_to.take();
        let replayed = event.is_some_and(|ev| ev.data["replayed"] == true);
        self.push_history(ws, Run { at: now, automation: id.to_owned(), name, outcome: e.outcome, event: Some(e.key.to_owned()), output: cut(e.output), sent: e.sent.map(cut), exit: e.exit, kind, data, to, replayed, delivered: e.delivered, turn_end: None, held: e.held, previous: false });
    }

    pub(crate) fn remember(rt: &mut Runtime, key: &str) {
        rt.cursor = Some(key.to_owned());
        if !rt.handled.iter().any(|h| h == key) {
            rt.handled.push(key.to_owned());
        }
        let extra = rt.handled.len().saturating_sub(HANDLED_KEPT);
        rt.handled.drain(..extra);
    }

    /// The action was accepted: its state, the run count, the cursor and the last output are saved together.
    fn apply_commit(&mut self, ws: &str, id: &str, begin: Option<&Begin>, c: Commit, now: Ms, out: &mut Vec<Output>) {
        let max_runs = self.definition(id).and_then(|d| d.max_runs);
        let Some(rt) = self.runtime_mut(ws, id) else { return };
        rt.run_count += 1;
        rt.last_run_at = Some(now);
        rt.last_outcome = Some(c.outcome);
        rt.last_output = Some(c.output.clone());
        if let Some(s) = &c.state {
            rt.state = Some(s.clone());
        }
        rt.failures = if c.outcome == Outcome::Failed { rt.failures + 1 } else { 0 };
        rt.held = None;
        Self::remember(rt, &c.key);
        let done = c.done || max_runs.is_some_and(|m| rt.run_count >= u64::from(m));
        // A one-shot automation that waits for the turn its message started is done when that turn has ended (`turn_ended`), not when the message went in.
        let finishing = done && c.delivered.is_some() && begin.is_some_and(|b| b.wait_turn);
        if done && !finishing {
            rt.status = Status::Done;
        }
        if finishing && let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(id)) {
            inst.finishing = true;
        }
        if let Some(error) = self.save_state(ws) {
            self.pause_with(ws, id, format!("could not save its state: {error}"), None, now, out);
        }
        self.record_history(ws, id, now, Entry { key: &c.key, outcome: c.outcome, output: &c.output, sent: c.sent.as_deref(), exit: c.exit, begin, delivered: c.delivered.clone(), held: c.held });
        out.push(Output::Changed);
        self.settle_timer(ws, id, Ended::Ran { done: done && !finishing }, now, out);
    }

    /// A run that did not come out (failed or skipped): its event is consumed, nothing else is saved.
    fn apply_record(&mut self, ws: &str, id: &str, begin: Option<&Begin>, (r, failed): (Record, bool), now: Ms, out: &mut Vec<Output>) {
        let Some(rt) = self.runtime_mut(ws, id) else { return };
        rt.last_outcome = Some(r.outcome);
        rt.last_output = Some(r.output.clone());
        if failed {
            rt.failures += 1;
        }
        Self::remember(rt, &r.key);
        self.save_state(ws);
        self.record_history(ws, id, now, Entry { key: &r.key, outcome: r.outcome, output: &r.output, sent: None, exit: None, begin, delivered: None, held: false });
        out.push(Output::Changed);
        self.settle_timer(ws, id, Ended::Passed, now, out);
    }

    /// Pauses with a reason shown; `keep`: the event of the run in flight stays, to run again on resume.
    pub(crate) fn pause_with(&mut self, ws: &str, id: &str, reason: String, keep: Option<&Begin>, now: Ms, out: &mut Vec<Output>) {
        let held = keep.and_then(|b| b.event.clone()).map(|event| Held { event, since: now });
        let timer_run = keep.is_some_and(|b| b.event.is_none());
        let Some(rt) = self.runtime_mut(ws, id) else { return };
        rt.status = Status::Paused;
        rt.paused = Some(Paused::Reason { reason: reason.clone() });
        rt.last_outcome = Some(Outcome::Failed);
        rt.last_output = Some(reason.clone());
        if held.is_some() {
            rt.held = held;
        }
        self.save_state(ws);
        self.record_history(ws, id, now, Entry { key: "paused", outcome: Outcome::Failed, output: &reason, sent: None, exit: None, begin: keep, delivered: None, held: false });
        if let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(id)) {
            inst.queue.clear();
        }
        out.push(Output::Acted { workspace: ws.to_owned(), automation: id.to_owned(), name: self.definition(id).map(|d| d.name.clone()).unwrap_or_default(), act: Act::Paused { reason } });
        out.push(Output::Changed);
        let ended = if timer_run { Some(Ended::Unsettled) } else { None };
        self.sync_active(ws, id, now, out);
        if let Some(e) = ended {
            self.settle_timer(ws, id, e, now, out);
        }
    }

    // ---- the timer machine -----------------------------------------------------------------------------------------------------------------

    pub(crate) fn apply_timer(&mut self, ws: &str, id: &str, effects: Vec<timer::Effect>, now: Ms, out: &mut Vec<Output>) {
        for effect in effects {
            match effect {
                timer::Effect::Wake(_) => {}
                timer::Effect::Next(next) => {
                    if let Some(rt) = self.runtime_mut(ws, id) {
                        rt.next_due_at = next;
                    }
                    self.save_state(ws);
                    out.push(Output::Changed);
                }
                timer::Effect::Fire { due, late } => {
                    let Some(def) = self.definition(id).cloned() else { return };
                    let begin = self.make_begin(&def, ws, None, Some(due), late);
                    let ticket = self.ticket(ws, id);
                    self.feed_run(ws, id, ticket, run::Event::Begin { begin: Box::new(begin), ticket, now }, now, out);
                }
                timer::Effect::Skip { due } => {
                    if let Some(rt) = self.runtime_mut(ws, id) {
                        rt.last_outcome = Some(Outcome::Skipped);
                        rt.last_output = Some("skipped: it was due while rundr was not running".to_owned());
                    }
                    self.save_state(ws);
                    self.record_history(ws, id, now, Entry { key: &format!("slot/{due}"), outcome: Outcome::Skipped, output: "skipped: it was due while rundr was not running", sent: None, exit: None, begin: None, delivered: None, held: false });
                    out.push(Output::Changed);
                }
                timer::Effect::Finish(why) => {
                    if let Some(rt) = self.runtime_mut(ws, id) {
                        rt.status = Status::Done;
                        if why == timer::Why::Expired {
                            rt.last_outcome = Some(Outcome::Expired);
                            rt.last_output = Some("expired".to_owned());
                        }
                    }
                    self.save_state(ws);
                    out.push(Output::Changed);
                }
            }
        }
    }

    // ---- the delivery machine --------------------------------------------------------------------------------------------------------------

    pub(crate) fn feed_delivery(&mut self, ws: &str, event: deliver::Event, now: Ms, out: &mut Vec<Output>) {
        let Some(slot) = self.slots.get_mut(ws) else { return };
        // A look is the answer to a request for one: it does not ask again (that is for the next tick), or the two would never stop.
        let looked = matches!(event, deliver::Event::Look { .. });
        // The terminal a fresh agent was started in: said by the host's answer, kept for the history entry of the run it accepts.
        let started_in = match &event {
            deliver::Event::Started { result: Ok(spawned), .. } => Some(spawned.address.clone()),
            _ => None,
        };
        let effects = deliver::step(&mut slot.deliver, event);
        let busy = slot.waits() && !looked;
        let mut accepted: Vec<(u64, String, Option<Delivered>)> = Vec::new();
        let mut unjournaled: Option<(bool, String)> = None;
        let mut waiting: Vec<(u64, crate::gate::Why)> = Vec::new();
        let mut passed: Vec<(u64, String)> = Vec::new();
        for effect in effects {
            match effect {
                deliver::Effect::Read { terminal } => out.push(Output::Read { workspace: ws.to_owned(), terminal }),
                deliver::Effect::Send { terminal, text, tickets, at } => {
                    for ticket in &tickets {
                        self.handed.insert(*ticket, Handed::Sent { terminal: terminal.clone(), text: text.clone() });
                    }
                    // The journal first: a send that was begun and whose answer is lost to a stop is settled at the next start as "may have been sent", never sent again.
                    if !self.journal(ws, &tickets, crate::model::FlightKind::Send, Some(&terminal), &text, now) {
                        unjournaled = Some((false, "could not write the journal, so nothing was sent".to_owned()));
                        continue;
                    }
                    let caller = format!("rundr-{}", tickets.first().copied().unwrap_or_default());
                    out.push(Output::Send { workspace: ws.to_owned(), terminal, text, tickets, caller, at });
                }
                deliver::Effect::Hold { ticket, terminal, text, clause } => {
                    self.handed.insert(ticket, Handed::Held { terminal: terminal.clone(), text: text.clone() });
                    self.hold(ws, ticket, &terminal, &text, clause, now);
                }
                deliver::Effect::Spawn { ticket, program, tell_parent, task } => {
                    self.handed.insert(ticket, Handed::Started { program: program.clone(), enter: task.is_some(), terminal: None });
                    if !self.journal(ws, &[ticket], crate::model::FlightKind::Spawn, None, task.as_deref().unwrap_or_default(), now) {
                        unjournaled = Some((true, "could not write the journal, so nothing was started".to_owned()));
                        continue;
                    }
                    let automation = self.tickets.get(&ticket).map(|t| t.automation.clone()).unwrap_or_default();
                    let name = self.definition(&automation).map(|d| d.name.clone()).unwrap_or_default();
                    out.push(Output::Spawn { workspace: ws.to_owned(), ticket, automation, name, program, task, tell_parent });
                }
                deliver::Effect::Notify { ticket, title, text, bad } => {
                    let automation = self.tickets.get(&ticket).map(|t| t.automation.clone()).unwrap_or_default();
                    out.push(Output::Notify { workspace: ws.to_owned(), automation, title, text, bad });
                }
                deliver::Effect::Accepted { ticket, summary, delivered } => accepted.push((ticket, summary, delivered)),
                deliver::Effect::Waiting { ticket, why } => waiting.push((ticket, why)),
                deliver::Effect::Skipped { ticket, why } => passed.push((ticket, why)),
                deliver::Effect::Wake(at) => {
                    if let Some(slot) = self.slots.get_mut(ws) {
                        slot.wake = Some(slot.wake.map_or(at, |w| w.min(at)));
                    }
                }
            }
        }
        if busy && !out.iter().any(|o| matches!(o, Output::NeedView { workspace } if workspace == ws)) {
            out.push(Output::NeedView { workspace: ws.to_owned() });
        }
        // The journal could not be written: the call is not made, and the delivery is answered as a call that failed (it waits and is tried again).
        if let Some((spawn, why)) = unjournaled {
            let refused = if spawn { deliver::Event::Started { now, result: Err(why) } } else { deliver::Event::Sent { now, result: Err(crate::gate::Why::new(crate::gate::Cause::Retry, why)) } };
            self.feed_delivery(ws, refused, now, out);
        }
        for (ticket, why) in waiting {
            self.answer(ticket, run::Event::Waiting { ticket, why }, now, out);
        }
        for (ticket, why) in passed {
            self.answer(ticket, run::Event::Skipped { ticket, why, withdraw: false }, now, out);
        }
        for (ticket, summary, delivered) in accepted {
            // What was handed over, and to whom: the mark, the toast and the history entry say it.
            let handed = self.handed.remove(&ticket);
            self.handed_to = match &handed {
                Some(Handed::Sent { terminal, .. } | Handed::Held { terminal, .. }) => Some(terminal.clone()),
                Some(Handed::Started { terminal, .. }) => terminal.clone().or_else(|| started_in.clone()),
                None => None,
            };
            let held = matches!(handed, Some(Handed::Held { .. }));
            if let (Some(handed), Some(t)) = (handed, self.tickets.get(&ticket)) {
                let automation = t.automation.clone();
                let name = self.definition(&automation).map(|d| d.name.clone()).unwrap_or_default();
                // The automation waits for the turn its message started to end (the core's `wait`, as the sender): one call after the other, so the send itself is not held up by it.
                if let Handed::Sent { terminal, .. } = &handed
                    && self.definition(&automation).is_some_and(|d| d.wait_turn)
                {
                    out.push(Output::WaitTurn { workspace: ws.to_owned(), automation: automation.clone(), terminal: terminal.clone(), caller: format!("rundr-{ticket}") });
                }
                let act = match handed {
                    Handed::Sent { terminal, text } => Act::Sent { terminal, text },
                    Handed::Held { terminal, text } => Act::Held { terminal, text },
                    Handed::Started { program, enter, terminal } => Act::Started { program, enter, terminal: terminal.or_else(|| started_in.clone()) },
                };
                out.push(Output::Acted { workspace: ws.to_owned(), automation, name, act });
            }
            self.answer(ticket, run::Event::Accepted { ticket, now, summary, delivered, held }, now, out);
            self.handed_to = None;
        }
    }

    /// How the turn a message started ended, recorded as a line of the history (the fact, no retry). A one-shot automation that waited for it is done now.
    pub(crate) fn turn_ended(&mut self, ws: &str, automation: &str, terminal: &str, now: Ms, result: Result<TurnEnd, String>, out: &mut Vec<Output>) {
        let name = self.definition(automation).map(|d| d.name.clone()).unwrap_or_default();
        let (output, turn_end) = match result {
            Ok(end) => (format!("Turn ended: {}", end.words()), Some(end)),
            Err(why) => (format!("Could not wait for the turn to end: {why}"), None),
        };
        let outcome = if turn_end.is_some() { Outcome::Fired } else { Outcome::Failed };
        self.push_history(ws, Run { at: now, automation: automation.to_owned(), name, outcome, event: None, output, sent: None, exit: None, kind: None, data: None, to: Some(terminal.to_owned()), replayed: false, delivered: None, turn_end, held: false, previous: false });
        let finishing = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(automation)).is_some_and(|i| std::mem::take(&mut i.finishing));
        if finishing && let Some(rt) = self.runtime_mut(ws, automation) {
            rt.status = Status::Done;
            self.save_state(ws);
        }
        out.push(Output::Changed);
    }

    // ---- time ------------------------------------------------------------------------------------------------------------------------------

    fn tick(&mut self, now: Ms, out: &mut Vec<Output>) {
        self.expire_asks(now, out);
        self.tick_holds(now, out);
        let keys: Vec<(String, Vec<String>)> = self.slots.iter().map(|(k, s)| (k.clone(), s.instances.keys().cloned().collect())).collect();
        for (ws, ids) in keys {
            for id in ids {
                let Some(def) = self.definition(&id).cloned() else { continue };
                let Some(slot) = self.slots.get(&ws) else { continue };
                let active = self.active(&def, slot);
                if is_timer(&def) {
                    if active && let Some(inst) = self.slots.get_mut(&ws).and_then(|s| s.instances.get_mut(&id)) {
                        let effects = timer::step(&mut inst.timer, timer::Event::Tick { now });
                        self.apply_timer(&ws, &id, effects, now, out);
                    }
                } else if active && def.expires_at.is_some_and(|x| now > x) {
                    if let Some(rt) = self.runtime_mut(&ws, &id) {
                        rt.status = Status::Done;
                        rt.last_outcome = Some(Outcome::Expired);
                        rt.last_output = Some("expired".to_owned());
                    }
                    self.save_state(&ws);
                    out.push(Output::Changed);
                }
                let tickets: Vec<u64> = self.slots.get(&ws).and_then(|s| s.instances.get(&id)).map(|i| i.runs.keys().copied().collect()).unwrap_or_default();
                for ticket in tickets {
                    self.feed_run(&ws, &id, ticket, run::Event::Tick { now }, now, out);
                }
            }
            if self.slots.get(&ws).is_some_and(|s| s.waits()) && !out.iter().any(|o| matches!(o, Output::NeedView { workspace } if *workspace == ws)) {
                out.push(Output::NeedView { workspace: ws.clone() });
            }
        }
    }
}

