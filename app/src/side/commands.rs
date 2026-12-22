//! The region's commands (`side.toggle`, `side.focus`, `side.maximize`, `side.close`) and the verbs the rest of the window uses to move the keyboard to or from it.

use crate::state::Rundr;
use rundr_feature_side::machine::{Event, Owner, State, Tabs};
use rundr_ui::window::Panel;
use rune::Tx;
use serde_json::Value;

impl Rundr {
    /// The maximise button, its key, a double press on the strip: maximised if it is beside the terminals, restored if it is maximised.
    pub fn side_maximise_toggle(&mut self, tx: &mut Tx) {
        let event = if self.side_state().is_maximised() { Event::Restore { fits: self.side_fits() } } else { Event::Maximise };
        self.side_event(event, tx);
    }

    /// Escape at the top level of the panel: the keyboard goes back to the terminals and the panel stays.
    pub fn side_leave(&mut self, tx: &mut Tx) {
        let fits = self.side_fits();
        self.side_event(Event::LeavePanel { fits }, tx);
    }

    /// A terminal is asked for (a tab, a pane or an agent chosen, a press in a pane): the keyboard goes to it, and a maximised panel gives the room back.
    pub fn side_reveal(&mut self, tx: &mut Tx) {
        let fits = self.side_fits();
        self.side_event(Event::Reveal { fits }, tx);
    }

    /// What the closed region of `space` opens with: the Agent panel in front while an agent shows something nobody looked at, else the panels it held when it was closed, else Changes. A panel
    /// that has nothing to show here is left out.
    fn side_last(&self, space: &str) -> Tabs {
        let gone = |panel| match panel {
            Panel::Agent => !rundr_feature_agent_panel::available(self, space),
            Panel::Files => self.change_is_remote(space),
            Panel::Changes => false,
        };
        let held = self.ui.side.get(space).and_then(|u| u.last);
        let held = Panel::ALL.into_iter().filter(|p| gone(*p)).fold(held, |tabs, p| tabs.and_then(|t| t.without(p))).unwrap_or(Tabs::one(Panel::Changes));
        if rundr_feature_agent_panel::unread(self, space) { held.bring(Panel::Agent) } else { held }
    }

    /// `side.toggle`, `side.focus`, `side.maximize` and `side.close`.
    pub fn side_command(&mut self, name: &str, a: &Value, tx: &mut Tx) -> Result<(), String> {
        if name == "side.focus" && self.float_cycle(tx) {
            return Ok(());
        }
        let state = self.side_state();
        if name.starts_with("agent.") {
            return rundr_feature_agent_panel::agent_command(self, name, tx);
        }
        if name != "side.toggle" && state == State::Closed {
            return Err("no side panel is open: open one with change.open or files.open".to_owned());
        }
        match name {
            "side.toggle" if a.get("panel").is_none_or(Value::is_null) => {
                let Some(space) = self.model.active.clone() else { return Err("no space".to_owned()) };
                let event = if state == State::Closed { Event::Open { tabs: self.side_last(&space), fits: self.side_fits() } } else { Event::Close };
                self.side_event(event, tx);
                Ok(())
            }
            "side.toggle" => {
                let panel = a.get("panel").and_then(Value::as_str).and_then(Panel::parse).ok_or("side.toggle: panel is \"changes\", \"files\" or \"agent\"")?;
                if state.has(panel) {
                    let fits = self.side_fits();
                    self.side_event(Event::Toggle { panel, fits }, tx);
                    Ok(())
                } else {
                    match panel {
                        Panel::Changes => self.open_change(None, tx),
                        Panel::Files => rundr_feature_files::open_files(self, None, tx),
                        Panel::Agent => rundr_feature_agent_panel::agent_command(self, "agent.open", tx),
                    }
                }
            }
            "side.focus" => {
                if state.owner() == Owner::Panel {
                    self.side_leave(tx);
                } else {
                    self.side_event(Event::FocusPanel, tx);
                }
                Ok(())
            }
            "side.maximize" => {
                self.side_maximise_toggle(tx);
                Ok(())
            }
            _ => {
                self.side_event(Event::Close, tx);
                Ok(())
            }
        }
    }
}
