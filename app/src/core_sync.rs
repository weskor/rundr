//! Living with the core: connecting and checking its hello, the event stream, the shared
//! layout documents (read, compare-and-set write, conflicts), the terminal list and what it
//! means (alerts, adoption of terminals labeled for a space, closed panes), and reconnecting
//! when the core goes away. Ported from herdr-app's `window.rs`; it is the same protocol, so
//! rundr and herdr-app can share a core.

use rundr_feature_review::traits::*;
use rundr_core::folders::Job;
use crate::state::{Failure, Rundr};
use crate::{programs, titles};
use rundr_core::goodbye::Goodbye;
use rundr_core::hc::{self, Core, EventLines, Mismatch, Stream};
use rundr_core::layout::Axis;
use rundr_core::mirror::{self, Document, View};
use rundr_core::mirror_sync::{self, Outcome, Work};
use rundr_core::model::{self, Model, Tab};
use rune::Tx;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What a terminal's folder last said about its repo, and what ran there then.
pub struct FolderCheck {
    pub at: Instant,
    pub cwd: String,
    pub busy: bool,
    pub repo: bool,
}

/// Changes made outside rundr (a commit in another app): looked for this often,
/// in repos, while the window is in front.
const FOLDER_FALLBACK: Duration = Duration::from_secs(60);
const RECONNECT_EVERY: Duration = Duration::from_secs(1); // between tries to reach a core that went away
const RESUBSCRIBE_AFTER: Duration = Duration::from_millis(500); // before a subscription that ended asks the core again
const MACHINES_EVERY: Duration = Duration::from_millis(2500); // between asks for the machines the core knows

/// Whether to ask a terminal's folder for its repo and branch again: only when
/// the answer could have changed. It moved, a command or an agent's turn just
/// ended there (a checkout, a commit), or a repo's fallback is due. A commit or fetch in a local repository is seen by
/// `folders`, which asks again by itself.
pub fn recheck(last: Option<&FolderCheck>, cwd: &str, busy: bool, active: bool) -> bool {
    let Some(last) = last else { return true };
    last.cwd != cwd || (last.busy && !busy) || (active && last.repo && last.at.elapsed() > FOLDER_FALLBACK)
}

/// Why rundr can't use the core it found, from the core's hello.
pub fn mismatch_failure(m: &Mismatch) -> Failure {
    match m {
        Mismatch::TooOld { have, need } => Failure {
            title: "The terminal service is too old".into(),
            detail: format!("herdr-core {have} is running; rundr needs {need} or newer."),
            hint: "Update herdr-core, then try again. Your terminals keep running.".into(),
            command: None,
        },
        Mismatch::Newer { generation } => Failure {
            title: "rundr is too old for the terminal service".into(),
            detail: format!("The service speaks API generation {generation}; this rundr speaks {}.", hc::GENERATION),
            hint: "Update rundr, then try again.".into(),
            command: None,
        },
        Mismatch::Missing(methods) => Failure {
            title: "The terminal service lacks what rundr needs".into(),
            detail: format!("It has no {}.", methods.join(", ")),
            hint: "Update herdr-core to a regular release, then try again.".into(),
            command: None,
        },
    }
}

/// Why connecting failed, as the view shows it.
pub fn connect_failure(error: &anyhow::Error) -> Failure {
    let detail = format!("{error:#}");
    let missing = detail.contains("is herdr-core installed") || detail.contains("No such file");
    Failure {
        title: if missing { "The terminal service isn't installed".into() } else { "Couldn\u{2019}t reach the terminal service".to_owned() },
        detail,
        hint: if missing {
            "rundr needs herdr-core to run terminals. Install it, or add its folder to HERDR_CORE_DIRS, then try again.".into()
        } else {
            "One of another session or version may be in the way. Run this to see, then try again.".into()
        },
        command: (!missing).then(|| "hc server status".to_owned()),
    }
}

/// The word of a core terminal record's `status` (it is either a string or a report object).
pub fn shape_record(obj: &mut serde_json::Map<String, Value>) {
    let report = obj.remove("status").unwrap_or(Value::Null);
    let word = report.get("state").cloned().unwrap_or_else(|| if report.is_string() { report.clone() } else { Value::Null });
    obj.insert("status".into(), word);
    let argv = programs::running_argv(&Value::Object(obj.clone()));
    let app = report.get("app").and_then(Value::as_str);
    let p = programs::of(app, &argv);
    obj.insert(
        "program".into(),
        json!({ "key": p.key, "name": p.name, "icon": p.icon, "tint": p.tint, "shell": p.shell, "agent": p.agent }),
    );
    obj.insert("report".into(), report);
}

/// A live record as the model sees it, shaped like herdr-app's `terminals_listed`.
pub fn shape_listing(list: &Value) -> HashMap<String, Value> {
    let mut live = HashMap::new();
    for t in list.get("terminals").and_then(Value::as_array).into_iter().flatten() {
        let Some(mut obj) = t.as_object().cloned() else { continue };
        shape_record(&mut obj);
        // As the panes show it: a spinning title would change every listing.
        if let Some(title) = obj.get("title").and_then(Value::as_str).map(|t| titles::shown_title(t).to_owned()) {
            obj.insert("title".into(), title.into());
        }
        if let Some(a) = obj.get("address").and_then(Value::as_str) {
            live.insert(a.to_owned(), Value::Object(obj));
        }
    }
    live
}

