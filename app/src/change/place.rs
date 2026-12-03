//! Where a key is pressed: the grammar's place (`rundr_settings::grammar::Place`) of a view in a mode.

use super::Mode;
use rundr_settings::grammar::Place;

/// Where a key is pressed in a view in `mode`, with the Read layout (`read`) or the Play one.
pub fn of(mode: Mode, read: bool) -> Place {
    match mode {
        Mode::Review => Place::Review,
        Mode::Walkthrough if read => Place::Read,
        Mode::Walkthrough => Place::Play,
        Mode::Overview => Place::Overview,
    }
}
