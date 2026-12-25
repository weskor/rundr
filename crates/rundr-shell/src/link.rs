//! The window's link to herdr-core: the connection and which one it is, the machines, the layout document of each and what was last read or written of it, the saved view, and the words the core was told
//! about each terminal. The drivers of it are `app/src/core_sync.rs` (threads, posts) and this file is what they decide.

use crate::goodbye::{self, Goodbye};
use rundr_core::hc::Core;
use rundr_core::mirror::{Document, View};
use rundr_core::mirror_sync::{self, Outcome, Slot, Work};
use rundr_core::model::{self, Model};
use rundr_core::terminal::Terminals;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::time::Instant;

pub struct Link {
    pub core: Option<Arc<Core>>,
    /// Bumped on each (re)connection: work for an older one is dropped.
    pub generation: u64,
    /// One layout document per machine ("" is this one).
    pub documents: BTreeMap<String, Slot>,
    /// The core's events are followed: the documents may be read and written.
    pub watching: bool,
    /// The machines core lists (`machine.list`), for the sidebar and the machines overlay.
    pub machines: Vec<Value>,
    /// The terminals were listed once: what changes from now on is news.
    pub listed_once: bool,
    /// Whether missing terminals are being asked after.
    pub checking_closed: bool,
    pub quitting: bool,
    /// The saved choices (focus, zoom, the selected tab) of the machines whose layout has not come yet.
    pub initial_view: Option<View>,
    written_view: String,
    /// The `where` label last written to the core for each terminal.
    told_where: HashMap<String, String>,
}

/// What a round of documents changed: whether the model did, and what the person is told (a title, its words).
#[derive(Debug, Default, PartialEq)]
pub struct Applied {
    pub changed: bool,
    pub notices: Vec<(&'static str, String)>,
}

/// A read or write of one machine's layout, and where its answer goes (`Slot::pending`).
pub struct Round {
    pub work: Work,
    pub answer: Sender<Outcome>,
}

fn on(machine: &str) -> Option<&str> {
    (!machine.is_empty()).then_some(machine)
}

impl Link {
    pub fn new(initial_view: Option<View>) -> Link {
        let mut local = Slot::default();
        local.connection(true, None, None);
        Link {
            core: None,
            generation: 0,
            documents: [(String::new(), local)].into(),
            watching: false,
            machines: Vec::new(),
            listed_once: false,
            checking_closed: false,
            quitting: false,
            initial_view,
            written_view: String::new(),
            told_where: HashMap::new(),
        }
    }

    /// A core answered: what was on its way to an older one is void. Whether it is the first of this window.
    pub fn connected(&mut self, core: Arc<Core>) -> bool {
        let first = self.core.is_none();
        self.generation += 1;
        self.watching = false;
        for (machine, slot) in &mut self.documents {
            slot.available = false;
            slot.connected = machine.is_empty();
            slot.read_attempted = false;
            slot.pending = None;
            slot.blocked = false;
        }
        self.core = Some(core);
        first
    }

    /// Whether the machine's layout has been read and can be written.
    pub fn available(&self, machine: Option<&str>) -> bool {
        self.documents.get(machine.unwrap_or("")).is_some_and(|slot| slot.available)
    }

    /// Whether the machine's layout can take changes now, or why not.
    pub fn require(&self, machine: Option<&str>) -> Result<(), String> {
        match self.documents.get(machine.unwrap_or("")) {
            Some(slot) if slot.available => Ok(()),
            Some(slot) => Err(slot.error.clone().unwrap_or_else(|| "This machine's layout is unavailable. Try again when it reconnects.".into())),
            None => Err(format!("no machine {:?}", machine.unwrap_or(""))),
        }
    }

    /// The rounds to run now: each machine whose document is to be read (`refresh`: all of them may have changed) or, unless a divider is being dragged, written. Each is on its way from here on.
    pub fn rounds(&mut self, model: &Model, refresh: bool, dragging: bool) -> Vec<Round> {
        if self.core.is_none() || self.quitting || !self.watching {
            return Vec::new();
        }
        let mut rounds = Vec::new();
        for (machine, slot) in &mut self.documents {
            slot.dirty |= refresh;
            if !slot.ready() {
                continue;
            }
            let doc = Document::capture(model, on(machine));
            let write = (!dragging && slot.available && slot.document.as_ref() != Some(&doc)).then_some(doc);
            if write.is_none() && slot.available && !slot.dirty {
                continue;
            }
            let (answer, pending) = channel();
            slot.pending = Some(pending);
            slot.dirty = false;
            rounds.push(Round { work: Work { machine: machine.clone(), version: slot.version, write }, answer });
        }
        rounds
    }

