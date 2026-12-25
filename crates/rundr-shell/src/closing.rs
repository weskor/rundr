//! The driver of the pending closes ([`rundr_core::closed`], docs/window-features.md, "Undo a close"): a close takes the pane, tab or space off the screen and parks its terminals in herdr-core (no other
//! window places them), the notice says they are still running and counts the seconds, Undo labels them again and puts them back, and the end (the time, the quit, a lost connection) ends them.
//! What the window must give is [`Window`]; nothing here has a clock of its own (`now` comes in), a wake is a number the window turns into one.

use rundr_core::closed::{Ended, Event, LABEL, What, overdue};
use crate::goodbye::Goodbye;
use rundr_core::hc::Core;
use rundr_core::model::Model;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Condvar, Mutex};

/// What the window gives the driver.
pub trait Window {
    fn model(&self) -> &Model;
    fn model_mut(&mut self) -> &mut Model;
    /// How long a close can be undone (Settings › Terminal), in seconds; 0: not at all.
    fn keep_secs(&self) -> u32;
    fn core(&self) -> Option<Arc<Core>>;
    /// The core's records of its terminals, by address.
    fn live(&self) -> &HashMap<String, Value>;
    fn home(&self) -> String;
    /// Ends terminals and the sub-agents under them, off the UI thread.
    fn kill(&self, addresses: &[String]);
    /// What [`Self::kill`] would end: the terminals and the sub-agents under them.
    fn doomed(&self, addresses: &[String]) -> Vec<String>;
    /// Runs `work` on a thread of its own; what it returns, if anything, is shown as a failure.
    fn spawn(&self, work: Box<dyn FnOnce() -> Option<String> + Send>);
    /// The notice of a close with its button (Undo asks for [`undo`] of `id`), shown for `secs`.
    fn notice(&mut self, id: u64, title: &str, words: &str, secs: f64);
    /// Changes the words of the notice of `id`; whether they changed.
    fn notice_words(&mut self, id: u64, words: &str) -> bool;
    fn notice_close(&mut self, id: u64);
    fn say(&mut self, title: &str, body: &str);
    /// A closed space ended (its time ran out, the window quits, the connection was lost): what the window keeps of it (its automations, its Changes views, its side region, its float) goes, as
    /// nothing can bring it back.
    fn space_ended(&mut self, id: &str);
}

/// The core calls of parking and putting back are made in the order they were asked: a close and an Undo a moment later must not cross. A job takes a ticket when it is asked and waits for its
/// turn on its thread; the ticket is given back when the job is over however it ends (done, panicked, or dropped without ever running), so no job waits for one that will not come.
static ORDER: (Mutex<Order>, Condvar) = (Mutex::new(Order { next: 0, done: BTreeSet::new(), issued: 0 }), Condvar::new());

struct Order {
    /// The ticket whose turn it is.
    next: u64,
    /// Tickets given back that are not yet their turn.
    done: BTreeSet<u64>,
    issued: u64,
}

struct Ticket(u64);

impl Ticket {
    fn take() -> Ticket {
        let mut o = ORDER.0.lock().unwrap_or_else(|e| e.into_inner());
        o.issued += 1;
        Ticket(o.issued - 1)
    }

