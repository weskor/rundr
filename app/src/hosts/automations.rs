//! The Automations page, in the window: the feature's host (`rundr_feature_automations_ui::AutosHost`) on the state. The page, its form, its machines and its views are the feature's
//! (`crates/features/automations-ui`); the engine's driver (`automations`), what reaches the terminals (`automations::reach`), the toast, the drawn menus and the other pages are the
//! window's.

use crate::state::Rundr;
use opencode_ui::popup::Menu;
use rundr_automations::engine::{Engine, Output};
use rundr_automations::model::Ms;
use rundr_feature_automations_ui::{AutosHost, Later, Page, Pick};
use rune::Tx;
use std::collections::HashSet;

impl AutosHost for Rundr {
    fn autos(&self) -> &Page {
        &self.autos
    }

    fn autos_mut(&mut self) -> &mut Page {
        &mut self.autos
    }

    fn engine(&self) -> Option<&Engine> {
        self.automations.as_ref().map(|a| &a.engine)
    }

    fn engine_mut(&mut self) -> Option<&mut Engine> {
        self.automations.as_mut().map(|a| &mut a.engine)
    }

    fn now_ms(&self) -> Ms {
        self.activity_clock.now() as Ms
    }

    fn workspace_key(&self, space: &str) -> Option<String> {
        self.automations.as_ref()?.workspace_key(space)
    }

    fn space_ids(&self) -> Vec<String> {
        self.model.spaces.iter().map(|sp| sp.id.clone()).collect()
    }

    fn live_addresses(&self) -> HashSet<String> {
        self.terms.values().map(|t| t.address.clone()).collect()
    }

    fn startable(&self) -> Vec<(String, String)> {
        crate::programs::startable()
    }

    fn auto_space(&self, workspace: &str) -> Option<String> {
        Rundr::auto_space(self, workspace)
    }

    fn auto_waiting_terminal(&self, workspace: &str) -> Option<String> {
        Rundr::auto_waiting_terminal(self, workspace)
    }

    fn auto_input(&mut self, input: rundr_automations::engine::Input) -> bool {
        self.auto_run(vec![input])
    }

    fn held_edit(&mut self, workspace: &str, address: &str, tx: &mut Tx) {
        self.held_edit_open(workspace, address, tx);
    }

    fn auto_apply(&mut self, outs: Vec<Output>) -> bool {
        Rundr::auto_apply(self, outs)
    }

    fn why_open(&mut self, address: &str, tx: &mut Tx) {
        Rundr::why_open(self, address, tx);
    }

    fn run(&mut self, command: &str, args: serde_json::Value, tx: &mut Tx) {
        Rundr::run(self, command, args, tx);
    }

    fn leave_other_pages(&mut self) {
        rundr_feature_settings::close_settings(self);
    }

    fn is_narrow(&self) -> bool {
        crate::narrow::is(self)
    }

    fn show_menu(&mut self, menu: Menu, anchor: &str, tx: &mut Tx, pick: Pick) {
        Rundr::show_menu(self, menu, anchor, tx, move |s: &mut Rundr, id, tx| pick(s, id, tx));
    }

    fn menu_open_at(&self, anchor: &str) -> bool {
        self.oc.popup.open_at(anchor)
    }

    fn post(&self, later: Later) {
        self.host.post(move |s: &mut Rundr, tx: &mut Tx| later(s, tx));
    }
}
