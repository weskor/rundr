//! The window's half of send records ([`rundr_automations::sendrec`], [`rundr_automations::ledger`]): a send that went in is kept as a record in the working tree's store, the core's record of the
//! terminal moves it on each time it changes and when the window opens, and what the machine says (the agent answered, or needs the person) is told where the person is not looking. Nothing here
//! types anything: it reads the core's record of a terminal and writes the store.

use std::collections::HashMap;
use std::path::PathBuf;

use rundr_automations::ledger::{self, Applied, TerminalFact};
use rundr_feature_review::traits::*;
use rundr_automations::model::Delivered;
use rundr_automations::sendrec::{Effect, Event, Record, State};
use rune::Tx;
use serde_json::Value;

use super::send::Send;
use crate::state::Rundr;

/// What the core's record of a terminal says, as far as a send record needs it.
fn fact_of(live: &HashMap<String, Value>, address: &str) -> Option<TerminalFact> {
    let r = live.get(address).filter(|r| r["state"] == "live")?;
    Some(TerminalFact { status: r["status"].as_str().map(str::to_owned), turn: r["turn"].as_u64(), at: r["status_ms"].as_i64().unwrap_or(0) })
}

/// A message on its way into the queue: what the record and the engine's command are made of.
pub(crate) struct Queued {
    pub(crate) space: String,
    pub(crate) key: String,
    pub(crate) agent: rundr_automations::ask::Agent,
    pub(crate) text: String,
    pub(crate) payload: rundr_automations::ask::Payload,
    pub(crate) record: Option<Record>,
    pub(crate) dir: Option<PathBuf>,
    pub(crate) stored: bool,
    pub(crate) applied: Option<Applied>,
}

impl Rundr {
    /// A send that went in: its record is made from what it was about and what the core answered, and kept.
    pub(super) fn record_send(&mut self, send: &Send, delivered: &Delivered, tx: &mut Tx) {
        let Some(seed) = send.payload.seed.clone() else { return };
        let now = rundr_service::system_now();
        let key = self.model.space(&send.space).map(|sp| self.auto_workspace(sp).key).unwrap_or_default();
        let mut record = Record::of(seed, &key, &send.text, &send.agent.address, &send.agent.name, now, send.snapshot.clone(), State::Sent);
        record.feed(Event::Delivered { status: delivered.status.clone(), started: delivered.started, turn: delivered.turn, at: now });
        self.records_keep(&send.space, record, tx);
    }

    /// `text` for `agent`, which is working, goes **when it is idle**: the record (state `queued`) is written first, then the engine holds the message in the agent's queue. The notes are stamped as sent; they
    /// are unstamped if the message never goes (see [`Rundr::records_loaded`]).
    pub(super) fn queue_to_agent(&mut self, space: &str, agent: &rundr_automations::ask::Agent, text: String, payload: rundr_automations::ask::Payload, tx: &mut Tx) {
        let now = rundr_service::system_now();
        let key = self.model.space(space).map(|sp| self.auto_workspace(sp).key).unwrap_or_default();
        let (folder, home, known) = (PathBuf::from(self.folder_for(space)), rundr_settings::home_dir(), self.sends.ledger.dir(space).map(PathBuf::from));
        let record = payload.seed.clone().map(|seed| Record::of(seed, &key, &text, &agent.address, &agent.name, now, None, State::Queued));
        // On their way from the press on (not from the worker's answer): a second press sees the notes in `queuing` and sends nothing. Every answer takes the entry away.
        let command_key = format!("queue:{}:{}", agent.address, self.delivery.queuing.len() as u64 + now as u64);
        let stored = record.clone();
        self.delivery.queuing.insert(command_key.clone(), Queued { space: space.to_owned(), key, agent: agent.clone(), text, payload, record, dir: None, stored: false, applied: None });
        let _ = tx;
        self.host.spawn("rundr-queue", move |host| {
            let dir = known.or_else(|| ledger::resolve(&folder, &home));
            // The record is in the store before the engine can deliver the message: what it delivers is then recorded.
            let kept = matches!((&dir, &stored), (Some(d), Some(r)) if rundr_automations::sendstore::add(d, now, r.clone()).is_ok());
            let applied = dir.as_ref().filter(|_| kept).and_then(|d| ledger::apply(d, now, Vec::new()).ok());
            host.post(move |s: &mut Rundr, tx: &mut Tx| s.queued_to_agent(command_key, dir, kept, applied, tx));
        });
    }