    /// Blocks until every ticket before this one is given back.
    fn wait(&self) {
        let mut o = ORDER.0.lock().unwrap_or_else(|e| e.into_inner());
        while o.next != self.0 {
            o = ORDER.1.wait(o).unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let mut o = ORDER.0.lock().unwrap_or_else(|e| e.into_inner());
        o.done.insert(self.0);
        while let Some(next) = Some(o.next).filter(|n| o.done.contains(n)) {
            o.done.remove(&next);
            o.next += 1;
        }
        ORDER.1.notify_all();
    }
}

fn wall_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn still_running(left: f64) -> String {
    format!("still running for {} s", left.ceil().max(1.0))
}

pub fn close_pane<W: Window + ?Sized>(w: &mut W, pane: &str, now: f64) {
    let name = w.model().address_of(pane).and_then(|a| Some(w.live().get(&a)?.get("name")?.as_str().filter(|n| !n.is_empty())?.to_owned()));
    if let Some(what) = w.model_mut().cut_pane(pane) {
        begin(w, name.unwrap_or_else(|| "pane".into()), what, now);
    }
}

pub fn close_tab<W: Window + ?Sized>(w: &mut W, id: &str, now: f64) {
    let title = w.model().space_of(id).and_then(|s| crate::view_data::tab_title_of(w.model(), s, id, w.live())).unwrap_or_else(|| "tab".into());
    if let Some(what) = w.model_mut().cut_tab(id) {
        begin(w, title, what, now);
    }
}

pub fn close_space<W: Window + ?Sized>(w: &mut W, id: &str, now: f64) {
    let title = w.model().space(id).map(|s| w.model().space_name(s, &w.home())).unwrap_or_else(|| "space".into());
    if let Some(what) = w.model_mut().cut_space(id) {
        begin(w, title, what, now);
    }
}

/// What was closed leaves the screen now; its terminals end when the window runs out (at once when the window is off).
fn begin<W: Window + ?Sized>(w: &mut W, title: String, what: What, now: f64) {
    let secs = w.keep_secs();
    let addresses = what.addresses();
    let Some(id) = w.model_mut().closed.begin(title.clone(), what, now, f64::from(secs)) else { return };
    if secs == 0 {
        let ended = w.model_mut().closed.tick(now);
        return ends(w, ended);
    }
    let due = (wall_ms() + u64::from(secs) * 1000).to_string();
    label(w, addresses.into_iter().map(|a| (a, json!({ "herdr.space": "", "herdr.tab": "", LABEL: due }), false)).collect());
    w.notice(id, &format!("Closed \u{201c}{title}\u{201d}"), &still_running(f64::from(secs)), f64::from(secs));
}

/// Undo: the close `id`, else the newest, is put back where it was. Whether something was (the window then gives it the keyboard).
pub fn undo<W: Window + ?Sized>(w: &mut W, id: Option<u64>) -> bool {
    let Some(item) = w.model_mut().closed.undo(id) else {
        w.say("Reopen closed", "Nothing was closed lately.");
        return false;
    };
    w.notice_close(item.id);
    let addresses = item.what.addresses();
    let back = w.model_mut().restore(item.what).is_some();
    let m = w.model();
    let labels = addresses
        .into_iter()
        .filter_map(|a| {
            let pane = m.pane_of(&a)?;
            let machine = a.split_once('/').map(|(m, _)| m.to_owned());
            let local = |id: &str| rundr_core::mirror::local(id, machine.as_deref()).to_owned();
            Some((a, json!({ "herdr.space": local(&m.space_of(&pane)?.id), "herdr.tab": local(&m.tab_of(&pane)?.id), LABEL: "" }), true))
        })
        .collect();
    label(w, labels);
    back
}

/// Labels terminals (and their `keep`), off the UI thread and in the order asked.
fn label<W: Window + ?Sized>(w: &W, jobs: Vec<(String, Value, bool)>) {
    let Some(core) = w.core() else { return };
    let ticket = Ticket::take();
    w.spawn(Box::new(move || {
        ticket.wait();
        let failed: Vec<String> = jobs
            .iter()
            .filter_map(|(a, labels, keep)| core.call("terminal.label", json!({ "terminal": a, "labels": labels })).and_then(|_| core.call("terminal.keep", json!({ "terminal": a, "keep": keep }))).err().map(|e| format!("{a}: {e:#}")))
            .collect();
        (!failed.is_empty()).then(|| failed.join("\n"))
    }));
}

/// The window's turn at `now`: what ran out ends, and the notices count down in whole seconds. Whether a notice changed, and when to look again (the next whole second or the end; none when nothing
/// is pending, so an idle window has no wake).
pub fn turn<W: Window + ?Sized>(w: &mut W, now: f64) -> (bool, Option<f64>) {
    if w.model().closed.items().is_empty() {
        return (false, None);
    }
    let ended = w.model_mut().closed.tick(now);
    let mut changed = !ended.is_empty();
    ends(w, ended);
    let mut wake: Option<f64> = None;
    for (id, left) in w.model().closed.items().iter().filter_map(|i| Some((i.id, i.ends_at()? - now))).collect::<Vec<_>>() {
        changed |= w.notice_words(id, &still_running(left));
        let at = now + left - (left.ceil() - 1.0).max(0.0);
        wake = Some(wake.map_or(at, |t| t.min(at)));
    }
    (changed, wake)
}

/// Terminals whose close ran out: they end (one a pane has again, put back by another window's layout, does not), and what the window kept of a space goes with it.
fn ends<W: Window + ?Sized>(w: &mut W, ended: Vec<Ended>) {
    for e in ended {
        w.notice_close(e.id);
        let free: Vec<String> = e.addresses.into_iter().filter(|a| w.model().pane_of(a).is_none()).collect();
        w.kill(&free);
        if let Some(space) = e.space {
            w.space_ended(&space);
        }
    }
}

/// The connection to the core came back after it went: what was pending ends, now, through the new one.
pub fn lost<W: Window + ?Sized>(w: &mut W) {
    let ended = w.model_mut().closed.end_all(Event::Lost);
    ends(w, ended);
}

/// The window quits: every pending close ends, in the goodbye: each terminal on a thread of its own, so that one that is slow to go does not keep the others waiting for the second the process gives
/// them. What does not end in time is ended by the next window that lists the core (`reap`).
pub fn quit<W: Window + ?Sized>(w: &mut W, bye: &mut Goodbye) {
    let ended = w.model_mut().closed.end_all(Event::Quit);
    for space in ended.iter().filter_map(|e| e.space.as_deref()) {
        w.space_ended(space);
    }
    let free: Vec<String> = ended.iter().flat_map(|e| e.addresses.clone()).filter(|a| w.model().pane_of(a).is_none()).collect();
    let Some(core) = w.core() else { return };
    for a in w.doomed(&free) {
        let core = core.clone();
        bye.add("closed terminal", move || {
            let _ = core.call("terminal.kill", json!({ "terminal": a }));
        });
    }
}

/// What a listing of the core shows of a close this window no longer holds: a terminal parked past its time ends (a window that quit, or a connection that was lost, left it), and is asked again
/// every [`RETRY_MS`] while it still runs.
pub fn reap<W: Window + ?Sized>(w: &mut W) {
    let m = w.model();
    let now = wall_ms();
    let late = overdue(w.live().iter(), now, |a| m.closed.holds(a) || m.pane_of(a).is_some());
    let late = w.model_mut().closed.reap(late, now);
    if !late.is_empty() {
        w.kill(&late);
    }
}

#[cfg(test)]
#[path = "closing_tests.rs"]
mod tests;
