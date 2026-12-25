//! The window's driver of the panes that are starting a terminal (`rundr_shell::starts`: the machine, the placeholder, the rules): it sends the request through a worker and never waits for herdr-core, feeds
//! the answer and the clock to the machines, carries out what they ask, and routes the keys and the paste typed into a pane that is starting to that pane and no other.

mod view;
pub use view::{body, element_key};

#[cfg(test)]
mod tests;

use crate::state::Rundr;
use rune::{Key, KeyEvent, Tx};
use rundr_shell::start::Event;
use rundr_shell::starts::{Answer, Do, Place, Request, Spec};
use serde_json::{Value, json};

/// What a pane that is starting shows as its title before the terminal says its own: the program asked for, else the tab's name, else "terminal".
fn title_of(argv: Option<&[String]>, name: &str) -> String {
    match argv.filter(|a| !a.is_empty()) {
        Some(argv) => rundr_core::programs::of(None, argv).name,
        None => Some(name).filter(|n| !n.is_empty()).unwrap_or("terminal").to_owned(),
    }
}

/// Where a new terminal goes: the pane's id, its place, the program asked for (as the person gave it) and what runs (an agent in a shell that stays), the folder, and the space and tab it belongs to.
pub struct New<'a> {
    pub pane: &'a str,
    pub place: Place,
    pub asked: Option<Vec<String>>,
    pub run: Option<Vec<String>>,
    pub name: &'a str,
    pub cwd: String,
    pub space: &'a str,
    pub ctx: &'a str,
    pub on: Option<&'a str>,
}

impl Rundr {
    /// A new pane for a terminal: its placeholder is in the model now (the tab, the split or the space is on screen in this frame) and the core is asked off the UI thread. `Err` for what is known at once
    /// (no core, a machine's layout that cannot take changes).
    pub fn start_terminal(&mut self, new: New<'_>, extra: Value, tx: &mut Tx) -> Result<(), String> {
        let scene = self.link.core.is_none() && crate::scenes::requested();
        if self.link.core.is_none() && !scene {
            return Err("not connected to the core".into());
        }
        if !scene {
            self.require_document(new.on)?;
        }
        let mut labels = json!({ "herdr.space": rundr_core::mirror::local(new.space, new.on), "herdr.tab": rundr_core::mirror::local(new.ctx, new.on) });
        if let (Some(map), Some(more)) = (labels.as_object_mut(), extra.as_object()) {
            map.extend(more.clone());
        }
        let cwd = Some(new.cwd).filter(|c| !c.is_empty());
        let title = title_of(new.asked.as_deref(), new.name);
        let spec = Spec { pane: new.pane.to_owned(), title, place: new.place, argv: new.run.unwrap_or_default(), cwd, labels, on: new.on.map(str::to_owned), after: None };
        let dos = self.starts.begin(&mut self.model, tx.clock(), spec);
        self.starts_do(dos, tx);
        Ok(())
    }

    /// Carries out what the machines asked for.
    pub(crate) fn starts_do(&mut self, dos: Vec<Do>, tx: &mut Tx) {
        for d in dos {
            match d {
                Do::Send { pane, token, request } => self.start_send(pane, token, request, tx),
                Do::WakeAt(at) => tx.wake_at(at),
                Do::Say(words) => self.toast("Not sent", words, false, None),
                Do::Kill(address) => self.kill(&[address]),
                Do::Attached { pane, .. } => self.start_attached(&pane, tx),
            }
        }
    }

    fn start_send(&mut self, pane: String, token: String, request: Request, tx: &mut Tx) {
        match self.link.core.clone() {
            Some(core) => {
                let mailbox = self.starts.mailbox();
                self.host.spawn("rundr-start", move |host| {
                    let result = rundr_shell::starts::run_request(&core, &request);
                    let _ = mailbox.send(Answer { pane, token, result });
                    host.post(|s, tx| s.starts_answered(tx));
                });
            }
            // A scene has no core: its new terminals are names only, so a script can split, open tabs and spaces on top of one.
            None if crate::scenes::requested() => {
                let address = format!("scene-t{}", self.starts.born_count() + 1);
                self.start_landed(&pane, &token, Ok(address), tx);
            }
            None => self.start_landed(&pane, &token, Err("not connected to the core".into()), tx),
        }
    }

    /// The workers' answers (a posted update says there are some): each goes to the machine of its pane, and what the window shows follows.
    pub(crate) fn starts_answered(&mut self, tx: &mut Tx) {
        let answers = self.starts.take_answers();
        for Answer { pane, token, result } in answers {
            self.start_landed(&pane, &token, result, tx);
        }
        self.sync(tx);
        self.flush_documents(false);
    }

    fn start_landed(&mut self, pane: &str, token: &str, result: Result<String, String>, tx: &mut Tx) {
        let dos = self.starts.answer(&mut self.model, tx.clock(), pane, token, result);
        self.starts_do(dos, tx);
    }

