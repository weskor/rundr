//! The Files pane of a space: its folder as a tree, and the files in it open in tabs, drawn by `opencode-code-view`'s file view and, for the files that have
//! a second look, by a preview (Markdown, a table, a picture). OpenCode's Files panel (`features/files`) in rundr's own structure: the reads are the
//! disk's, not a server's.
//!
//! **It reads and never writes.** Nothing in this module (see `safe`) opens a file for writing, makes, renames or removes one: it lists folders, reads
//! files up to a cap, asks git two read-only questions (`check-ignore`, `status`) and shows the result. A test (`tests::the_pane_reaches_no_write_api`)
//! reads these sources for anything that could write.
//!
//! - It is a tab of the space's strip like the Changes tab ([`FILES_TAB`]), app-local (`Rundr.files`; `Ui.files` in ui.json keeps whether it is open and in
//!   front, the tree's width and what is open in it), never part of the layout the core syncs. One per space: opening it again shows it.
//! - **Tree** (`tree`, `list`): one folder at a time, read when it is opened, on a worker; ignored files left out (the person can show them), dotfiles
//!   left out (ditto), git's letters and a mark on the folders that hold changes (`list::status`: the status the Changes view's uncommitted source reads).
//! - **Files** (`tabs`, `load`): a press of a row opens the file in the preview tab, which the next such open replaces until it is pinned (a double press,
//!   or doing something to it); a file is read once, on a worker, up to [`safe::TEXT_CAP`] (a picture [`safe::IMAGE_CAP`]), and is read again when the
//!   disk changed under it (`fresh`).
//! - **Safety** (`safe`): paths are resolved to real paths and held inside the space's folder; a link that leaves it is shown and opened only after a
//!   question; `/proc`, `/sys`, `/dev`, sockets, devices and pipes are never opened.
//! - **Keys** (`keys`): the Changes grammar's (`rundr_settings::grammar`, the place [`rundr_settings::grammar::Place::Files`]): the same key means the same thing in both.
//!
//! Everything a person sees of it is in `view` and its parts; what it reads of other parts of the app is the space's folder, the settings, the open-in menu
//! and the ask seam of the Changes view.

#![forbid(unsafe_code)]

pub mod ask;
pub mod code;
pub mod command;
pub mod fresh;
pub mod jump;
pub mod keys;
pub mod kind;
pub mod list;
pub mod load;
pub mod menu;
pub mod pass;
pub mod preview;
pub mod safe;
pub mod scenes;
pub mod tabs;
pub mod tree;
pub mod treeview;
pub mod view;

pub use ask::*;
pub use code::*;
pub use command::*;
pub use fresh::*;
pub use jump::*;
pub use keys::*;
pub use load::*;
pub use menu::*;
pub use treeview::*;

#[cfg(test)]
mod safe_tests;


use rundr_automations::ask::{Agent, Choice};
use rundr_kernel::command::{Arg, cmd, opt};
use rundr_kernel::host::SceneHost;
use rundr_kernel::registry::Area;
use rundr_ui::story::Registry;
use rundr_settings::SettingsHost;
use rundr_ui::dialog::DialogHost;
use rundr_ui::mermaid_view::DiagramHost;
use rundr_ui::post::{Work, WorkIf};
use opencode_ui::popup::{Menu, PopupHost};
use rune::{El, ImageCache, TextEdit, Tx};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use tabs::Tabs;
use tree::TreeState;

/// Where a space's folder is, as the window's model says it.
pub struct Location {
    /// The space lives on another machine: this computer cannot read its folder.
    pub remote: bool,
    /// The folder: the space's own, else where its terminal is.
    pub folder: String,
}

/// What the Files pane opens something in: a file at a line, or a folder (what the open-in rows are made for).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenTarget {
    File { path: String, line: Option<u32> },
    Folder { path: String },
}

/// What a menu's pick does: it runs on the window's thread with the window as the feature knows it.
pub type Pick = Box<dyn FnOnce(&mut dyn FilesHost, Option<&str>, &mut Tx)>;

