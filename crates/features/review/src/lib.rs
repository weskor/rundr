//! Review, the default mode of the Changes view: the diff drawn on OpenCode's code viewer, the file tree and its filter, notes, threads and the composer under a line, the sources that choose what is read
//! (all changes, one commit, "Since…", the uncommitted changes), the instrument (what has been seen and ticked, the minimap and the ruler), sending a review to the forge and telling the agent.
//!
//! What this crate is: Review's own state ([`View`] for each view: the code view's documents; [`State`] for the window: the text fields, the popovers, the review being sent), its keys, polls and drivers
//! (the loads that read the commits and the working tree), how it is drawn, and its scenes. What it reads is the model (`rundr_change::Change`). What belongs to the window or to another feature
//! (the overlay stack, the request watcher, the agents, the folders of spaces, the menus) is asked through [`ReviewHost`] and the traits of `host` it names.
//!
//! The crate depends on the model, the UI foundation and the vendored OpenCode crates, and on no other feature.

#![forbid(unsafe_code)]

mod poses;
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
pub mod sends;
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
pub mod host;
pub mod scenes;
pub mod state;
#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod split_tests;
#[cfg(test)]
mod ws_jump_tests;
#[cfg(test)]
mod test_views;

use rundr_change::Change;
use rundr_change::host::ChangeHost;
use rundr_kernel::command::{Arg, Command, cmd, internal, opt, req, unkeyed};
use rundr_kernel::registry::Area;
use rundr_ui::story::Registry;
pub use sends::ReviewSends;
pub use host::{OpenSpot, ReviewAgents, ReviewDialogs, ReviewHost, ReviewModes, ReviewRequests, ReviewScenes, ReviewViews, WalkRead};
pub use state::State;

/// The Change view of a host.
pub type CV<H> = Change<<H as ChangeHost>::Views>;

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
    pub use crate::sends::{SendsActs, SendsExt};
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
    pub use crate::{CV, OpenSpot, ReviewHost, ReviewViews, WalkRead};
    pub use rundr_change::host::Place;
    pub use rundr_change::{Change, Views as _};
}

const TO: &[Arg] = &[req("to")];
const MAYBE_TO: &[Arg] = &[opt("to")];
const NAME_VALUE: &[Arg] = &[req("name"), opt("value")];
const SCOPE: &[Arg] = &[req("scope")];
const NONE: &[Arg] = &[];

/// Deleting the note under the cursor, however it is asked (`d d`, the note's menu, the palette): it asks first (`change.note_delete` without `confirmed` opens the confirm about the note
/// `note` names, the cursor's when none is), and what the menu draws in the danger ink is decided by this field.
pub const NOTE_DELETE: Command = internal("change.note_delete", &[opt("confirmed"), opt("note")], "In the Change view: delete the note under the cursor. It asks first; the confirm's Delete passes `confirmed` and the note's id, and refuses when that note is not the cursor's.").destroying();
const MAYBE_RECORD: &[Arg] = &[opt("record")];

/// Lists the feature: its commands (the window keeps `change.open`, `change.close` and `change.mode`, which open, close and switch the view), its scenes and its `look.sh` area.
pub fn register<H: ReviewScenes + rundr_kernel::host::SceneHost>(r: &mut Registry<H>) {
    r.poses_from(poses::POSES);
    r.command(cmd("change.refresh", NONE, "In the Change view: take the newer commits the worktree has got since the view was opened. Coverage and notes carry over for the hunks that are unchanged; it never happens on its own."));
    r.command(NOTE_DELETE);
    r.command(internal("change.unseen", NONE, "In the Change view: show Review with the cursor on the first hunk whose changed lines are not all seen, else the first one not viewed (what the Overview's \"Your review\" line does)."));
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
    r.command(cmd("change.tell_notes", NONE, "In the Change view: send the notes at once, as one message (each as `<path>:<lines>`, the hunk's signature and the note's words): every note not yet sent and every note written to since it was sent. One agent: typed into its terminal, or queued for when it is idle while it works; several: you pick one; none: copied. There is no dialog and the core presses Enter. Needs no \"Tell the agent\" switch and calls no forge. Stamps the notes it typed or queued as sent to an agent; with none new, sends nothing."));
    r.command(cmd("sends.show_changes", MAYBE_RECORD, "Show what changed in the working tree since a note or a question was sent to an agent (the record's id; none: the newest of the selected space that was answered or is going): opens the Changes panel on the source \"Since your note 14:02\", read against the snapshot taken just before the send, at the first changed hunk nearest where the note is. It reads files and git and types nothing."));
    r.command(cmd("sends.show_terminal", MAYBE_RECORD, "Show the terminal of the agent a note or a question was sent to (the record's id; none: the newest of the selected space): the keyboard goes to it. It sends nothing."));
    r.command(cmd("sends.queue", NONE, "Show the messages you queued for the agent that has the keyboard (else the first agent of the selected space that has some), in the order they go: Edit, Send now, Remove, and Alt+Up and Alt+Down to move one. They are typed one at a time, each when the agent is idle; opening the list types nothing."));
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
        scenes: &["change-*", "since-*", "requests-*", "tell-*"],
        stories: &["Review"],
    });
}
