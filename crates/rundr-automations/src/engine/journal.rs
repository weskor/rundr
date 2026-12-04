//! The journal: no message is sent twice because an engine stopped.
//!
//! herdr-core's `terminal.send` has no message id, so a send cannot be made idempotent the way OpenCode's is (it derives the id from the automation and the run and the session de-duplicates). What
//! rundr can do is write down, **before** the call, that the call is about to be made ([`Engine::journal`]: the workspace's state file, atomic and synced), and write that it was answered with the commit
//! that follows ([`Engine::settle_flights`], then `apply_commit`'s own save). An engine that stops between the two (killed, the machine off, the core gone while the call was made) leaves the
//! entry behind, and the next one that loads the workspace settles it ([`Engine::recover`]): the event or timer slot of the run is consumed (marked handled, the cursor moved, the slot passed), a
//! history row says **"may have been sent"**, and it is never sent again. The conservative side: a call that did not go in is not made up either, and the row says what is known and what is not.

use super::{Engine, Output};
use crate::model::{Delivered, Flight, FlightKind, Ms, Outcome, Run, Status};
use crate::run::HISTORY_TEXT_MAX;
use crate::timer;

/// What the history row of a settled flight says (and what the list shows as the automation's last output).
pub const RECOVERED: &str = "The automation engine stopped while this was being sent: it may have been sent. It is not sent again.";

impl Engine {
    /// Writes the journal entry of each run in `tickets` (a send for them, joined as one message, or the start of an agent for it) to the workspace's state file. False when it could not be saved:
    /// the call must not be made.
    pub(crate) fn journal(&mut self, ws: &str, tickets: &[u64], kind: FlightKind, terminal: Option<&str>, text: &str, now: Ms) -> bool {
        let mut entries = Vec::new();
        for ticket in tickets {
            let Some(automation) = self.tickets.get(ticket).map(|t| t.automation.clone()) else { continue };
            let begin = self.slots.get(ws).and_then(|s| s.instances.get(&automation)).and_then(|i| i.runs.get(ticket)).and_then(|r| r.begin());
            let (event, slot) = begin.map_or((None, None), |b| (b.event.as_ref().map(|e| e.id.clone()), b.slot));
            entries.push(Flight { ticket: *ticket, automation, kind, event, slot, terminal: terminal.map(str::to_owned), text: text.chars().take(HISTORY_TEXT_MAX).collect(), at: now });
        }
        let Some(slot) = self.slots.get_mut(ws) else { return true };
        if entries.is_empty() {
            return true;
        }
        slot.state.inflight.retain(|f| !tickets.contains(&f.ticket));
        slot.state.inflight.extend(entries);
        self.save_state(ws).is_none()
    }

    /// The call of kind `kind` in this workspace was answered: its entries come off the journal. A refusal (`refused`) is saved at once; an accepted answer is saved by the commit that follows it.
    pub(crate) fn settle_flights(&mut self, ws: &str, kind: FlightKind, refused: bool) {
        let Some(slot) = self.slots.get_mut(ws) else { return };
        let before = slot.state.inflight.len();
        slot.state.inflight.retain(|f| f.kind != kind);
        if refused && slot.state.inflight.len() != before {
            self.save_state(ws);
        }
    }

    /// Settles what the previous engine left in the journal of a workspace: for each entry the event is marked handled (or the timer's slot passed), the run is counted, and the history says it may
    /// have been sent. Runs once, when the workspace is loaded and the definitions are readable, before anything of it can run.
    pub(crate) fn recover(&mut self, ws: &str, now: Ms, out: &mut Vec<Output>) {
        let Some(slot) = self.slots.get_mut(ws) else { return };
        if !std::mem::take(&mut slot.recovery_pending) {
            return;
        }
        let flights = std::mem::take(&mut slot.state.inflight);
        if flights.is_empty() {
            return;
        }
        for f in flights {
            let Some(def) = self.definition(&f.automation).cloned() else { continue };
            let key = f.event.clone().or_else(|| f.slot.map(|s| format!("slot/{s}"))).unwrap_or_else(|| format!("flight/{}", f.at));
            // A timer's slot is used up: the next one is the first after now (the phase kept), and an `at` is done.
            let next = f.slot.and_then(|slot_at| timer::plan_of(&def.trigger, &def.tz, def.expires_at, def.catch_up && self.file.settings.catch_up, def.time.created).map(|plan| (plan, slot_at)));
            let Some(rt) = self.runtime_mut(ws, &f.automation) else { continue };
            rt.run_count += 1;
            rt.last_run_at = Some(now);
            rt.last_outcome = Some(Outcome::Fired);
            rt.last_output = Some(RECOVERED.to_owned());
            Self::remember(rt, &key);
            if let Some((plan, slot_at)) = next {
                match timer::slot_after(&plan, slot_at, now) {
                    Some(due) => rt.next_due_at = Some(due),
                    None => {
                        rt.next_due_at = None;
                        rt.status = Status::Done;
                    }
                }
            }
            let name = def.name.clone();
            self.push_history(
                ws,
                Run {
                    at: now,
                    automation: f.automation.clone(),
                    name,
                    outcome: Outcome::Fired,
                    event: Some(key),
                    output: RECOVERED.to_owned(),
                    sent: Some(f.text.clone()).filter(|t| !t.is_empty()),
                    exit: None,
                    kind: None,
                    data: None,
                    to: f.terminal.clone(),
                    replayed: false,
                    delivered: Some(Delivered { uncertain: true, ..Delivered::default() }),
                    turn_end: None,
                    held: false,
                    previous: false,
                },
            );
        }
        self.save_state(ws);
        out.push(Output::Changed);
    }
}
