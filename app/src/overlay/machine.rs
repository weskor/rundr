//! The window's overlays as one explicit state machine: the machine is `rundr_core::overlays` (what is open, in what order, and who gets the keyboard when each closes); this is
//! it over the window's [`Overlay`]. The table test of the machine is here, over the real overlays.

use crate::state::Overlay;

pub use rundr_core::overlays::{Back, Effect, How, Kind, opener_of};
#[cfg(test)]
pub use rundr_core::overlays::{Left, SINK, step};

pub type State = rundr_core::overlays::State<Overlay>;
pub type Event = rundr_core::overlays::Event<Overlay>;
#[cfg(test)]
pub type Layer = rundr_core::overlays::Layer<Overlay>;

impl Overlay {
    pub fn kind(&self) -> Kind {
        match self {
            Overlay::Palette => Kind::Palette,
            Overlay::Help => Kind::Help,
            Overlay::Machines => Kind::Machines,
            Overlay::AddMachine => Kind::AddMachine,
            Overlay::Confirm { .. } => Kind::Confirm,
            Overlay::Prompt { .. } => Kind::Prompt,
            Overlay::Peek { .. } => Kind::Peek,
            Overlay::Instructions { .. } => Kind::Instructions,
            Overlay::SendReview => Kind::SendReview,
            Overlay::PasteGuard => Kind::PasteGuard,
            Overlay::LinkConfirm => Kind::LinkConfirm,
            Overlay::NewWorktree => Kind::NewWorktree,
            Overlay::TellNotes(_) => Kind::TellNotes,
            Overlay::FindFiles => Kind::FindFiles,
            Overlay::SendRefused => Kind::SendRefused,
            Overlay::HeldEdit => Kind::HeldEdit,
            Overlay::Queue => Kind::Queue,
            Overlay::WhyTerminal => Kind::WhyTerminal,
        }
    }
}

impl From<&Overlay> for Kind {
    fn from(overlay: &Overlay) -> Kind {
        overlay.kind()
    }
}

/// The preview of "Send notes to the agent" that is open, to edit what its box says.
pub trait TellNotes {
    fn tell_notes_mut(&mut self) -> Option<&mut rundr_change::tellnotes::Preview>;
}

impl TellNotes for State {
    fn tell_notes_mut(&mut self) -> Option<&mut rundr_change::tellnotes::Preview> {
        self.layers_mut().rev().find_map(|l| if let Overlay::TellNotes(p) = &mut l.overlay { Some(&mut **p) } else { None })
    }
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