/// What this feature asks of the window, besides the settings ([`SettingsHost`]: the Files switches, the keymap), what a dialog needs ([`DialogHost`]) and what the diagrams of a
/// preview need ([`DiagramHost`]). The state the window owns comes through the accessors; the rest is what only the window knows: the model of spaces, the menus, the open-in
/// rows, the agents of a space, the overlay stack, the worker threads.
pub trait FilesHost: SettingsHost + DialogHost + DiagramHost {
    /// The panes of the spaces that have one open, and what decodes their pictures.
    fn files(&self) -> &Files;

    fn files_mut(&mut self) -> &mut Files;

    /// What `ui.json` keeps of each space's pane: the window saves it ([`FilesHost::save_ui`]).
    fn ui_files(&self) -> &BTreeMap<String, FilesUi>;

    fn ui_files_mut(&mut self) -> &mut BTreeMap<String, FilesUi>;

    /// Writes `ui.json`.
    fn save_ui(&mut self);

    /// The keyboard goes to the pane, or away from it, as the window now shows it.
    fn follow_focus(&mut self, tx: &mut Tx);

    /// The selected space; the space the window shows.
    fn active_space(&self) -> Option<&str>;

    fn set_active_space(&mut self, id: &str);

    /// Where `space`'s folder is; none for an id the model has not.
    fn location(&self, space: &str) -> Option<Location>;

    /// A Changes view of `space` that was in front goes behind (one thing is in front).
    fn put_changes_behind(&mut self, space: &str);

    /// A page, a dialog, a menu is over the panes: they have no keys.
    fn floating_over_panes(&self) -> bool;

    fn window_active(&self) -> bool;

    /// The window is the narrow one (a pane shows the tree or the file, not both).
    fn is_narrow(&self) -> bool;

    /// A scene or a test runs: reads land in the frame that asked for them.
    fn headless(&self) -> bool;

    /// A confirmation dialog: its `title`, the `detail` under it and the `action` its button is called; the button runs `command` with `args`.
    fn confirm(&mut self, title: &str, detail: String, action: &str, command: &str, args: serde_json::Value);

    /// The window's own command, by name (`files.open`, `change.open`).
    fn run_command(&mut self, command: &str, args: serde_json::Value, tx: &mut Tx);

    /// A text field the Changes view's "ask the agent" prompt and this pane's share: only one is in front.
    fn ask_edit(&self) -> &TextEdit;

    fn ask_edit_mut(&mut self) -> &mut TextEdit;

    /// The agents of `space`, most recently focused first, and what typing a text into one of them does (`requests::ask`).
    fn ask_agents(&self, space: &str) -> Vec<Agent>;

    /// "Always use this agent for this workspace": the agent gets the core label `rundr.main=1`, and later sends go to it without asking.
    fn ask_always(&mut self, space: &str, agent: &Agent);

    fn ask_deliver(&mut self, space: &str, agent: &Agent, text: String, question: bool, tx: &mut Tx);

    fn ask_unreachable(&mut self, choice: &Choice, text: String, tx: &mut Tx);

    /// A shipped program's icon (`claude`) at `size`, in `color` when it is a one-colour glyph.
    fn program_icon(&self, name: &str, tint: bool, size: f32, color: rune::Color) -> El;

    /// The link `url` (found in the file `from`) leaves the folder or is not what it says: asks the person first. `odd_scheme`: it is not a web link.
    fn confirm_link(&mut self, url: &str, from: &str, odd_scheme: bool);

    /// Opens a menu at a right press, or under the element keyed `anchor`; the pick runs when a row is chosen or the menu closes.
    fn context_menu(&mut self, menu: Menu, at: [f32; 2], tx: &mut Tx, pick: Pick);

    fn show_menu(&mut self, menu: Menu, anchor: &str, tx: &mut Tx, pick: Pick);

    /// Whether the menu under `anchor` is open.
    fn menu_open_at(&self, anchor: &str) -> bool;

