//! Search in files (`files.search`, the palette's "Search in files", Ctrl+Shift+G): a list dialog over one space's folder, on the engine the Changes view's repository search uses too
//! (`rundr_explain::find`).
//!
//! - [`search`]: the state ([`search::Find`]), what a query starts, the debounce, the batches that arrive, the ranking at the end and the keys of the field.
//! - [`view`]: the dialog drawn (a large dialog, a sheet in a narrow window), generic over the window's state.
//! - [`scenes`]: the scenes of the dialog's every state and its story.
//!
//! The window implements [`FindFilesHost`] and calls [`register`] once; nothing here names its state. Where the right press on a match gets the editor's rows from, and what
//! opens the file in the Files pane, are the window's: this feature knows neither the open-in menu nor the Files pane.

#![forbid(unsafe_code)]

mod poses;
pub mod scenes;
pub mod search;
pub mod view;

use rundr_kernel::command::cmd;
use rundr_kernel::host::SceneHost;
use rundr_kernel::registry::Area;
use rundr_settings::SettingsHost;
use rundr_ui::dialog::DialogHost;
use rundr_ui::post::Work;
use rundr_ui::story::{Registry, Story};
use rune::Tx;
use std::path::PathBuf;

/// What this feature asks of the window, besides the settings ([`SettingsHost`]: the Files pane's two switches), what a dialog needs ([`DialogHost`]) and the toast.
pub trait FindFilesHost: SettingsHost + DialogHost {
    /// The dialog's state, which the window owns.
    fn find(&self) -> &search::Find;

    fn find_mut(&mut self) -> &mut search::Find;

    /// The selected space.
    fn active_space(&self) -> Option<String>;

    /// The folder `space` lists on this computer, or why it has none (a space on another machine, a folder that is gone).
    fn space_folder(&self, space: &str) -> Result<PathBuf, String>;

    /// Puts the dialog on the window's overlay stack; takes it off again (`close`); whether it is on the stack (a press on the scrim pops it without this feature knowing).
    fn find_overlay_open(&mut self);

    fn find_overlay_cancel(&mut self);

    fn find_is_open(&self) -> bool;

    /// Whether the window is the narrow one (the dialog is a sheet from the bottom edge).
    fn is_narrow(&self) -> bool;

    /// Shows the file `path` of `space`'s folder in the Files pane at `line`. The error is why it cannot be shown.
    fn open_file(&mut self, space: &str, path: &str, line: Option<u32>, tx: &mut Tx) -> Result<(), String>;

    /// The right press on the match `hit` (an index into the hits): Open in rundr and the editor's rows for the file at its line, at `at`. A pick that opened something closes the dialog.
    fn hit_menu(&mut self, hit: usize, at: [f32; 2], tx: &mut Tx);

    /// Runs `work` on a thread of its own, named `name`; it is given the way back to the window's thread.
    fn spawn(&self, name: &str, work: Work<dyn FindFilesHost>);
}

/// Lists the feature's command, palette entry, scenes, story and area in the window's tables.
pub fn register<H: FindFilesHost + SceneHost + 'static>(r: &mut Registry<H>) {
    r.poses_from(poses::POSES);
    r.command(cmd("files.search", &[], "Search every file of the selected space's folder (a space on this computer): results by file with the line and the words lit, three switches (case, whole words, regular expression); Return opens a file at its line in the Files pane."));
    r.palette("Search in files", "files.search", Some("files.focus"));
    r.scene("tools-find", scenes::find::<H>);
    r.scene("tools-find-builtin", scenes::find_builtin::<H>);
    r.scene("tools-find-empty", scenes::find_empty::<H>);
    r.scene("tools-find-searching", scenes::find_searching::<H>);
    r.scene("tools-find-none", scenes::find_none::<H>);
    r.scene("tools-find-cut", scenes::find_cut::<H>);
    r.scene("tools-find-failed", scenes::find_failed::<H>);
    r.scene("tools-find-remote", scenes::find_remote::<H>);
    r.story(Story::new("find-in-files", "Find in files", "Search in files: results grouped by file, line previews, the matches lit, the three switches", scenes::find_in_files::<H>).setup(scenes::open_find::<H>));
    r.area(Area { name: "find-files", about: "Search in files: every state of the dialog", paths: &["crates/features/find-files/"], scenes: &["tools-find*"], stories: &["Find in files"] });
}
