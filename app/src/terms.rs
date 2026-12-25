//! The terminals on screen: per visible pane a core attachment (`Core::attach` at the pane's
//! size), its bytes fed into a `rundr_term::Terminal`, what the terminal sends back going to
//! `Core::input`, credits, resizes, focus, and what happens when the stream ends or the core
//! goes away. A terminal of the shown tab stays attached while a zoom hides its pane (it leaves
//! with a fade and returns whole); one the tab no longer has is detached, and the core repaints it
//! when shown again. A terminal is attached at the core's size until its pane has been laid out,
//! and only then is it resized.

use crate::state::{Overlay, Rundr};
use rundr_core::hc::{Attached, Stream};
use rundr_term::{PathLink, Places, Terminal};
use rune::{Cx, El, KeyEvent, Tx};
use serde_json::{Value, json};

/// The slot of a terminal shown in a pane in place of its own (`<pane>#swap`).
pub const SWAP: &str = "#swap";

/// The slot of a peeked terminal.
pub fn peek_key(address: &str) -> String {
    format!("peek:{address}")
}

pub struct TermSlot {
    /// The pane id, `<pane>#swap`, or `peek:<address>`.
    pub key: String,
    pub address: String,
    pub term: Terminal,
    pub channel: Option<u32>,
    /// Which attach this is: answers for an older one are dropped.
    pub token: u64,
    pub attaching: bool,
    /// How the stream ended (`exited`, `killed`, ...), or why it can't attach.
    pub ended: Option<String>,
    /// The core connection dropped; waiting to reattach.
    pub lost: bool,
    /// The terminal's own title, as shown.
    pub title: String,
}

pub(crate) fn display_facts(config: &rundr_term::config::Config) -> Value {
    let hex = |c: rundr_term::config::Rgb| format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2);
    json!({"fg": hex(config.theme.fg), "bg": hex(config.theme.bg), "cursor": hex(config.theme.cursor)})
}

