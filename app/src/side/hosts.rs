//! The two traits the region is talked to through: what the panels' features ask of it (`rundr_ui::window::Panels`) and what its own controls ask (`rundr_feature_side::SideHost`).

use crate::state::Rundr;
use rundr_feature_side::machine::Event;
use rundr_feature_side::resize;
use rundr_feature_side::SideHost;
use rundr_ui::window::{Panel, Panels};
use rune::Tx;

impl Panels for Rundr {
    fn panel_front(&self, panel: Panel) -> Option<&str> {
        self.side_front(panel)
    }

    fn panel_keys(&self) -> bool {
        self.side_keys()
    }

    fn panel_width(&self) -> f32 {
        self.side.panel_w
    }

    fn panel_show(&mut self, panel: Panel, space: &str, tx: &mut Tx) {
        self.model.active = Some(space.to_owned());
        let fits = self.side_fits();
        self.side_event(Event::Show { panel, fits }, tx);
        // A scene that is not about the region (the Changes and Files scenes from before it) draws its panel over the whole main area, as the tab did: its content is what it shows.
        if crate::scenes::panels_maximised() && self.side_state().is_open() {
            self.side_event(Event::Maximise, tx);
        }
    }

    fn panel_close(&mut self, panel: Panel, tx: &mut Tx) {
        self.side_event(Event::CloseTab { panel }, tx);
    }
}

impl SideHost for Rundr {
    fn side_show(&mut self, panel: Panel, tx: &mut Tx) {
        self.run(match panel {
            Panel::Changes => "change.open",
            Panel::Files => "files.open",
            Panel::Agent => "agent.open",
        }, serde_json::Value::Null, tx);
    }

    fn side_select(&mut self, panel: Panel, tx: &mut Tx) {
        // The Agent tab is offered while an agent shows something, before the region holds it: pressing it brings it in.
        let fits = self.side_fits();
        self.side_event(if self.side_state().has(panel) { Event::Select { panel } } else { Event::Show { panel, fits } }, tx);
    }

    fn side_close_tab(&mut self, panel: Panel, tx: &mut Tx) {
        self.side_event(Event::CloseTab { panel }, tx);
    }

    fn side_close(&mut self, tx: &mut Tx) {
        self.side_event(Event::Close, tx);
    }

    fn side_maximise(&mut self, tx: &mut Tx) {
        self.side_maximise_toggle(tx);
    }

    fn side_pressed(&mut self, tx: &mut Tx) {
        self.side_event(Event::PressedPanel, tx);
    }

    fn side_drag(&mut self, event: resize::Event, tx: &mut Tx) {
        Rundr::side_drag(self, event, tx);
    }

    fn side_laid(&mut self, width: f32) {
        self.side.panel_w = width;
    }
}
