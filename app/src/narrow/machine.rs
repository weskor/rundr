//! The narrow window and its sidebar drawer as one explicit state machine (the rule in `docs/architecture.md`; OpenCode's `features/narrow/src/machine.rs` and its
//! `TabsDrawer`, which keep the same events: the trigger, a press outside, Escape, a choice, the viewport crossing the breakpoint).
//!
//! The window is **Wide** (the sidebar is beside the panes and there is no drawer), **Narrow** (a drawer in waiting) or **DrawerOpen**. The drawer cannot be open in a wide
//! window: it is not a flag beside a mode that the two disagree about, there is no such state. [`step`] returns what to do ([`Effect`]): every way the drawer closes hands
//! the keyboard back to the terminal and animates, whoever closed it (the scrim, Escape, the toggle, a choice, the window growing past the breakpoint); the callers used to
//! decide that each for themselves and two of five did not.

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

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
