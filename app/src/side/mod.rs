//! The side region in the window: the driver of `rundr_feature_side`'s machine. The Changes view and the Files pane open here, beside the terminals of the selected space, as OpenCode's
//! side region opens beside its chat; the region belongs to the space (`Ui.side`, saved in `ui.json`), not to a terminal tab.
//!
//! The machine decides ([`rundr_feature_side::machine`]); this file does what it asks and keeps what the window must know of it:
//!
//! - **Who has the keyboard** is one answer, [`Rundr::side_keys`] (the state's owner): `keyboard_key` gives a terminal the keys only when it is not the panel's, `change_has_keys` and
//!   `files_has_keys` give the panel the keys only when it is.
//! - **What is in front** is [`Rundr::change_front`] and `rundr_feature_files::files_front`: the panel is shown beside the terminals or maximised, in the selected space. Everything that
//!   reads the Changes view ("is it being looked at") reads that, so a panel that is closed, behind the other, or covered by the Settings page is not.
//! - **Hooks**: a panel that stops being in front (closed, or behind the other) is let go of as the view was when its tab was left (`panel_hidden`, `panel_closed`); one that comes in front starts reading
//!   nothing until a key is pressed in it (`panel_shown`).
//! - **Widths** ([`Rundr::side_widths`]) and **the divider** ([`Rundr::side_drag`]): the terminals keep a width, the panel takes the rest; while the divider is dragged the terminals' resizes are held
//!   to a few a second (`rundr_feature_side::hold`).

mod commands;
mod hosts;
pub mod view;

use crate::state::Rundr;
use rundr_feature_side::machine::{Effect, Event, Owner, State, step};
use rundr_feature_side::width::{self, Measure, Widths};
use rundr_feature_walkthrough::traits::ReadActs as _;
use rundr_ui::window::Panel;
use rune::Tx;

/// What the window keeps of the side region that is not saved: the divider's gesture, the terminals' resizes held back while it is dragged, and how wide the panel was laid out.
#[derive(Default)]
pub struct Side {
    pub resize: rundr_feature_side::resize::State,
    pub holds: rundr_feature_side::hold::Holds,
    pub panel_w: f32,
    /// The Agent panel's forms and what was seen of them (`rundr_feature_agent_panel`).
    pub agent: rundr_feature_agent_panel::Page,
}

impl Rundr {
    /// The selected space's region.
    pub fn side_state(&self) -> State {
        self.model.active.as_deref().and_then(|id| self.ui.side.get(id)).map_or(State::Closed, |u| u.state)
    }

    /// The selected space, when `panel` is the one in front of its region (beside the terminals or maximised).
    pub fn side_front(&self, panel: Panel) -> Option<&str> {
        let id = self.model.active.as_deref()?;
        (self.ui.side.get(id)?.state.front() == Some(panel)).then_some(id)
    }

    /// The keyboard is in the region: the panel in front has the keys and no terminal has them.
    pub fn side_keys(&self) -> bool {
        self.side_state().owner() == Owner::Panel && self.float_keys().is_none()
    }

    /// The terminals' column width in layout points: the one of a terminal that has been laid out, else the font's advance (0.6 em) rounded.
    fn side_cell(&self) -> f32 {
        let scale = self.look.pixel_scale.get().max(0.01);
        self.panes.terms.values().map(|t| t.term.cell_px().0).find(|w| *w > 0).map_or((self.settings.font_size * 0.6).round().max(1.0), |w| w as f32 / scale)
    }

    pub fn side_measure(&self) -> Measure {
        Measure { window: self.narrow.width(), sidebar: self.sidebar_taken(), cell: self.side_cell(), inset: self.settings.terminal_padding[0] }
    }

    /// What the panel in front wants of the row (`width::WANT_*`): the Walkthrough's Play wants room for its two halves, a split diff for two, anything else 480.
    fn side_want(&self) -> f32 {
        use rundr_change::Mode;
        let Some(id) = self.model.active.as_deref() else { return width::WANT_UNIFIED };
        match (self.side_state().front(), self.ui.change.get(id).map(|c| c.mode)) {
            (Some(Panel::Changes), Some(Mode::Walkthrough)) if !self.walk_is_read() => rundr_feature_walkthrough::layout::STACK_BELOW,
            (Some(Panel::Changes), Some(Mode::Review)) if self.settings.change_layout == rundr_settings::ChangeLayout::Split => width::WANT_SPLIT,
            _ => width::WANT_UNIFIED,
        }
    }

    pub fn side_stored_width(&self) -> Option<f32> {
        self.model.active.as_deref().and_then(|id| self.ui.side.get(id)).and_then(|u| u.terminal_width)
    }

    pub fn side_widths(&self) -> Widths {
        width::widths(self.side_measure(), self.side_stored_width(), self.side_want())
    }

    /// Whether the terminals keep their columns beside the panel. Before the window has been laid out (width 0) it does.
    pub fn side_fits(&self) -> bool {
        self.narrow.width() <= 0.0 || self.side_widths().fits
    }

