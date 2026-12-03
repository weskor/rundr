//! Review, the default mode of the Changes view: the diff drawn on OpenCode's code viewer, the file tree and its filter, notes, threads and the composer under a line, the sources that choose what is read
//! (all changes, one commit, "Since…", the uncommitted changes), the instrument (what has been seen and ticked, the minimap and the ruler), sending a review to the forge and telling the agent.
//!
//! What this crate is: Review's own state ([`View`] for each view: the code view's documents; [`State`] for the window: the text fields, the popovers, the review being sent), its keys, polls and drivers
//! (the loads that read the commits and the working tree), how it is drawn, and its scenes. What it reads is the model (`rundr_change::Change`). What belongs to the window or to another feature
//! (the overlay stack, the request watcher, the agents, the folders of spaces, the menus) is asked through [`ReviewHost`].
//!
//! The crate depends on the model, the UI foundation and the vendored OpenCode crates, and on no other feature.

#![forbid(unsafe_code)]

pub mod ask;
pub mod askview;
pub mod bridge;
pub mod buffer;
pub mod cards;
pub mod codeview;
pub mod commitpick;
pub mod commits;
pub mod cursor;
pub mod diff;
pub mod discuss;
pub mod filejump;
pub mod files;
pub mod find;
pub mod gate;
pub mod grep;
pub mod kinds;
pub mod layers;
pub mod note;
pub mod options;
pub mod pop;
pub mod refresh;
pub mod review;
pub mod send;
pub mod sendview;
pub mod since;
pub mod source;
pub mod splitview;
pub mod summary;
pub mod tell;
pub mod tellnotes;
pub mod tree;
pub mod treeview;
pub mod uncommitted;
pub mod fence;
pub mod scenes;
pub mod state;

use rundr_change::Change;
use rundr_settings::SettingsHost;
use rundr_ui::dialog::DialogHost;
use opencode_ui::popup::PopupHost;
use rundr_kernel::command::{Arg, cmd, internal, opt, req, unkeyed};
use rundr_kernel::registry::Area;
use rundr_ui::story::Registry;
use rune::Tx;
pub use state::State;

/// What the window keeps beside the model of each view for Review (the code view's documents), and what the model asks of it (`rundr_change::Views`).
pub trait ReviewViews: rundr_change::Views {
    fn review(&self) -> &codeview::State;
    fn review_mut(&mut self) -> &mut codeview::State;
    /// Whether the test seams are honoured (a scene, or the window's own tests): a snapshot's time reads the same on every machine then.
    fn seams_allowed(&self) -> bool;
}

/// Where a right-click in the Changes view is, for the Open in menu: a file's header in the diff (by its number), or a file or folder of the tree (by its path).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenSpot {
    File(usize),
    Path(String),
}

/// The Change view of a host.
pub type CV<H> = Change<<H as ReviewHost>::Views>;

