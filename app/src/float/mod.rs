//! The floating pane in the window: the driver of `rundr_feature_float` (`docs/window-features.md`, "The floating pane"). The pane stays in the shared layout where it was docked; its tab's tree stops
//! drawing it. One answer says who has the keyboard (`float_keys`, then `side_keys`, then the focused pane); the card draws the pane's own terminal slot, kept attached in every tab of the space.

mod view;
pub mod scenes;
pub use view::wrap;

use crate::state::Rundr;
use rundr_core::layout::Node;
use rundr_core::model::Tab;
use rundr_feature_float::grip::{self, Grip};
use rundr_feature_float::{Effect, Event, FloatHost, State};
use rune::{Phase, Tx};
use serde_json::{Value, json};

/// The area when none has been laid out yet (a command before the first frame).
const FIRST_AREA: [f32; 2] = [1000.0, 700.0];

impl Rundr {
    pub(crate) fn float_state(&self) -> &State {
        static DOCKED: State = State::Docked { last: None };
        self.model.active.as_deref().map_or(&DOCKED, |id| self.ui.float.of(id))
    }

    /// The pane that floats or is minimised in the selected space.
    pub fn float_pane(&self) -> Option<&str> { self.float_state().pane() }

    /// The pane whose card is on screen (not a capsule, not under a page).
    pub fn float_shows(&self) -> Option<&str> { self.float_state().floating().map(|(pane, _)| pane).filter(|_| !self.page_front()) }

    /// The pane that has the keyboard because its card has it.
    pub fn float_keys(&self) -> Option<&str> { self.float_state().has_keys().then(|| self.float_pane()).flatten() }

    /// The node of `tab` its tree draws: what is zoomed, but never the floating pane alone (its card draws it: it is a pane of the tree, so the whole tree is drawn instead). The tree never
    /// draws the floating pane: `tree_blocks` are the panes it does draw, and none means the tab shows its empty state with the way back (`views::main_area`).
    pub(crate) fn tree_root<'a>(&self, tab: &'a Tab) -> &'a Node {
        let shown = tab.shown();
        if self.float_pane() == Some(shown.id.as_str()) { &tab.root } else { shown }
    }

    /// The panes the tree of `tab` draws, in order: the visible ones of `tree_root`, not the floating one.
    pub(crate) fn tree_blocks<'a>(&self, tab: &'a Tab) -> Vec<&'a Node> {
        let float = self.float_pane();
        self.tree_root(tab).visible_blocks().into_iter().filter(|n| float != Some(n.id.as_str())).collect()
    }

    /// The terminal the float's pane shows, as `wanted_terms` lists terminals: kept attached in every tab of its space.
    pub fn float_wanted(&self) -> Option<(String, String)> {
        let pane = self.float_pane()?;
        let address = self.swapped.get(pane).cloned().or_else(|| self.model.tabs().find_map(|t| t.root.find(pane)).and_then(|n| n.terminal().map(str::to_owned)))?;
        Some((self.pane_key(pane), address))
    }

    /// The machine hears `event` for the selected space and what it asks is done.
    pub fn float_event(&mut self, event: Event, tx: &mut Tx) {
        let Some(space) = self.model.active.clone() else { return };
        let was = self.float_state().clone();
        let effects = self.ui.float.step(&space, event);
        let now = self.float_state().clone();
        // A pane that floats leaves its tab's tree: nothing zoomed on it, and the keyboard of that tab goes to a pane that is drawn.
        if let (Some(pane), None) = (now.pane(), was.pane())
            && let Some(id) = self.model.tab_of(pane).map(|t| t.id.clone())
            && let Some(tab) = self.model.tab_mut(&id)
        {
            let others: Vec<String> = tab.root.panes().iter().map(|n| n.id.clone()).filter(|p| p != pane).collect();
            tab.zoomed = tab.zoomed.take().filter(|z| z != pane);
            tab.focused = tab.focused.take().filter(|f| f != pane).or_else(|| others.first().cloned());
        }
        // The keyboard follows `float_keys` (`follow_focus`): only the save is the machine's to ask.
        if effects.contains(&Effect::Save) {
            self.save_ui();
        }
        self.follow_focus(tx);
        if was != now {
            self.focus_element(tx);
        }
    }

    /// Something else takes the keyboard: the card lets go of it.
    pub(crate) fn float_yield(&mut self, tx: &mut Tx) {
        if self.float_keys().is_some() {
            self.float_event(Event::Yield, tx);
        }
    }

    /// `pane.focus` of `pane`: a press in the card, or the keyboard going to another pane.
    pub(crate) fn float_focus(&mut self, pane: &str, tx: &mut Tx) -> bool {
        if self.float_pane() == Some(pane) {
            self.float_event(Event::Pressed, tx);
            return true;
        }
        self.float_yield(tx);
        false
    }

    /// "Focus" after the panel: the keyboard goes to the card, and from the card back (to the terminals, or to the panel while it is maximised). False where the focus command is the side
    /// region's own (a terminal with the region open, or no card on screen).
    pub(crate) fn float_cycle(&mut self, tx: &mut Tx) -> bool {
        if self.float_keys().is_some() {
            self.float_event(Event::Yield, tx);
            return true;
        }
        if self.float_shows().is_none() {
            return false;
        }
        let side = self.side_state();
        if side.is_open() && side.owner() == rundr_feature_side::Owner::Terminal {
            return false;
        }
        // From the open panel the card is next, and the terminals after it: the panel lets go.
        if side.is_open() {
            self.side_leave(tx);
        }
        self.float_event(Event::Take, tx);
        true
    }

    /// `pane.float`: float a pane (the one with the keyboard, else the focused one), or dock it back where it floats already; another pane that floats docks first.
    pub fn float_command(&mut self, name: &str, a: &Value, tx: &mut Tx) -> Result<(), String> {
        let state = self.float_state().clone();
        match name {
            "pane.float" => {
                let pane = a.get("pane").and_then(Value::as_str).map(str::to_owned).or_else(|| self.float_keys().map(str::to_owned)).or_else(|| self.model.focused_pane()).ok_or("no pane to float")?;
                if self.model.tab_of(&pane).is_none() || self.model.address_of(&pane).is_none() {
                    return Err(format!("no terminal pane {pane:?}"));
                }
                if state.pane() == Some(pane.as_str()) {
                    self.float_event(Event::Dock, tx);
                } else {
                    self.float_event(Event::Dock, tx);
                    let size = self.ui.float.size();
                    let area = if size[0] > 0.0 && size[1] > 0.0 { size } else { FIRST_AREA };
                    self.float_event(Event::Float { pane, area }, tx);
                }
            }
            "float.minimise" => match state {
                State::Floating { .. } => self.float_event(Event::Minimise, tx),
                State::Minimised { .. } => self.float_event(Event::Restore, tx),
                State::Docked { .. } => return Err("no pane floats: float one with pane.float".to_owned()),
            },
            _ => {
                if state.pane().is_none() {
                    return Err("no pane floats".to_owned());
                }
                self.float_event(Event::Dock, tx);
            }
        }
        Ok(())
    }

    /// The window's poll: a pane that is gone from its space's layout stops floating.
    pub fn poll_float(&mut self) -> bool {
        let gone: Vec<String> = self.ui.float.panes().filter(|(space, pane)| self.model.space(space).is_some_and(|sp| !sp.tabs.iter().any(|t| t.root.find(pane).is_some()))).map(|(space, _)| space.to_owned()).collect();
        gone.iter().for_each(|space| drop(self.ui.float.step(space, Event::Gone)));
        if !gone.is_empty() {
            self.save_ui();
        }
        !gone.is_empty()
    }
}

