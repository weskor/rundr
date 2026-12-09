//! What the person's paste and a link in terminal text may do before they reach anything, and the find bar over a terminal. The paste rule, the paste and link questions
//! ([`guard`]), a pasted picture's way to a program ([`pasted`]) and the bar ([`find`]) are here; the terminals, the overlay stack and the keyboard are the window's, through [`SafetyHost`].

#![forbid(unsafe_code)]

pub mod find;
pub mod guard;
pub mod pasted;

pub use find::*;
pub use guard::*;
pub use pasted::paste_image;

use rundr_settings::SettingsHost;
use rundr_term::Terminal;
use rundr_ui::dialog::DialogHost;
use rune::Tx;

/// Which of the two questions the window's overlay stack holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Paste,
    Link,
}

/// What the paste guard and the link question hold while they are open, and the find bar's own.
#[derive(Default)]
pub struct Safety {
    pub paste: Option<PendingPaste>,
    pub link: Option<PendingLink>,
    pub find: Find,
}

/// What this feature asks of the window: its state, the terminals it pastes into and finds in, the overlay stack the questions are on, and the keyboard.
pub trait SafetyHost: SettingsHost + DialogHost {
    fn safety(&self) -> &Safety;

    fn safety_mut(&mut self) -> &mut Safety;

    /// The terminal of the slot `key`, if the window has one.
    fn term(&self, key: &str) -> Option<&Terminal>;

    /// The slot of the terminal that has the keyboard (a peek's included).
    fn keyboard_key(&self) -> Option<String>;

    /// Types `text` into the terminal as a paste (bracketed when the program asked for that): what a paste that passed the rule ends in.
    fn paste_into(&mut self, key: &str, text: &str);

    /// Whether `address` is a terminal the core lists as live.
    fn is_live(&self, address: &str) -> bool;

    /// Peeks at the terminal at `address` (an overlay).
    fn peek(&mut self, address: &str);

    /// Puts a question on the window's overlay stack; takes it off as cancelled (Escape, the cross, a press outside, Cancel) or as answered (the button).
    fn open_gate(&mut self, gate: Gate);

    fn cancel_gate(&mut self, gate: Gate);

    fn finish_gate(&mut self, gate: Gate);

    /// The keyboard goes back to the terminal it was in.
    fn focus_element(&mut self, tx: &mut Tx);
}
