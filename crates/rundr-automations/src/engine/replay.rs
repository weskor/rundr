//! Replay, OpenCode's "Event watches request replay from their saved cursor" for the one source that has a state to compare: the merge request of a workspace (`forge` events).
//!
//! OpenCode's MCP stream numbers its events, so a watch that was closed reopens "from its last committed event". rundr's sources push no numbered stream, but a request has a **state**, and
//! the watcher already turns two states into events (`rundr_explain::forge::events::Seen`). So each `forge` automation keeps its own `Seen` in each workspace
//! ([`crate::model::Runtime::watch`]): what the request looked like when the automation last listened. While it listens, every read moves it on. While it is paused, or rundr is closed,
//! it stays; on resume or start the next read is compared with it, and what is still true and was not seen (a check that is still failing, a comment that came, a review that changed,
//! the conflicts) is delivered **once**, in the order `Seen` lists them, marked `replayed` (`event.data.replayed`, the history's "replayed" tag).
//!
//! * The cursor is saved only while nothing of the automation waits or is in flight ([`Engine::flush_watch`]): an event that was queued and not accepted when rundr closed is replayed
//!   at the next start, and one that was accepted is in the workspace's handled ids and is not delivered twice.
//! * A new automation (no cursor) only fills the cursor in: it does not act on what was already there.
//! * Comments are replayed only while the request still has unresolved discussions (`Watched::unresolved` is not 0): an all-resolved request has nothing to address.
//! * `agent` and `git` events are edge-triggered with no state to compare in the past (an agent that stopped while rundr was closed is not told when it starts), so they are not replayed;
//!   a timer follows OpenCode's own rule (a missed `at` runs once, a repeating one resumes at its next slot: [`crate::timer`]).

use rundr_explain::forge::events::{Event as Forge, Seen};

use super::{Engine, Output};
use crate::events;
use crate::model::{Definition, Event, Ms, Trigger};
use crate::sources::forge::translate;

fn watches_forge(def: &Definition) -> bool {
    matches!(&def.trigger, Trigger::Event { server, .. } if server == "forge")
}

impl Engine {
    /// A full read of a workspace's request: kept, and each `forge` automation's cursor is brought up to it (replaying what it missed, where it was not listening).
    pub(crate) fn watch_read(&mut self, ws: &str, now: Ms, read: rundr_explain::forge::watch::Watched, viewer: Option<String>, out: &mut Vec<Output>) {
        let Some(slot) = self.slots.get_mut(ws) else { return };
        slot.read = Some((read, viewer));
        let ids: Vec<String> = self.file.automations.iter().filter(|d| watches_forge(d) && Self::applies(d, &self.slots[ws].ws)).map(|d| d.id.clone()).collect();
        for id in ids {
            self.watch_one(ws, &id, now, out);
        }
    }

    /// Brings one automation's cursor up to the latest read of its workspace. Where it was not listening, the events that were missed and are still true are queued, marked replayed.
    pub(crate) fn watch_one(&mut self, ws: &str, id: &str, now: Ms, out: &mut Vec<Output>) {
        let Some(def) = self.definition(id).cloned() else { return };
        if !watches_forge(&def) {
            return;
        }
        let Some(slot) = self.slots.get(ws) else { return };
        let Some((read, viewer)) = slot.read.clone() else { return };
        if !Self::applies(&def, &slot.ws) || !self.active(&def, slot) {
            return;
        }
        let Some(inst) = slot.instances.get(id) else { return };
        let listening = inst.listening;
        let saved: Option<Seen> = inst.mem.clone().or_else(|| slot.state.automations.get(id).and_then(|rt| rt.watch.clone()).and_then(|v| serde_json::from_value(v).ok()));
        let (mem, missed) = match saved {
            None => (Seen::first(&read), Vec::new()),
            Some(mut mem) => {
                let events = mem.next(&read, viewer.as_deref());
                (mem, events)
            }
        };
        if let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(id)) {
            inst.mem = Some(mem);
            inst.listening = true;
        }
        if !listening && !missed.is_empty() {
            let mut missed: Vec<Forge> = missed;
            if read.unresolved == Some(0) {
                missed.retain(|e| !matches!(e, Forge::Comment { .. }));
            }
            let mut events = translate(&read, &missed, now);
            events.retain(|e| events::matches(&def.trigger, e));
            for event in &mut events {
                if let Some(map) = event.data.as_object_mut() {
                    map.insert("replayed".into(), serde_json::Value::Bool(true));
                }
            }
            for event in events {
                self.queue_event(ws, &def, event, now, out);
            }
        }
        self.flush_watch(ws, id);
    }

    /// Queues an event for one automation unless it was handled, is queued or is in flight (the same event is one event), and starts it when its run is idle.
    fn queue_event(&mut self, ws: &str, def: &Definition, event: Event, now: Ms, out: &mut Vec<Output>) {
        let Some(slot) = self.slots.get(ws) else { return };
        let (Some(rt), Some(inst)) = (slot.state.automations.get(&def.id), slot.instances.get(&def.id)) else { return };
        if rt.handled.contains(&event.id) || inst.queue.iter().any(|q| q.id == event.id) || inst.runs.values().any(|r| r.begin().is_some_and(|b| b.event.as_ref().is_some_and(|e| e.id == event.id))) {
            return;
        }
        if let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(&def.id)) {
            inst.queue.push_back(event);
        }
        self.pump(ws, &def.id, now, out);
    }

    /// Saves the cursor when nothing of the automation waits or is in flight (see the module's words).
    pub(crate) fn flush_watch(&mut self, ws: &str, id: &str) {
        let Some(slot) = self.slots.get(ws) else { return };
        let Some(inst) = slot.instances.get(id) else { return };
        let Some(mem) = inst.mem.as_ref().filter(|_| inst.queue.is_empty() && inst.runs.is_empty()) else { return };
        let Ok(value) = serde_json::to_value(mem) else { return };
        if slot.state.automations.get(id).is_some_and(|rt| rt.watch.as_ref() == Some(&value)) {
            return;
        }
        if let Some(rt) = self.runtime_mut(ws, id) {
            rt.watch = Some(value);
        }
        self.save_state(ws);
    }

    /// A run was let go without its event being accepted (the automation was paused or deleted while it waited): the cursor goes back to the saved one, and the automation listens again from
    /// there: the next read replays what it never accepted.
    pub(crate) fn revert_watch(&mut self, ws: &str, id: &str) {
        if let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(id)) {
            inst.mem = None;
            inst.listening = false;
        }
    }

    /// Every workspace's instance of an automation listens again (it was resumed): each replays from its cursor and the latest read.
    pub(crate) fn replay_all(&mut self, id: &str, now: Ms, out: &mut Vec<Output>) {
        let all: Vec<String> = self.slots.iter().filter(|(_, s)| s.instances.contains_key(id)).map(|(k, _)| k.clone()).collect();
        for ws in all {
            self.watch_one(&ws, id, now, out);
        }
    }
}