    /// The open-in rows of a menu for `target`, what picking one does (true: it did something), and the head's "Open in editor" (an error toasts why not).
    fn open_in_rows(&mut self, menu: Menu, target: &OpenTarget) -> Menu;

    fn open_in_pick(&mut self, id: &str, target: &OpenTarget, tx: &mut Tx) -> bool;

    fn open_in_editor(&mut self, target: &OpenTarget);

    /// Runs `work` on a thread of its own, named `name`; it is given the way back to the window's thread. The second asks for a frame only if what it landed changed something.
    fn spawn(&self, name: &str, work: Work<dyn FilesHost>);

    fn spawn_check(&self, name: &str, work: WorkIf<dyn FilesHost>);
}

/// What the pane's views are generic over: the window's state, which the drawn menus of `opencode-ui` also ask for (the host trait itself is a trait object's).
pub trait FilesView: FilesHost + PopupHost + 'static {}

impl<T: FilesHost + PopupHost + 'static> FilesView for T {}

/// The id the Files tab has in the tab strip (no id the core makes has a colon).
pub const FILES_TAB: &str = "rundr:files";
/// How often the open files and folders are looked at while the pane is in front and the window is active, in seconds of the window's clock.
pub const POLL: f64 = 2.0;
/// The tree column's default, least and greatest width.
pub const TREE_DEFAULT: f32 = 280.0;
pub const TREE_MIN: f32 = 200.0;
pub const TREE_MAX: f32 = 480.0;

/// What `ui.json` keeps of a space's Files pane.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilesUi {
    /// The pane exists for the space: its tab is in the strip.
    pub open: bool,
    /// It is in front of the panes.
    pub front: bool,
    /// The tree's width, once the person dragged it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree_width: Option<f32>,
    /// The tree was hidden by hand.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tree_hidden: bool,
    /// The folders that are open.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub expanded: Vec<String>,
}

/// Which part of the pane has the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Tree,
    Viewer,
}

/// What a space's Files pane holds while it runs.
pub struct FilesPane {
    /// The space's folder.
    pub root: PathBuf,
    pub tree: TreeState,
    pub tabs: Tabs,
    pub status: list::Status,
    pub focus: Focus,
    pub seq: rundr_settings::seq::Sequencer,
    /// The tree's filter field and the "go to line" field (the find bar's is the code document's own).
    pub filter: TextEdit,
    pub goto: TextEdit,
    pub goto_open: bool,
    /// What `a` asked, while its prompt or its list of agents is open.
    pub ask: Option<rundr_automations::ask::Ask>,
    /// The file jump (`space f`), while it is open: its field and the row that is lit.
    pub jump: Option<jump::Jump>,
    /// The tree's width when its hairline was pressed, while it is dragged.
    pub drag_from: Option<f32>,
    /// When the next look at the disk begins: idle, due, or one out (`pass`).
    pub refresh: pass::State,
    /// The picture stage's measured size, for its fit.
    pub stage: std::rc::Rc<std::cell::Cell<[f32; 2]>>,
    /// In a pane too narrow for the tree beside the file: the tree is shown (over the file) by the tree toggle.
    pub narrow_tree: bool,
}

impl FilesPane {
    pub fn new(root: PathBuf, ui: &FilesUi, s: &rundr_settings::Settings) -> FilesPane {
        let mut tree = TreeState::new(s.files_show_hidden, s.files_show_ignored);
        tree.expanded = ui.expanded.iter().cloned().collect();
        FilesPane {
            root,
            tree,
            tabs: Tabs::default(),
            status: list::Status::default(),
            focus: Focus::Tree,
            seq: Default::default(),
            filter: TextEdit::new(""),
            goto: TextEdit::new(""),
            goto_open: false,
            ask: None,
            jump: None,
            drag_from: None,
            refresh: Default::default(),
            stage: Default::default(),
            narrow_tree: false,
        }
    }
}