/// What Review asks of the window, besides the settings, the toast and the dialogs. Each method is there for a call site of this crate.
pub trait ReviewHost: SettingsHost + DialogHost + PopupHost + Sized + 'static {
    type Views: ReviewViews;

    /// The window-level state of Review.
    fn review(&self) -> &State;
    fn review_mut(&mut self) -> &mut State;
    /// The Change view of `space` (only for a space on this computer, made when its Changes view is opened), and the whole map of them: a view of a commit takes the place of the range's (see `commits`).
    fn view(&self, space: &str) -> Option<&CV<Self>>;
    fn view_mut(&mut self, space: &str) -> Option<&mut CV<Self>>;
    fn views(&self) -> impl Iterator<Item = (&String, &CV<Self>)>;
    fn views_mut(&mut self) -> impl Iterator<Item = (&String, &mut CV<Self>)>;
    fn views_map(&mut self) -> &mut std::collections::HashMap<String, CV<Self>>;
    /// A view made for a load (`load_id`) as the window makes them: its remembered mode and cursor, its options.
    fn change_fresh_view(&self, load_id: u64) -> CV<Self>;
    /// Counts the loads of Change views: an answer for an older one is dropped.
    fn loads_mut(&mut self) -> &mut u64;
    /// What the sidebar's rows show of the spaces whose view is not open (`rundr_change::Chip`).
    fn chips_mut(&mut self) -> &mut std::collections::HashMap<String, rundr_change::Chip>;

    /// The space whose Change view is in front, and whether a space is on another machine: its repository is not read here.
    fn change_front(&self) -> Option<&str>;
    fn change_is_remote(&self, space: &str) -> bool;
    /// The folder of a space on this computer, and the top of its repository as the request watcher found it.
    fn folder_for(&self, space: &str) -> String;
    fn request_top(&self, space: &str) -> Option<std::path::PathBuf>;
    /// Whether the model of spaces lists `space`, and the window is active (a scene is not).
    fn space_exists(&self, space: &str) -> bool;
    fn window_active(&self) -> bool;
    /// This run is a headless scene (`--scene`): nothing starts a git or a thread that a scene would not wait for.
    fn scene_run(&self) -> bool;
    /// Something floats over the view (an overlay, the header's menu, the notices): the keys and the dwell are not the view's.
    fn window_floats(&self) -> bool;
    

    /// A button runs a command of the table; the cursor and mode of the front view are written into `ui.json`; `settings.json` is written.
    fn run(&mut self, command: &str, args: serde_json::Value, tx: &mut Tx);
    fn change_remember(&mut self, tx: &mut Tx);
    /// The menu of what Open in offers for a place in the Changes view, at the press (or at what the pointer is on).
    fn open_in_menu(&mut self, spot: OpenSpot, at: [f32; 2], tx: &mut Tx);
    fn open_in_menu_at_pointer(&mut self, at: [f32; 2], tx: &mut Tx);
    /// Hands an address from the forge to the system's opener (the caller has decided that it may be opened).
    fn open_url(&mut self, url: &str);
    fn save_ui(&mut self);
    fn write_settings(&mut self);
    /// What `ui.json` keeps of a space's view (whether the tree is shown), its tree's width, and the width the sidebar takes of the window.
    fn change_ui(&self, space: &str) -> Option<&rundr_change::ChangeUi>;
    fn change_ui_mut(&mut self, space: &str) -> &mut rundr_change::ChangeUi;
    fn tree_width(&self) -> f32;
    fn sidebar_taken(&self) -> f32;

    /// The view goes to `mode`, closes, or takes a key (the list of the notes popover has the keys of the view), and the sequencer reads a key.
    fn change_mode(&mut self, mode: rundr_change::Mode, tx: &mut Tx);
    fn close_change(&mut self, tx: &mut Tx);
    fn change_key(&mut self, ev: &rune::KeyEvent, tx: &mut Tx) -> bool;
    fn change_sequence(&mut self, space: &str, ev: &rune::KeyEvent, tx: &mut Tx) -> bool;
    /// What other features show for Review: the Walkthrough's player goes to a step, says which layout it has, where the Read page's cursor is; the Overview scrolls to its discussion, lets go of its cursor and
    /// opens an address from the forge's text.
    fn walk_goto(&mut self, n: usize, tx: &mut Tx);
    fn walk_is_read(&self) -> bool;
    fn read_cursor_line(&self) -> Option<(usize, u32)>;
    fn change_jump_step(&mut self, n: usize, tx: &mut Tx);
    fn goto_discussion(&mut self, space: &str, tx: &mut Tx);
    fn overview_has_cursor(&self, space: &str) -> bool;
    fn clear_overview_cursor(&mut self, space: &str);
    fn change_open_link(&mut self, url: &str, host: &str);

    /// The menus the window draws: a menu under an element, the popup's state.
    fn show_menu(&mut self, menu: opencode_ui::popup::Menu, anchor: &str, tx: &mut Tx, pick: impl FnOnce(&mut Self, Option<&str>, &mut Tx) + 'static);
    /// Runs `work` on a thread of its own, named `name` (git and the forge's CLI are started there); it is given the way back to the window's thread.
    fn spawn(&self, name: &str, work: rundr_ui::post::Work<Self>);

    /// What the request watcher found of the space's request: its details, the sidebar's line, how the last read went; wanting the details read, polling them, reading again.
    fn request_details_of(&self, space: &str) -> Option<&rundr_explain::forge::RequestDetails>;
    fn request_info(&self, space: &str) -> Option<&rundr_explain::forge::RequestInfo>;
    fn request_fetch(&self, space: &str) -> Option<&rundr_change::request::Fetch>;
    fn want_request_details(&mut self, space: &str, unread: bool);
    fn poll_request_details(&mut self);
    fn refresh_requests(&mut self) -> Result<(), String>;
    fn request_viewer(&self, host: &str) -> Option<String>;
    fn request_origin(&self, space: &str) -> Option<rundr_explain::change::Origin>;

    /// The agents of a space and how a text reaches one (typed into its terminal, copied where it has none): Ask and telling the agent about the notes share them with the Files pane.
    fn ask_agents(&self, space: &str) -> Vec<rundr_automations::ask::Agent>;
    fn ask_deliver(&mut self, space: &str, agent: &rundr_automations::ask::Agent, text: String, question: bool, tx: &mut Tx);
    fn ask_deliver_as(&mut self, space: &str, agent: &rundr_automations::ask::Agent, text: String, told: Vec<rundr_automations::ask::Told>, copied: &str, tx: &mut Tx);
    fn ask_unreachable(&mut self, choice: &rundr_automations::ask::Choice, text: String, tx: &mut Tx);
    fn ask_unreachable_as(&mut self, choice: &rundr_automations::ask::Choice, text: String, copied: &str, tx: &mut Tx);
    fn set_main_agent(&mut self, space: &str, agent: &rundr_automations::ask::Agent);
    /// A toast with one button, "Show terminal", for the terminal at `address`.
    fn toast_open(&mut self, title: &str, body: &str, address: Option<String>);
    fn agent_icon(&self, nk: &rune_kit::Kit, name: &str, tint: bool, size: f32, color: rune::Color) -> rune::El;

    /// The dialogs Review opens on the window's overlay stack: the preview of telling the agent about the notes, and the review being sent.
    fn open_tell_notes(&mut self, preview: Box<rundr_change::tellnotes::Preview>);
    fn tell_notes(&self) -> Option<&rundr_change::tellnotes::Preview>;
    fn tell_notes_mut(&mut self) -> Option<&mut rundr_change::tellnotes::Preview>;
    fn finish_tell_notes(&mut self);
    fn cancel_tell_notes(&mut self);
    fn open_send_dialog(&mut self);
    fn finish_send_dialog(&mut self);
    fn cancel_send_dialog(&mut self);

    /// Puts the window in the state of a Review scene (`rundr --scene change-review`).
    /// The code view's documents the fallbacks of a space with no view: the diff's, the whole-file buffer's and the tree's model (the window keeps them beside the views).
    fn code_doc_mut(&mut self, space: &str) -> &mut opencode_code_view::diff::DiffDocState;
    fn file_doc_mut(&mut self, space: &str) -> &mut opencode_code_view::file::CodeDocState;
    fn tree_model_mut(&mut self) -> &mut rundr_change::tree::Model;

    fn scene(&mut self, scene: scenes::Scene);
}

