//! Keeping the window true to the model: `sync` after every change (terminals attached
//! for what's visible, seen marks, the saved view, keyboard focus), and the frame `poll`
//! that watches settings.json and keys.json (live reload), toasts and the clock.

use crate::settings::{self, Settings};
use crate::state::Rundr;
use rune::{PopupItem, PopupMenu, Tx};
use rundr_term::LinkTarget;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(500);

impl Rundr {
    /// Creates what's visible, drops what isn't, saves, focuses.
    pub fn sync(&mut self, tx: &mut Tx) {
        self.colours_on_control(tx);
        self.model.order_spaces();
        let model = &self.model;
        let live = &self.live;
        self.swapped.retain(|p, a| model.address_of(p).is_some() && live.contains_key(a));
        let panes: std::collections::HashSet<String> = self.model.tabs().flat_map(|c| c.root.walk().into_iter().map(|n| n.id.clone())).collect();
        // `<pane>#frame` is where a pane's frame is, the target of a pane drag.
        self.rects.retain(|id, _| panes.contains(id.strip_suffix("#frame").unwrap_or(id)));
        self.flights.borrow_mut().retain(|id, _| panes.contains(id));
        self.sync_terms();
        if self.window_active {
            let visible = self.visible_addresses();
            self.model.mark_seen(&visible);
        }
        self.save();
        self.follow_focus(tx);
        let rows = self.agent_rows();
        self.tracker.hold(&rows);
        if self.tracker.track(&rows, rundr_core::model::now_ms()) || self.tracker.prune_pins(&self.kids()) {
            self.save_tracker();
        }
    }

    // ---- settings -------------------------------------------------------------

    /// Applies new settings and writes them (a hand edit that's broken is left alone).
    pub fn write_settings(&mut self) {
        let path = settings::file("settings.json");
        let broken = Settings::load(&path).is_err() && path.exists();
        self.restyle_terminals();
        if !broken && settings::write_atomic(&path, &self.settings.text()) {
            self.settings_stamp = settings::mtime(&path);
        }
    }

    /// Gives every space the model lists an avatar colour, as herdr-app does, once the layout has arrived (before it
    /// the list is empty, and an empty list would forget what was kept).
    fn sync_space_colors(&mut self) -> bool {
        if !self.documents.get("").is_some_and(|slot| slot.available) {
            return false;
        }
        let home = self.home();
        let names: Vec<(String, String)> = self.model.spaces.iter().map(|sp| (sp.id.clone(), self.model.space_name(sp, &home))).collect();
        let spaces: Vec<(&str, &str)> = names.iter().map(|(id, name)| (id.as_str(), name.as_str())).collect();
        self.space_colors.sync(&spaces)
    }

    /// Reads settings.json again when it changed on disk: by hand, or the Settings window.
    pub fn reload_settings(&mut self) {
        let path = settings::file("settings.json");
        let stamp = settings::mtime(&path);
        if stamp == self.settings_stamp {
            return;
        }
        self.settings_stamp = stamp;
        match Settings::load(&path) {
            Ok(s) => {
                self.settings_error = None;
                if s != self.settings {
                    self.settings = s;
                    self.poll_interval_changed();
                    self.restyle_terminals();
                }
            }
            Err(e) => {
                tracing::warn!("settings.json not applied: {e}");
                self.settings_error = Some(e);
            }
        }
    }

    pub fn reload_keys(&mut self) {
        let stamp = settings::mtime(&settings::file("keys.json"));
        if stamp == self.keys_stamp {
            return;
        }
        self.keys_stamp = stamp;
        let (keymap, problems) = crate::keys::load();
        if !problems.is_empty() {
            tracing::warn!("keys.json: {}", problems.join("; "));
            self.toast("keys.json has problems", problems.join("\n"), true, None);
        }
        self.keymap = keymap;
        self.keys_problems = problems;
    }

    // ---- the frame ------------------------------------------------------------

    /// Runs before every frame: true when something the view shows changed.
    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        for shift in self.releases.drain(..) {
            shift.set([0.0, 0.0]);
        }
        let watched = self.watch_files(tx);
        // Last, so a toast a watcher just queued shows now. They keep their own wakes, so they
        // run on every poll, not twice a second.
        let toasts = self.pump_toasts(tx);
        // The board's trips: news that is due, trips that are over.
        let flow = self.lead.flow.tick(tx.clock(), tx);
        watched || toasts || flow
    }

    /// The twice-a-second work: settings.json and keys.json (live reload) and the agents' ages.
    fn watch_files(&mut self, tx: &mut Tx) -> bool {
        let now = Instant::now();
        if now < self.next_poll {
            return false;
        }
        self.next_poll = now + POLL;
        tx.wake_after(POLL);
        let mut changed = false;
        let before = (self.settings.clone(), self.keys_problems.len(), self.lead.permissions.clone());
        self.reload_settings();
        self.reload_keys();
        // Merging: what the files that decide it say, and a toast when one asks for it without rundr's own dialogs.
        self.check_permissions();
        changed |= before != (self.settings.clone(), self.keys_problems.len(), self.lead.permissions.clone());
        changed |= self.sync_space_colors();
        self.project_dialog_blurred();
        // The memory view shows what is on disk: again when it changed.
        changed |= self.memory_changed();
        // The agents list's ages ("5m") move on.
        if now.duration_since(self.aged) > Duration::from_secs(30) {
            self.aged = now;
            changed = true;
        }
        changed
    }

    // ---- menus and links --------------------------------------------------------

    /// The terminal's right-click menu.
    pub fn terminal_menu(&mut self, at: [f32; 2], tx: &mut Tx) {
        let menu = PopupMenu::new()
            .item(PopupItem::new("copy", "Copy"))
            .item(PopupItem::new("paste", "Paste"))
            .separator()
            .item(PopupItem::new("right", "Split right"))
            .item(PopupItem::new("down", "Split down"))
            .item(PopupItem::new("zoom", "Zoom pane"))
            .separator()
            .item(PopupItem::new("close", "Close pane"));
        tx.popup_menu(menu, (at[0], at[1]), |s: &mut Rundr, picked, tx| {
            let action = match picked.as_deref() {
                Some("copy") => "terminal.copy",
                Some("paste") => "terminal.paste",
                Some("right") => "pane.split:right",
                Some("down") => "pane.split:down",
                Some("zoom") => "pane.zoom",
                Some("close") => "pane.close",
                _ => return,
            };
            s.run_action(action, tx);
        });
    }

    /// A link in terminal text: a terminal address peeks, anything else opens.
    pub fn open_link(&mut self, link: LinkTarget) {
        match link {
            LinkTarget::Terminal(address) => {
                // The terminal already resolved the word to a live address.
                if self.live.contains_key(&address) {
                    self.open_overlay(crate::state::Overlay::Peek { address });
                }
            }
            LinkTarget::External(target) => rundr_term::links::open(&target),
        }
    }
}
