//! The narrow window and its sidebar drawer as one explicit state machine (the rule in `docs/architecture.md`; OpenCode's `features/narrow/src/machine.rs` and its
//! `TabsDrawer`, which keep the same events: the trigger, a press outside, Escape, a choice, the viewport crossing the breakpoint).
//!
//! The window is **Wide** (the sidebar is beside the panes and there is no drawer), **Narrow** (a drawer in waiting) or **DrawerOpen**. The drawer cannot be open in a wide
//! window: it is not a flag beside a mode that the two disagree about, there is no such state. [`step`] returns what to do ([`Effect`]): every way the drawer closes hands
//! the keyboard back to the terminal and animates, whoever closed it (the scrim, Escape, the toggle, a choice, the window growing past the breakpoint); the callers used to
//! decide that each for themselves and two of five did not.

use rundr_core::layout::{Axis, Kind, Node, Size};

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

/// The least width a pane gets while panes share the window, **at any window width**: 320 points are about 39 columns of the 13 pt terminal font, where a shell's prompt and an agent's
/// lines still fit. When the floors and the seams of a tab do not fit the room, its panes are shown one at a time under a switcher instead.
pub const PANE_MIN_W: f32 = 320.0;

fn shown<'a>(n: &'a Node, skip: Option<&str>) -> Vec<&'a Node> {
    n.children().iter().filter(|c| !c.hidden && skip != Some(c.id.as_str())).collect()
}

/// The least width `n` needs: a pane its floor, a row its panes' floors and the seams between them, a column the widest of its rows. A child with a fixed size needs at least that; the pane
/// `skip` (the floating one: its card draws it, not the tree) is not there.
pub fn min_width(n: &Node, skip: Option<&str>, gap: f32) -> f32 {
    match &n.kind {
        Kind::Block { .. } => PANE_MIN_W,
        Kind::Stack { .. } => n.active_child().map_or(0.0, |c| min_width(c, skip, gap)),
        Kind::Column { .. } => shown(n, skip).into_iter().map(|c| slot_min(c, Axis::Column, skip, gap)).fold(0.0, f32::max),
        Kind::Row { .. } => {
            let kids = shown(n, skip);
            kids.len().saturating_sub(1) as f32 * gap + kids.into_iter().map(|c| slot_min(c, Axis::Row, skip, gap)).sum::<f32>()
        }
    }
}

/// What the slot of `c` in a container of `axis` must not be narrower than: its own content's floor, and in a row also its own `min` and fixed width.
pub fn slot_min(c: &Node, axis: Axis, skip: Option<&str>, gap: f32) -> f32 {
    let own = min_width(c, skip, gap);
    if axis != Axis::Row {
        return own;
    }
    let fixed = if let Some(Size::Px { px }) = c.size { px } else { 0.0 };
    own.max(c.min.unwrap_or(0.0)).max(fixed)
}

/// The width each pane of `root` gets in `width` points, left to right (`gap` between panes, a divider's width): the weights share what the fixed sizes and the dividers leave, a pane that
/// would get under its floor is held at the floor and the others share what is left (a flex layout's clamp, which is what the window's layout does), a column gives every pane its whole
/// width. The pane `skip` is not there (the floating one: its card draws it, not the tree).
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
        Kind::Column { .. } => {
            for c in shown(n, skip) {
                widths(c, w, skip, gap, out);
            }
        }
        Kind::Row { .. } => {
            let kids = shown(n, skip);
            let mins: Vec<f32> = kids.iter().map(|c| slot_min(c, Axis::Row, skip, gap)).collect();
            let weights: Vec<Option<f32>> = kids
                .iter()
                .map(|c| match c.size {
                    Some(Size::Px { .. }) => None,
                    Some(Size::Weight { weight }) => Some(weight),
                    None => Some(1.0),
                })
                .collect();
            let fixed: f32 = kids.iter().zip(&weights).filter(|(_, w)| w.is_none()).map(|(c, _)| if let Some(Size::Px { px }) = c.size { px } else { 0.0 }).sum();
            let room = (w - kids.len().saturating_sub(1) as f32 * gap - fixed).max(0.0);
            // Hold what falls under its floor at the floor and share the rest among the others, until no one more falls under.
            let mut held = vec![false; kids.len()];
            let mut got = vec![0.0f32; kids.len()];
            loop {
                let free = room - (0..kids.len()).filter(|&i| held[i] && weights[i].is_some()).map(|i| got[i]).sum::<f32>();
                let total: f32 = (0..kids.len()).filter(|&i| !held[i]).filter_map(|i| weights[i]).sum::<f32>().max(f32::EPSILON);
                let mut again = false;
                for i in 0..kids.len() {
                    let Some(weight) = weights[i] else { continue };
                    if held[i] {
                        continue;
                    }
                    got[i] = free * weight / total;
                    if got[i] < mins[i] {
                        got[i] = mins[i];
                        held[i] = true;
                        again = true;
                    }
                }
                if !again {
                    break;
                }
            }
            for (i, c) in kids.into_iter().enumerate() {
                let cw = if let Some(Size::Px { px }) = c.size { px } else { got[i] };
                widths(c, cw, skip, gap, out);
            }
        }
    }
}

#[cfg(test)]
#[path = "narrow_tests.rs"]
mod tests;