/// The palette of the Changes view: OpenCode's, for the window's appearance. One source of truth for what it draws: `opencode_ui`'s palette and the kit built from it (`opencode_ui::palette::kit`), never the app's
/// own kit for what the view puts on the screen.
pub fn pal<H: rundr_kernel::host::ShellHost>(s: &H) -> &'static opencode_ui::palette::Pal {
    rundr_ui::theme::pal(s.dark())
}

/// The traits whose methods Review's files (and the window that composes it) call: import it with `use rundr_feature_review::prelude::*`.
/// The extension traits whose methods the window calls on its state and on a view (the host traits themselves are the window's to import where it implements them: two features' hosts share method names).
pub mod traits {
    pub use crate::ask::{AskActs, AskExt};
    pub use crate::bridge::{OpenInReviewExt, RestExt};
    pub use crate::buffer::{BufferActs, BufferExt};
    pub use crate::cards::{CardsActs};
    pub use crate::codeview::{CodeviewActs, CodeviewActs2, CodeviewExt};
    pub use crate::commitpick::{CommitpickActs};
    pub use crate::commits::{CommitsActs};
    pub use crate::cursor::{CursorActs, ModExt};
    pub use crate::diff::{DiffActs, DiffExt};
    pub use crate::discuss::{DiscussActs, DiscussExt};
    pub use crate::filejump::{FilejumpActs};
    pub use crate::files::{FilesActs, FilesExt};
    pub use crate::find::{FindActs, FindExt};
    pub use crate::gate::{GateActs};
    pub use crate::kinds::{KindsActs};
    pub use crate::layers::{LayersActs, LayersExt};
    pub use crate::note::{NoteActs, NoteExt};
    pub use crate::options::{OptionsActs, OptionsExt};
    pub use crate::refresh::{RefreshActs};
    pub use crate::review::{ReviewActs};
    pub use crate::send::{SendActs};
    pub use crate::since::{SinceActs, SinceExt};
    pub use crate::splitview::{SplitviewActs};
    pub use crate::summary::{SummaryActs};
    pub use crate::tellnotes::{TellnotesActs};
    pub use crate::tree::{TreeActs, TreeExt};
    pub use crate::uncommitted::{UncommittedActs};
    pub use rundr_change::Views as _;
}