    /// The ids of the notes of `space` in a message that is being queued (the engine has not said yes or no): on their way until it does. A command that timed out or was refused is not on its way (its row says what
    /// happened; an answer that comes late still stamps the notes): they can be sent again.
    pub(crate) fn queuing_told<'a>(&'a self, space: &'a str) -> impl Iterator<Item = &'a str> {
        let failed = |key: &str| self.autos.calls.failure(key).is_some();
        self.delivery.queuing.iter().filter(move |(key, q)| q.space == space && !failed(key)).flat_map(|(_, q)| q.payload.told.iter().map(|t| t.id.as_str()))
    }

    /// The record is written: the engine is asked to hold the message (off the UI thread; its answer is [`Rundr::queued_to_agent_answered`]). Nothing is sent here.
    fn queued_to_agent(&mut self, command_key: String, dir: Option<PathBuf>, stored: bool, applied: Option<Applied>, _tx: &mut Tx) {
        let Some(q) = self.delivery.queuing.get_mut(&command_key) else { return };
        (q.dir, q.stored, q.applied) = (dir, stored, applied);
        let record_id = q.record.as_ref().filter(|_| q.stored).map(|r| r.id.clone());
        let command = rundr_automations::engine::Command::Queue { workspace: q.key.clone(), terminal: q.agent.address.clone(), text: q.text.clone(), origin: q.payload.origin(), record: record_id };
        rundr_feature_automations_ui::autos_send(self, command_key, command);
    }

    /// The engine said yes or no to a message for the queue: yes is the toast, the stamps and the record; no drops the record that waited for it and says why.
    pub(crate) fn queued_to_agent_answered(&mut self, key: &str, result: Result<(), String>, tx: &mut Tx) {
        self.autos.calls.dismiss(key);
        let Some(q) = self.delivery.queuing.remove(key) else { return };
        let now = rundr_service::system_now();
        let record_id = q.record.as_ref().filter(|_| q.stored).map(|r| r.id.clone());
        if let (Some(dir), Some(applied)) = (q.dir.clone(), q.applied) {
            self.records_loaded(&q.space, Some(dir), applied, tx);
        }
        match result {
            Ok(()) => {
                if q.record.is_some() && !q.stored {
                    // No repository to keep it in: the window knows it for as long as it is open.
                    if let Some(record) = q.record.clone() {
                        self.records_memory(&q.space, record, tx);
                    }
                }
                self.tell_mark(&q.space, &q.payload.told, &q.agent.name, tx.clock());
                self.toast(rundr_feature_review::tellnotes::went(q.payload.told.len(), "queued for", &q.agent.name), "It is sent when the agent is idle, after anything queued before it.".to_owned(), false, None);
            }
            Err(why) => {
                // Nothing was queued: the record that waits for it goes too.
                if let (Some(dir), Some(id)) = (q.dir.clone(), record_id) {
                    self.host.spawn("rundr-records", move |_| {
                        let _ = rundr_automations::ledger::drop_in(&dir, now, &id);
                    });
                }
                self.toast("Send when it\u{2019}s idle", why, true, None);
            }
        }
    }

    /// Keeps `record` in `space`'s store, found first where it is not known (off the UI thread); a space with no repository keeps it in memory.
    pub(crate) fn records_keep(&mut self, space: &str, record: Record, _tx: &mut Tx) {
        let (folder, home, space) = (PathBuf::from(self.folder_for(space)), rundr_settings::home_dir(), space.to_owned());
        let known = self.sends.ledger.dir(&space).map(PathBuf::from);
        self.host.spawn("rundr-records", move |host| {
            let dir = known.or_else(|| ledger::resolve(&folder, &home));
            let now = rundr_service::system_now();
            let applied = dir.as_ref().and_then(|d| rundr_automations::sendstore::add(d, now, record.clone()).ok().and_then(|_| ledger::apply(d, now, Vec::new()).ok()));
            host.post(move |s: &mut Rundr, tx: &mut Tx| match (dir, applied) {
                (Some(dir), Some(applied)) => s.records_loaded(&space, Some(dir), applied, tx),
                _ => s.records_memory(&space, record, tx),
            });
        });
    }