    /// The pane that had the keyboard has the terminal now, in the same card: the keyboard goes from the placeholder, which is gone, to the terminal. Whichever way the terminal came: the worker's answer (`start_landed`) or, before it, the core's listing (`start_claims`), where Rune would else hand the keyboard to a neighbour (in a split, the terminal beside it).
    fn start_attached(&mut self, pane: &str, tx: &mut Tx) {
        let key = self.pane_key(pane);
        if self.panes.focused_key.as_deref() == Some(key.as_str()) {
            self.sync_terms();
            if let Some(slot) = self.panes.terms.get(&key) {
                slot.term.set_focused(true);
            }
            self.focus_element(tx);
        }
    }

    /// The window's turn for the machines: the clock, and the wake for the next deadline. True when a pane's state changed.
    pub fn starts_poll(&mut self, tx: &mut Tx) -> bool {
        self.starts_tick(tx.clock(), tx)
    }

    /// [`Rundr::starts_poll`] at `now` on the window's clock.
    pub(crate) fn starts_tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.starts.is_empty() {
            return false;
        }
        let (dos, changed) = self.starts.tick(&mut self.model, now);
        self.starts_do(dos, tx);
        if let Some(at) = self.starts.wake() {
            tx.wake_at(at);
        }
        changed
    }

    /// The model changed under the machines: a document replaced it (the placeholders are put back), or a pane's tab or space closed (its start is over: the core's terminal, if it comes, is killed).
    pub(crate) fn starts_follow_model(&mut self, replaced: bool, tx: &mut Tx) {
        let now = tx.clock();
        let mut dos = if replaced { self.starts.restore(&mut self.model, now) } else { Vec::new() };
        dos.extend(self.starts.reap(&mut self.model, now));
        self.starts_do(dos, tx);
    }

    /// "Try again" on a pane whose start failed: the same request, with the same token.
    pub fn start_retry(&mut self, pane: &str, tx: &mut Tx) {
        let dos = self.starts.feed(&mut self.model, tx.clock(), pane, Event::Retry { now: tx.clock() });
        self.starts_do(dos, tx);
    }

    /// A terminal found in no pane, by the label of the request that made it: it fills the pane that waits for it, or is killed. False when it is not for the starts to judge (the adoption by labels goes on).
    pub(crate) fn start_claims(&mut self, token: &str, address: &str, tx: &mut Tx) -> bool {
        match self.starts.claim(&mut self.model, tx.clock(), token, address) {
            Some(dos) => {
                let attached = dos.iter().any(|d| matches!(d, Do::Attached { .. }));
                self.starts_do(dos, tx);
                if attached {
                    self.sync(tx);
                }
                true
            }
            None => false,
        }
    }

    /// A key pressed in the pane `pane` that is starting. A chord of the window's is the window's (false: it goes on); text and Enter are held for this pane; any other key is not sent, and the pane says so.
    pub fn start_key(&mut self, pane: &str, ev: &KeyEvent, tx: &mut Tx) -> bool {
        use rundr_settings::keys::{Action, Focus};
        let hatch = rundr_settings::keys::chord_of(rundr_settings::keys::ESCAPE_HATCH).is_ok_and(|c| c.matches_tx(ev, tx));
        // As a terminal asks: the keys that are the program's (F6, `terminal` in the keymap) are not the window's here either.
        if hatch || self.keys.map.find(ev, tx, Focus::Terminal).is_some_and(|b| b.action != Action::Terminal) {
            return false;
        }
        let chord = ev.mods.cmd || ev.mods.ctrl || ev.mods.logo;
        let event = match &ev.key {
            Key::Text(t) if !chord => Event::Typed { bytes: t.clone().into_bytes() },
            Key::Enter if !chord => Event::Typed { bytes: b"\r".to_vec() },
            Key::Backspace if !chord => Event::Typed { bytes: vec![0x7f] },
            _ => Event::Key,
        };
        let dos = self.starts.feed(&mut self.model, tx.clock(), pane, event);
        self.starts_do(dos, tx);
        true
    }

    /// A key that sends text of its own (a binding) pressed in a pane that is starting: not held, and the pane says so.
    pub fn start_key_not_held(&mut self, pane: &str, tx: &mut Tx) {
        let dos = self.starts.feed(&mut self.model, tx.clock(), pane, Event::Key);
        self.starts_do(dos, tx);
    }

    /// The person pastes into the pane that has the keyboard and is starting.
    pub fn start_paste(&mut self, pane: &str, text: &str, tx: &mut Tx) {
        let dos = self.starts.feed(&mut self.model, tx.clock(), pane, Event::Paste { text: text.to_owned() });
        self.starts_do(dos, tx);
    }
}
