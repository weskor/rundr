//! The Agent panel, in the window: the feature's host (`rundr_feature_agent_panel::AgentPanelHost`) on the state, and the arrangement of its scenes (a window of one space with two terminals, an engine of
//! the scene's own that is told what they show, the region beside the terminals). The panel, its form and its views are the feature's (`crates/features/agent-panel`).

use crate::state::Rundr;
use rundr_automations::{client::Client, engine::Command, model::Ms};
use rundr_core::model::{Alert, Posted};
use rundr_feature_agent_panel::{AgentLinks, Ask, AgentPanelHost, AgentPanelScenes, Arrange, Page, Snapshot};
use rundr_feature_side::{Focus, State, Tabs, machine::Event};
use rundr_kernel::host::SceneHost as _;
use rundr_ui::window::Panel;
use rune::Tx;

impl AgentPanelHost for Rundr {
    fn agent(&self) -> &Page { &self.side.agent }
    fn agent_mut(&mut self) -> &mut Page { &mut self.side.agent }
    fn engine(&self) -> Option<&Client> { self.automations.as_ref().map(|a| &a.client) }
    fn now_ms(&self) -> Ms { self.activity_clock.now() as Ms }
    fn active_space(&self) -> Option<&str> { self.model.active.as_deref() }
    fn terminal_space(&self, terminal: &str) -> Option<&str> { self.model.space_of(&self.model.pane_of(terminal)?).map(|space| space.id.as_str()) }
    fn agent_name(&self, terminal: &str) -> String { self.agent_display_name(terminal) }
    fn engine_send(&mut self, key: String, command: Command, request: String) { self.engine_ask_send(&key, 0, command, request) }
    fn ask(&mut self, terminal: &str, ask: Ask) {
        match ask {
            Ask::Waits => self.alert(terminal, Alert::Blocked, false, Posted::Ask),
            Ask::InView if self.window_active => self.looked_at(&[], Some(terminal)),
            Ask::InView => {}
            Ask::Over => self.ask_over(terminal),
        }
    }
    fn withdraw(&mut self, tx: &mut Tx) -> bool { self.side_state().has(Panel::Agent) && self.side_event(Event::Withdrawn { panel: Panel::Agent }, tx) }
}

impl AgentLinks for Rundr {
    fn ask_link(&mut self, shown: &str, target: &str) { rundr_feature_terminal_safety::open_link(self, rundr_term::LinkTarget::External(rundr_term::links::Target::Url(target.to_owned())), Some(shown)) }
}

impl AgentPanelScenes for Rundr {
    fn scene_agent(&mut self, snapshot: Snapshot, arrange: Arrange) {
        if arrange == Arrange::Unread {
            self.scene_from("files-tree");
        } else {
            crate::scenes::shell::split(self);
            self.model.set_word("t1", Some("idle".into()), Some("codex".into()), true);
        }
        self.activity_clock.pin(rundr_feature_agent_panel::fixtures::NOW as u64);
        crate::scenes::automations::attach_engine(self, "agent", false);
        if let Some(a) = self.automations.as_mut() {
            if arrange == Arrange::Live { for e in &snapshot.panels { a.client.show_in_process(&e.terminal, &e.spec.to_string(), e.at as i64).expect("the scene's engine takes what its terminals show"); } } else { a.client.pretend_show(snapshot) }
        }
        self.poll_automations();
        let _ = self.toasts.take_queue();
        self.side_put("sp1", State::Open { tabs: Tabs::one(if arrange == Arrange::Unread { Panel::Files } else { Panel::Agent }), focus: if arrange == Arrange::Empty { Focus::Panel } else { Focus::Terminal } });
        let width = match arrange { Arrange::Narrow => Some(640.0), Arrange::Alone | Arrange::Live | Arrange::Empty => Some(420.0), Arrange::Unread => None };
        self.ui.side.entry("sp1".to_owned()).or_default().terminal_width = width;
    }
}