/// What the window keeps for every space's pane.
pub struct Files {
    pub panes: HashMap<String, FilesPane>,
    /// Decodes the pictures the pane shows (on rune's own threads).
    pub images: ImageCache,
    /// Jobs run at once on the UI thread instead of on a worker: a scene or a test that wants what a read brings in the frame that asked.
    pub inline: bool,
    /// What a handler that outlives its pane reads: a document and a field to stand in for the ones that are gone.
    pub none: opencode_code_view::CodeDocState,
    pub none_edit: TextEdit,
    pub none_tree: tree::Model,
    /// The zoom a picture handler reads when its tab is gone.
    pub none_zoom: rune_kit::StageZoom,
}

impl Files {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Files {
        Files { panes: HashMap::new(), images: ImageCache::new(Arc::new(wake)), inline: false, none: Default::default(), none_edit: TextEdit::new(""), none_tree: Default::default(), none_zoom: Default::default() }
    }
}

/// The selected space's id, when its Files pane is in front.
pub fn files_front(s: &dyn FilesHost) -> Option<&str> {
    let id = s.active_space()?;
    s.ui_files().get(id).filter(|f| f.open && f.front).map(|_| id)
}

/// Whether the selected space's Files tab is in the strip, in front or behind.
pub fn files_open(s: &dyn FilesHost) -> bool {
    s.active_space().and_then(|id| s.ui_files().get(id)).is_some_and(|f| f.open)
}

/// Whether keys go to the pane: it is in front and nothing floats over it.
pub fn files_has_keys(s: &dyn FilesHost) -> bool {
    !s.floating_over_panes() && files_front(s).is_some_and(|id| s.files().panes.get(id).is_some_and(|p| (p.ask.is_none() || ask::picking(p)) && p.jump.is_none() && !p.goto_open))
}

/// The folder a space's pane lists: the space's own, else where its terminal is. None for a space on another machine, which this computer cannot read.
pub fn files_folder(s: &dyn FilesHost, space: &str) -> Result<PathBuf, String> {
    let location = s.location(space).ok_or_else(|| format!("no space {space:?}"))?;
    if location.remote {
        return Err(REMOTE.to_owned());
    }
    let folder = location.folder;
    let path = PathBuf::from(folder);
    if !path.is_dir() {
        return Err(format!("{} is not a folder on this computer", path.display()));
    }
    Ok(path)
}

/// The window changed what it shows: ui.json says so, and the keyboard goes to the panes or away from them.
pub fn files_state_changed(s: &mut dyn FilesHost, tx: &mut Tx) {
    s.save_ui();
    s.follow_focus(tx);
}

/// Opens the Files pane of `space` (default: the selected one) and brings it in front; with it already open it is shown.
pub fn open_files(s: &mut dyn FilesHost, space: Option<String>, tx: &mut Tx) -> Result<(), String> {
    let id = space.or_else(|| s.active_space().map(str::to_owned)).ok_or("no space to show files for")?;
    let root = files_folder(s, &id)?;
    s.set_active_space(&id);
    let ui = s.ui_files_mut().entry(id.clone()).or_default();
    (ui.open, ui.front) = (true, true);
    // One thing is in front: the Changes view goes behind.
    s.put_changes_behind(&id);
    if !s.files().panes.contains_key(&id) {
        let pane = FilesPane::new(root, &s.ui_files()[&id], s.settings());
        s.files_mut().panes.insert(id.clone(), pane);
        files_start(s, &id, tx);
    } else {
        // Showing it again looks at the disk again.
        files_refresh_soon(s, &id);
    }
    files_state_changed(s, tx);
    Ok(())
}

/// Closes the pane: its tab leaves the strip, and the tab that was shown before it is back. What was open in it is let go.
pub fn close_files(s: &mut dyn FilesHost, tx: &mut Tx) {
    let Some(id) = s.active_space().map(str::to_owned) else { return };
    if let Some(ui) = s.ui_files_mut().get_mut(&id) {
        (ui.open, ui.front) = (false, false);
    }
    s.files_mut().panes.remove(&id);
    files_state_changed(s, tx);
}

