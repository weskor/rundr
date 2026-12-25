//! The window's driver of the start (`rundr_shell::boot`: the machine, the snapshot's format, and what is saved and not): the state it keeps, the restore at launch, the poll's tick, the save.

#[cfg(test)]
mod tests;

use crate::state::Rundr;
use rundr_shell::boot::{Effect, Event, FILE, Snapshot, State, step, write_private};
use rundr_core::{hc::Failure, model::Model};
use rune::Tx;

/// What the window keeps of its start.
#[derive(Default)]
pub struct Boot {
    pub state: State,
    /// When the saved window drawn was written (ms since the epoch), if one is drawn.
    pub saved_ms: Option<i64>,
    /// What was last written (an unchanged window writes nothing), and when.
    written: String,
    last_write: Option<std::time::Instant>,
}

/// A window that changes is saved at most this often (seconds), and once more when it quits.
const SAVE_EVERY: f64 = 5.0;

impl Rundr {
    pub fn boot_live(&self) -> bool {
        self.boot.state.is_live()
    }

    /// The saved window, if there is one that reads: put in place of the model for the preview, with the machine begun.
    pub fn boot_restore(&mut self) {
        let snapshot = std::fs::read_to_string(rundr_settings::file(FILE)).ok().and_then(|text| Snapshot::read(&text));
        if let Some(snap) = snapshot {
            let (model, live) = snap.draw_as();
            self.model = model;
            self.known.set(live);
            self.boot.saved_ms = Some(snap.saved_ms);
        }
    }

    /// A connection begins at `now`.
    pub fn boot_begin(&mut self, now: f64) {
        let preview = self.boot.saved_ms.is_some();
        let _ = step(&mut self.boot.state, Event::Begin { now, preview });
    }

    /// The window's poll: whether the mark is due. True when what the window draws changed.
    pub fn boot_tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        if !matches!(self.boot.state, State::Preview { .. }) {
            return false;
        }
        let was = self.boot.state.clone();
        for effect in step(&mut self.boot.state, Event::Tick { now }) {
            if let Effect::WakeAt(at) = effect {
                tx.wake_at(at);
            }
        }
        was != self.boot.state
    }

    /// The core's layout is in (or it has none to give): the window is live. The preview that the layout did not replace is not what the core has, so it goes.
    pub fn boot_landed(&mut self, replaced: bool) {
        if self.boot.state.is_live() {
            return;
        }
        if !replaced && self.boot.saved_ms.is_some() {
            self.model = Model::default();
            self.known.set(Default::default());
        }
        let _ = step(&mut self.boot.state, Event::Landed);
    }

    pub fn boot_refused(&mut self, failure: Failure) {
        let _ = step(&mut self.boot.state, Event::Refused(failure));
    }

    /// The card's button: herdr-core is installed or updated by a worker (minutes, on a slow line), and then the window connects.
    pub fn boot_repair(&mut self) {
        for effect in step(&mut self.boot.state, Event::Repair) {
            if let Effect::Run(fix) = effect {
                self.host.spawn("rundr-core-setup", move |host| {
                    let done = rundr_core::setup::run(fix);
                    host.post(move |s, tx| match done {
                        Ok(()) => s.connect(tx.clock()),
                        Err(failure) => s.boot_refused(failure),
                    });
                });
            }
        }
    }

    /// A key typed before the core's layout is in: dropped, and the mark says so.
    pub fn boot_key_dropped(&mut self) {
        let _ = step(&mut self.boot.state, Event::KeyDropped);
    }

    /// Writes the window as the next launch will draw it first: when live, when it changed, at most every [`SAVE_EVERY`] seconds; `force` (the window is closing) at once.
    pub fn save_boot(&mut self, force: bool) {
        if !self.boot.state.is_live() {
            return;
        }
        if !force && self.boot.last_write.is_some_and(|at| at.elapsed().as_secs_f64() < SAVE_EVERY) {
            return;
        }
        let Some(mut snap) = Snapshot::capture(&self.model, &self.known.live, rundr_core::model::now_ms() as i64) else { return };
        snap.saved_ms = 0;
        let text = serde_json::to_string(&snap).unwrap_or_default();
        if text == self.boot.written {
            return;
        }
        snap.saved_ms = rundr_core::model::now_ms() as i64;
        let body = serde_json::to_string(&snap).unwrap_or_default();
        if !rundr_settings::is_fixture() && write_private(&rundr_settings::file(FILE), &body) {
            self.boot.written = text;
        }
        self.boot.last_write = Some(std::time::Instant::now());
    }

    pub fn boot_marked(&self) -> bool {
        matches!(self.boot.state, State::Marked)
    }

    /// What a pane without its terminal says: while the saved window is drawn before the core answers, nothing for 300 ms and then the one status of the wait (the same words as the window's own
    /// first-launch card); with the core there, that the terminal is attaching.
    pub fn pane_wait(&self) -> &'static str {
        match (self.boot.state.is_live(), self.boot_marked()) {
            (true, _) => "Attaching\u{2026}",
            (false, true) => "Connecting to the terminal service\u{2026}",
            (false, false) => "",
        }
    }
}