/// Everything the crate's own files use: the traits and the host.
pub mod prelude {
    pub use crate::traits::*;
    pub use crate::ask::{AskActs, AskExt};
    pub use crate::bridge::{OpenInReviewExt, RestExt};
    pub use crate::buffer::{BufferActs, BufferExt};
    pub use crate::cards::{CardsActs};
    pub use crate::codeview::{CodeviewActs, CodeviewActs2, CodeviewExt};
    pub use crate::commitpick::{CommitpickActs};
    pub use crate::commits::{CommitsActs};
    pub use crate::cursor::{CursorActs, ModExt};
    pub use crate::diff::{DiffActs, DiffExt};
    pub use crate::discuss::{DiscussActs, DiscussExt};
    pub use crate::filejump::{FilejumpActs};
    pub use crate::files::{FilesActs, FilesExt};
    pub use crate::find::{FindActs, FindExt};
    pub use crate::gate::{GateActs};
    pub use crate::kinds::{KindsActs};
    pub use crate::layers::{LayersActs, LayersExt};
    pub use crate::note::{NoteActs, NoteExt};
    pub use crate::options::{OptionsActs, OptionsExt};
    pub use crate::refresh::{RefreshActs};
    pub use crate::review::{ReviewActs};
    pub use crate::send::{SendActs};
    pub use crate::since::{SinceActs, SinceExt};
    pub use crate::splitview::{SplitviewActs};
    pub use crate::summary::{SummaryActs};
    pub use crate::tellnotes::{TellnotesActs};
    pub use crate::tree::{TreeActs, TreeExt};
    pub use crate::uncommitted::{UncommittedActs};
    pub use crate::{CV, ReviewHost, ReviewViews};
    pub use rundr_change::{Change, Views as _};
}

const TO: &[Arg] = &[req("to")];
const MAYBE_TO: &[Arg] = &[opt("to")];
const NAME_VALUE: &[Arg] = &[req("name"), opt("value")];
const SCOPE: &[Arg] = &[req("scope")];
const NONE: &[Arg] = &[];

