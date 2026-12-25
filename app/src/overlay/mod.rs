//! The driver of the overlay machine (`machine`): opening, closing and the window's turn. Each call builds an [`Event`], hands it to the state and does what comes back;
//! the keyboard is given back in [`Rundr::overlays_turn`], which the window's poll runs (a close hook has no `Tx` of its own).

pub mod machine;

use crate::change::host::SINK;
use crate::state::{Overlay, Rundr};
use machine::{Back, Effect, Event, How, Kind};
use rune::Tx;

impl Rundr {
    /// Opens an overlay on top. One that does not stack (everything but a question) takes the place of the one of its kind.
    pub fn open_overlay(&mut self, overlay: Overlay) {
        self.overlay_event(Event::Open(overlay));
    }

    /// Escape, the cross or a press outside a dialog that has no owner of its own to ask: the overlay on top closes and nothing was done.
    pub fn close_overlay(&mut self) {
        self.overlay_event(Event::Dismiss);
    }

    /// The overlay of `kind` closes and nothing was done (its Cancel, Escape, the cross, a press outside): the keyboard goes back to where it was.
    pub fn cancel_overlay(&mut self, kind: Kind) {
        self.close_overlay_as(kind, How::Cancelled);
    }

    /// The overlay of `kind` closes because its work is done or it has nothing left to show (a command ran, a send ended, its terminal went): where the keyboard goes
    /// is for that work to say.
    pub fn finish_overlay(&mut self, kind: Kind) {
        self.close_overlay_as(kind, How::Done);
    }

    pub fn close_overlay_as(&mut self, kind: Kind, how: How) {
        self.overlay_event(Event::Close { kind, how });
    }

    /// The peek of the terminal `address` closes because the terminal has gone or has become a tab (a peek of another terminal stays).
    pub fn finish_peek(&mut self, address: &str) {
        if self.over.overlays.iter().any(|o| matches!(o, Overlay::Peek { address: a } if a == address)) {
            self.finish_overlay(Kind::Peek);
        }
    }

    /// A drawn menu's pick has run: what it opened goes back to where the menu left the keyboard (`back`: the root for a menu on a trigger that takes no key, where
    /// the keyboard was for a menu at a right-click), not to the menu's own row, which is gone by then.
    pub fn overlays_opened_from(&mut self, back: Back) {
        self.overlay_event(Event::From(back));
    }

    fn overlay_event(&mut self, event: Event) {
        for effect in self.over.overlays.send(event) {
            if effect == Effect::ResetHelp {
                self.over.help_search = rune::TextEdit::new("");
            }
        }
    }

    /// What the last view build found: the controls an overlay would return the keyboard to that are not in the window. The next turn hears of them.
    pub fn overlay_openers_missing(&self, keys: Vec<String>) {
        *self.over.gone.borrow_mut() = keys;
    }

    /// The window's turn (every poll): the overlays opened since the last one learn what held the keyboard, and one that closed without doing anything gives it back.
    /// True when the keyboard was moved.
    pub fn overlays_turn(&mut self, tx: &mut Tx) -> bool {
        if self.over.drawn.take() {
            self.over.overlays.send(Event::Drawn);
        }
        for key in self.over.gone.take() {
            self.over.overlays.send(Event::Gone(key));
        }
        if !self.over.overlays.wants_turn() {
            return false;
        }
        let focused = tx.focused().map(str::to_owned);
        let mut moved = false;
        for effect in self.over.overlays.send(Event::Turn { focused }) {
            match effect {
                Effect::Return(key) => tx.return_focus(key, false),
                Effect::Blur => tx.blur(),
                Effect::Root => tx.focus(SINK, false),
                // Only the help's opening asks for this, and it is done when it opens.
                Effect::ResetHelp => continue,
            }
            moved = true;
        }
        moved
    }
}

#[cfg(test)]
#[path = "focus_tests.rs"]
mod focus_tests;