/// Shows a real tab instead of the pane; the pane stays open, its tab still in the strip.
pub fn leave_files(s: &mut dyn FilesHost, tx: &mut Tx) {
    let Some(id) = s.active_space().map(str::to_owned) else { return };
    if s.ui_files().get(&id).is_some_and(|f| f.front) {
        if let Some(ui) = s.ui_files_mut().get_mut(&id) {
            ui.front = false;
        }
        if let Some(p) = s.files_mut().panes.get_mut(&id) {
            p.seq.reset();
            p.ask = None;
        }
        files_state_changed(s, tx);
    }
}

/// The tree's open folders are kept in ui.json.
pub fn files_remember(s: &mut dyn FilesHost, space: &str) {
    let Some(pane) = s.files().panes.get(space) else { return };
    let expanded: Vec<String> = pane.tree.expanded.iter().cloned().collect();
    if let Some(ui) = s.ui_files_mut().get_mut(space).filter(|u| u.expanded != expanded) {
        ui.expanded = expanded;
        s.save_ui();
    }
}


/// Why a space on another machine has no Files pane: the folder is not on this computer.
pub const REMOTE: &str = "Files are read on this computer only";

const OPEN: &[Arg] = &[opt("path"), opt("line"), opt("space"), opt("confirmed")];
const PATH: &[Arg] = &[opt("path")];
const LINE: &[Arg] = &[opt("line")];
const MODE: &[Arg] = &[opt("mode")];

