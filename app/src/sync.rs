//! Keeping the window true to the model: `sync` after every change (terminals attached
//! for what's visible, seen marks, the saved view, keyboard focus), and the frame `poll`
//! that watches settings.json and keys.json (live reload), toasts and the clock.

use rundr_feature_review::traits::*;
use rundr_feature_walkthrough::traits::*;
use rundr_settings::{Settings};
use crate::state::Rundr;
use rune::Tx;
use std::time::{Duration, Instant};

/// The window's own turn for what lives on disk and in the engine (settings.json and keys.json, the engine's files, the agents' ages): once a second, the one timer an idle window has (`docs/architecture.md`, "Performance").
const POLL: Duration = Duration::from_secs(1); const AGES_MOVE_ON: Duration = Duration::from_secs(30);

impl Rundr {
    /// Creates what's visible, drops what isn't, saves, focuses.
    pub fn sync(&mut self, tx: &mut Tx) {
        // Until the core's layout is in, the window is a saved copy: no terminal is attached, nothing is saved, nothing is marked seen.
        if !self.boot_live() {
            return;
        }
        rundr_ui::motion::colours_at_once(tx);
        // A pane that was starting and whose tab or space closed is over: its start is cancelled.
        self.starts_follow_model(false, tx);
        self.model.order_spaces();
        self.hold_new_spaces();
        let model = &self.model;
        let live = &self.known.live;
        self.panes.swapped.retain(|p, a| model.address_of(p).is_some() && live.contains_key(a));
        let panes: std::collections::HashSet<String> = self.model.tabs().flat_map(|c| c.root.walk().into_iter().map(|n| n.id.clone())).collect();
        // `<pane>#frame` is where a pane's frame is, the target of a pane drag.
        self.panes.rects.retain(|id, _| panes.contains(id.strip_suffix("#frame").unwrap_or(id)));
        self.panes.flights.borrow_mut().retain(|id, _| panes.contains(id));
        self.sync_terms();
        if self.look.window_active {
            let visible = self.visible_addresses();
            self.model.mark_seen(&visible);
            self.looked_at(&visible, None);
        }
        self.save();
        self.follow_focus(tx);
        // A recording began where the keyboard was: when it is somewhere else, nothing shows it any more, so it ends.
        rundr_feature_dictation::watch(self);
        let rows = self.agent_rows();
        self.tracker.hold(&rows);
        if self.tracker.track(&rows, rundr_core::model::now_ms()) || self.tracker.prune_pins(&self.kids()) {
            self.save_tracker();
        }
        self.agents_moved(tx);
        // A snapshot for the space of each agent that stopped working ("Since…").
        for space in self.tracker.stops(&rows) {
            self.since_take(&space, rundr_git::snapshot::Kind::Stopped);
        }
        let kids = self.kids();
        if crate::agents::forget_ended(&mut self.ui.agents_open, &kids) {
            self.save_ui();
        }
        // The window as the next launch draws it first (`boot`).
        self.save_boot(false);
    }

    // ---- settings -------------------------------------------------------------

    /// Applies new settings and writes them (a hand edit that's broken is left alone).
    pub fn write_settings(&mut self) {
        let path = rundr_settings::file("settings.json");
        let broken = Settings::load(&path).is_err() && path.exists();
        self.restyle_terminals();
        if !broken && rundr_settings::write_atomic(&path, &self.settings.text()) {
            self.settings_file.stamp = rundr_settings::mtime(&path);
        }
    }

    /// Gives every space the model lists an avatar colour, as herdr-app does, once the layout has arrived (before it
    /// the list is empty, and an empty list would forget what was kept).
    fn sync_space_colors(&mut self) -> bool {
        if !self.link.documents.get("").is_some_and(|slot| slot.available) {
            return false;
        }
        let home = self.home();
        let names: Vec<(String, String)> = self.model.spaces.iter().map(|sp| (sp.id.clone(), self.model.space_name(sp, &home))).collect();
        let spaces: Vec<(&str, &str)> = names.iter().map(|(id, name)| (id.as_str(), name.as_str())).collect();
        self.lists.colors.sync(&spaces)
    }

