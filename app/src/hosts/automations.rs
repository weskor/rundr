//! The Automations page, in the window: the feature's host (`rundr_feature_automations_ui::AutosHost`) on the state. The page, its form, its machines and its views are the feature's
//! (`crates/features/automations-ui`); the engine's client (`automations`), a person's own send (`automations::reach`), the toast, the drawn menus and the other pages are the
//! window's.

use crate::state::Rundr;
use opencode_ui::popup::Menu;
use rundr_automations::ask::{Agent, Choice};
use rundr_automations::client::Client;
use rundr_automations::model::Ms;
use rundr_feature_automations_ui::{AgentAsk, AutosHost, Later, Page, Pick};
use rune::Tx;

impl AutosHost for Rundr {
    fn autos(&self) -> &Page {
        &self.autos
    }

    fn autos_mut(&mut self) -> &mut Page {
        &mut self.autos
    }

    fn engine(&self) -> Option<&Client> {
        self.automations.as_ref().map(|a| &a.client)
    }

    fn engine_send(&mut self, key: &str, ticket: u64, command: rundr_automations::engine::Command, request: String) {
        Rundr::engine_ask_send(self, key, ticket, command, request);
    }

    fn engine_start(&mut self, _tx: &mut Tx) {
        self.engine_ask();
    }

    fn now_ms(&self) -> Ms {
        self.lists.clock.now() as Ms
    }

    fn workspace_key(&self, space: &str) -> Option<String> {
        self.automations.as_ref()?.workspace_key(space)
    }

    fn space_ids(&self) -> Vec<String> {
        self.model.spaces.iter().map(|sp| sp.id.clone()).collect()
    }

    fn terminal_label(&self, address: &str, cap: usize) -> Option<String> {
        rundr_core::titles::terminal_label(&self.model, self.known.live.get(address), address, cap)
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

    fn held_edit(&mut self, workspace: &str, address: &str, asked: Option<&str>, tx: &mut Tx) {
        self.held_edit_open(workspace, address, asked, tx);
    }

    fn why_open(&mut self, address: &str, tx: &mut Tx) {
        Rundr::why_open(self, address, tx);
    }

    fn leave_other_pages(&mut self) {
        self.show_page(super::Front::Automations);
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

impl AgentAsk for Rundr {
    fn agents_of(&self, space: &str) -> Vec<Agent> {
        self.ask_agents(space)
    }

    fn tell_agent(&mut self, space: &str, agent: Option<&Agent>, text: String, tx: &mut Tx) {
        match agent {
            Some(agent) => self.send_to_agent(space, agent, text, "text copied", Default::default(), tx),
            None => self.ask_unreachable_as(&Choice::None, text, "text copied", tx),
        }
    }
}
