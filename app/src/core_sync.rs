//! Living with the core: connecting and checking its hello, the event stream, the shared
//! layout documents (read, compare-and-set write, conflicts), the terminal list and what it
//! means (alerts, adoption of terminals labeled for a space, closed panes), and reconnecting
//! when the core goes away. Ported from herdr-app's `window.rs`; it is the same protocol, so
//! rundr and herdr-app can share a core.

use rundr_core::terminal::TerminalRecord;
use rundr_feature_review::traits::*;
use crate::state::Rundr;
use rundr_shell::goodbye::Goodbye;
use rundr_core::hc::{self, Core, EventLines, Stream};
use rundr_core::listing::{self, launch_failure};
use rundr_core::layout::Axis;
use rundr_core::mirror;
use rundr_core::mirror_sync::{self, Outcome, Work};
use rundr_shell::link::Round;
use rundr_core::model::{self, Model, Tab};
use rune::Tx;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

const RECONNECT_EVERY: Duration = Duration::from_secs(1); // between tries to reach a core that went away
const RESUBSCRIBE_AFTER: Duration = Duration::from_millis(500); // before a subscription that ended asks the core again
const MACHINES_EVERY: Duration = Duration::from_millis(2500); // between asks for the machines the core knows

impl Rundr {
    // ---- connecting ---------------------------------------------------------

    /// Connects to the user's core (starting it if needed) off the UI thread.
    pub fn connect(&mut self, now: f64) {
        self.boot_begin(now);
        self.host.spawn("rundr-connect", |host| {
            let result = crate::dev::connect().map_err(|e| hc::connect_failure(&e)).and_then(|core| match hc::check(&core.hello) {
                Ok(()) => Ok(core),
                Err(m) => Err(hc::mismatch_failure(&m)),
            });
            host.post(move |s, tx| match result {
                Ok(core) => s.connected(core, tx),
                Err(failure) => s.boot_refused(failure),
            });
        });
    }