    /// The answer of the machine's round, when it is there: the round is over.
    pub fn answered(&mut self, machine: &str) -> Option<Outcome> {
        self.documents.get_mut(machine)?.pending.take()?.try_recv().ok()
    }

    /// Applies what a round brought for one machine.
    pub fn apply(&mut self, model: &mut Model, machine: &str, result: Outcome) -> Applied {
        let mut applied = Applied::default();
        let Some(slot) = self.documents.get_mut(machine) else { return applied };
        let first = slot.document.is_none();
        slot.read_attempted = true;
        let (document, version, replace, conflict) = match result {
            Outcome::Read(d, v) => {
                let replace = !slot.available || slot.version != v || slot.document.is_none();
                let projection = Document::capture(model, on(machine));
                let unsent = slot.document.as_ref().is_some_and(|old| old != &projection);
                let conflict = replace && unsent && projection != d;
                (d, v, replace, conflict)
            }
            Outcome::Written(d, v) => (d, v, false, false),
            Outcome::Conflict(d, v) => (d, v, true, true),
            Outcome::Unavailable(error) => {
                slot.available = false;
                slot.blocked = false;
                if slot.connected || slot.error.is_none() {
                    slot.error = Some(error);
                }
                return applied;
            }
            Outcome::Undecodable(error) | Outcome::Blocked(error) => {
                slot.available = false;
                slot.blocked = true;
                if slot.connected || slot.error.is_none() {
                    slot.error = Some(error.clone());
                }
                if slot.connected && slot.notified_error.as_ref() != Some(&error) {
                    let who = on(machine).unwrap_or("This machine");
                    applied.notices.push(("Layout unavailable", format!("{who}: {error}")));
                    slot.notified_error = Some(error);
                }
                return applied;
            }
        };
        slot.version = version;
        slot.available = slot.connected;
        slot.blocked = false;
        if slot.connected {
            slot.error = None;
            slot.notified_error = None;
        }
        if replace {
            document.replace(model, on(machine));
            if first && let Some(view) = &self.initial_view {
                view.apply_machine(model, on(machine));
            }
            applied.changed = true;
        }
        slot.document = Some(document);
        if conflict {
            applied.notices.push(("Layout changed elsewhere", "The other screen's layout is shown.".to_owned()));
        }
        applied
    }

    /// Applies the machine list (`machine.list`). True when spaces of a machine that is no longer listed went from the model.
    pub fn machines_listed(&mut self, model: &mut Model, list: &Value) -> bool {
        // Temporary machines are agents' short-lived sandboxes: the app leaves them out.
        let kept: Vec<Value> = list["machines"].as_array().into_iter().flatten().filter(|m| m["temporary"] != true).cloned().collect();
        let states: HashMap<String, String> = kept.iter().filter_map(|m| Some((m["name"].as_str()?.to_owned(), m["state"].as_str()?.to_owned()))).collect();
        for machine in &kept {
            let Some(name) = machine["name"].as_str() else { continue };
            let state = machine["state"].as_str().unwrap_or("unavailable");
            let reason = (state != "connected").then(|| {
                machine["why"].as_str().map(str::to_owned).unwrap_or_else(|| match state {
                    "needs_update" => format!("{name} needs a core update; run hc machine update {name}"),
                    "needs_login" => format!("{name} needs login; run hc machine login {name}"),
                    _ => format!("{name} is {state}"),
                })
            });
            self.documents.entry(name.to_owned()).or_default().connection(state == "connected", machine["since_ms"].as_u64(), reason);
        }
        if model.spaces.iter().any(|s| s.machine.as_deref().is_some_and(|m| !states.contains_key(m))) {
            self.initial_view = Some(self.view(model));
        }
        self.documents.retain(|m, _| m.is_empty() || states.contains_key(m.as_str()));
        let before = model.spaces.len();
        model.spaces.retain(|s| s.machine.as_deref().is_none_or(|m| states.contains_key(m)));
        self.machines = kept;
        before != model.spaces.len()
    }