/// Lists the feature: its commands (the window keeps `change.open`, `change.close` and `change.mode`, which open, close and switch the view), its scenes and its `look.sh` area.
pub fn register<H: ReviewHost + rundr_kernel::host::SceneHost>(r: &mut Registry<H>) {
    r.command(cmd("change.refresh", NONE, "In the Change view: take the newer commits the worktree has got since the view was opened. Coverage and notes carry over for the hunks that are unchanged; it never happens on its own."));
    r.command(internal("change.move", TO, "In the Change view: move the cursor (down, up, top, bottom, half-down, half-up, next-hunk, prev-hunk, next-file, prev-file)."));
    r.command(internal("change.search", TO, "In the Change view: search the diff (begin), or go to the next or previous match (next, prev)."));
    r.command(internal("change.expand", NONE, "In the Change view: open what is under the cursor: the collapsed lines of a bar, the code around a hunk, a folded file; on a file's header fold or unfold it."));
    r.command(internal("change.toggle_file", NONE, "In the Change view: fold the file under the cursor, or open it again."));
    r.command(internal("change.mark", SCOPE, "In the Change view: mark the file under the cursor (\"file\") as viewed (every hunk of it that counts is marked and the file folds), or take the mark off when it is viewed already."));
    r.command(cmd("change.discussion", MAYBE_TO, "In the Change view: go to the first thread of the request's discussion that waits for an answer (\"unresolved\", the default; the header's \"N unresolved\" does it): in Review the cursor goes to it under its line, and where none is on a line of the change the overview's Discussion section opens. The discussion is the forge's, shown read-only; nothing here replies, resolves or writes."));
    r.command(internal("change.back", NONE, "In the Change view (the q key): step back: the file picker, the note composer, a panel, an open file, the selection or the search goes first; with none of them, the view's tab closes."));
    r.command(internal("change.peel", NONE, "In the Change view (the Escape key): the same steps as change.back, but with none of them left nothing happens: Escape never closes the Changes tab."));
    r.command(internal("change.select", TO, "In the Change view: start a selection of lines at the cursor (\"start\"; again to let it go), or clear it (\"clear\"). j and k stretch it; the next note is written on it."));
    r.command(internal("change.note", SCOPE, "In the Change view: write a note on the cursor's line or the selection (\"line\"; a line that has a note edits it), on the cursor's hunk (\"hunk\"), edit the note under the cursor (\"edit\") or delete it (\"delete\")."));
    r.command(cmd("change.notes", NONE, "In the Change view: list every note; Enter jumps to one, e edits it, d d deletes it."));
    r.command(cmd("change.ask", NONE, "In the Change view: ask the agent about the selected lines (the cursor's line where none are selected; in the Read layout, the line of an excerpt that has the cursor): a one-line prompt, and Enter types `[rundr] <path>:<lines> (<new|old> side, <source>): <question>` into the space's agent terminal (the agent opens the lines itself; no code is pasted), or copies it where the space has none. Several agents: you pick one. Never presses Enter unless \"Press Enter after it\" is on, and never starts a generation."));
    r.command(cmd("change.files", NONE, "In the Change view: jump to any file of the repository at the head of the change, by fuzzy name."));
    r.command(cmd("change.commits", NONE, "In the Change view: choose what to read, All changes, the uncommitted changes or one commit of the change, from a list (the uncommitted changes with +N \u{2212}M and their file count while the working tree is dirty, \"Working tree clean\" while it is not; each commit with its short id, subject, age, +N \u{2212}M, a tick once every line of a commit that counts is seen), filtered by subject or id. A commit's view is against its first parent, with its own coverage and notes; reading adds up between a commit and All changes by the added lines (removed lines count in All changes only). The uncommitted changes have a session of their own and count toward nothing else."));
    r.command(cmd("change.commit", TO, "In the Change view: show \"next\" (newer) or \"prev\" (older) source, going round through All changes, the commits (from the oldest to the newest) and the uncommitted changes while the working tree is dirty, \"all\", \"worktree\" (what is on disk and not committed: HEAD against the working tree), \"since-stopped\" (the working tree against a snapshot taken when an agent of the space last stopped working) or \"since-look\" (against the snapshot taken when you last closed or left the Changes tab), or one commit by at least 4 characters of its id. The snapshots are copies under rundr's own folder, never anything inside the repository."));
    r.command(cmd("change.tell_notes", NONE, "In the Change view: open the preview of one message made of the notes not yet sent to an agent (each as `<path>:<lines>`, the hunk's signature and the note's words) and, from its button, type it into the space's agent terminal, or copy it where the space has none. Several agents: you pick one. It types nothing itself: only the preview's button does, never presses Enter unless \"Press Enter after it\" is on, needs no \"Tell the agent\" switch and calls no forge. Stamps the notes it typed as sent to an agent."));
    r.command(cmd("change.reload", NONE, "In the Change view: read the uncommitted changes again now (they are read again by themselves while they are shown, unless a note composer, a selection or a panel is open: the sub-bar's \"Changed on disk\" chip, whose popover has Refresh, is this)."));
    r.command(cmd("change.grep", NONE, "In the Change view: search the whole repository at the head of the change (prefix re: for a regular expression)."));
    r.command(cmd("change.summary", NONE, "In the Change view: the closing summary: hunks reviewed, only scrolled past and pending, lines seen, notes, and exporting the notes."));
    r.command(unkeyed("change.send", NONE, "In the Change view: open the preview of a review made of your notes, to be sent to the space's GitLab merge request under your account. It sends nothing itself: only the preview's confirm button sends, and only with Allow sending reviews to GitLab on in Settings. Never approves, merges, replies or resolves. No key is bound to it."));
    r.command(cmd("change.tree", MAYBE_TO, "In the Change view: show the file tree beside the diff or hide it (\"toggle\", the default), or move the keys into it and back (\"focus\"). It follows the file being read; Enter or a press on a file jumps the diff to it."));
    r.command(cmd("change.option", NAME_VALUE, "In the Change view: a Diff option, as the Diff options menu has them. \"whitespace\" hides the changes that are only whitespace or shows them again (value \"on\", \"off\" or \"toggle\", the default): a display filter, so hunk ids, notes and stored coverage do not change, and those lines are outside the totals while it is on. \"tests\" hides the files of kind tests (in the diff and the file tree; a bar at the end says how many, and a jump to one shows it for that visit) or lists them again (the same values): they stay in every total. \"wrap\" wraps long lines inside the text column (the same values). \"layout\" is \"unified\" or \"split\" (old text left, new right; \"toggle\", the default): split needs a diff column of two halves and is drawn unified where there is less, keeping the choice. \"discussion\" shows the request's existing review threads under the lines they are on, read-only, or hides them (the same values as \"whitespace\"; on by default). Each is remembered in settings.json for every Change view."));
    scenes::register(r);
    r.area(Area {
        name: "changes",
        about: "the Changes view: review, tree, overview, discussion, notes, since, summary",
        paths: &["crates/features/review/", "crates/rundr-change/", "app/src/change/", "crates/rundr-explain/", "vendor/opencode/crates/opencode-code-view/"],
        scenes: &["change-*", "since-*", "requests-*"],
        stories: &["Review"],
    });
}
