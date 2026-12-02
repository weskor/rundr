//! Tools of the window that belong to no one view, each in a module of its own and all reached through the one field `Rundr.toolbox`:
//!
//! - [`rewind`]: the layout debugger (Settings › Developer, `app.rewind`): freezes the window over the last minute of its frames.
//! - [`tips`]: the paced tip cards (at most one a day), an explicit state machine over an injectable clock.
//! - [`find_files`], `find_view`: "Search in files", the list dialog over one space's folder, on the engine the Changes view's repository search uses too (`rundr_explain::find`).
//! - [`dictation`]: hold to talk through the Hex app, where it is installed and running, into the focused terminal or text field.
//! - [`scenes`]: the scenes of these four (`tools-*`).
//!
//! Adapted from OpenCode (Rune): `surfaces/glitch` (the rewind host), `features/tips`, `features/dictation` and `crates/hex-client` (`THIRD_PARTY_NOTICES.md`).

pub mod clock;
pub mod dictation;
pub mod find_files;
pub mod find_view;
pub mod rewind;
pub mod scenes;
#[cfg(test)]
mod scenes_tests;
#[cfg(test)]
mod shell_tests;
pub mod tips;

use crate::state::Rundr;
use rune::{KeyEvent, Tx};

/// What the tools keep.
#[derive(Default)]
pub struct Toolbox {
    pub rewind: rewind::Rewinder,
    pub tips: tips::Tips,
    pub find: find_files::Find,
    pub dictation: dictation::Dictation,
    /// The story the window shows instead of itself (`--story NAME`, `stories`), by its name; none in a normal window.
    pub story: Option<&'static str>,
}

/// The commands of the tools: `app.rewind`, `files.search` and `app.dictate`.
pub fn run(s: &mut Rundr, name: &str, tx: &mut Tx) -> Result<(), String> {
    match name {
        "app.rewind" => {
            rewind::toggle(s, tx);
            Ok(())
        }
        "files.search" => find_files::open(s, tx),
        "app.dictate" => {
            dictation::press(s, tx);
            Ok(())
        }
        _ => Err(format!("unknown command {name:?}")),
    }
}

/// A key before the app's own chords: the open scrubber takes every key; a press of the dictation key is noted (its release ends the recording, and a held key
/// repeating does not press again). `None`: not taken.
pub fn on_key(s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx, in_terminal: bool) -> Option<bool> {
    if let Some(taken) = rewind::key(s, ev, tx) {
        return Some(taken);
    }
    // Escape while a recording is on throws it away (a key the program or the field would take is theirs again once it is over).
    if ev.key == rune::Key::Escape && dictation::escape(s) {
        return Some(true);
    }
    dictation::note_press(s, ev, tx, in_terminal)
}

/// Every poll, cheap: the recorder follows its setting, the tips look at the clock (a few times a minute), a dictation follows what its thread heard. True when
/// something visible changed.
pub fn poll(s: &mut Rundr, tx: &mut Tx) -> bool {
    let rewind = rewind::apply(s, tx);
    let tips = tips::poll(s, tx);
    let dictation = dictation::poll(s, tx);
    find_files::watch(s);
    rewind || tips || dictation
}

/// The window is closing: what the tips counted of the time of use is kept.
pub fn quit(s: &mut Rundr) {
    tips::flush(s);
}

/// The window was hidden or shown again.
pub fn visibility(s: &mut Rundr, shown: bool) {
    s.toolbox.tips.set_shown(shown);
}