    fn records_memory(&mut self, space: &str, record: Record, tx: &mut Tx) {
        self.sends.ledger.keep(space, record);
        self.records_follow(tx);
    }

    /// What a read of a space's store gave (and the store itself, when it was just found): the ledger takes it, and what the machine asked is done.
    fn records_loaded(&mut self, space: &str, dir: Option<PathBuf>, applied: Applied, tx: &mut Tx) {
        if self.sends.ledger.dir(space).is_none() {
            self.sends.ledger.set_dir(space, dir);
        }
        // A message that waited in the queue and whose record is gone was removed or expired: it never went in, so its notes are not "sent".
        let waited: Vec<(String, Vec<String>)> = self.sends.ledger.records(space).iter().filter(|r| r.state == State::Queued).map(|r| (r.id.clone(), r.places.iter().filter_map(|p| p.note.clone()).collect())).collect();
        self.sends.ledger.loaded(space, &applied);
        for (id, notes) in waited {
            if !notes.is_empty() && !self.sends.ledger.records(space).iter().any(|r| r.id == id) {
                self.tell_unmark(space, &notes, tx.clock());
            }
        }
        for (id, effects) in applied.effects {
            self.records_told(space, &id, &effects, tx);
        }
        self.records_push();
        self.records_follow(tx);
    }

    /// The window's turn (once a second): a space's store that is not known is found and read (the first look is how a window that was closed meets what was going), and a worker looks at the ones that are
    /// known for a change on disk and reads again the ones that changed: the window's thread stats nothing.
    pub fn poll_records(&mut self, tx: &mut Tx) {
        let (home, spaces) = (rundr_settings::home_dir(), self.model.spaces.iter().map(|sp| sp.id.clone()).collect::<Vec<_>>());
        for space in spaces {
            if self.change_is_remote(&space) || !self.sends.ledger.needs_dir(&space) {
                continue;
            }
            let (folder, home) = (PathBuf::from(self.folder_for(&space)), home.clone());
            self.host.spawn("rundr-records", move |host| {
                let dir = ledger::resolve(&folder, &home);
                let applied = dir.as_ref().and_then(|d| ledger::apply(d, rundr_service::system_now(), Vec::new()).ok());
                if let Some(applied) = applied {
                    host.post(move |s: &mut Rundr, tx: &mut Tx| s.records_loaded(&space, dir, applied, tx));
                } else {
                    host.post(move |s: &mut Rundr, _: &mut Tx| s.sends.ledger.set_dir(&space, None));
                }
            });
        }
        if !self.sends.ledger.watched().is_empty() && !crate::scenes::requested() && let Some(ended) = self.sends.ledger.begin_check() {
            let watched: Vec<(String, PathBuf, _)> = self.sends.ledger.watched().into_iter().filter(|(space, ..)| !self.change_is_remote(space)).collect();
            self.host.spawn("rundr-records-look", move |host| {
                for (space, dir, sig) in watched {
                    if rundr_automations::sendstore::signature(&dir) == sig {
                        continue;
                    }
                    if let Ok(applied) = ledger::apply(&dir, rundr_service::system_now(), Vec::new()) {
                        host.post(move |s: &mut Rundr, tx: &mut Tx| s.records_loaded(&space, Some(dir), applied, tx));
                    }
                }
                drop(ended);
            });
        }
        // An answer the person has had in front of them for a few seconds (the Changes panel shown, the window active) is seen: its dot goes and the Overview's list lets it go.
        if self.window_active && !crate::scenes::requested() && let Some(space) = self.change_front().map(str::to_owned) {
            let now = rundr_service::system_now();
            let seen: Vec<String> = self.sends.ledger.records(&space).iter().filter(|r| matches!(r.state, State::Answered { at, .. } if now - at >= 6_000) && r.unseen_answer()).map(|r| r.id.clone()).collect();
            for id in seen {
                self.record_seen(&space, &id);
            }
        }
        self.records_push();
        let _ = tx;
    }

