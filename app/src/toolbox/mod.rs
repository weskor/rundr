//! Tools of the window that belong to no one view, each in a module of its own and all reached through the one field `Rundr.toolbox`:
//!
//! - rewind (`rundr_feature_rewind`): the layout debugger (Settings › Developer, `app.rewind`): freezes the window over the last minute of its frames.
//! - the tips (`rundr_feature_tips`): the paced tip cards (at most one a day), an explicit state machine over an injectable clock.
//! - search in files (`rundr_feature_find_files`): "Search in files", the list dialog over one space's folder, on the engine the Changes view's repository search uses too (`rundr_git::find`).
//! - dictation (`rundr_feature_dictation`): hold to talk through the Hex app, where it is installed and running, into the focused terminal or text field.
//!
//! Adapted from OpenCode (Rune): `surfaces/glitch` (the rewind host), `features/tips`, `features/dictation` and `crates/hex-client` (`THIRD_PARTY_NOTICES.md`).

use crate::state::Rundr;
use rune::{KeyEvent, Tx};

pub mod skills;

/// What the tools keep.
#[derive(Default)]
pub struct Toolbox {
    pub rewind: rundr_feature_rewind::Rewinder,
    pub tips: rundr_feature_tips::Tips,
    pub find: rundr_feature_find_files::search::Find,
    pub dictation: rundr_feature_dictation::Dictation,
    pub ports: rundr_feature_ports::Ports,
    pub repositories: rundr_feature_repositories::Repositories,
    pub updates: rundr_feature_updates::Updates,
    /// What the window does about rundr's skills (`skills`).
    pub skills: rundr_skills::wire::Wire,
    /// The story the window shows instead of itself (`--story NAME`, `stories`), by its name; none in a normal window.
    pub story: Option<&'static str>,
}

/// The commands of the tools: `app.rewind`, `files.search` and `app.dictate`.
pub fn run(s: &mut Rundr, name: &str, tx: &mut Tx) -> Result<(), String> {
    match name {
        "app.rewind" => {
            rundr_feature_rewind::toggle(s, tx);
            Ok(())
        }
        "files.search" => rundr_feature_find_files::search::open(s, tx),
        "app.dictate" => {
            rundr_feature_dictation::press(s, tx);
            Ok(())
        }
        "app.update" => {
            rundr_feature_updates::open(s, tx);
            Ok(())
        }
        "repositories.open" => {
            rundr_feature_repositories::toggle(s);
            Ok(())
        }
        "terminal.open-port" => {
            rundr_feature_ports::open_focused(s, tx);
            Ok(())
        }
        _ => Err(format!("unknown command {name:?}")),
    }
}

/// A key before the app's own chords: the open scrubber takes every key; a press of the dictation key is noted (its release ends the recording, and a held key
/// repeating does not press again). `None`: not taken.
pub fn on_key(s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx, in_terminal: bool) -> Option<bool> {
    if let Some(taken) = rundr_feature_rewind::key(s, ev, tx) {
        return Some(taken);
    }
    // Escape while a recording is on throws it away (a key the program or the field would take is theirs again once it is over).
    if ev.key == rune::Key::Escape && rundr_feature_dictation::escape(s) {
        return Some(true);
    }
    rundr_feature_dictation::note_press(s, ev, tx, in_terminal)
}

/// Every poll, cheap: the recorder follows its setting, the tips look at the clock (a few times a minute), a dictation follows what its thread heard. True when
/// something visible changed.
pub fn poll(s: &mut Rundr, tx: &mut Tx) -> bool {
    let rewind = rundr_feature_rewind::apply(s, tx);
    let tips = rundr_feature_tips::poll(s, tx);
    let dictation = rundr_feature_dictation::poll(s, tx);
    rundr_feature_find_files::search::watch(s);
    let updates = rundr_feature_updates::engine::poll(s, s.look.window_active, tx);
    updates | rundr_feature_ports::poll(s, tx) || rundr_feature_repositories::poll(s, tx) || rewind || tips || dictation
}

/// The window is closing: what the tips counted of the time of use is kept.
pub fn quit(s: &mut Rundr) {
    rundr_feature_dictation::quit(s);
    rundr_feature_tips::flush(s);
}

/// The window was hidden or shown again.
pub fn visibility(s: &mut Rundr, shown: bool) {
    s.toolbox.tips.set_shown(shown);
    rundr_feature_ports::visibility(s, shown);
}
