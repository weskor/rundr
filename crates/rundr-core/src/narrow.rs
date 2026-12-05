//! The narrow window and its sidebar drawer as one explicit state machine (the rule in `docs/architecture.md`; OpenCode's `features/narrow/src/machine.rs` and its
//! `TabsDrawer`, which keep the same events: the trigger, a press outside, Escape, a choice, the viewport crossing the breakpoint).
//!
//! The window is **Wide** (the sidebar is beside the panes and there is no drawer), **Narrow** (a drawer in waiting) or **DrawerOpen**. The drawer cannot be open in a wide
//! window: it is not a flag beside a mode that the two disagree about, there is no such state. [`step`] returns what to do ([`Effect`]): every way the drawer closes hands
//! the keyboard back to the terminal and animates, whoever closed it (the scrim, Escape, the toggle, a choice, the window growing past the breakpoint); the callers used to
//! decide that each for themselves and two of five did not.

use crate::layout::{Axis, Kind, Node, Size};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Wide,
    /// Under the breakpoint, the drawer closed.
    Narrow,
    /// Under the breakpoint, the sidebar over the panes on its scrim.
    DrawerOpen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The toggle of the titlebar (or `sidebar.toggle`).
    Toggle,
    /// A press on the scrim.
    Scrim,
    Escape,
    /// A space, a tab, an agent or any command was picked: the drawer has done its work.
    Chose,
    /// What the view measured of the window: whether it is under the breakpoint. Heard every frame; only a crossing changes anything.
    Measured { narrow: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// What moved lands on the app's springs (`Tx::animated`).
    Animate,
    /// The drawer's modal is gone: the keyboard goes back to the focused terminal.
    FocusTerminal,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (*state, event) {
        (State::Wide, Event::Measured { narrow: true }) => {
            *state = State::Narrow;
            Vec::new()
        }
        (State::Narrow, Event::Toggle) => {
            *state = State::DrawerOpen;
            vec![Effect::Animate]
        }
        (State::Narrow, Event::Measured { narrow: false }) => {
            *state = State::Wide;
            Vec::new()
        }
        (State::DrawerOpen, Event::Toggle | Event::Scrim | Event::Escape | Event::Chose) => {
            *state = State::Narrow;
            vec![Effect::Animate, Effect::FocusTerminal]
        }
        // A drawer does not outlive the layout that has it.
        (State::DrawerOpen, Event::Measured { narrow: false }) => {
            *state = State::Wide;
            vec![Effect::FocusTerminal]
        }
        // Every pair that is left changes nothing: a toggle or a press in a wide window, a choice with the drawer shut, a measure that is no crossing.
        _ => Vec::new(),
    }
}

/// The width each pane of `root` gets in `width` points, left to right (`gap` between panes, a divider's width): the weights share what the fixed sizes and the dividers leave, a column gives every
/// pane its whole width. The pane `skip` is not there (the floating one: its card draws it, not the tree).
pub fn pane_widths(root: &Node, width: f32, skip: Option<&str>, gap: f32) -> Vec<(String, f32)> {
    let mut out = Vec::new();
    widths(root, width, skip, gap, &mut out);
    out
}

fn widths(n: &Node, w: f32, skip: Option<&str>, gap: f32, out: &mut Vec<(String, f32)>) {
    if n.hidden || skip == Some(n.id.as_str()) {
        return;
    }
    match &n.kind {
        Kind::Block { .. } => out.push((n.id.clone(), w)),
        Kind::Stack { .. } => {
            if let Some(c) = n.active_child() {
                widths(c, w, skip, gap, out);
            }
        }
        Kind::Row { .. } | Kind::Column { .. } => {
            let shown: Vec<&Node> = n.children().iter().filter(|c| !c.hidden && skip != Some(c.id.as_str())).collect();
            if n.axis() == Some(Axis::Column) {
                for c in shown {
                    widths(c, w, skip, gap, out);
                }
                return;
            }
            let fixed: f32 = shown.iter().filter_map(|c| if let Some(Size::Px { px }) = c.size { Some(px) } else { None }).sum();
            let weight = |c: &Node| match c.size {
                Some(Size::Weight { weight }) => weight,
                _ => 1.0,
            };
            let total: f32 = shown.iter().filter(|c| !matches!(c.size, Some(Size::Px { .. }))).map(|c| weight(c)).sum::<f32>().max(f32::EPSILON);
            let room = (w - shown.len().saturating_sub(1) as f32 * gap - fixed).max(0.0);
            for c in shown {
                let cw = if let Some(Size::Px { px }) = c.size { px } else { room * weight(c) / total };
                widths(c, cw, skip, gap, out);
            }
        }
    }
}


#[cfg(test)]
#[path = "narrow_tests.rs"]
mod tests;