    /// Reads settings.json again when it changed on disk: by hand (the Settings page writes it itself and is not told).
    pub fn reload_settings(&mut self) {
        let path = rundr_settings::file("settings.json");
        let stamp = rundr_settings::mtime(&path);
        if stamp == self.settings_file.stamp {
            return;
        }
        self.settings_file.stamp = stamp;
        match Settings::load(&path) {
            Ok(s) => {
                self.settings_file.error = None;
                if s != self.settings {
                    self.settings = s;
                    crate::look::apply(&self.settings);
                    rundr_feature_settings::colours::sync(self);
                    self.restyle_terminals();
                    self.change_apply_options();
                    self.instructions_read_all();
                    self.page.sync_edits(&self.settings);
                    self.page.app.sync_edits(&self.settings);
                }
                self.skills_follow(); // idempotent; and what a settings.json that could not be read at the start still owes: followed whatever the repaired file holds
            }
            Err(e) => {
                tracing::warn!("settings.json not applied: {e}");
                self.settings_file.error = Some(e);
            }
        }
    }

    pub fn reload_keys(&mut self) {
        let stamp = rundr_settings::mtime(&rundr_settings::file("keys.json"));
        if stamp == self.keys.stamp {
            return;
        }
        self.keys.stamp = stamp;
        // What the Shortcuts page holds of the file is read again, here: the page's views read nothing.
        rundr_feature_settings::shortcuts_reload(self);
        let (keymap, problems) = crate::keys::load();
        if !problems.is_empty() {
            tracing::warn!("keys.json: {}", problems.join("; "));
            self.toast("keys.json has problems", problems.join("\n"), true, None);
        }
        self.set_keymap(keymap);
        self.keys.problems = problems;
    }

    // ---- the frame ------------------------------------------------------------

    /// Runs before every frame: true when something the view shows changed.
    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        for shift in self.panes.releases.drain(..) {
            shift.set([0.0, 0.0]);
        }
        // First: what the window measured says whether the panel sits beside the terminals or over them, and the terminals' held resizes go out.
        let side = self.poll_side(tx) | self.poll_float();
        let files = rundr_feature_files::poll_files(self, tx) || side;
        let changed = self.poll_change(tx) || files;
        self.speech_sync(tx);
        let watched = self.watch_files(tx) || changed;
        // Last, so a toast a watcher just queued shows now. They keep their own wakes, so they
        // run on every poll, not once a second.
        let closing = self.closed_turn(tx);
        let toasts = self.pump_toasts(tx) || closing;
        let reveal = rundr_feature_settings::poll_reveal(self, tx);
        // Where the window is, for the history (it draws nothing), and a tab held over another long enough to combine (it draws the ring).
        self.nav_observe(tx.clock());
        let held = self.poll_drag(tx);
        // A tab's hover card comes due.
        let card = self.poll_preview(tx);
        // What the narrow machine asked for since the last poll (a drawer closed by the view's own measure, or by a caller that had no `Tx`).
        let narrow = self.narrow_effects(tx);
        let refocused = rundr_feature_automations_ui::autos_refocus(self, tx);
        // A person's own send: what the core answered, and a dialog that was closed another way.
        let sends = self.poll_sends(tx);
        // A pane that is starting: it says "Still starting…" after two seconds and has failed after ten.
        let starting = self.starts_poll(tx);
        // Last: the overlays that opened or closed since the last poll learn where the keyboard was, or give it back.
        let overlays = self.overlays_turn(tx);
        self.lists.clock.read_if(watched || toasts || reveal || held || card || narrow || refocused || sends || starting || overlays)
    }

    /// The once-a-second work: settings.json and keys.json (live reload) and the agents' ages.
    fn watch_files(&mut self, tx: &mut Tx) -> bool {
        let now = Instant::now();
        if now < self.look.next_poll {
            return false;
        }
        self.look.next_poll = now + POLL;
        tx.wake_after(POLL);
        let mut changed = false;
        let before = (self.settings.clone(), self.keys.problems.len());
        self.reload_settings();
        self.reload_keys();
        changed |= before != (self.settings.clone(), self.keys.problems.len());
        changed |= self.sync_space_colors();
        changed |= self.poll_requests();
        changed |= self.poll_automations();
        // A command to the engine whose answer did not come: the store may say the engine did it (`rundr_automations::once`).
        rundr_feature_automations_ui::autos_reconcile(self, tx);
        self.poll_records(tx);
        changed |= rundr_feature_automations_ui::autos_tick(self);
        changed |= rundr_feature_agent_panel::tick(self, tx);
        self.poll_walk_plan();
        // The agents list's ages ("5m") move on.
        if now.duration_since(self.look.aged) > AGES_MOVE_ON {
            self.look.aged = now;
            changed = true;
        }
        // The unfolded agent rows' times count up by the second.
        changed |= self.activity_tick();
        changed
    }
}