/// Whether the core's record still puts a terminal in this space and tab and
/// it still runs. A listing taken just before it ended still shows it running,
/// and labels outlive the program: putting it back would show a dead pane.
pub fn adoptable(record: &Value, space: &str, tab: Option<&str>, machine: Option<&str>) -> bool {
    let label = record.pointer("/labels/herdr.space").and_then(Value::as_str);
    let labeled_tab = record.pointer("/labels/herdr.tab").and_then(Value::as_str).filter(|s| !s.is_empty());
    record["state"] == "live" && label == Some(mirror::local(space, machine)) && labeled_tab == tab.map(|t| mirror::local(t, machine))
}

impl Rundr {
    // ---- connecting ---------------------------------------------------------

    /// Connects to the user's core (starting it if needed) off the UI thread.
    pub fn connect(&mut self, now: f64) {
        self.boot_begin(now);
        self.host.spawn("rundr-connect", |host| {
            let result = crate::dev::connect().map_err(|e| connect_failure(&e)).and_then(|core| match hc::check(&core.hello) {
                Ok(()) => Ok(core),
                Err(m) => Err(mismatch_failure(&m)),
            });
            host.post(move |s, tx| match result {
                Ok(core) => s.connected(core, tx),
                Err(failure) => s.boot_refused(failure),
            });
        });
    }

    fn connected(&mut self, core: Arc<Core>, tx: &mut Tx) {
        crate::dev::mark("connected");
        let first = self.core.is_none();
        self.generation += 1;
        self.documents_watching = false;
        for (machine, slot) in &mut self.documents {
            slot.available = false;
            slot.connected = machine.is_empty();
            slot.read_attempted = false;
            slot.pending = None;
            slot.blocked = false;
        }
        self.core = Some(core.clone());
        if !first {
            tracing::info!("reconnected to the core");
            rundr_core::closing::lost(self);
            let keys: Vec<String> = self.terms.keys().cloned().collect();
            for key in keys {
                self.reattach(&key);
            }
        }
        self.start_pump(core.clone());
        self.start_machine_poll(core.clone());
        self.start_watch_loss(core);
        self.sync(tx);
    }

    /// Resolves once the core goes away, then dials until it's back: cores restart
    /// (upgrades, crashes) and their programs survive.
    fn start_watch_loss(&self, core: Arc<Core>) {
        let generation = self.generation;
        self.host.spawn("rundr-watch", move |host| {
            pollster::block_on(core.closed());
            tracing::warn!("lost the core; reconnecting");
            let fresh = loop {
                std::thread::sleep(RECONNECT_EVERY);
                if let Ok(core) = Core::connect() {
                    break core;
                }
            };
            host.post(move |s, tx| {
                if s.generation == generation {
                    s.connected(fresh, tx);
                }
            });
        });
    }

    /// The terminals come from the core's events (a snapshot, then each change), not from
    /// listing them all every tick.
    fn start_pump(&self, core: Arc<Core>) {
        let generation = self.generation;
        self.host.spawn("rundr-events", move |host| {
            let Ok((channel, rx, snapshot)) = core.subscribe().inspect_err(|e| tracing::warn!("cannot subscribe to the core: {e:#}")) else {
                // No layout will come: what was drawn of the saved window is not the core's, and the window is the empty one it always was.
                host.post(move |s, _| {
                    if s.generation == generation {
                        s.boot_landed(false);
                    }
                });
                return;
            };
            let mut lines = EventLines::new(&snapshot);
            let first = mirror_sync::round(&core, Work { machine: String::new(), version: 0, write: None });
            let listed = lines.live();
            host.post(move |s, tx| {
                if s.generation != generation {
                    return;
                }
                s.documents_watching = true;
                s.documents.entry(String::new()).or_default().connection(true, None, None);
                let replaced = s.documents_updated(None, vec![first], tx);
                // The layout of the core is in (or there is none): the window is live, in this frame, in the place the saved one drew.
                s.boot_landed(replaced);
                s.terminals_listed(listed, tx);
                s.sync(tx);
                s.flush_documents(false);
            });
            while let Ok(item) = rx.recv_blocking() {
                let Stream::Data(bytes) = item else { break };
                let pushed = lines.push(&bytes);
                core.credit(channel, bytes.len());
                if !(pushed.docs || pushed.terminals) {
                    continue;
                }
                let listed = pushed.terminals.then(|| lines.live());
                host.post(move |s, tx| {
                    if s.generation != generation {
                        return;
                    }
                    if let Some(listed) = listed {
                        s.terminals_listed(listed, tx);
                    }
                    s.flush_documents(pushed.docs);
                });
            }
            // The stream ended: the core went away (the watcher reconnects), or it ended
            // the subscription; ask again once the core answers.
            std::thread::sleep(RESUBSCRIBE_AFTER);
            host.post(move |s, _| {
                if s.generation == generation
                    && let Some(core) = s.core.clone()
                    && !s.quitting
                {
                    s.documents_watching = false;
                    s.start_pump(core);
                }
            });
        });
    }

