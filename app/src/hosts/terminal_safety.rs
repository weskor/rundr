//! The terminal's paste and link questions and its find bar, in the window: the feature's host (`rundr_feature_terminal_safety::SafetyHost`) on the state. The rule, the two
//! questions and the bar are the feature's (`crates/features/terminal-safety`); the terminals, the overlay stack and the keyboard are the window's.

use crate::overlay::machine::Kind;
use crate::state::{Overlay, Rundr};
use rundr_feature_terminal_safety::{Gate, Safety, SafetyHost};
use rundr_term::Terminal;
use rune::Tx;

fn kind(gate: Gate) -> Kind {
    match gate {
        Gate::Paste => Kind::PasteGuard,
        Gate::Link => Kind::LinkConfirm,
    }
}

impl SafetyHost for Rundr {
    fn safety(&self) -> &Safety {
        &self.safety
    }

    fn safety_mut(&mut self) -> &mut Safety {
        &mut self.safety
    }

    fn term(&self, key: &str) -> Option<&Terminal> {
        self.panes.terms.get(key).map(|slot| &slot.term)
    }

    fn keyboard_key(&self) -> Option<String> {
        Rundr::keyboard_key(self)
    }

    fn paste_into(&mut self, key: &str, text: &str) {
        Rundr::paste_into(self, key, text);
    }

    fn is_live(&self, address: &str) -> bool {
        self.known.live.contains_key(address)
    }

    fn peek(&mut self, address: &str) {
        self.open_overlay(Overlay::Peek { address: address.to_owned() });
    }

    fn open_gate(&mut self, gate: Gate) {
        self.open_overlay(match gate {
            Gate::Paste => Overlay::PasteGuard,
            Gate::Link => Overlay::LinkConfirm,
        });
    }

    fn cancel_gate(&mut self, gate: Gate) {
        self.cancel_overlay(kind(gate));
    }

    fn finish_gate(&mut self, gate: Gate) {
        self.finish_overlay(kind(gate));
    }

    fn focus_element(&mut self, tx: &mut Tx) {
        Rundr::focus_element(self, tx);
    }
}