    fn connected(&mut self, core: Arc<Core>, tx: &mut Tx) {
        crate::dev::mark("connected");
        let first = self.link.connected(core.clone());
        if !first {
            tracing::info!("reconnected to the core");
            rundr_shell::closing::lost(self);
            let keys: Vec<String> = self.panes.terms.keys().cloned().collect();
            for key in keys {
                self.reattach(&key, tx);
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
        let generation = self.link.generation;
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
                if s.link.generation == generation {
                    s.connected(fresh, tx);
                }
            });
        });
    }

    /// The terminals come from the core's events (a snapshot, then each change), not from
    /// listing them all every tick.
    fn start_pump(&self, core: Arc<Core>) {
        let generation = self.link.generation;
        self.host.spawn("rundr-events", move |host| {
            let Ok((channel, rx, snapshot)) = core.subscribe().inspect_err(|e| tracing::warn!("cannot subscribe to the core: {e:#}")) else {
                // No layout will come: what was drawn of the saved window is not the core's, and the window is the empty one it always was.
                host.post(move |s, _| {
                    if s.link.generation == generation {
                        s.boot_landed(false);
                    }
                });
                return;
            };
            let mut lines = EventLines::new(&snapshot);
            let first = mirror_sync::round(&core, Work { machine: String::new(), version: 0, write: None });
            let listed = lines.live();
            host.post(move |s, tx| {
                if s.link.generation != generation {
                    return;
                }
                s.link.watching = true;
                s.link.documents.entry(String::new()).or_default().connection(true, None, None);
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
                    if s.link.generation != generation {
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
                if s.link.generation == generation
                    && let Some(core) = s.link.core.clone()
                    && !s.link.quitting
                {
                    s.link.watching = false;
                    s.start_pump(core);
                }
            });
        });
    }

    /// Machines send no events: asked now and then.
    fn start_machine_poll(&self, core: Arc<Core>) {
        let generation = self.link.generation;
        self.host.spawn("rundr-machines", move |host| {
            loop {
                let machines = core.call("machine.list", json!({})).ok();
                let stop = machines.is_none() && core.call("server.status", json!({})).is_err();
                host.post(move |s, tx| {
                    if s.link.generation != generation {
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
        let Some(core) = self.link.core.clone() else { return };
        let generation = self.link.generation;
        for Round { work, answer } in self.link.rounds(&self.model, refresh, self.drag.divider.is_some()) {
            let core = core.clone();
            self.host.spawn("rundr-document", move |host| {
                let (machine, outcome) = mirror_sync::round(&core, work);
                let _ = answer.send(outcome);
                host.post(move |s, tx| {
                    if s.link.generation != generation || s.link.quitting {
                        return;
                    }
                    if let Some(result) = s.link.answered(&machine)
                        && s.documents_updated(None, vec![(machine, result)], tx)
                    {
                        s.sync(tx);
                    }
                    s.flush_documents(false);
                });
            });
        }
    }

    /// Saves what the window keeps of the layout before it goes (the view, at once, on this thread), and leaves the last write of each machine's layout to the goodbye (`rundr_shell::goodbye`): a worker that
    /// waits for the round already on its way and then writes what the window has now, for at most the goodbye's cap. Nothing waits for herdr-core with the window open.
    pub fn drain_documents(&mut self, bye: &mut Goodbye) {
        if self.link.quitting {
            return;
        }
        self.link.quitting = true;
        // The window of a saved copy is not the core's layout: nothing is written back from it.
        if !self.boot_live() {
            return;
        }
        self.save_view();
        for unsaved in self.link.drain(&self.model, bye) {
            tracing::error!("{unsaved}");
        }
    }

    /// Applies what the documents round brought (and the machine list). True when the model changed.
    pub fn documents_updated(&mut self, machines: Option<Value>, results: Vec<(String, Outcome)>, tx: &mut Tx) -> bool {
        let mut changed = false;
        for (machine, result) in results {
            let applied = self.link.apply(&mut self.model, &machine, result);
            if applied.changed {
                crate::dev::mark("layout_applied");
            }
            changed |= applied.changed;
            for (title, words) in applied.notices {
                tracing::warn!("{title} (machine {machine:?}): {words}");
                self.toast(title, words, false, None);
            }
        }
        if let Some(machines) = machines {
            changed |= self.link.machines_listed(&mut self.model, &machines);
            self.machine_add_seen();
        }
        // A layout that replaced the model took the panes that are starting with it: they are put back where they were (`starts`).
        if changed {
            self.starts_follow_model(true, tx);
        }
        changed
    }

    pub fn save_view(&mut self) {
        self.link.save_view(&self.model, |view| rundr_settings::write_atomic(&rundr_settings::file("view.json"), view));
    }

    /// Live folders used for unnamed spaces; not restart state.
    fn note_pane_folders(&mut self) {
        let panes: Vec<(String, String)> =
            self.model.tabs().flat_map(|c| c.root.terminals()).filter_map(|n| Some((n.id.clone(), n.terminal()?.to_owned()))).collect();
        self.model.pane_folders.retain(|p, _| panes.iter().any(|(id, _)| id == p));
        for (pane, addr) in panes {
            if let Some(cwd) = self.known.cwds.get(&addr) {
                self.model.pane_folders.insert(pane, cwd.clone());
            }
        }
    }

    /// Persists the view (focus, zoom, the selected tab) and tells the core where terminals live.
    pub fn save(&mut self) {
        // Quitting: programs may end in any order now. Their panes aren't closing.
        if self.link.quitting {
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
        let Some(core) = self.link.core.clone() else { return };
        for (addr, place) in self.link.tell_where(&self.model, &self.known.live, &self.home()) {
            // Off the UI thread; a failed write is forgotten so the next save tries again.
            let core = core.clone();
            self.host.spawn("rundr-where", move |host| {
                let params = json!({ "terminal": addr, "labels": { "where": place } });
                if let Err(e) = core.call("terminal.label", params) {
                    tracing::warn!("where label for {addr}: {e:#}");
                    host.post(move |s, _| s.link.where_failed(&addr, &place));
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
        self.known.set(listing::shape_listing(&v));
        self.notices_gone();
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
        let mut unblocked = Vec::new();
        for (addr, rec) in &self.known.live {
            let word = rec.status.clone();
            let app = rec.report.app.clone();
            let looking = visible.contains(addr) && self.look.window_active;
            let prev = self.model.agents.get(addr).and_then(|a| a.word.clone());
            let child = rec.parent.is_some();
            if let Some(alert) = self.model.alert_for(addr, child, prev.as_deref(), word.as_deref(), looking) {
                alerts.push((addr.clone(), alert, looking));
            }
            if Model::unblocked(prev.as_deref(), word.as_deref()) {
                unblocked.push(addr.clone());
            }
            changed |= self.model.set_word(addr, word, app, looking);
        }
        unblocked.iter().for_each(|addr| self.status_over(addr));
        // Changes already made before rundr started aren't news.
        if self.link.listed_once {
            for (addr, alert, looking) in alerts {
                self.alert(&addr, alert, looking, rundr_core::model::Posted::Status);
            }
        }
        self.track_folders();
        for key in self.panes.terms.keys().cloned().collect::<Vec<_>>() {
            let address = self.panes.terms[&key].address.clone();
            if self.known.live.get(&address).is_some_and(|r| r.pid.is_some()) {
                self.reattach_if_needed(&key, tx);
            }
            self.tell_term(&key);
        }
        self.link.listed_once = true;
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
        if self.link.quitting {
            return false;
        }
        let terminals: Vec<(String, String)> = self.model.tabs().flat_map(|c| c.root.terminals()).filter_map(|n| Some((n.id.clone(), n.terminal()?.to_owned()))).collect();
        let missing = terminals.into_iter().filter(|(_, a)| !self.known.live.contains_key(a) && !self.just_born(a)).collect::<Vec<_>>();
        if !missing.is_empty() && !self.link.checking_closed {
            self.check_closed(missing);
        }
        let mut orphans = self
            .known.live
            .iter()
            .filter(|(a, _)| self.model.pane_of(a).is_none() && !self.known.changing.contains(*a) && !self.model.closed.holds(a))
            .filter_map(|(a, r)| {
                let machine = a.split_once('/').map(|(m, _)| m);
                if !self.link.available(machine) {
                    return None;
                }
                Some((a.clone(), mirror::qualify(r.label("herdr.space")?, machine), r.label("herdr.tab").map(|t| mirror::qualify(t, machine))))
            })
            .collect::<Vec<_>>();
        orphans.sort();
        rundr_shell::closing::reap(self);
        for (addr, space, tab) in orphans {
            // A terminal one of this window's own requests made (its `rundr.start` label) is for the pane that waits for it, or is killed when none does (`starts`): it is not placed by its labels.
            let token = self.known.live.get(&addr).and_then(|r| r.labels.get("rundr.start").cloned());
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
        let Some(core) = self.link.core.clone() else { return };
        self.link.checking_closed = true;
        let generation = self.link.generation;
        self.host.spawn("rundr-closed", move |host| {
            let closed = missing
                .into_iter()
                .filter(|(_, addr)| match core.call("terminal.get", json!({"terminal":addr})) {
                    Ok(v) => matches!(v["reason"].as_str(), Some("exited" | "killed")),
                    Err(e) => hc::error_kind(&e) == Some("not_found"),
                })
                .collect::<Vec<_>>();
            host.post(move |s, tx| {
                s.link.checking_closed = false;
                if generation != s.link.generation {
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
        let Some(core) = self.link.core.clone() else { return };
        self.known.changing.insert(addr.clone());
        let generation = self.link.generation;
        self.host.spawn("rundr-adopt", move |host| {
            let (address, wanted_space, wanted_tab) = (addr.clone(), space.clone(), tab.clone());
            let ready = (|| {
                let record = TerminalRecord::read(&core.call("terminal.get", json!({"terminal":address}))?);
                let machine = address.split_once('/').map(|(m, _)| m);
                if !listing::adoptable(&record, &wanted_space, wanted_tab.as_deref(), machine) {
                    return Ok(false);
                }
                if !record.keep {
                    core.call("terminal.keep", json!({"terminal":address,"keep":true}))?;
                }
                anyhow::Ok(true)
            })();
            host.post(move |s, tx| {
                s.known.changing.remove(&addr);
                if generation != s.link.generation || s.link.quitting {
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
            let rec = self.known.live.get(addr);
            let folder = self
                .known.cwds
                .get(addr)
                .cloned()
                .or_else(|| rec.and_then(|r| r.folder()).map(str::to_owned))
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
        // Refresh unnamed spaces when a terminal moves.
        if self.known.track(self.link.core.as_ref(), &self.home(), self.look.window_active) {
            self.note_pane_folders();
        }
    }

    /// The answers the git workers left (`rundr_shell::folders`): each goes to its folder's terminals.
    pub fn folders_answered(&mut self, tx: &mut Tx) {
        for a in self.known.answers() {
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
        if self.known.answered(&mut self.model, machine.as_deref(), &cwd, &info, repo) {
            self.sync(tx);
        }
    }

    /// Tells the person a terminal failed to start, with what it said.
    pub fn notify_launch_failure(&mut self, address: &str) {
        if !self.starts.unborn(address) {
            return;
        }
        let Some(core) = self.link.core.clone() else { return };
        let address = address.to_owned();
        self.host.spawn("rundr-launch", move |host| {
            let Some(record) = core.call("terminal.get", json!({"terminal": address})).ok().map(|r| TerminalRecord::read(&r)) else { return };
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
        let here = p.and_then(|p| p.active_tab()).and_then(|c| c.focused_pane()).and_then(|f| self.model.address_of(&f)).and_then(|a| self.known.cwds.get(&a).cloned());
        here.or_else(|| p.map(|p| p.folder.clone())).unwrap_or_else(|| self.home())
    }

    /// Whether the machine's layout can take changes now.
    pub fn require_document(&self, machine: Option<&str>) -> Result<(), String> {
        self.link.require(machine)
    }

    pub fn machine_of(&self, space: &str) -> Option<String> {
        self.model.space(space).and_then(|p| p.machine.clone())
    }
}