/// Lists the pane's commands, palette entries, scenes, story and area in the window's tables.
pub fn register<H: FilesHost + SceneHost + 'static>(r: &mut Registry<H>) {
    r.command(cmd("files.open", OPEN,
        "Open the Files pane of a space (default: the selected one) and bring it in front; with a path (relative to the space's folder, or an absolute one inside it) and optionally a line, open that file in the pane. A link that leaves the folder is asked about first unless confirmed."));
    r.command(cmd("files.close", &[], "Close the Files pane of the selected space: its tab leaves the strip and the tab that was shown before it is back."));
    r.command(cmd("files.jump", &[], "In the Files pane: jump to any file of the folder by fuzzy name (also the files the tree leaves out: ignored ones and dotfiles, when they are shown)."));
    r.command(cmd("files.reload", &[], "In the Files pane: read the shown file again now (a file that changed on disk is read again by itself while the reader is near the top, else the \"Changed on disk\" chip offers it)."));
    r.command(cmd("files.refresh", &[], "In the Files pane: look at the disk again now: the open folders of the tree, git's letters and every open file."));
    r.command(cmd("files.reopen", &[], "In the Files pane: open the tab that was closed last (the last 20 are kept)."));
    r.command(cmd("files.close_tab", PATH, "In the Files pane: close a file's tab (default: the shown one)."));
    r.command(cmd("files.close_others", PATH, "In the Files pane: close every tab but one (default: the shown one)."));
    r.command(cmd("files.preview", MODE, "In the Files pane: show the shown file as \"source\" or as its \"preview\" (Markdown, SVG, a table, a picture); default: the other one."));
    r.command(cmd("files.wrap", &[], "In the Files pane: wrap long lines of the code, or scroll them sideways again."));
    r.command(cmd("files.ignored", &[], "In the Files pane: show the files git ignores in the tree, or leave them out again."));
    r.command(cmd("files.hidden", &[], "In the Files pane: show the dotfiles in the tree, or leave them out again."));
    r.command(cmd("files.open_all_folders", &[], "In the Files pane: open every folder of the tree that is read (a very big tree opens its first folders only)."));
    r.command(cmd("files.close_all_folders", &[], "In the Files pane: close every folder of the tree."));
    r.command(cmd("files.copy_path", LINE, "In the Files pane: copy the shown file's path relative to the folder; with line (true), as path:line of the line the reader is on."));
    r.command(cmd("files.goto", LINE, "In the Files pane: go to a line of the shown file (default: ask for the number)."));
    r.command(cmd("files.find", &[], "In the Files pane: find in the shown file (a preview is shown as source first)."));
    r.command(cmd("files.focus", &[], "In the Files pane: move the keys into the tree and back to the file."));
    r.palette("Open files", "files.open", Some("change.grep"));
    r.palette("Close files", "files.close", Some("files.open"));
    r.palette("Go to file", "files.jump", Some("files.close"));
    r.palette("Reload file", "files.reload", Some("files.jump"));
    r.palette("Refresh files", "files.refresh", Some("files.reload"));
    r.palette("Reopen closed file tab", "files.reopen", Some("files.refresh"));
    r.palette("Close file tab", "files.close_tab", Some("files.reopen"));
    r.palette("Close other file tabs", "files.close_others", Some("files.close_tab"));
    r.palette("Show file as source", "files.preview:source", Some("files.close_others"));
    r.palette("Show file as preview", "files.preview:preview", Some("files.preview:source"));
    r.palette("Wrap lines in file", "files.wrap", Some("files.preview:preview"));
    r.palette("Show ignored files", "files.ignored", Some("files.wrap"));
    r.palette("Show dotfiles", "files.hidden", Some("files.ignored"));
    r.palette("Open all folders", "files.open_all_folders", Some("files.hidden"));
    r.palette("Close all folders", "files.close_all_folders", Some("files.open_all_folders"));
    r.palette("Copy file path", "files.copy_path", Some("files.close_all_folders"));
    r.palette("Copy file path and line", "files.copy_path:true", Some("files.copy_path"));
    r.palette("Go to line", "files.goto", Some("files.copy_path:true"));
    r.palette("Find in file", "files.find", Some("files.goto"));
    r.palette("Focus files tree", "files.focus", Some("files.find"));
    r.scene("files-tree", scenes::tree::<H>);
    r.scene("files-code", scenes::code::<H>);
    r.scene("files-code-wrap", scenes::code_wrap::<H>);
    r.scene("files-find", scenes::find::<H>);
    r.scene("files-goto", scenes::goto::<H>);
    r.scene("files-markdown", scenes::markdown::<H>);
    r.scene("files-markdown-source", scenes::markdown_source::<H>);
    r.scene("files-mermaid", scenes::mermaid::<H>);
    r.scene("files-image", scenes::image::<H>);
    r.scene("files-svg", scenes::svg::<H>);
    r.scene("files-svg-source", scenes::svg_source::<H>);
    r.scene("files-csv", scenes::csv_table::<H>);
    r.scene("files-csv-source", scenes::csv_source::<H>);
    r.scene("files-tsv", scenes::tsv_table::<H>);
    r.scene("files-json", scenes::json_file::<H>);
    r.scene("files-tabs", scenes::tabs::<H>);
    r.scene("files-binary", scenes::binary::<H>);
    r.scene("files-large", scenes::large::<H>);
    r.scene("files-deleted", scenes::deleted::<H>);
    r.scene("files-gone", scenes::gone::<H>);
    r.scene("files-changed", scenes::changed::<H>);
    r.scene("files-loading", scenes::loading::<H>);
    r.scene("files-outside", scenes::outside::<H>);
    r.scene("files-special", scenes::special::<H>);
    r.scene("files-filter", scenes::filter::<H>);
    r.scene("files-ignored", scenes::ignored::<H>);
    r.scene("files-funnel", scenes::funnel::<H>);
    r.scene("files-jump", scenes::jump::<H>);
    r.scene("files-ask", scenes::ask::<H>);
    r.scene("files-tab-menu", scenes::tab_menu::<H>);
    r.scene("files-row-menu", scenes::row_menu::<H>);
    r.scene("files-line-menu", scenes::line_menu::<H>);
    r.scene("files-remote", scenes::remote::<H>);
    r.area(Area { name: "files", about: "The Files pane: the tree, the tabs, every kind of file and its menus", paths: &["crates/features/files/"], scenes: &["files-*"], stories: &[] });
}
