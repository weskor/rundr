//! What the window's poll does for the Changes view, and how the view's state reaches the disk: the poll itself (held keys, dwell, the walkthrough's
//! clock, the panning), the cursor and mode written to `ui.json`, and the coverage and notes written after their debounce or at once.

use super::{Mode, dwell};
use crate::state::Rundr;
use rune::Tx;

impl Rundr {
    /// What the poll does for the view: loads one a restart left open, fires a held `]`, reads what stays in view, saves
    /// coverage and the cursor. True when the view changed (a held key fired, a load began, lines were read).
    pub fn poll_change(&mut self, tx: &mut Tx) -> bool {
        self.poll_change_at(tx.clock(), tx)
    }

    /// [`Rundr::poll_change`] at `now` on the window's clock.
    pub fn poll_change_at(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.probe_chips();
        let mut changed = self.next_apply();
        changed |= self.change_generate_pump(tx);
        changed |= self.poll_uncommitted(now, tx);
        // A notices popover whose notices are gone, or whose view is not in front, closes now and not when the next notice comes.
        changed |= self.change_notices_seen();
        let open: Vec<String> = self.model.active.iter().filter(|id| self.ui.change.get(*id).is_some_and(|c| c.open && c.front) && !self.changes.contains_key(*id)).cloned().collect();
        for id in open {
            self.ensure_change(&id);
            changed = true;
        }
        // The layout the choice and the width come to (the file tree opened, the window resized, the rail appeared): the rows are made again.
        if self.change_fit_layouts() {
            changed = true;
            if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get(&id)) {
                v.show_cursor(tx);
            }
        }
        // A view that is not in front is not being read, and when it comes back nothing is marked until a key is pressed in it.
        let front = self.change_front().map(str::to_owned);
        for v in self.changes.iter_mut().filter(|(id, _)| front.as_deref() != Some(id.as_str())).map(|(_, v)| v) {
            v.started = false;
            v.moved = false;
            v.unwatch();
            v.walk.pause(now);
            v.walk.unwatch();
            v.pan.forget();
        }
        if let Some(id) = front {
            let fired = self.changes.get_mut(&id).and_then(|v| v.seq.lapse(now));
            if let Some(act) = fired {
                self.change_act(act, tx);
                changed = true;
            }
            changed |= self.overview_poll(&id, tx);
            if let Some(due) = self.changes.get(&id).and_then(|v| v.seq.due()) {
                tx.wake_at(due);
            }
            self.change_gate(&id, now);
            // What stays in view long enough is read, while the view is being read (`change_reading`).
            let reading = self.change_reading();
            let read = self.walk_is_read();
            let reading_read = self.change_reading_read();
            if let Some(v) = self.changes.get_mut(&id) {
                let dwell = dwell::line_secs();
                // The Read layout reads the rows of the also-files it unfolded in place, by the same rule; Review reads the rows in its viewport.
                if read && v.mode == Mode::Walkthrough {
                    let rows = v.read_rows_in_view();
                    changed |= v.watch_rows(&rows, reading_read, now, dwell);
                } else {
                    changed |= v.watch(reading, now, dwell);
                }
                if v.ready_to_read() {
                    v.watch_offer();
                }
                if let Some(due) = v.next_due(dwell) {
                    tx.wake_at(due);
                }
            }
            let watching = self.change_watching_walk();
            if let Some(v) = self.changes.get_mut(&id) {
                changed |= v.walk_tick(read, watching, now, tx);
                // The lines Review picked out after "Open in Review" are let go of when their moment is over.
                if let Some(e) = v.emphasis {
                    if now >= e.until {
                        v.emphasis = None;
                        v.rows_rev += 1;
                        changed = true;
                    } else {
                        tx.wake_at(e.until);
                    }
                }
            }
            self.walk_follow(&id, tx);
            changed |= self.pan_poll(&id, now, tx);
            changed |= self.change_tree_follow(&id, tx);
        }
        // What was read or noted in a commit counts in All changes and the other way round: the credits are made again when either moved.
        for v in self.changes.values_mut() {
            changed |= v.all_mut().refresh_credits();
        }
        let play = !self.walk_is_read();
        for v in self.changes.values_mut() {
            changed |= v.next_sync(play);
        }
        if let Some(id) = self.change_front().map(str::to_owned) {
            self.next_walk_follow(&id, tx);
            self.next_buffer_follow(&id, tx);
        }
        self.change_save(now, tx);
        if let Some(at) = self.change_dirty
            && now >= at + CURSOR_SAVE_AFTER
        {
            self.change_dirty = None;
            self.save_ui();
        }
        changed
    }

    /// Writes the cursor and mode of the front view into `ui.change`, to be saved a moment later.
    pub(super) fn change_remember(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        self.change_tree_follow(&id, tx);
        let Some(v) = self.changes.get_mut(&id) else { return };
        // Lines opened above the cursor (a bar's down button) push its row down, maybe out of the window.
        if let Some(from) = v.reveal.take() {
            v.show(from, tx);
        }
        let (mode, cursor) = (v.mode, v.anchor());
        // What ui.json keeps is the range's: a commit's or the uncommitted changes' view is not restored by a restart, so its cursor and mode are not written over it.
        let commit = !v.on_range();
        if let Some(ui) = self.ui.change.get_mut(&id).filter(|_| !commit) {
            if let Some(cursor) = cursor {
                ui.cursor = Some(cursor);
            }
            ui.mode = mode;
        }
        if self.change_dirty.is_none() {
            self.change_dirty = Some(tx.clock());
            tx.wake_after(std::time::Duration::from_secs_f64(CURSOR_SAVE_AFTER));
        }
    }

    /// Writes the coverage and the notes of the views whose debounce is over, and asks to be woken when the others' is.
    fn change_save(&mut self, now: f64, tx: &mut Tx) {
        let mut failed = Vec::new();
        for top in self.changes.values() {
            // The range's view is parked under a commit's: what was read in either is written.
            for v in [Some(top), top.parked.as_deref()].into_iter().flatten() {
                if let Err(e) = v.cover.save_if_due(now) {
                    failed.push(("coverage", e.to_string()));
                }
                if let Err(e) = v.notes.save_if_due(now) {
                    failed.push(("notes", e.to_string()));
                }
                for at in [v.cover.save_at(), v.notes.save_at()].into_iter().flatten() {
                    tx.wake_at(at);
                }
            }
        }
        for (what, message) in failed {
            self.toast(format!("Could not save {what}"), message, true, None);
        }
    }

    /// Writes coverage and notes that are not written yet, at once: of every view (`all`: the app is quitting), or of the ones
    /// that are not in front (the view was closed, or its space left).
    pub fn change_flush(&mut self, all: bool) {
        let front = self.change_front().map(str::to_owned);
        let mut failed = Vec::new();
        for (id, top) in &self.changes {
            // The range's view parked under a commit's is not in front: what was done in it is written whatever `all` says.
            let parked = top.parked.as_deref().into_iter();
            let shown = (all || front.as_deref() != Some(id.as_str())).then_some(top);
            for v in parked.chain(shown) {
                if let Err(e) = v.cover.flush() {
                    failed.push(("coverage", e.to_string()));
                }
                if let Err(e) = v.notes.flush() {
                    failed.push(("notes", e.to_string()));
                }
            }
        }
        for (what, message) in failed {
            self.toast(format!("Could not save {what}"), message, true, None);
        }
    }
}

/// Seconds the cursor waits before it is written to ui.json.
const CURSOR_SAVE_AFTER: f64 = 0.5;