// What a test reads back: every byte the person typed or pasted into a terminal, in order, since there is no core to send it to (per thread, so tests don't meet).
#[cfg(test)]
thread_local! {
    static TYPED: std::cell::RefCell<Vec<(String, Vec<u8>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Every byte sent to a terminal on this thread, by its slot key.
#[cfg(test)]
pub fn typed() -> Vec<(String, Vec<u8>)> {
    TYPED.with(|t| t.borrow().clone())
}

impl Rundr {
    /// What should be attached: each pane of the shown tab (what's swapped into it, if
    /// anything), and a peeked terminal.
    pub fn wanted_terms(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let Some(tab) = self.model.active_tab() {
            // Every pane of the tab, the zoomed-out ones too: they stay drawn while they leave
            // and come back whole when the zoom ends.
            let shown: Vec<&str> = tab.shown().visible_blocks().iter().map(|n| n.id.as_str()).collect();
            let peeked = self.is_peeking();
            for n in tab.root.visible_blocks() {
                let Some(own) = n.terminal() else { continue };
                let (key, address) = match self.panes.swapped.get(&n.id) {
                    Some(a) => (format!("{}{SWAP}", n.id), a.clone()),
                    None => (n.id.clone(), own.to_owned()),
                };
                // The peek attaches a terminal of its own: a hidden pane showing the same one
                // would be a second attachment to it for nothing.
                if peeked == Some(address.as_str()) && !shown.contains(&n.id.as_str()) {
                    continue;
                }
                out.push((key, address));
            }
        }
        out.extend(self.float_wanted().filter(|(key, _)| !out.iter().any(|(k, _)| k == key)));
        if let Some(a) = self.is_peeking() {
            out.push((peek_key(a), a.to_owned()));
        }
        out
    }

    /// The slot a pane shows: its swapped-in one, else its own.
    pub fn pane_key(&self, pane: &str) -> String {
        if self.panes.swapped.contains_key(pane) { format!("{pane}{SWAP}") } else { pane.to_owned() }
    }

    /// Creates what's visible, drops what isn't.
    pub fn sync_terms(&mut self) {
        if self.link.core.is_none() {
            return;
        }
        let wanted = self.wanted_terms();
        for (key, address) in &wanted {
            if self.panes.terms.get(key).is_some_and(|t| &t.address == address) {
                continue;
            }
            self.detach_slot(key);
            let term = Terminal::new(crate::look::terminal_config(&self.settings, self.dark()));
            self.panes.token += 1;
            self.panes.terms.insert(
                key.clone(),
                TermSlot { key: key.clone(), address: address.clone(), term, channel: None, token: self.panes.token, attaching: false, ended: None, lost: false, title: address.clone() },
            );
            self.tell_term(key);
            self.attach(key);
        }
        let gone: Vec<String> = self.panes.terms.keys().filter(|k| !wanted.iter().any(|(w, _)| w == *k)).cloned().collect();
        for key in gone {
            self.detach_slot(&key);
        }
    }

    /// The space whose pane shows the terminal at `address`.
    pub fn space_of_address(&self, address: &str) -> Option<String> {
        let tab = self.model.tab_of(&self.model.pane_of(address)?)?;
        self.model.space_of(&tab.id).map(|sp| sp.id.clone())
    }

    /// A path of the terminal `key`'s text, clicked with the link modifier: shown beside the terminal (in Review at its line when the file is in the open change, else in the
    /// Files pane, which asks first about one outside the space's folder) with the keyboard staying in the terminal; with Shift (`editor`) in Open in's editor, which asks
    /// first about one outside the space's folder too. Never the system's opener, never for a terminal on another computer.
    pub fn open_path(&mut self, key: &str, link: &PathLink, editor: bool, tx: &mut Tx) {
        let address = self.panes.terms.get(key).map(|t| t.address.clone());
        let Some(space) = address.as_deref().filter(|a| !a.contains('/')).and_then(|a| self.space_of_address(a)) else {
            return self.toast("Open file", address.map_or("That terminal is not open any more", |a| if a.contains('/') { rundr_feature_files::REMOTE } else { "That terminal is in no space" }), false, None);
        };
        let (path, line) = (link.real.to_string_lossy(), link.spot.line);
        if editor {
            if link.rel.is_some() {
                return rundr_feature_open_in::menu::open_path(self, &path, link.dir, line);
            }
            let (detail, args) = rundr_feature_open_in::menu::outside_question(&link.real, link.dir, line);
            return self.open_overlay(Overlay::Confirm { title: "Open outside the folder in the editor?".into(), detail, action: "Open".into(), command: "app.open_in".into(), args });
        }
        let in_folder = link.rel.is_some() && !link.dir;
        if in_folder && self.changes.get_mut(&space).is_some_and(|view| rundr_feature_review::bridge::open_path_in_review(view, &link.real, line, tx)) {
            rundr_ui::window::Panels::panel_show(self, rundr_ui::window::Panel::Changes, &space, tx);
        } else {
            self.run("files.open", json!({ "space": space, "path": path, "line": line, "dir": link.dir, "rel": link.rel }), tx);
        }
        // The keyboard stays in the terminal, unless the panel took the room (maximised) or a question waits for its answer.
        if self.over.overlays.is_empty() && matches!(self.side_state(), rundr_feature_side::machine::State::Open { .. }) {
            let fits = self.side_fits();
            self.side_event(rundr_feature_side::machine::Event::LeavePanel { fits }, tx);
        }
    }

    /// What a terminal takes from the core's facts: its folder (for links to files), the
    /// words that name other terminals, where right-clicks go.
    pub fn tell_term(&self, key: &str) {
        let Some(slot) = self.panes.terms.get(key) else { return };
        let machine = slot.address.split_once('/').map(|(m, _)| m.to_owned());
        let live = self.known.addresses();
        // A terminal's paths are looked for on this computer's disk only, off the window's thread (the job runs on a worker; the link is looked for again when it is back).
        let folder = self.space_of_address(&slot.address).and_then(|sp| self.model.space(&sp).map(|sp| sp.folder.clone())).filter(|f| !f.is_empty());
        slot.term.set_places((!slot.address.contains('/')).then(|| Places { cwd: self.known.cwds.get(&slot.address).map(std::path::PathBuf::from), folder: folder.map(std::path::PathBuf::from) }));
        let (host, key) = (self.host.clone(), key.to_owned());
        slot.term.set_looker(Some(move |job: rundr_term::paths::Job| {
            let (host, key) = (host.clone(), key.clone());
            rundr_term::paths::queue().push(Box::new(move || {
                job();
                host.post(move |s: &mut Rundr, tx: &mut Tx| {
                    if s.panes.terms.get(&key).is_some_and(|t| t.term.refresh_link(rundr_term::link_modifier(tx.mods()))) {
                        tx.live_only();
                    }
                });
            }));
        }));
        slot.term.set_address_resolver(Some(move |word: &str| {
            // `t7` is on the machine of the terminal showing it; `vps/t7` names one elsewhere.
            let address = if word.contains('/') { word.to_owned() } else { rundr_core::mirror::qualify(word, machine.as_deref()) };
            live.borrow().contains(&address).then_some(address)
        }));
        let to_program = self.known.live.get(&slot.address).and_then(|r| r.label("herdr.right-click")) == Some("program");
        slot.term.set_right_click_to_program(to_program);
    }

    fn detach_slot(&mut self, key: &str) {
        if let Some(slot) = self.panes.terms.remove(key)
            && let (Some(ch), Some(core)) = (slot.channel, self.link.core.clone())
        {
            core.detach(ch);
        }
    }

    /// Attaches off the UI thread: a terminal on a machine still dialing can take seconds,
    /// and the window must keep drawing meanwhile.
    pub fn attach(&mut self, key: &str) {
        let Some(core) = self.link.core.clone() else { return };
        self.panes.token += 1;
        let token = self.panes.token;
        let Some(slot) = self.panes.terms.get_mut(key) else { return };
        slot.token = token;
        slot.attaching = true;
        let (cols, rows) = slot.term.size();
        let fitted = slot.term.is_fitted();
        let (address, key) = (slot.address.clone(), key.to_owned());
        let hint = self.known.live.get(&address).map(|r| (r.cols, r.rows));
        // The terminal's size: attaching one whose pane hasn't been laid out (hidden by a zoom, or
        // not drawn yet) doesn't resize its program. The core's record says what it is until the
        // pane's layout does.
        let (cols, rows) = match hint {
            Some((c, r)) if !fitted && c > 0 && r > 0 => (c.max(2), r.max(1)),
            _ => (cols.max(2), rows.max(1)),
        };
        let facts = display_facts(&crate::look::terminal_config(&self.settings, self.dark()));
        self.host.spawn("rundr-attach", move |host| {
            let attached = core.attach(&address, cols, rows, facts);
            host.post(move |s, tx| s.attached(&key, token, (cols, rows), attached, tx));
        });
    }

    pub(crate) fn attached(&mut self, key: &str, token: u64, size: (u16, u16), attached: anyhow::Result<Attached>, tx: &mut Tx) {
        let Some(core) = self.link.core.clone() else { return };
        let Some(slot) = self.panes.terms.get_mut(key).filter(|s| s.token == token) else {
            // The pane went away while the attach was in flight.
            if let Ok(a) = attached {
                core.detach(a.channel);
            }
            return;
        };
        slot.attaching = false;
        let slot_address = slot.address.clone();
        match attached {
            Ok(a) => {
                slot.lost = false;
                slot.channel = Some(a.channel);
                // The pane may have been laid out while the attach was in flight.
                let now = slot.term.size();
                if slot.term.is_fitted() && now != size {
                    core.resize(a.channel, now.0, now.1);
                }
                if let Some(t) = a.terminal.get("title").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    slot.title = crate::titles::safe(crate::titles::shown_title(t), crate::titles::ROW);
                }
                let (host, stream_key) = (self.host.clone(), key.to_owned());
                let rx = a.stream;
                std::thread::Builder::new()
                    .name("rundr-stream".into())
                    .spawn(move || {
                        while let Ok(first) = rx.recv_blocking() {
                            let mut batch = vec![first];
                            while let Ok(more) = rx.try_recv() {
                                batch.push(more);
                            }
                            let key = stream_key.clone();
                            host.post(move |s, tx| s.stream_batch(&key, token, batch, tx));
                        }
                    })
                    .ok();
                if self.panes.focused_key.as_deref() == Some(key) {
                    core.focus(a.channel, self.look.window_active);
                }
                // What was typed into the pane while its terminal started goes to it now, in order, as one write: to this terminal and no other.
                let (typed, stale) = self.starts.take_typed(&slot_address, tx.clock());
                core.input(a.channel, &typed);
                if stale {
                    self.toast("Not sent", rundr_shell::start::NOT_SENT, false, None);
                }
            }
            // Gone for good (removed, finished, unknown) versus a connection problem.
            Err(e) if rundr_core::hc::error_kind(&e) == Some("unavailable") || format!("{e:#}").contains("lost the core") || format!("{e:#}").contains("no reply") => {
                slot.lost = true;
            }
            // It ended between being listed and being attached: its pane goes, like one whose
            // program exits while shown.
            Err(e) if rundr_core::hc::error_kind(&e) == Some("finished") => {
                slot.ended = Some("finished".into());
                self.terminal_ended(key, tx);
            }
            Err(e) => {
                slot.ended = Some(format!("{e:#}"));
                if self.starts.drop_typed(&slot_address) {
                    self.toast("Not sent", rundr_shell::start::NOT_SENT, false, None);
                }
            }
        }
    }

    /// Feeds relayed bytes in: output, then the stream's end.
    fn stream_batch(&mut self, key: &str, token: u64, batch: Vec<Stream>, tx: &mut Tx) {
        let Some(core) = self.link.core.clone() else { return };
        let Some(slot) = self.panes.terms.get_mut(key).filter(|s| s.token == token) else { return };
        let mut ended = false;
        for item in batch {
            match item {
                Stream::Data(bytes) => {
                    slot.term.write(&bytes);
                    if let Some(ch) = slot.channel {
                        core.credit(ch, bytes.len());
                        // What the core leaves to viewers (e.g. kitty graphics replies).
                        core.input(ch, &slot.term.take_outgoing());
                    }
                    if let [Some(text), _] = slot.term.take_clipboard() {
                        tx.copy(text);
                    }
                }
                Stream::Closed(why) => {
                    slot.channel = None;
                    slot.ended = Some(why.get("reason").and_then(Value::as_str).unwrap_or("ended").to_owned());
                    ended = true;
                }
                Stream::Lost => {
                    slot.channel = None;
                    slot.lost = true;
                    return;
                }
            }
        }
        if let Some(title) = slot.term.take_title() {
            let title = if title.is_empty() { slot.address.clone() } else { title };
            slot.title = crate::titles::safe(crate::titles::shown_title(&title), crate::titles::ROW);
        }
        if ended {
            self.terminal_ended(key, tx);
        }
    }

    /// Attaches to the same terminal on a (new) core connection.
    pub fn reattach(&mut self, key: &str, tx: &mut Tx) {
        let config = crate::look::terminal_config(&self.settings, self.dark());
        let Some(slot) = self.panes.terms.get_mut(key) else { return };
        if matches!(slot.ended.as_deref(), Some("exited" | "killed" | "finished")) {
            return;
        }
        (slot.ended, slot.lost, slot.channel) = (None, false, None);
        // The core repaints the whole screen (and history) on attach. The terminal is a new element: the keyboard that was on the old one goes to it (Rune would hand it to a neighbour: in a split, the terminal beside it).
        let had_keys = tx.focused().is_some_and(|at| at == slot.term.key());
        slot.term = Terminal::new(config);
        if had_keys { slot.term.set_focused(true); tx.focus(slot.term.key(), false) }
        self.attach(key);
    }

    /// A kept terminal can restart without its core connection changing.
    pub fn reattach_if_needed(&mut self, key: &str, tx: &mut Tx) {
        if self.panes.terms.get(key).is_some_and(|t| (t.lost || t.ended.is_some()) && !t.attaching) {
            self.reattach(key, tx);
        }
    }

    /// A stream ended: a program that exited or was killed takes its pane with it. A stream
    /// that just broke (the core died) says neither, and the next listing decides.
    fn terminal_ended(&mut self, key: &str, tx: &mut Tx) {
        let Some(slot) = self.panes.terms.get(key) else { return };
        let (address, ended) = (slot.address.clone(), slot.ended.clone());
        if key.starts_with("peek:") {
            self.finish_peek(&address);
            self.sync(tx);
            return;
        }
        if let Some(pane) = key.strip_suffix(SWAP) {
            self.panes.swapped.remove(pane);
            return self.sync(tx);
        }
        self.notify_launch_failure(&address);
        let closed = ended.as_deref().is_some_and(|w| matches!(w, "exited" | "killed" | "finished"));
        if closed && self.model.address_of(key).as_deref() == Some(address.as_str()) {
            self.model.remove_pane(key);
            self.sync(tx);
            self.flush_documents(false);
        }
    }

    // ---- what the terminal sends and how it sits --------------------------------

    pub fn terminal_input(&self, key: &str, bytes: &[u8]) {
        // What a test reads back: every byte the person typed or pasted into a terminal, in order, since there is no core to send it to.
        #[cfg(test)]
        TYPED.with(|t| t.borrow_mut().push((key.to_owned(), bytes.to_vec())));
        if let (Some(core), Some(ch)) = (self.link.core.as_ref(), self.panes.terms.get(key).and_then(|t| t.channel)) {
            core.input(ch, bytes);
        }
    }

    /// A terminal's grid changed size. While the side region's divider is dragged it is held, and told to the core at most every `hold::EVERY` seconds and once more when the drag ends (`poll_side`):
    /// the terminal on screen follows the pointer, the program in it is told a few times a second, not once for every column.
    pub fn terminal_resized(&mut self, key: &str, cols: u16, rows: u16) {
        if self.side.resize.dragging() {
            self.side.holds.hold(key, cols, rows);
            return;
        }
        self.terminal_resized_now(key, cols, rows);
    }

    pub fn terminal_resized_now(&self, key: &str, cols: u16, rows: u16) {
        if let (Some(core), Some(ch)) = (self.link.core.as_ref(), self.panes.terms.get(key).and_then(|t| t.channel)) {
            core.resize(ch, cols, rows);
        }
    }

    /// Tells the core which terminal has the keyboard (it keeps its own attention rules).
    pub fn terminal_focused(&self, key: &str, focused: bool) {
        if let (Some(core), Some(ch)) = (self.link.core.as_ref(), self.panes.terms.get(key).and_then(|t| t.channel)) {
            core.focus(ch, focused && self.look.window_active);
        }
    }

    pub fn focused_slot(&self) -> Option<&TermSlot> {
        let key = self.panes.focused_key.as_deref()?;
        self.panes.terms.get(key)
    }

    pub fn copy_selection(&mut self, tx: &mut Tx) {
        if let Some(text) = self.focused_slot().and_then(|s| s.term.selection_text()).filter(|t| !t.is_empty()) {
            tx.copy(text);
        }
    }

    /// Where the keyboard goes: the peeked terminal, else the focused pane's; none while the side panel has the keyboard (`side_keys`).
    pub fn keyboard_key(&self) -> Option<String> {
        if let Some(a) = self.is_peeking() {
            return Some(peek_key(a));
        }
        if let Some(pane) = self.float_keys() {
            return Some(self.pane_key(pane));
        }
        if self.side_keys() {
            return None;
        }
        let pane = self.model.focused_pane().filter(|p| self.float_pane() != Some(p.as_str()))?;
        self.model.tab_of(&pane)?;
        Some(self.pane_key(&pane))
    }

    /// Keeps the rune keyboard focus on the terminal that should have it.
    pub fn follow_focus(&mut self, tx: &mut Tx) {
        let want = self.keyboard_key();
        if want == self.panes.focused_key {
            return;
        }
        if let Some(old) = self.panes.focused_key.take() {
            self.terminal_focused(&old, false);
            if let Some(slot) = self.panes.terms.get(&old) {
                slot.term.set_focused(false);
            }
        }
        self.panes.focused_key = want.clone();
        if let Some(key) = want {
            self.terminal_focused(&key, true);
            if let Some(slot) = self.panes.terms.get(&key) {
                slot.term.set_focused(true);
            }
            self.focus_element(tx);
        }
    }

    /// Asks rune to put the keyboard on the focused terminal's element, once this change is on screen (`Tx::focus`): a pane made just now has its element in the very next frame. The keyboard ring
    /// (`pane::header`'s card ring, in a split) shows when a key brought the change.
    pub fn focus_element(&mut self, tx: &mut Tx) {
        self.focus_element_ringed(tx, tx.by_keys());
    }

    /// [`Self::focus_element`] with the ring (`ring`) of a keyboard focus or without it: Escape from a region gives the keyboard back with none, as a terminal that has it at rest shows none.
    pub fn focus_element_ringed(&mut self, tx: &mut Tx, ring: bool) {
        if let Some(element) = self.keyboard_element() {
            tx.focus(element, ring);
        }
    }

    /// The element of the focused terminal: a pane that is starting holds the keyboard itself (what is typed in it is held for it, and the terminal beside it never gets it).
    pub(crate) fn keyboard_element(&self) -> Option<String> {
        let key = self.panes.focused_key.as_ref()?;
        if self.starts.get(key).is_some() {
            return Some(crate::starts::element_key(key));
        }
        self.panes.terms.get(key).map(|slot| slot.term.key())
    }

    /// A control of ours that a key pressed is about to go, or its dialog is: Rune would hand the keyboard to a neighbour, which may end or send something (Close pane). It goes back to the terminal it came from, with no ring, as Escape
    /// gives it back (design system, "Keyboard": where the keyboard goes when its control goes). A pointer press leaves the keyboard where it was.
    pub fn keyboard_back(&mut self, tx: &mut Tx) {
        if tx.by_keys() {
            self.focus_element_ringed(tx, false);
        }
    }

    /// [`Self::keyboard_back`] where no key brought the change (an engine's answer closes the dialog): asked to wait for the terminal, as a closing dialog gives the keyboard to nothing after it.
    pub fn keyboard_to_terminal(&mut self, tx: &mut Tx) {
        if let Some(element) = self.keyboard_element() {
            tx.focus_when_shown(element, false);
        }
    }

    /// Pushes new settings (font, colours, padding) into every terminal.
    pub fn restyle_terminals(&mut self) {
        let config = crate::look::terminal_config(&self.settings, self.dark());
        for slot in self.panes.terms.values() {
            slot.term.set_config(config.clone());
        }
    }

    // ---- keys -----------------------------------------------------------------

    /// A key the app might own: reserved reset, the keymap's `global`, `terminal` and `change` sections.
    /// True when taken.
    pub fn handle_key(&mut self, ev: &KeyEvent, tx: &mut Tx, in_terminal: bool) -> bool {
        use rundr_settings::keys::{Action, Focus};
        // A key lands at once; what it opens and wants to animate (the side panel) says so afterwards.
        rundr_ui::motion::at_once(tx);
        // A key puts a tab's hover card away (`tab_preview`); the key itself is the app's, the terminal's or the view's.
        self.preview_dismiss(tx);
        if let Ok(chord) = rundr_settings::keys::chord_of(rundr_settings::keys::ESCAPE_HATCH)
            && chord.matches_tx(ev, tx)
        {
            self.run("app.reset", serde_json::json!({ "confirmed": true }), tx);
            return true;
        }
        // Before the core's layout is in the window is a saved copy: no terminal has the keyboard, and a key held now would be typed into whichever one has it when the core answers, which may not be the
        // one the person saw. It is dropped, and the titlebar says why (`boot`).
        if !self.boot_live() {
            self.boot_key_dropped();
            return true;
        }
        // The tools: an open rewind scrubber takes every key, and the dictation key's press is noted (`toolbox`).
        if let Some(taken) = crate::toolbox::on_key(self, ev, tx, in_terminal) {
            return taken;
        }
        // The Settings page, while it is open: recording a shortcut takes every key, and Escape goes back.
        if !in_terminal && rundr_feature_settings::settings_key(self, ev, tx) {
            return true;
        }
        // A menu of `opencode-ui` keeps the keys it uses; any other key closes it and is the view's.
        if !in_terminal && self.change_menu_open() {
            return self.menu_key(ev, tx);
        }
        // The Automations and Repositories pages, where no menu has the keys: Escape clears the search, leaves the editor, then the page.
        if !in_terminal && (rundr_feature_automations_ui::autos_key(self, ev, tx) || rundr_feature_repositories::key(self, ev)) {
            return true;
        }
        // The Change view, where it has the keyboard: its sequences first, then its keys, then the global ones.
        let away = !in_terminal && self.side_keys_elsewhere(tx);
        if !in_terminal && !away && self.change_has_keys() {
            return self.change_key(ev, tx);
        }
        // The Files pane, where it has the keyboard: the same grammar over the pane, then the global keys.
        if !in_terminal && !away && rundr_feature_files::files_has_keys(self) && rundr_feature_files::files_key(self, ev, tx, false) {
            return true;
        }
        // Escape in a region of the chrome (the sidebar, the titlebar, a pane header, a page) gives the keyboard back to the terminal it came from.
        if !in_terminal && ev.key == rune::Key::Escape && self.leave_region(tx) {
            return true;
        }
        let focus = if in_terminal { Focus::Terminal } else { Focus::Global };
        let Some(binding) = self.keys.map.find(ev, tx, focus).cloned() else { return false };
        match binding.action {
            // The key itself goes to the program unless there's an image to send instead.
            Action::Command(name, _) if name == "terminal.paste_image" => {
                let pressed = in_terminal.then(|| crate::paste::Pressed { event: ev.clone(), physical: tx.physical_key(), base: tx.key_base() });
                self.paste_image(pressed, tx)
            }
            Action::Command(name, args) => {
                self.run(&name, args, tx);
                // A key that moved the panes takes the keyboard to the pane it chose now, with the ring, not at the next poll.
                if name.starts_with("pane.") {
                    self.follow_focus(tx);
                }
                true
            }
            Action::Send(text) => {
                if let Some(key) = self.keyboard_key() {
                    // A pane that is still starting holds no key of a binding: it says it was not sent (`starts`).
                    if self.starts.get(&key).is_some() {
                        self.start_key_not_held(&key, tx);
                        return true;
                    }
                    self.auto_person_typed(&key);
                    self.terminal_input(&key, text.as_bytes());
                }
                true
            }
            Action::Terminal => false,
        }
    }

    // ---- the element ----------------------------------------------------------

    /// The terminal drawn for slot `key`, wired to this state.
    pub fn terminal_element(&self, key: &str, cx: &Cx<Rundr>, pane: Option<&str>) -> Option<El> {
        use rundr_term::Hooks;
        let slot = self.panes.terms.get(key)?;
        let (k_input, k_resize, k_focus, k_drop, k_paste) = (key.to_owned(), key.to_owned(), key.to_owned(), key.to_owned(), key.to_owned());
        let pane = pane.map(str::to_owned);
        let (k_menu, k_path) = (slot.address.clone(), key.to_owned());
        let hooks = Hooks::<Rundr>::new()
            .on_input(move |s: &mut Rundr, bytes: &[u8]| {
                s.auto_person_typed(&k_input);
                s.terminal_input(&k_input, bytes)
            })
            .on_resize(move |s: &mut Rundr, cols, rows| s.terminal_resized(&k_resize, cols, rows))
            .on_press(move |s: &mut Rundr, tx: &mut Tx| {
                if let Some(p) = &pane {
                    s.run("pane.focus", json!({ "pane": p }), tx);
                }
            })
            .on_focus(move |s: &mut Rundr, focused| s.terminal_focused(&k_focus, focused))
            .on_context_menu(move |s: &mut Rundr, at: [f32; 2], link, tx: &mut Tx| crate::menus::terminal(s, &k_menu, at, link, tx))
            .on_link(|s: &mut Rundr, link, shown: Option<&str>| rundr_feature_terminal_safety::open_link(s, link, shown))
            .on_path(move |s: &mut Rundr, link: PathLink, editor: bool, tx: &mut Tx| s.open_path(&k_path, &link, editor, tx))
            .on_paste(move |s: &mut Rundr, text: &str, _tx: &mut Tx| rundr_feature_terminal_safety::paste_text(s, &k_paste, text))
            .intercept(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.handle_key(ev, tx, true));
        // The grid is laid out in the zoomed window's points: its pixels are display pixels times zoom.
        let view = rundr_term::terminal_view(&slot.term, cx.env().scale * self.settings.zoom, hooks);
        let view = view.on_drop_files(move |s: &mut Rundr, files, _tx| s.dropped(&k_drop, files));
        Some(rundr_feature_terminal_safety::with_bar(self, key, view))
    }
}
