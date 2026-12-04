//! The driver of the pending closes ([`crate::closed`], docs/window-features.md, "Undo a close"): a close takes the pane, tab or space off the screen and parks its terminals in herdr-core (no other
//! window places them), the notice says they are still running and counts the seconds, Undo labels them again and puts them back, and the end (the time, the quit, a lost connection) ends them.
//! What the window must give is [`Window`]; nothing here has a clock of its own (`now` comes in), a wake is a number the window turns into one.

use crate::closed::{Ended, Event, LABEL, What, overdue};
use crate::goodbye::Goodbye;
use crate::hc::Core;
use crate::model::Model;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, atomic::{AtomicU64, Ordering}};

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
    /// What the window keeps of a closed space (its Changes views, its side region) goes, once nothing can bring it back.
    fn prune_views(&mut self);
}

/// The core calls of parking and putting back are made in the order they were asked: a close and an Undo a moment later must not cross.
static NEXT: AtomicU64 = AtomicU64::new(0);
static TURN: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());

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
    let title = w.model().space_of(id).and_then(|s| Some(Model::tab_name(s, s.tab(id)?))).unwrap_or_else(|| "tab".into());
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
            let local = |id: &str| crate::mirror::local(id, machine.as_deref()).to_owned();
            Some((a, json!({ "herdr.space": local(&m.space_of(&pane)?.id), "herdr.tab": local(&m.tab_of(&pane)?.id), LABEL: "" }), true))
        })
        .collect();
    label(w, labels);
    back
}

/// Labels terminals (and their `keep`), off the UI thread and in the order asked.
fn label<W: Window + ?Sized>(w: &W, jobs: Vec<(String, Value, bool)>) {
    let Some(core) = w.core() else { return };
    let ticket = NEXT.fetch_add(1, Ordering::SeqCst);
    w.spawn(Box::new(move || {
        let mut turn = TURN.0.lock().unwrap_or_else(|e| e.into_inner());
        while *turn != ticket {
            turn = TURN.1.wait(turn).unwrap_or_else(|e| e.into_inner());
        }
        let failed: Vec<String> = jobs
            .iter()
            .filter_map(|(a, labels, keep)| core.call("terminal.label", json!({ "terminal": a, "labels": labels })).and_then(|_| core.call("terminal.keep", json!({ "terminal": a, "keep": keep }))).err().map(|e| format!("{a}: {e:#}")))
            .collect();
        *turn += 1;
        TURN.1.notify_all();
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

/// Terminals whose close ran out: they end (one a pane has again, put back by another window's layout, does not), and a space's views go.
fn ends<W: Window + ?Sized>(w: &mut W, ended: Vec<Ended>) {
    for e in ended {
        w.notice_close(e.id);
        let free: Vec<String> = e.addresses.into_iter().filter(|a| w.model().pane_of(a).is_none()).collect();
        w.kill(&free);
        if e.space.is_some() {
            w.prune_views();
        }
    }
}

/// The connection to the core came back after it went: what was pending ends, now, through the new one.
pub fn lost<W: Window + ?Sized>(w: &mut W) {
    let ended = w.model_mut().closed.end_all(Event::Lost);
    ends(w, ended);
}

/// The window quits: every pending close ends, in the goodbye (the process waits for it at most a second).
pub fn quit<W: Window + ?Sized>(w: &mut W, bye: &mut Goodbye) {
    let ended = w.model_mut().closed.end_all(Event::Quit);
    let free: Vec<String> = ended.iter().flat_map(|e| e.addresses.clone()).filter(|a| w.model().pane_of(a).is_none()).collect();
    let doomed = w.doomed(&free);
    let Some(core) = w.core().filter(|_| !doomed.is_empty()) else { return };
    bye.add("closed terminals", move || {
        for a in doomed {
            let _ = core.call("terminal.kill", json!({ "terminal": a }));
        }
    });
}

/// What a listing of the core shows of a close this window no longer holds: a terminal parked past its time ends (a window that quit, or a connection that was lost, left it).
pub fn reap<W: Window + ?Sized>(w: &mut W) {
    let m = w.model();
    let late = overdue(w.live().iter(), wall_ms(), |a| m.closed.holds(a) || m.pane_of(a).is_some());
    let late = w.model_mut().closed.reap(late);
    if !late.is_empty() {
        w.kill(&late);
    }
}

#[cfg(test)]
#[path = "closing_tests.rs"]
mod tests;