    /// The core's record of each terminal moves the records that follow a turn on: called when the core's terminals were listed or one reported, and by the poll.
    pub fn records_follow(&mut self, tx: &mut Tx) {
        let listed = self.listed_once && self.core.is_some() || crate::scenes::seams_allowed();
        let now = rundr_service::system_now();
        let live = self.live.clone();
        let terminal = |a: &str| fact_of(&live, a);
        // Records kept in memory (no repository, or a scene): the same events.
        for (space, id, event) in self.sends.ledger.memory_events(listed, &terminal) {
            let effects = self.sends.ledger.feed_memory(&space, &id, event);
            self.records_told(&space, &id, &effects, tx);
        }
        let spaces: Vec<String> = self.model.spaces.iter().map(|sp| sp.id.clone()).collect();
        for space in spaces {
            let Some(dir) = self.sends.ledger.dir(&space).map(PathBuf::from) else { continue };
            let events = ledger::events(self.sends.ledger.records(&space), listed, &terminal);
            if events.is_empty() {
                continue;
            }
            self.host.spawn("rundr-records", move |host| {
                if let Ok(applied) = ledger::apply(&dir, now, events) {
                    host.post(move |s: &mut Rundr, tx: &mut Tx| s.records_loaded(&space, Some(dir), applied, tx));
                }
            });
        }
    }

    /// What the machine of a record asked: the person is told where they are not looking.
    fn records_told(&mut self, space: &str, id: &str, effects: &[Effect], _tx: &mut Tx) {
        let Some((agent, terminal, noted)) = self.sends.ledger.records(space).iter().find(|r| r.id == id).map(|r| (r.agent.clone(), r.terminal.clone(), r.places.iter().any(|p| p.note.is_some()))) else { return };
        let panel_shown = self.change_front() == Some(space);
        // What changed since the send is counted once its turn ended (a snapshot against the tree now), off the UI thread.
        if effects.contains(&Effect::Answered)
            && let Some(dir) = self.sends.ledger.dir(space).map(PathBuf::from)
        {
            let (folder, home, id, space) = (PathBuf::from(self.folder_for(space)), rundr_settings::home_dir(), id.to_owned(), space.to_owned());
            self.host.spawn("rundr-records", move |host| {
                if let Ok(applied) = ledger::count(&dir, &folder, &home, &id, rundr_service::system_now()) {
                    host.post(move |s: &mut Rundr, tx: &mut Tx| s.records_loaded(&space, Some(dir), applied, tx));
                }
            });
        }
        for effect in effects {
            match (effect, panel_shown) {
                (Effect::Answered, false) => self.toasts.show(crate::toasts::ToastView { title: format!("{agent} answered your {}", if noted { "note" } else { "question" }), body: String::new(), error: false, agent: None, show: None, open: None, changes: Some((space.to_owned(), id.to_owned())), lead: None }),
                (Effect::NeedsYou, false) => self.toast_show(format!("{agent} needs you in the terminal"), &terminal),
                _ => {}
            }
        }
    }
}

impl Rundr {
    /// The person looked at the answer of record `id`: it is no news any more, here and in the store.
    pub fn record_seen(&mut self, space: &str, id: &str) {
        if !self.sends.ledger.records(space).iter().any(|r| r.id == id && !r.seen) {
            return;
        }
        self.sends.ledger.seen(space, id);
        if let Some(dir) = self.sends.ledger.dir(space).map(PathBuf::from) {
            let id = id.to_owned();
            self.host.spawn("rundr-records", move |_| {
                let _ = ledger::see(&dir, &id, rundr_service::system_now());
            });
        }
        self.records_push();
    }

    /// "Show changes" from a toast (or anywhere that is not the Changes view): the panel opens for the space, and the view shows what changed since the send.
    pub fn record_show_changes(&mut self, space: &str, id: &str, tx: &mut Tx) {
        let _ = self.open_change(Some(space.to_owned()), tx);
        if let Err(why) = rundr_feature_review::traits::SendsActs::send_show_changes(self, space, id, tx) {
            self.toast("Show changes", why, false, None);
        }
    }