    /// The view to keep: the model's, and the saved one's of the machines whose layout never came.
    fn view(&self, model: &Model) -> View {
        let mut view = View::capture(model);
        if let Some(saved) = &self.initial_view {
            view.preserve_unloaded(saved, |machine| self.documents.get(machine.unwrap_or("")).is_some_and(|s| s.document.is_some()));
        }
        view
    }

    /// Writes the view (`write` says whether it could) when a layout is in and it is not what was written last.
    pub fn save_view(&mut self, model: &Model, write: impl FnOnce(&str) -> bool) {
        if !self.documents.values().any(|s| s.document.is_some()) {
            return;
        }
        let text = serde_json::to_string_pretty(&self.view(model)).unwrap_or_default() + "\n";
        if text != self.written_view && write(&text) {
            self.written_view = text;
        }
    }

    /// The saved view was set aside: the next save writes the model's own.
    pub fn forget_view(&mut self) {
        self.initial_view = None;
        self.written_view.clear();
    }

    /// Leaves the last write of each machine's layout to the goodbye: a worker that waits for the round already on its way and then writes what the window has now, for at most the goodbye's cap. The layouts that
    /// cannot be saved are said, in words for the log.
    pub fn drain(&mut self, model: &Model, bye: &mut Goodbye) -> Vec<String> {
        let mut unsaved = Vec::new();
        let Some(core) = self.core.clone() else { return unsaved };
        for (machine, slot) in &mut self.documents {
            let doc = Document::capture(model, on(machine));
            let pending = slot.pending.take();
            if pending.is_none() && slot.document.as_ref() == Some(&doc) {
                continue;
            }
            if pending.is_none() && !slot.available {
                unsaved.push(format!("layout on {machine:?} could not save before quit: {}", slot.error.as_deref().unwrap_or("machine unavailable")));
                continue;
            }
            let (machine, mut version, mut current, core) = (machine.clone(), slot.version, slot.document.clone(), core.clone());
            bye.add("layout", move || {
                let deadline = Instant::now() + goodbye::CAP;
                if let Some(pending) = pending {
                    match pending.recv_timeout(goodbye::CAP) {
                        Ok(Outcome::Read(d, v) | Outcome::Written(d, v) | Outcome::Conflict(d, v)) => (version, current) = (v, Some(d)),
                        Ok(_) | Err(_) => return,
                    }
                }
                if current.as_ref() != Some(&doc) {
                    mirror_sync::round_timeout(&core, Work { machine, version, write: Some(doc) }, deadline.saturating_duration_since(Instant::now()));
                }
            });
        }
        unsaved
    }

    /// Where each live terminal is now, in words (`<space> / <tab>`; a sub-agent's is its parent's), when the core was not told that yet: from here on it is taken as told.
    pub fn tell_where(&mut self, model: &Model, live: &Terminals, home: &str) -> Vec<(String, String)> {
        let mut want: HashMap<String, String> = HashMap::new();
        for space in &model.spaces {
            let name = model.space_name(space, home);
            for tab in &space.tabs {
                for address in model::addresses(&tab.root) {
                    want.insert(address, format!("{name} / {}", Model::tab_name(space, tab)));
                }
            }
        }
        for address in live.keys() {
            if want.contains_key(address) {
                continue;
            }
            let mut at = address.as_str();
            for _ in 0..32 {
                let Some(parent) = live.get(at).and_then(|r| r.parent.as_deref()) else { break };
                if let Some(place) = want.get(parent).cloned() {
                    want.insert(address.clone(), place);
                    break;
                }
                at = parent;
            }
        }
        self.told_where.retain(|a, _| live.contains_key(a));
        want.retain(|address, place| live.contains_key(address) && self.told_where.get(address) != Some(place));
        self.told_where.extend(want.clone());
        want.into_iter().collect()
    }

    /// The core did not take a terminal's words: the next save tells it again (unless they changed since).
    pub fn where_failed(&mut self, address: &str, place: &str) {
        if self.told_where.get(address).is_some_and(|told| told == place) {
            self.told_where.remove(address);
        }
    }
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