impl FloatHost for Rundr {
    fn float_pressed(&mut self, tx: &mut Tx) { self.float_event(Event::Pressed, tx) }
    fn float_minimise(&mut self, tx: &mut Tx) { self.float_event(Event::Minimise, tx) }
    fn float_dock(&mut self, tx: &mut Tx) { self.float_event(Event::Dock, tx) }
    fn float_restore(&mut self, tx: &mut Tx) { self.float_event(Event::Restore, tx) }
    fn float_close(&mut self, tx: &mut Tx) {
        if let Some(pane) = self.float_pane().map(str::to_owned) {
            self.run("pane.close", json!({ "pane": pane }), tx);
        }
    }

    fn float_grip(&mut self, g: Grip, phase: Phase, at: [f32; 2], cancelled: bool, tx: &mut Tx) {
        let [ox, oy, w, h] = self.ui.float.area;
        let at = [at[0] - ox, at[1] - oy];
        let Some((_, rect)) = self.float_state().floating().map(|(p, r)| (p.to_owned(), r)) else { return };
        let event = match phase {
            Phase::Down => grip::Event::Down { grip: g, at, rect },
            Phase::Move => grip::Event::Move { at, area: [w, h] },
            Phase::Up => grip::Event::Up { cancelled },
        };
        for effect in grip::step(&mut self.ui.float.grip, event) {
            match effect {
                grip::Effect::Place(rect) => self.float_event(Event::Place { rect, area: [w, h] }, tx),
                grip::Effect::Settled => self.save_ui(),
            }
        }
    }

    fn float_laid(&mut self, area: [f32; 4], tx: &mut Tx) {
        if self.ui.float.area == area {
            return;
        }
        self.ui.float.area = area;
        // A card from a bigger window is brought inside the one there is now (never before the first layout, which measures nothing).
        if area[2] > 0.0 && area[3] > 0.0 {
            self.float_event(Event::Fit { area: [area[2], area[3]] }, tx);
        }
    }
}

#[cfg(test)]
mod tests;
