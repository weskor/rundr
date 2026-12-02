//! The scenes of the tools (`tools-*`): fixed states for snapshots and for the tests that drive them. A scene has no core, no Hex and no `rg` that matters: the results of the search
//! dialog here are the engine's own output shape with nothing behind it (`Find::ended`); the live search is `files-tree` with a script that opens the dialog and types.

use super::dictation::{Phase, Presence, Problem};
use super::find_files::{Find, Run};
use super::tips::{self, Tip};
use crate::state::{Overlay, Rundr};
use rundr_explain::find::{Backend, Done, GrepMatch};

/// `scene`'s state, then what the tool's scene adds to it.
fn from(s: &mut Rundr, scene: &str) {
    let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(s);
}

/// The window, recording its frames (Developer: Frame rewind on). A script presses `ctrl-alt-shift-r` after something moved.
pub fn rewind(s: &mut Rundr) {
    from(s, "split");
    s.settings.dev_rewind = true;
}

/// The window with a tip card in the toast stack.
pub fn tip(s: &mut Rundr) {
    from(s, "split");
    tips::force(s, Tip::SearchFiles);
}

/// The tip that has no button of its own.
pub fn tip_plain(s: &mut Rundr) {
    from(s, "split");
    tips::force(s, Tip::SpaceMenu);
}

/// A tip card over a window whose agents list overflows (its scroller holds the 8 pt strip): what the narrow drawer's idle checks open and close again.
pub fn tip_long(s: &mut Rundr) {
    from(s, "agents-long");
    tips::force(s, Tip::SearchFiles);
}

fn hit(path: &str, line: u32, text: &str, needle: &str) -> GrepMatch {
    let at = text.to_lowercase().find(&needle.to_lowercase()).unwrap_or(0);
    let word = at..at + needle.len();
    GrepMatch { path: path.to_owned(), line, col: at as u32 + 1, text: text.to_owned(), spans: vec![word] }
}

fn hits() -> Vec<GrepMatch> {
    vec![
        hit("src/parse.rs", 4, "/// Reads `key = value` lines; blank lines and `#` marks are skipped, and the notes of a line with no `=` say what is wrong with it.", "notes"),
        hit("src/main.rs", 9, "    // notes in the settings file are skipped", "notes"),
        hit("src/main.rs", 21, "        Err(why) => eprintln!(\"no notes in {path}: {why}\"),", "notes"),
        hit("README.md", 3, "A small project to read in the **Files** pane. The [architecture notes](docs/architecture.md) say how the parts fit.", "notes"),
        hit("docs/architecture.md", 12, "See also [the notes](notes.md).", "notes"),
        hit("docs/notes.md", 1, "# Notes", "notes"),
    ]
}

fn done(backend: Backend, truncated: bool) -> Run {
    Run::Done(Done { backend, truncated, timed_out: false, cancelled: false })
}

/// The files pane's folder of the scene's space.
fn dialog(s: &mut Rundr, query: &str, hits: Vec<GrepMatch>, run: Run) {
    from(s, "files-tree");
    let space = s.model.active.clone().unwrap_or_default();
    let root = s.files_folder(&space).unwrap_or_default();
    s.toolbox.find = Find::ended(&space, root, query, hits, run);
    s.overlays.push(Overlay::FindFiles);
}

/// Results of a finished search: grouped by file, ranked, the words lit.
pub fn find(s: &mut Rundr) {
    dialog(s, "notes", hits(), done(Backend::Rg, false));
}

/// The same, searched by the built-in matcher (no `rg`), with a switch on.
pub fn find_builtin(s: &mut Rundr) {
    dialog(s, "notes", hits(), done(Backend::Builtin, false));
    s.toolbox.find.case = true;
    s.toolbox.find.word = true;
}

/// Nothing typed yet.
pub fn find_empty(s: &mut Rundr) {
    dialog(s, "", Vec::new(), Run::Idle);
}

/// Searching: some matches in, more coming.
pub fn find_searching(s: &mut Rundr) {
    dialog(s, "notes", hits().into_iter().take(2).collect(), Run::Searching);
}

/// Nothing found.
pub fn find_none(s: &mut Rundr) {
    dialog(s, "zebra", Vec::new(), done(Backend::Rg, false));
}

/// The search stopped at its limit.
pub fn find_cut(s: &mut Rundr) {
    dialog(s, "notes", hits(), done(Backend::Rg, true));
}

/// A pattern that is not a regular expression.
pub fn find_failed(s: &mut Rundr) {
    dialog(s, "(", Vec::new(), Run::Failed("unclosed group".to_owned()));
    s.toolbox.find.regex = true;
}

/// A space on another machine: nothing to search, and why.
pub fn find_remote(s: &mut Rundr) {
    dialog(s, "notes", Vec::new(), Run::Refused(crate::files::REMOTE.to_owned()));
}

/// The window with dictation on and Hex running; the machine is put in `phase`.
fn dictating(s: &mut Rundr, phase: Phase) {
    from(s, "split");
    s.settings.dictation = true;
    s.toolbox.dictation.pin(Presence::Running);
    s.toolbox.dictation.force(phase);
}

pub fn dictation_idle(s: &mut Rundr) {
    dictating(s, Phase::Idle);
}

pub fn dictation_listening(s: &mut Rundr) {
    dictating(s, Phase::Listening { attempt: 1, ready: true, hold: None });
}

pub fn dictation_transcribing(s: &mut Rundr) {
    dictating(s, Phase::Transcribing { attempt: 1, stopped: 0.0 });
}

pub fn dictation_failed(s: &mut Rundr) {
    dictating(s, Phase::Failed(Problem::of(super::dictation::hex::NOT_RUNNING)));
}

/// Hex is not on this computer: no mic.
pub fn dictation_missing(s: &mut Rundr) {
    dictating(s, Phase::Idle);
    s.toolbox.dictation.pin(Presence::Missing);
}
