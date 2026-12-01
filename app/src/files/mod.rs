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
//! - **Keys** (`keys`): the Changes grammar's (`change::grammar`, the place [`crate::change::grammar::Place::Files`]): the same key means the same thing in both.
//!
//! Everything a person sees of it is in `view` and its parts; what it reads of other parts of the app is the space's folder, the settings, the open-in menu
//! and the ask seam of the Changes view.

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
pub mod preview;
pub mod safe;
pub mod tabs;
pub mod tree;
pub mod treeview;
pub mod view;

#[cfg(test)]
mod tests;

use crate::state::Rundr;
use rune::{ImageCache, TextEdit, Tx};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tabs::Tabs;
use tree::TreeState;

/// The id the Files tab has in the tab strip (no id the core makes has a colon).
pub const FILES_TAB: &str = "rundr:files";
/// How often the open files and folders are looked at while the pane is in front and the window is active, in seconds of the window's clock.
pub const POLL: f64 = 2.0;
/// The pane's width under which the tree and the file are not side by side: the tree is the whole body until a file is open, and a tree toggle shows it again.
pub const NARROW: f32 = 640.0;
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
    pub seq: crate::change::keys::Sequencer,
    /// The tree's filter field and the "go to line" field (the find bar's is the code document's own).
    pub filter: TextEdit,
    pub goto: TextEdit,
    pub goto_open: bool,
    /// What `a` asked, while its prompt or its list of agents is open.
    pub ask: Option<crate::change::ask::Ask>,
    /// The file jump (`space f`), while it is open: its field and the row that is lit.
    pub jump: Option<jump::Jump>,
    /// The tree's width when its hairline was pressed, while it is dragged.
    pub drag_from: Option<f32>,
    /// The looks at the disk: when one is due, when the last began, whether one is out.
    pub refresh: fresh::Refresh,
    /// The picture stage's measured size, for its fit.
    pub stage: std::rc::Rc<std::cell::Cell<[f32; 2]>>,
    /// In a pane too narrow for the tree beside the file: the tree is shown (over the file) by the tree toggle.
    pub narrow_tree: bool,
}

impl FilesPane {
    pub fn new(root: PathBuf, ui: &FilesUi, s: &crate::settings::Settings) -> FilesPane {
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

impl Rundr {
    /// The selected space's id, when its Files pane is in front.
    pub fn files_front(&self) -> Option<&str> {
        let id = self.model.active.as_deref()?;
        self.ui.files.get(id).filter(|f| f.open && f.front).map(|_| id)
    }

    /// Whether the selected space's Files tab is in the strip, in front or behind.
    pub fn files_open(&self) -> bool {
        self.model.active.as_deref().and_then(|id| self.ui.files.get(id)).is_some_and(|f| f.open)
    }

    /// Whether keys go to the pane: it is in front and nothing floats over it.
    pub fn files_has_keys(&self) -> bool {
        !self.page.open && self.overlays.is_empty() && !self.next_menu_open() && self.files_front().is_some_and(|id| self.files.panes.get(id).is_some_and(|p| (p.ask.is_none() || ask::picking(p)) && p.jump.is_none() && !p.goto_open))
    }

    /// The folder a space's pane lists: the space's own, else where its terminal is. None for a space on another machine, which this computer cannot read.
    pub fn files_folder(&self, space: &str) -> Result<PathBuf, String> {
        if self.change_is_remote(space) {
            return Err(REMOTE.to_owned());
        }
        let sp = self.model.space(space).ok_or_else(|| format!("no space {space:?}"))?;
        let folder = if sp.folder.is_empty() { self.folder_for(space) } else { sp.folder.clone() };
        let path = PathBuf::from(folder);
        if !path.is_dir() {
            return Err(format!("{} is not a folder on this computer", path.display()));
        }
        Ok(path)
    }

    /// The window changed what it shows: ui.json says so, and the keyboard goes to the panes or away from them.
    pub fn files_state_changed(&mut self, tx: &mut Tx) {
        self.save_ui();
        self.follow_focus(tx);
    }

    /// Opens the Files pane of `space` (default: the selected one) and brings it in front; with it already open it is shown.
    pub fn open_files(&mut self, space: Option<String>, tx: &mut Tx) -> Result<(), String> {
        let id = space.or_else(|| self.model.active.clone()).ok_or("no space to show files for")?;
        let root = self.files_folder(&id)?;
        self.model.active = Some(id.clone());
        let ui = self.ui.files.entry(id.clone()).or_default();
        (ui.open, ui.front) = (true, true);
        // One thing is in front: the Changes view goes behind.
        if let Some(c) = self.ui.change.get_mut(&id) {
            c.front = false;
        }
        if !self.files.panes.contains_key(&id) {
            let pane = FilesPane::new(root, &self.ui.files[&id], &self.settings);
            self.files.panes.insert(id.clone(), pane);
            self.files_start(&id, tx);
        } else {
            // Showing it again looks at the disk again.
            self.files_refresh_soon(&id);
        }
        self.files_state_changed(tx);
        Ok(())
    }

    /// Closes the pane: its tab leaves the strip, and the tab that was shown before it is back. What was open in it is let go.
    pub fn close_files(&mut self, tx: &mut Tx) {
        let Some(id) = self.model.active.clone() else { return };
        if let Some(ui) = self.ui.files.get_mut(&id) {
            (ui.open, ui.front) = (false, false);
        }
        self.files.panes.remove(&id);
        self.files_state_changed(tx);
    }

    /// Shows a real tab instead of the pane; the pane stays open, its tab still in the strip.
    pub fn leave_files(&mut self, tx: &mut Tx) {
        let Some(id) = self.model.active.clone() else { return };
        if self.ui.files.get(&id).is_some_and(|f| f.front) {
            if let Some(ui) = self.ui.files.get_mut(&id) {
                ui.front = false;
            }
            if let Some(p) = self.files.panes.get_mut(&id) {
                p.seq.reset();
                p.ask = None;
            }
            self.files_state_changed(tx);
        }
    }

    /// The tree's open folders are kept in ui.json.
    pub fn files_remember(&mut self, space: &str) {
        let Some(pane) = self.files.panes.get(space) else { return };
        let expanded: Vec<String> = pane.tree.expanded.iter().cloned().collect();
        if let Some(ui) = self.ui.files.get_mut(space).filter(|u| u.expanded != expanded) {
            ui.expanded = expanded;
            self.save_ui();
        }
    }
}

/// Why a space on another machine has no Files pane: the folder is not on this computer.
pub const REMOTE: &str = "Files are read on this computer only";
