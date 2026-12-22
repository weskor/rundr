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
//! * A new automation (no cursor) only fills the cursor in: it does not act on what was already there. Unless the branch was looked at and had no request ([`Input::Empty`](super::Input::Empty)): the cursor
//!   then starts empty, and the request that appears is news from its first read.
//! * Comments are replayed only while the request still has unresolved discussions (`Watched::unresolved` is not 0): an all-resolved request has nothing to address.
//! * `agent` and `git` events are edge-triggered with no state to compare in the past (an agent that stopped while rundr was closed is not told when it starts), so they are not replayed;
//!   a timer follows OpenCode's own rule (a missed `at` runs once, a repeating one resumes at its next slot: [`crate::timer`]).

use rundr_explain::forge::events::{Event as Forge, Seen};

use super::{Engine, Output};
use crate::events;
use crate::model::{Definition, Event, Ms, Outcome, Run, Trigger};
use crate::sources::forge::translate;
use crate::time::HOUR;

/// What a replay will not send: an event whose request has been quiet longer than this (the time of the request's last update, or of the comment itself) is **recorded** in the history, not
/// delivered. An engine that was down overnight does not wake up and send a morning's worth of old news to an agent; a few hours of downtime still delivers what is still true.
pub const REPLAY_MAX_AGE: Ms = 6 * HOUR;

/// How long ago the thing a forge event is about happened, as far as the read says: a comment's own time, else the request's last update. None where the read does not say (it is then treated as recent).
fn age_of(read: &rundr_explain::forge::watch::Watched, event: &Forge, now: Ms) -> Option<Ms> {
    let updated = read.details.updated_at.map(|s| s * 1000);
    let basis = match event {
        Forge::Comment { logins, .. } => read.remarks.iter().filter(|r| logins.iter().any(|l| l.eq_ignore_ascii_case(&r.login))).filter_map(|r| r.at).max().map(|s| s * 1000).or(updated),
        _ => updated,
    };
    basis.map(|t| (now - t).max(0))
}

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

    /// An automation's cursor in a workspace: the one of the latest read, else the saved one.
    fn cursor_of(slot: &super::Slot, id: &str) -> Option<Seen> {
        let inst = slot.instances.get(id)?;
        inst.mem.clone().or_else(|| slot.state.automations.get(id).and_then(|rt| rt.watch.clone()).and_then(|v| serde_json::from_value(v).ok()))
    }

    /// The branch of a workspace was looked at and has no open request. An active `forge` automation with no cursor gets [`Seen::empty`] and is current: the request that appears next is compared with
    /// an empty read, so what is failing in it is news (the poller tells it live, as it does; this cursor is what a replay compares with). One that has a cursor keeps it: a cursor that is already
    /// empty is current again, a cursor of a request stays for the next read to compare with.
    pub(crate) fn watch_empty(&mut self, ws: &str) {
        let Some(slot) = self.slots.get(ws) else { return };
        let ids: Vec<String> = self.file.automations.iter().filter(|d| watches_forge(d) && Self::applies(d, &slot.ws) && self.active(d, slot)).map(|d| d.id.clone()).collect();
        for id in ids {
            let Some(slot) = self.slots.get(ws) else { return };
            let mem = match Self::cursor_of(slot, &id) {
                None => Seen::empty(),
                Some(cursor) if cursor.is_empty() => cursor,
                Some(_) => continue,
            };
            let Some(inst) = self.slots.get_mut(ws).and_then(|s| s.instances.get_mut(&id)) else { continue };
            inst.mem = Some(mem);
            inst.listening = true;
            self.flush_watch(ws, &id);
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
        let saved = Self::cursor_of(slot, id);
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
            let (stale, recent): (Vec<Forge>, Vec<Forge>) = missed.into_iter().partition(|e| age_of(&read, e, now).is_some_and(|a| a > REPLAY_MAX_AGE));
            for (event, forge) in translate(&read, &stale, now).into_iter().zip(&stale) {
                if events::matches(&def.trigger, &event) {
                    let age = age_of(&read, forge, now).unwrap_or(0);
                    self.record_stale(ws, &def, event, age, now, out);
                }
            }
            let mut events = translate(&read, &recent, now);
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

    /// An event that is too old to send: consumed, and said in the history (the engine was not listening when it happened, and it is more than [`REPLAY_MAX_AGE`] old).
    fn record_stale(&mut self, ws: &str, def: &Definition, event: Event, age: Ms, now: Ms, out: &mut Vec<Output>) {
        let words = format!("Recorded, not sent: it happened about {} hours ago, while this automation was not listening, and replays are not sent past {} hours", age / HOUR, REPLAY_MAX_AGE / HOUR);
        let Some(rt) = self.runtime_mut(ws, &def.id) else { return };
        if rt.handled.contains(&event.id) {
            return;
        }
        rt.last_outcome = Some(Outcome::Skipped);
        rt.last_output = Some(words.clone());
        Self::remember(rt, &event.id);
        self.save_state(ws);
        let data = crate::text::clean_value(&event.data, 200, 10);
        self.push_history(
            ws,
            Run { at: now, automation: def.id.clone(), name: def.name.clone(), outcome: Outcome::Skipped, event: Some(event.id.clone()), output: words, sent: None, exit: None, kind: Some(event.kind()), data: Some(data), to: None, replayed: true, delivered: None, turn_end: None, held: false, previous: false },
        );
        out.push(Output::Changed);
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
