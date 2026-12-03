//! The scenes of Search in files (`tools-find*`) and its story: fixed states for snapshots and for the tests that drive them. A scene has no core and no `rg` that matters: the
//! results of the dialog here are the engine's own output shape with nothing behind it (`Find::ended`); the live search is `files-tree` with a script that opens the dialog and types.

use crate::FindFilesHost;
use crate::search::{Find, Run};
use rundr_explain::find::{Backend, Done, GrepMatch};
use rundr_kernel::host::SceneHost;
use rundr_ui::story::Ctx;
use rune::{El, el};

/// What a scene of the dialog needs of the window.
pub trait Scene: FindFilesHost + SceneHost {}

impl<T: FindFilesHost + SceneHost> Scene for T {}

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
fn dialog<H: Scene>(s: &mut H, query: &str, hits: Vec<GrepMatch>, run: Run) {
    s.scene_from("files-tree");
    let space = s.active_space().unwrap_or_default();
    let root = s.space_folder(&space).unwrap_or_default();
    *s.find_mut() = Find::ended(&space, root, query, hits, run);
    s.find_overlay_open();
}

/// Results of a finished search: grouped by file, ranked, the words lit.
pub fn find<H: Scene>(s: &mut H) {
    dialog(s, "notes", hits(), done(Backend::Rg, false));
}

/// The same, searched by the built-in matcher (no `rg`), with a switch on.
pub fn find_builtin<H: Scene>(s: &mut H) {
    dialog(s, "notes", hits(), done(Backend::Builtin, false));
    s.find_mut().case = true;
    s.find_mut().word = true;
}

/// Nothing typed yet.
pub fn find_empty<H: Scene>(s: &mut H) {
    dialog(s, "", Vec::new(), Run::Idle);
}

/// Searching: some matches in, more coming.
pub fn find_searching<H: Scene>(s: &mut H) {
    dialog(s, "notes", hits().into_iter().take(2).collect(), Run::Searching);
}

/// Nothing found.
pub fn find_none<H: Scene>(s: &mut H) {
    dialog(s, "zebra", Vec::new(), done(Backend::Rg, false));
}

/// The search stopped at its limit.
pub fn find_cut<H: Scene>(s: &mut H) {
    dialog(s, "notes", hits(), done(Backend::Rg, true));
}

/// A pattern that is not a regular expression.
pub fn find_failed<H: Scene>(s: &mut H) {
    dialog(s, "(", Vec::new(), Run::Failed("unclosed group".to_owned()));
    s.find_mut().regex = true;
}

/// A space on another machine: nothing to search, and why.
pub fn find_remote<H: Scene>(s: &mut H) {
    dialog(s, "notes", Vec::new(), Run::Refused("Files are read on this computer only".to_owned()));
}

fn story_hit(path: &str, line: u32, text: &str, needle: &str) -> GrepMatch {
    let at = text.find(needle).unwrap_or(0);
    let word = at..at + needle.len();
    GrepMatch { path: path.to_owned(), line, col: at as u32 + 1, text: text.to_owned(), spans: vec![word] }
}

/// The story's state: a finished search over the repository.
pub fn open_find<H: Scene>(s: &mut H) {
    let hits = vec![
        story_hit("crates/rundr-explain/src/find.rs", 41, "pub struct GrepOptions {", "Grep"),
        story_hit("crates/rundr-explain/src/find.rs", 168, "    pub fn grep(repo: &Path, head: &Sha, query: &str, opts: GrepOptions)", "grep"),
        story_hit("crates/rundr-explain/src/find.rs", 196, "    pub fn grep_worktree(repo: &Path, query: &str, opts: GrepOptions)", "grep"),
        story_hit("app/src/change/files.rs", 262, "    pub fn change_grep_open(&mut self, n: usize, tx: &mut Tx) {", "grep"),
        story_hit("app/src/change/grep.rs", 3, "//! The repository search (`space g`, the command `change.grep`, `Panel::Grep`)", "grep"),
        story_hit("README.md", 88, "The Changes view has a repository grep: `space g`.", "grep"),
    ];
    let done = Done { backend: Backend::Rg, truncated: false, timed_out: false, cancelled: false };
    *s.find_mut() = Find::ended("rundr", "/home/dev/rundr".into(), "grep", hits, Run::Done(done));
    s.find_mut().case = false;
    s.find_overlay_open();
}

/// The dialog, in the story's window.
pub fn find_in_files<H: FindFilesHost + 'static>(ctx: &Ctx<H>, layer: &mut Vec<El>) -> El {
    crate::view::dialog(ctx.s, ctx.k, layer);
    el().key("story-find").size(1.0, 1.0)
}