    /// Copies the ledger's records, and the queues the engine holds, into the Change views, when they moved: the notes' cards, the list and the Overview read them there.
    pub fn records_push(&mut self) {
        let rev = self.sends.ledger.rev;
        let spaces: Vec<String> = self.changes.keys().cloned().collect();
        for space in spaces {
            let (queue, queues) = self.queues_of(&space);
            let Some(v) = self.changes.get(&space) else { continue };
            if v.sends.rev == rev && v.sends.queue == queue && v.sends.queues == queues {
                continue;
            }
            let records = self.sends.ledger.records(&space).to_vec();
            let kept = records.iter().filter(|r| self.sends.ledger.kept(&space, &r.id)).map(|r| r.id.clone()).collect::<std::collections::HashSet<_>>();
            let view = rundr_change::sends::View { records, kept, queue, queues, rev };
            if let Some(v) = self.changes.get_mut(&space) {
                if let Some(parked) = v.parked.as_deref_mut() {
                    parked.sends = view.clone();
                }
                v.sends = view;
            }
        }
    }

    /// What the engine holds for the person's own queue in `space`: each queued record's place in its agent's line (1 is next), and each agent's queue for the strips.
    pub(crate) fn queues_of(&self, space: &str) -> (HashMap<String, usize>, Vec<rundr_change::sends::Queued>) {
        let (mut places, mut queues) = (HashMap::new(), Vec::new());
        let Some(client) = self.automations.as_ref().map(|a| &a.client) else { return (places, queues) };
        let Some(sp) = self.model.space(space) else { return (places, queues) };
        for held in client.queued_in(&self.auto_workspace(sp).key) {
            let mine: Vec<_> = held.items.iter().filter(|i| i.origin.queues()).collect();
            for (n, item) in mine.iter().enumerate() {
                if let Some(id) = &item.record {
                    places.insert(id.clone(), n + 1);
                }
            }
            queues.extend(self.queued_for(&held));
        }
        (places, queues)
    }

    /// The person's own queue in a hold, as the strips say it; none when they have nothing in it.
    pub(crate) fn queued_for(&self, held: &rundr_automations::engine::HeldView) -> Option<rundr_change::sends::Queued> {
        let count = held.items.iter().filter(|i| i.origin.queues()).count();
        if count == 0 {
            return None;
        }
        let record = self.live.get(&held.terminal);
        let agent = record.and_then(|r| r["program"]["name"].as_str()).filter(|n| !n.is_empty()).unwrap_or("the agent").to_owned();
        let waiting = match record.and_then(|r| r["status"].as_str()) {
            Some("working") => Some("waiting for it to finish".to_owned()),
            Some("blocked") => Some("waiting: the agent needs you".to_owned()),
            _ => None,
        };
        Some(rundr_change::sends::Queued { terminal: held.terminal.clone(), agent, count, waiting })
    }
}

impl Rundr {
    /// `sends.show_changes` and `sends.show_terminal`: for record `id`, or the newest one of the selected space that is going or was answered (the palette's).
    pub fn record_command(&mut self, name: &str, id: Option<&str>, tx: &mut Tx) -> Result<(), String> {
        let found = match id {
            Some(id) => self.sends.ledger.all().find(|(_, r)| r.id == id),
            None => {
                let space = self.model.active.clone().ok_or("no space")?;
                self.sends.ledger.all().filter(|(s, r)| *s == space && r.state != State::Superseded).max_by_key(|(_, r)| r.at)
            }
        };
        let (space, record) = found.map(|(s, r)| (s.to_owned(), r.clone())).ok_or("nothing has been sent to an agent from here yet")?;
        if name == "sends.show_changes" {
            self.record_show_changes(&space, &record.id, tx);
            return Ok(());
        }
        self.record_seen(&space, &record.id);
        self.run("agent.focus", serde_json::json!({ "terminal": record.terminal }), tx);
        Ok(())
    }
}