    /// The machine hears `event` for the selected space, and what it asks for is done. True when its state changed.
    pub fn side_event(&mut self, event: Event, tx: &mut Tx) -> bool {
        let Some(space) = self.model.active.clone() else { return false };
        if !matches!(event, Event::Measured { .. }) {
            self.float_yield(tx);
        }
        let before = self.side_state();
        // A region that is not there changes only by being asked for a panel: nothing else makes an entry for the space.
        if before == State::Closed && !matches!(event, Event::Show { .. } | Event::Toggle { .. } | Event::Open { .. }) {
            return false;
        }
        let entry = self.ui.side.entry(space.clone()).or_default();
        let effects = step(&mut entry.state, event);
        let after = entry.state;
        if after == State::Closed {
            entry.last = before.tabs().or(entry.last);
        }
        self.side_applied(&space, before, after, effects, tx);
        before != after
    }

    /// What the window does about a step: the panels that came in front or went away are told, the springs and `ui.json` and the keyboard are done.
    fn side_applied(&mut self, space: &str, before: State, after: State, effects: Vec<Effect>, tx: &mut Tx) {
        for panel in Panel::ALL {
            let (was_front, is_front) = (before.front() == Some(panel), after.front() == Some(panel));
            if before.has(panel) && !after.has(panel) {
                self.panel_closed(space, panel, was_front);
            } else if was_front && !is_front {
                self.panel_hidden(space, panel);
            } else if is_front && !was_front {
                self.panel_shown(space, panel, tx);
            }
        }
        for effect in effects {
            match effect {
                Effect::Animate => rundr_ui::motion::animate(tx, rundr_ui::motion::Reason::SidePanel),
                Effect::Save => self.save_ui(),
                // The card is there in the frame this change shows (`Tx::focus` waits for it); a key brought it, so the keyboard ring shows.
                Effect::FocusPanel => tx.focus(rundr_feature_side::view::CARD, tx.by_keys()),
                Effect::FocusTerminal => {}
            }
        }
        // The terminal that has the keyboard (or none, while the panel has it) follows the state; where it goes to a terminal, rune's focus goes there too.
        self.follow_focus(tx);
        if after.owner() == Owner::Terminal && before.owner() == Owner::Panel {
            self.focus_element(tx);
        }
    }

    /// A panel stopped being in front but stays open behind the other: what a view does when it is left (a look ends, nothing floats over it, nothing is read).
    fn panel_hidden(&mut self, space: &str, panel: Panel) {
        match panel {
            Panel::Changes => self.change_left(space, false),
            Panel::Files => rundr_feature_files::files_hidden(self),
            Panel::Agent => {}
        }
    }

    /// A panel's tab was closed: what is hidden is let go of, and a run in the model that was making a walkthrough stops.
    fn panel_closed(&mut self, space: &str, panel: Panel, was_front: bool) {
        match panel {
            Panel::Changes => {
                if was_front {
                    self.change_left(space, true);
                } else if let Some(v) = self.changes.get_mut(space) {
                    drop(v.all_mut().lesson.generation.send(rundr_change::generate::machine::Event::Dropped));
                }
            }
            Panel::Files => rundr_feature_files::files_closed(self, space),
            Panel::Agent => {}
        }
    }

    fn panel_shown(&mut self, space: &str, panel: Panel, tx: &mut Tx) {
        match panel {
            Panel::Changes => self.change_entered(space),
            Panel::Files => rundr_feature_files::files_shown(self, space, tx),
            Panel::Agent => {}
        }
    }

    /// The window's poll: what it measured of the window is told to the machine (a crossing maximises the panel or restores it), and the terminals' held resizes go out.
    pub fn poll_side(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        if self.side_state() != State::Closed {
            let fits = self.side_fits();
            changed |= self.side_event(Event::Measured { fits }, tx);
        }
        let now = tx.clock();
        let due = self.side.holds.due(now, !self.side.resize.dragging());
        for (key, cols, rows) in due {
            self.terminal_resized_now(&key, cols, rows);
        }
        if let Some(wait) = self.side.holds.wait(now) {
            tx.wake_after(std::time::Duration::from_secs_f64(wait.max(0.001)));
        }
        changed
    }

    /// The divider's gesture: the terminals' width follows the pointer between the limits, a cancelled drag puts the old one back, a double press the default. Saved when it ends.
    pub fn side_drag(&mut self, event: rundr_feature_side::resize::Event, tx: &mut Tx) {
        use rundr_feature_side::resize::{Effect, Event};
        let Some(space) = self.model.active.clone() else { return };
        let (lo, hi) = self.side_widths().drag;
        let ends = matches!(event, Event::Up { .. } | Event::Down { clicks: 2.., .. });
        for effect in rundr_feature_side::resize::step(&mut self.side.resize, event) {
            let entry = self.ui.side.entry(space.clone()).or_default();
            match effect {
                Effect::Size(w) => entry.terminal_width = Some(w.clamp(lo, hi)),
                Effect::Restore(was) => entry.terminal_width = was,
                Effect::Reset => entry.terminal_width = None,
            }
        }
        if ends {
            self.save_ui();
            // The last size the drag made is told to the core now.
            self.poll_side(tx);
        }
    }
}

impl Rundr {
    /// Puts `space`'s region in `state` without the machine's events: what a scene (or a test) says the window was left in.
    pub(crate) fn side_put(&mut self, space: &str, state: State) {
        self.ui.side.insert(space.to_owned(), rundr_feature_side::SideUi { state, terminal_width: None, last: None });
    }
}

#[cfg(test)]
mod tests;
