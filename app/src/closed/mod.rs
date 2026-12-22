//! The window's side of the pending closes (`rundr_core::closing`, docs/window-features.md, "Undo a close"): what the driver asks of the window, and the commands' entry points.

use crate::change::host::ToastAct;
use crate::state::Rundr;
use opencode_ui::toast::{self, Entry, ToastAction};
use rundr_core::closing::{self, Window};
use rundr_core::hc::Core;
use rundr_core::model::Model;
use rune::Tx;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

impl Window for Rundr {
    fn model(&self) -> &Model { &self.model }
    fn model_mut(&mut self) -> &mut Model { &mut self.model }
    fn keep_secs(&self) -> u32 { self.settings.terminal_keep_closed.secs() }
    fn core(&self) -> Option<Arc<Core>> { self.core.clone() }
    fn live(&self) -> &HashMap<String, Value> { &self.live }
    fn home(&self) -> String { Rundr::home(self) }
    fn kill(&self, addresses: &[String]) { Rundr::kill(self, addresses) }
    fn doomed(&self, addresses: &[String]) -> Vec<String> { Rundr::doomed(self, addresses) }
    fn spawn(&self, work: Box<dyn FnOnce() -> Option<String> + Send>) {
        self.host.spawn("rundr-closed-labels", move |host| if let Some(failed) = work() { host.post(move |s: &mut Rundr, _| s.toast("Could not park a closed terminal", failed, true, None)) });
    }
    fn notice(&mut self, id: u64, title: &str, words: &str, secs: f64) {
        toast::show(self, Entry { action: Some(ToastAction::Custom(ToastAct::Undo(id))), handle: Some(id), ..Entry::new(title, Some(words.to_owned()), false) }, Some(secs));
    }
    fn notice_words(&mut self, id: u64, words: &str) -> bool {
        let words = Some(words.to_owned());
        self.oc.toast.by_handle_mut(id).is_some_and(|e| e.description != words && { e.description = words; true })
    }
    fn notice_close(&mut self, id: u64) {
        if let Some(shown) = self.oc.toast.id_for_handle(id) { toast::dismiss_id(self, shown) }
    }
    fn say(&mut self, title: &str, body: &str) { self.toast(title, body, false, None) }
    fn space_ended(&mut self, id: &str) {
        self.auto_forget_ended(id);
        self.prune_views();
    }
}

impl Rundr {
    pub(crate) fn close_pane(&mut self, pane: &str, tx: &mut Tx) { self.oc.clock = tx.clock(); closing::close_pane(self, pane, tx.clock()) }
    pub(crate) fn close_tab(&mut self, id: &str, tx: &mut Tx) { self.oc.clock = tx.clock(); closing::close_tab(self, id, tx.clock()) }
    pub(crate) fn close_space(&mut self, id: &str, tx: &mut Tx) { self.oc.clock = tx.clock(); closing::close_space(self, id, tx.clock()) }

    /// Undo: the newest close (or the one the notice is of) is put back where it was, with the keyboard.
    pub(crate) fn closed_undo(&mut self, id: Option<u64>, tx: &mut Tx) {
        self.oc.clock = tx.clock();
        if closing::undo(self, id) {
            // The restored pane has the keyboard, also from a floating card that held it.
            self.float_yield(tx);
            self.side_reveal(tx);
        }
        self.sync(tx);
        self.flush_documents(false);
    }

    /// The window's turn: what ran out ends, the notices count down; the next wake is the next whole second or the end, none with nothing pending.
    pub(crate) fn closed_turn(&mut self, tx: &mut Tx) -> bool {
        let (changed, wake) = closing::turn(self, tx.clock());
        wake.into_iter().for_each(|at| tx.wake_at(at));
        changed
    }

    /// What the window keeps of a closed space goes with it, once nothing can bring it back.
    pub(crate) fn prune_views(&mut self) {
        let model = &self.model;
        let here = |id: &String| model.space(id).is_some() || model.closed.holds_space(id);
        self.ui.change.retain(|id, _| here(id));
        self.ui.side.retain(|id, _| here(id));
        // Another machine's spaces are away while it is: only this computer's are known to be gone.
        self.ui.folders.keep(|id| here(id) || id.contains('/'));
        self.changes.retain(|id, _| here(id));
        let gone: Vec<String> = self.ui.float.panes().map(|(space, _)| space.to_owned()).filter(|space| !here(space)).collect();
        gone.iter().for_each(|space| self.ui.float.forget(space));
        self.save_ui();
    }
}

#[cfg(test)]
mod tests;