    /// Machines send no events: asked now and then.
    fn start_machine_poll(&self, core: Arc<Core>) {
        let generation = self.generation;
        self.host.spawn("rundr-machines", move |host| {
            loop {
                let machines = core.call("machine.list", json!({})).ok();
                let stop = machines.is_none() && core.call("server.status", json!({})).is_err();
                host.post(move |s, tx| {
                    if s.generation != generation {
                        return;
                    }
                    if let Some(m) = machines {
                        if s.documents_updated(Some(m), vec![], tx) {
                            s.sync(tx);
                        }
                        s.flush_documents(false);
                    }
                });
                if stop {
                    return;
                }
                std::thread::sleep(MACHINES_EVERY);
            }
        });
    }

    // ---- documents ----------------------------------------------------------

    /// Reads or writes each machine's layout document that needs it, off the UI thread.
    pub fn flush_documents(&mut self, refresh: bool) {
        let Some(core) = self.core.clone() else { return };
        if self.quitting || !self.documents_watching {
            return;
        }
        let generation = self.generation;
        let dragging = self.drag.divider.is_some();
        for (machine, slot) in &mut self.documents {
            slot.dirty |= refresh;
            if !slot.ready() {
                continue;
            }
            let doc = Document::capture(&self.model, (!machine.is_empty()).then_some(machine.as_str()));
            let write = (!dragging && slot.available && slot.document.as_ref() != Some(&doc)).then_some(doc);
            if write.is_none() && slot.available && !slot.dirty {
                continue;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            slot.pending = Some(rx);
            slot.dirty = false;
            let work = Work { machine: machine.clone(), version: slot.version, write };
            let core = core.clone();
            self.host.spawn("rundr-document", move |host| {
                let (machine, outcome) = mirror_sync::round(&core, work);
                let _ = tx.send(outcome);
                host.post(move |s, tx| {
                    if s.generation != generation || s.quitting {
                        return;
                    }
                    let result = s.documents.get_mut(&machine).and_then(|slot| slot.pending.take()).and_then(|rx| rx.try_recv().ok());
                    if let Some(result) = result
                        && s.documents_updated(None, vec![(machine, result)], tx)
                    {
                        s.sync(tx);
                    }
                    s.flush_documents(false);
                });
            });
        }
    }

    /// Saves what the window keeps of the layout before it goes (the view, at once, on this thread), and leaves the last write of each machine's layout to the goodbye (`rundr_core::goodbye`): a worker that
    /// waits for the round already on its way and then writes what the window has now, for at most the goodbye's cap. Nothing waits for herdr-core with the window open.
    pub fn drain_documents(&mut self, bye: &mut Goodbye) {
        if self.quitting {
            return;
        }
        self.quitting = true;
        // The window of a saved copy is not the core's layout: nothing is written back from it.
        if !self.boot_live() {
            return;
        }
        self.save_view();
        let Some(core) = self.core.clone() else { return };
        let machines: Vec<String> = self.documents.keys().cloned().collect();
        for machine in machines {
            let doc = Document::capture(&self.model, (!machine.is_empty()).then_some(machine.as_str()));
            let Some(slot) = self.documents.get_mut(&machine) else { continue };
            let pending = slot.pending.take();
            if pending.is_none() && slot.document.as_ref() == Some(&doc) {
                continue;
            }
            if pending.is_none() && !slot.available {
                tracing::error!("layout on {machine:?} could not save before quit: {}", slot.error.as_deref().unwrap_or("machine unavailable"));
                continue;
            }
            let (mut version, mut current, core) = (slot.version, slot.document.clone(), core.clone());
            bye.add("layout", move || {
                let deadline = Instant::now() + rundr_core::goodbye::CAP;
                if let Some(pending) = pending {
                    match pending.recv_timeout(rundr_core::goodbye::CAP) {
                        Ok(Outcome::Read(d, v) | Outcome::Written(d, v) | Outcome::Conflict(d, v)) => (version, current) = (v, Some(d)),
                        Ok(_) | Err(_) => return,
                    }
                }
                if current.as_ref() != Some(&doc) {
                    mirror_sync::round_timeout(&core, Work { machine, version, write: Some(doc) }, deadline.saturating_duration_since(Instant::now()));
                }
            });
        }
    }

    /// Applies what the documents round brought (and the machine list). True when the model changed.
    pub fn documents_updated(&mut self, machines: Option<Value>, results: Vec<(String, Outcome)>, tx: &mut Tx) -> bool {
        let mut changed = false;
        for (machine, result) in results {
            let Some(slot) = self.documents.get_mut(&machine) else { continue };
            let first = slot.document.is_none();
            slot.read_attempted = true;
            let (document, version, replace, conflict) = match result {
                Outcome::Read(d, v) => {
                    let replace = !slot.available || slot.version != v || slot.document.is_none();
                    let projection = Document::capture(&self.model, (!machine.is_empty()).then_some(machine.as_str()));
                    let unsent = slot.document.as_ref().is_some_and(|old| old != &projection);
                    let conflict = replace && unsent && projection != d;
                    (d, v, replace, conflict)
                }
                Outcome::Written(d, v) => (d, v, false, false),
                Outcome::Conflict(d, v) => (d, v, true, true),
                error @ (Outcome::Unavailable(_) | Outcome::Undecodable(_) | Outcome::Blocked(_)) => {
                    let blocked = !matches!(&error, Outcome::Unavailable(_));
                    let error = match error {
                        Outcome::Unavailable(e) | Outcome::Undecodable(e) | Outcome::Blocked(e) => e,
                        _ => unreachable!(),
                    };
                    let notify = slot.connected && blocked && slot.notified_error.as_ref() != Some(&error);
                    slot.available = false;
                    slot.blocked = blocked;
                    if slot.connected || slot.error.is_none() {
                        slot.error = Some(error.clone());
                    }
                    if notify {
                        tracing::warn!("layout on {machine:?} unavailable: {error}");
                        slot.notified_error = Some(error.clone());
                        let who = if machine.is_empty() { "This machine" } else { machine.as_str() };
                        let body = format!("{who}: {error}");
                        self.toast("Layout unavailable", body, false, None);
                    }
                    continue;
                }
            };
            slot.version = version;
            slot.available = slot.connected;
            slot.blocked = false;
            if slot.connected {
                slot.error = None;
                slot.notified_error = None;
            }
            slot.document = Some(document.clone());
            if replace {
                let on = (!machine.is_empty()).then_some(machine.as_str());
                document.replace(&mut self.model, on);
                crate::dev::mark("layout_applied");
                if first && let Some(view) = &self.initial_view {
                    view.apply_machine(&mut self.model, on);
                }
                changed = true;
            }
            if conflict {
                self.toast("Layout changed elsewhere", "The other screen's layout is shown.", false, None);
            }
        }
        if let Some(machines) = machines {
            // Temporary machines are agents' short-lived sandboxes: the app leaves them out.
            let kept: Vec<Value> = machines["machines"].as_array().into_iter().flatten().filter(|m| m["temporary"] != true).cloned().collect();
            let states: HashMap<String, String> =
                kept.iter().filter_map(|m| Some((m["name"].as_str()?.to_owned(), m["state"].as_str()?.to_owned()))).collect();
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
            if self.model.spaces.iter().any(|s| s.machine.as_deref().is_some_and(|m| !states.contains_key(m))) {
                let mut view = View::capture(&self.model);
                if let Some(saved) = &self.initial_view {
                    view.preserve_unloaded(saved, |m| self.documents.get(m.unwrap_or("")).is_some_and(|s| s.document.is_some()));
                }
                self.initial_view = Some(view);
            }
            self.documents.retain(|m, _| m.is_empty() || states.contains_key(m.as_str()));
            let before = self.model.spaces.len();
            self.model.spaces.retain(|s| s.machine.as_deref().is_none_or(|m| states.contains_key(m)));
            changed |= before != self.model.spaces.len();
            self.machines = kept;
            self.machine_add_seen();
        }
        // A layout that replaced the model took the panes that are starting with it: they are put back where they were (`starts`).
        if changed {
            self.starts_follow_model(true, tx);
        }
        changed
    }

    pub fn save_view(&mut self) {
        let mut view = View::capture(&self.model);
        if let Some(saved) = &self.initial_view {
            view.preserve_unloaded(saved, |machine| self.documents.get(machine.unwrap_or("")).is_some_and(|s| s.document.is_some()));
        }
        let view = serde_json::to_string_pretty(&view).unwrap_or_default() + "\n";
        if self.documents.values().any(|s| s.document.is_some())
            && view != self.written_view
            && rundr_settings::write_atomic(&rundr_settings::file("view.json"), &view)
        {
            self.written_view = view;
        }
    }

    /// Live folders used for unnamed spaces; not restart state.
    fn note_pane_folders(&mut self) {
        let panes: Vec<(String, String)> =
            self.model.tabs().flat_map(|c| c.root.terminals()).filter_map(|n| Some((n.id.clone(), n.terminal()?.to_owned()))).collect();
        self.model.pane_folders.retain(|p, _| panes.iter().any(|(id, _)| id == p));
        for (pane, addr) in panes {
            if let Some(cwd) = self.cwds.get(&addr) {
                self.model.pane_folders.insert(pane, cwd.clone());
            }
        }
    }

    /// Persists the view (focus, zoom, the selected tab) and tells the core where terminals live.
    pub fn save(&mut self) {
        // Quitting: programs may end in any order now. Their panes aren't closing.
        if self.quitting {
            return;
        }
        self.note_pane_folders();
        self.save_view();
        self.write_where();
    }

    /// Tells the core where each terminal lives, in words: the `where` label,
    /// `<space> / <tab>`, which hc shows in its picker and `ls`. Sub-agents get their
    /// parent's. Only this follows renames and moves.
    pub fn write_where(&mut self) {
        let Some(core) = self.core.clone() else { return };
        let m = &self.model;
        let home = self.home();
        let mut want: HashMap<String, String> = HashMap::new();
        for p in &m.spaces {
            let name = m.space_name(p, &home);
            for c in &p.tabs {
                for a in model::addresses(&c.root) {
                    want.insert(a, format!("{name} / {}", Model::tab_name(p, c)));
                }
            }
        }
        for addr in self.live.keys() {
            if want.contains_key(addr) {
                continue;
            }
            let mut cur = addr.clone();
            for _ in 0..32 {
                let Some(p) = self.live.get(&cur).and_then(|r| r.get("parent")).and_then(Value::as_str) else { break };
                if let Some(place) = want.get(p).cloned() {
                    want.insert(addr.clone(), place);
                    break;
                }
                cur = p.to_owned();
            }
        }
        self.written_where.retain(|a, _| self.live.contains_key(a));
        for (addr, place) in want {
            if self.written_where.get(&addr) == Some(&place) || !self.live.contains_key(&addr) {
                continue;
            }
            // Off the UI thread; a failed write is forgotten so the next save tries again.
            self.written_where.insert(addr.clone(), place.clone());
            let core = core.clone();
            self.host.spawn("rundr-where", move |host| {
                let params = json!({ "terminal": addr, "labels": { "where": place } });
                if let Err(e) = core.call("terminal.label", params) {
                    tracing::warn!("where label for {addr}: {e:#}");
                    host.post(move |s, _| {
                        if s.written_where.get(&addr) == Some(&place) {
                            s.written_where.remove(&addr);
                        }
                    });
                }
            });
        }
    }

    // ---- core facts ---------------------------------------------------------

    /// The terminals as the core lists them: where they go (a layout that arrived late can
    /// place one now), what they mean now (a finished agent you're looking at is no longer
    /// news), their folders and streams.
    pub fn terminals_listed(&mut self, v: Value, tx: &mut Tx) {
        crate::dev::mark("terminals_listed");
        self.live = shape_listing(&v);
        *self.live_addresses.borrow_mut() = self.live.keys().cloned().collect();
        self.tend_terminals(true, tx);
    }

    /// The addresses on screen now, for done-vs-seen.
    pub fn visible_addresses(&self) -> Vec<String> {
        let mut out = self.model.visible_addresses();
        // The pane that floats is looked at as its card is on screen, in any tab (a capsule shows none of it).
        if let Some(address) = self.float_pane().and_then(|pane| self.model.address_of(pane)) {
            out.retain(|a| *a != address);
            out.extend(self.float_shows().map(|_| address));
        }
        out.extend(self.is_peeking().map(str::to_owned));
        out
    }

    pub fn tend_terminals(&mut self, listed: bool, tx: &mut Tx) {
        // Place newly labeled terminals first: one that is blocked on its first
        // listing is ours, and must ring.
        let mut changed = self.reconcile(tx);
        let visible: HashSet<String> = self.visible_addresses().into_iter().collect();
        let mut alerts = Vec::new();
        for (addr, rec) in &self.live {
            let word = rec.get("status").and_then(Value::as_str).map(str::to_owned);
            let app = rec.get("report").and_then(|r| r.get("app")).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
            let looking = visible.contains(addr) && self.window_active;
            let prev = self.model.agents.get(addr).and_then(|a| a.word.clone());
            let child = rec.get("parent").and_then(Value::as_str).is_some_and(|p| !p.is_empty());
            if let Some(alert) = self.model.alert_for(addr, child, prev.as_deref(), word.as_deref(), looking) {
                alerts.push((addr.clone(), alert, looking));
            }
            changed |= self.model.set_word(addr, word, app, looking);
        }
        // Changes already made before rundr started aren't news.
        if self.listed_once {
            for (addr, alert, looking) in alerts {
                self.alert(&addr, alert, looking);
            }
        }
        self.track_folders();
        for key in self.terms.keys().cloned().collect::<Vec<_>>() {
            let address = self.terms[&key].address.clone();
            if self.live.get(&address).is_some_and(|r| r["pid"].as_u64().is_some()) {
                self.reattach_if_needed(&key);
            }
            self.tell_term(&key);
        }
        self.listed_once = true;
        // What an agent's turn did to a send's record: the core's record of each terminal is what answers.
        self.records_follow(tx);
        if changed || listed {
            self.sync(tx);
        }
    }

    /// Keeps the model true to core, on every listing: drops panes whose terminal
    /// is gone (ended while hidden, or while the app was closed) and places
    /// terminals labeled `herdr.space` that aren't shown (started by an agent, a script,
    /// or before a restart). Returns whether anything changed.
    fn reconcile(&mut self, tx: &mut Tx) -> bool {
        if self.quitting {
            return false;
        }
        let terminals: Vec<(String, String)> = self.model.tabs().flat_map(|c| c.root.terminals()).filter_map(|n| Some((n.id.clone(), n.terminal()?.to_owned()))).collect();
        let missing = terminals.into_iter().filter(|(_, a)| !self.live.contains_key(a) && !self.just_born(a)).collect::<Vec<_>>();
        if !missing.is_empty() && !self.checking_closed {
            self.check_closed(missing);
        }
        let mut orphans = self
            .live
            .iter()
            .filter(|(a, _)| self.model.pane_of(a).is_none() && !self.changing_terminals.contains(*a) && !self.model.closed.holds(a))
            .filter_map(|(a, r)| {
                let machine = a.split_once('/').map(|(m, _)| m);
                if !self.documents.get(machine.unwrap_or("")).is_some_and(|s| s.available) {
                    return None;
                }
                let labels = r.get("labels")?;
                let space = labels.get("herdr.space")?.as_str().filter(|s| !s.is_empty())?;
                let tab = labels.get("herdr.tab").and_then(Value::as_str).filter(|s| !s.is_empty());
                Some((a.clone(), mirror::qualify(space, machine), tab.map(|t| mirror::qualify(t, machine))))
            })
            .collect::<Vec<_>>();
        orphans.sort();
        rundr_core::closing::reap(self);
        for (addr, space, tab) in orphans {
            // A terminal one of this window's own requests made (its `rundr.start` label) is for the pane that waits for it, or is killed when none does (`starts`): it is not placed by its labels.
            let token = self.live.get(&addr).and_then(|r| r.pointer("/labels/rundr.start")).and_then(Value::as_str).map(str::to_owned);
            if let Some(token) = token
                && self.start_claims(&token, &addr, tx)
            {
                continue;
            }
            self.start_adoption(addr, space, tab);
        }
        false
    }

    pub fn just_born(&mut self, addr: &str) -> bool {
        self.starts.just_born(addr)
    }

    /// Asks only whether a missing terminal is closed. Core owns restarting it.
    fn check_closed(&mut self, missing: Vec<(String, String)>) {
        let Some(core) = self.core.clone() else { return };
        self.checking_closed = true;
        let generation = self.generation;
        self.host.spawn("rundr-closed", move |host| {
            let closed = missing
                .into_iter()
                .filter(|(_, addr)| match core.call("terminal.get", json!({"terminal":addr})) {
                    Ok(v) => matches!(v["reason"].as_str(), Some("exited" | "killed")),
                    Err(e) => hc::error_kind(&e) == Some("not_found"),
                })
                .collect::<Vec<_>>();
            host.post(move |s, tx| {
                s.checking_closed = false;
                if generation != s.generation {
                    return;
                }
                let mut changed = false;
                for (pane, addr) in closed {
                    if s.model.address_of(&pane).as_deref() == Some(&addr) {
                        s.notify_launch_failure(&addr);
                        s.model.remove_pane(&pane);
                        changed = true;
                    }
                }
                if changed {
                    s.sync(tx);
                    s.flush_documents(false);
                }
            });
        });
    }

    fn start_adoption(&mut self, addr: String, space: String, tab: Option<String>) {
        let Some(core) = self.core.clone() else { return };
        self.changing_terminals.insert(addr.clone());
        let generation = self.generation;
        self.host.spawn("rundr-adopt", move |host| {
            let (address, wanted_space, wanted_tab) = (addr.clone(), space.clone(), tab.clone());
            let ready = (|| {
                let record = core.call("terminal.get", json!({"terminal":address}))?;
                let machine = address.split_once('/').map(|(m, _)| m);
                if !adoptable(&record, &wanted_space, wanted_tab.as_deref(), machine) {
                    return Ok(false);
                }
                if record["keep"].as_bool() != Some(true) {
                    core.call("terminal.keep", json!({"terminal":address,"keep":true}))?;
                }
                anyhow::Ok(true)
            })();
            host.post(move |s, tx| {
                s.changing_terminals.remove(&addr);
                if generation != s.generation || s.quitting {
                    return;
                }
                if matches!(ready, Ok(true)) && s.model.pane_of(&addr).is_none() && s.require_document(addr.split_once('/').map(|(m, _)| m)).is_ok() {
                    s.adopt(&addr, &space, tab.as_deref());
                    s.sync(tx);
                    s.flush_documents(false);
                }
            });
        });
    }

    /// Puts a live terminal where its labels say, without changing what's shown. A space
    /// or tab the app doesn't know is made under the label's id, unnamed.
    fn adopt(&mut self, addr: &str, space: &str, ctx: Option<&str>) {
        let machine = addr.split_once('/').map(|(m, _)| m.to_owned());
        let pane = self.model.fresh_id_on("p", machine.as_deref());
        let ctx_id = ctx.map(str::to_owned).unwrap_or_else(|| self.model.fresh_id_on("tb", machine.as_deref()));
        // Found by its labels: no names, so they're called the automatic way.
        let new_ctx = Tab::new(&ctx_id, "", &pane, addr);
        if self.model.space(space).is_none() {
            // Its live folder may not be read yet: the core's record has it.
            let rec = self.live.get(addr);
            let folder = self
                .cwds
                .get(addr)
                .cloned()
                .or_else(|| rec.and_then(|r| r.get("foreground").and_then(|f| f.get("cwd")).or_else(|| r.get("cwd"))).and_then(Value::as_str).map(str::to_owned))
                .unwrap_or_else(|| self.home());
            let active = self.model.active.clone();
            self.model.add_space(space, "", &folder, new_ctx);
            self.model.space_mut(space).unwrap().machine = machine;
            self.model.active = active.or(Some(space.to_owned()));
            return;
        }
        let target = self.model.tab(&ctx_id).and_then(|c| c.root.panes().last().map(|p| p.id.clone()));
        if let Some(target) = target {
            let tab = self.model.tab_of(&target).unwrap();
            let (focused, before, zoomed, id) = (tab.focused.clone(), tab.before.clone(), tab.zoomed.clone(), tab.id.clone());
            self.model.split(&target, Axis::Row, &pane, addr);
            let tab = self.model.tab_mut(&id).unwrap();
            tab.focused = focused;
            tab.before = before;
            tab.zoomed = zoomed;
            return;
        }
        let keep = self.model.space(space).and_then(|p| p.active.clone());
        self.model.add_tab(space, new_ctx);
        if let Some(p) = self.model.space_mut(space) {
            p.active = keep;
        }
    }

    /// Reads each terminal's live folder, and its repo and branch for the sidebar.
    fn track_folders(&mut self) {
        let home = self.home();
        let mut asked: HashSet<rundr_core::folders::Key> = HashSet::new();
        let mut in_use: HashSet<rundr_core::folders::Key> = HashSet::new();
        let mut moved = false;
        let live: Vec<(String, Value)> = self.live.iter().map(|(a, r)| (a.clone(), r.clone())).collect();
        for (addr, rec) in &live {
            // Core's live folder of what runs there (any machine), else the shell's (local).
            let cwd = rec
                .get("foreground")
                .and_then(|f| f.get("cwd"))
                .and_then(Value::as_str)
                .map(str::to_owned)
                // (a pid on another machine means nothing here)
                .or_else(|| rec.get("pid").and_then(Value::as_u64).filter(|_| !addr.contains('/')).and_then(crate::process_cwd::read).map(|p| p.to_string_lossy().into_owned()))
                .or_else(|| rec.get("cwd").and_then(Value::as_str).map(str::to_owned));
            let Some(cwd) = cwd else { continue };
            let status = rec.get("status").and_then(Value::as_str);
            let program = programs::Program {
                shell: rec["program"]["shell"].as_bool() == Some(true),
                agent: rec["program"]["agent"].as_bool() == Some(true),
                ..Default::default()
            };
            let busy = programs::busy(status, &program);
            let last = self.folders_checked.get_mut(addr);
            let key = (addr.split_once('/').map(|(m, _)| m.to_owned()), cwd.clone());
            if recheck(last.as_deref(), &cwd, busy, self.window_active) {
                moved |= self.cwds.get(addr) != Some(&cwd);
                self.cwds.insert(addr.clone(), cwd.clone());
                let repo = last.as_ref().is_none_or(|l| l.cwd != cwd || l.repo); // until git says otherwise
                self.folders_checked.insert(addr.clone(), FolderCheck { at: Instant::now(), cwd: cwd.clone(), busy, repo });
                // Another machine's terminal (`vps/t7`): git runs there. Once per machine and folder, however many terminals are there.
                if asked.insert(key.clone()) {
                    self.folders.ask(key.clone(), Job { core: self.core.clone(), home: home.clone() });
                }
            } else if let Some(last) = last {
                last.busy = busy;
            }
            in_use.insert(key);
        }
        self.folders_checked.retain(|a, _| self.live.contains_key(a));
        self.folders.retain(&in_use);
        // Refresh unnamed spaces when a terminal moves.
        if moved {
            self.note_pane_folders();
        }
    }

    /// The answers the git workers left (`rundr_core::folders`): each goes to its folder's terminals.
    pub fn folders_answered(&mut self, tx: &mut Tx) {
        for a in self.folders.take_answers() {
            self.folder_answered(a.on, a.cwd, a.info, a.repo, tx);
        }
    }

    /// What git said about a folder (`folders`): for every terminal there, on the UI thread, the facts the sidebar shows.
    pub fn folder_answered(&mut self, machine: Option<String>, cwd: String, info: model::FolderInfo, repo: bool, tx: &mut Tx) {
        // A commit, a checkout or a fetch moved the repository: a Change view pinned to its range at that folder asks whether it is behind.
        self.change_folder_moved(machine.as_deref(), &cwd);
        if machine.is_none() {
            *self.changes.looks.entry(cwd.clone()).or_default() += 1;
        }
        let here: Vec<String> = self.cwds.iter().filter(|(a, c)| **c == cwd && a.split_once('/').map(|(m, _)| m) == machine.as_deref()).map(|(a, _)| a.clone()).collect();
        let mut changed = false;
        for addr in here {
            if let Some(check) = self.folders_checked.get_mut(&addr) {
                check.repo = repo;
            }
            if self.model.folder_info.get(&addr) != Some(&info) {
                self.model.folder_info.insert(addr, info.clone());
                changed = true;
            }
        }
        if changed {
            self.sync(tx);
        }
    }

    /// Tells the person a terminal failed to start, with what it said.
    pub fn notify_launch_failure(&mut self, address: &str) {
        if !self.starts.unborn(address) {
            return;
        }
        let Some(core) = self.core.clone() else { return };
        let address = address.to_owned();
        self.host.spawn("rundr-launch", move |host| {
            let Some(record) = core.call("terminal.get", json!({"terminal": address})).ok() else { return };
            if launch_failure(&record, "").is_none() {
                return;
            }
            let output = core.call("terminal.read", json!({"terminal": address, "lines": 5})).unwrap_or(Value::Null);
            if let Some(body) = launch_failure(&record, output["text"].as_str().unwrap_or_default()) {
                host.post(move |s, _| s.toast("Terminal failed to start", body, true, None));
            }
        });
    }

    /// The model's selected pane might have changed under a listing: the focused terminal's folder.
    pub fn folder_for(&self, space: &str) -> String {
        let p = self.model.space(space);
        let here = p.and_then(|p| p.active_tab()).and_then(|c| c.focused_pane()).and_then(|f| self.model.address_of(&f)).and_then(|a| self.cwds.get(&a).cloned());
        here.or_else(|| p.map(|p| p.folder.clone())).unwrap_or_else(|| self.home())
    }

    /// Whether the machine's layout can take changes now.
    pub fn require_document(&self, machine: Option<&str>) -> Result<(), String> {
        match self.documents.get(machine.unwrap_or("")) {
            Some(slot) if slot.available => Ok(()),
            Some(slot) => Err(slot.error.clone().unwrap_or_else(|| "This machine's layout is unavailable. Try again when it reconnects.".into())),
            None => Err(format!("no machine {:?}", machine.unwrap_or(""))),
        }
    }

    pub fn machine_of(&self, space: &str) -> Option<String> {
        self.model.space(space).and_then(|p| p.machine.clone())
    }
}

/// An early exit's story for a toast: exit code and the last lines it printed.
pub fn launch_failure(record: &Value, output: &str) -> Option<String> {
    let code = record["exit_code"].as_i64().filter(|c| *c != 0)?;
    let elapsed = record["finished_ms"].as_u64()?.checked_sub(record["created_ms"].as_u64()?)?;
    if record["reason"].as_str() != Some("exited") || elapsed > 2000 {
        return None;
    }
    let lines = output.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>();
    let tail = lines[lines.len().saturating_sub(5)..].join("\n");
    Some(if tail.is_empty() { format!("Exit code {code}") } else { format!("Exit code {code}\n{tail}") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listings_become_records_with_a_word_a_program_and_a_shown_title() {
        let list = json!({"terminals": [
            {"address": "t1", "argv": ["/bin/zsh"], "title": "\u{2733} Fix tests", "state": "live",
             "status": {"state": "working", "app": "claude-code"}},
            {"address": "t2", "argv": ["/bin/zsh"], "state": "live", "status": "idle"},
            {"address": "t3", "argv": ["vim"], "state": "live"},
        ]});
        let live = shape_listing(&list);
        assert_eq!(live["t1"]["status"], "working");
        assert_eq!(live["t1"]["title"], "Fix tests");
        assert_eq!(live["t1"]["program"]["agent"], true);
        assert_eq!(live["t1"]["program"]["name"], "Claude Code");
        assert_eq!(live["t2"]["status"], "idle");
        assert_eq!(live["t2"]["program"]["shell"], true);
        assert_eq!(live["t3"]["status"], Value::Null);
        assert_eq!(live["t3"]["program"]["key"], "vim");
    }

    #[test]
    fn a_finished_terminal_is_not_put_back_in_its_tab() {
        let record = |state: &str| json!({ "state": state, "labels": { "herdr.space": "sp1", "herdr.tab": "tb1" } });
        assert!(adoptable(&record("live"), "sp1", Some("tb1"), None));
        assert!(!adoptable(&record("finished"), "sp1", Some("tb1"), None));
        assert!(!adoptable(&record("live"), "sp1", Some("tb2"), None));
        assert!(adoptable(&record("live"), "vps/sp1", Some("vps/tb1"), Some("vps")));
    }

    #[test]
    fn a_folder_is_asked_again_only_when_its_answer_could_have_changed() {
        let checked = |busy, repo, ago: Duration| FolderCheck { at: Instant::now() - ago, cwd: "/src".into(), busy, repo };
        assert!(recheck(None, "/src", false, true));
        assert!(!recheck(Some(&checked(false, true, Duration::from_secs(1))), "/src", false, true));
        assert!(recheck(Some(&checked(false, true, Duration::from_secs(1))), "/other", false, true), "it moved");
        assert!(recheck(Some(&checked(true, true, Duration::from_secs(1))), "/src", false, true), "a command just ended");
        assert!(recheck(Some(&checked(false, true, Duration::from_secs(61))), "/src", false, true), "the fallback is due");
        assert!(!recheck(Some(&checked(false, true, Duration::from_secs(61))), "/src", false, false), "not while the window is behind");
        assert!(!recheck(Some(&checked(false, false, Duration::from_secs(61))), "/src", false, true), "no repo here");
    }

    #[test]
    fn early_launch_failures_show_exit_code_and_last_output_lines() {
        let mut record = json!({"reason":"exited", "exit_code":127, "created_ms":1000, "finished_ms":3000});
        assert_eq!(launch_failure(&record, "old\none\ntwo\nthree\nfour\nfive\n\n").as_deref(), Some("Exit code 127\none\ntwo\nthree\nfour\nfive"));
        assert_eq!(launch_failure(&record, "").as_deref(), Some("Exit code 127"));
        record["exit_code"] = 0.into();
        assert!(launch_failure(&record, "").is_none());
        record["exit_code"] = 1.into();
        record["finished_ms"] = 3001.into();
        assert!(launch_failure(&record, "").is_none());
        record["finished_ms"] = 999.into();
        assert!(launch_failure(&record, "").is_none());
        record["finished_ms"] = 2000.into();
        record["reason"] = "killed".into();
        assert!(launch_failure(&record, "").is_none());
        assert!(launch_failure(&Value::Null, "").is_none());
    }
}
