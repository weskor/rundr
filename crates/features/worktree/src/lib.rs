//! New worktree: the dialog that makes a git worktree of the repository a space is in, for a new or an existing branch, and opens it as a space.
//!
//! - [`model`] (`rundr_shell::worktree`): what git says about the repository, what a form asks for, whether that can be done and what exactly would be run, and the run (`git worktree add`).
//!   No window types.
//! - [`dialog`]: the dialog's state ([`dialog::State`], a field of the window's state) and what its controls do, as functions over a [`WorktreeHost`].
//! - [`view`]: the dialog drawn, generic over the window's state.
//! - [`fixture`]: the git a scene and a test hold in place of the real one.
//!
//! The window implements [`WorktreeHost`] and calls [`register`] once; nothing here names its state.

#![forbid(unsafe_code)]

mod poses;
pub mod dialog;
pub use rundr_shell::worktree::fixture;
pub use rundr_shell::worktree as model;
pub mod scenes;
pub mod view;

use rune::Tx;
use rundr_core::model::FolderInfo;
use rundr_kernel::command::{Arg, cmd, opt};
use rundr_kernel::host::{SceneHost, ShellHost};
use rundr_kernel::registry::{Area, Registry};
use rundr_ui::dialog::DialogHost;

/// What a worker thread hands back: it runs on the UI thread, with the window.
pub type Then = Box<dyn FnOnce(&mut dyn WorktreeHost, &mut Tx) + Send>;
/// Work for a thread of its own: it returns what runs on the UI thread when it is done.
pub type Work = Box<dyn FnOnce() -> Then + Send>;

/// What this feature asks of the window, besides what every feature gets ([`ShellHost`]) and what a dialog needs ([`DialogHost`]).
pub trait WorktreeHost: ShellHost + DialogHost {
    /// The dialog's state, which the window owns.
    fn worktree(&self) -> &dialog::State;

    fn worktree_mut(&mut self) -> &mut dialog::State;

    /// Whether the dialog is open (it is on the window's overlay stack): an answer from git that comes after it was closed is dropped (`dialog::read`).
    fn worktree_is_open(&self) -> bool;

    /// Puts the dialog on the window's overlay stack (`dialog::open`).
    fn worktree_overlay_open(&mut self);

    /// Takes it off: the person closed it (Escape, the cross, a press outside, Cancel), so the keyboard goes back to where it was (`dialog::close`).
    fn worktree_overlay_cancel(&mut self);

    /// Takes it off: it did its work, so a pane the new space focused keeps the keyboard (`dialog::made`).
    fn worktree_overlay_finish(&mut self);

    /// The folder git runs in for `space` (default: the selected one), or why there is none: no such space, or one on another machine (`dialog::open`).
    fn worktree_folder_of(&self, space: Option<&str>) -> Result<String, String>;

    /// Runs `work` on a thread of its own, named `name`; what it returns runs on the UI thread with the window when it has finished (`dialog::open` reads the repository,
    /// `dialog::create` runs git).
    fn worktree_work(&self, name: &str, work: Work);

    /// Makes a space for `folder`, as `space.new` with a folder does: the id of the pane of its first terminal (a terminal that is still starting, whose pane is there at once), or why not (`dialog::made`).
    fn worktree_open_space(&mut self, folder: &str, tx: &mut Tx) -> Result<Option<String>, String>;

    /// Gives the sidebar the facts of a new worktree's terminal before git has been asked, so its space nests under its main checkout at once (`dialog::made`): `pane` is what [`WorktreeHost::worktree_open_space`]
    /// answered; the facts go to the terminal when its pane has one.
    fn worktree_folder_info(&mut self, pane: &str, info: FolderInfo);
}

/// Lists what the feature adds to the window's tables: its command (`worktree.new`) and its palette entry, after "Rename space". The window calls it once.
pub fn register<H: WorktreeHost + SceneHost + 'static, S>(r: &mut Registry<H, S>) {
    r.poses_from(poses::POSES);
    const SPACE: &[Arg] = &[opt("space")];
    r.command(cmd("worktree.new", SPACE, "Make a git worktree for a new or an existing branch of a space's repository (default: the selected space), and open it as a space. Never deletes or changes your checkout."));
    r.palette("New worktree\u{2026}", "worktree.new", Some("space.rename"));
    r.scene("worktree", scenes::empty::<H>);
    r.scene("worktree-valid", scenes::valid::<H>);
    r.scene("worktree-notrepo", scenes::not_a_repo::<H>);
    r.scene("worktree-bad-name", scenes::bad_name::<H>);
    r.scene("worktree-duplicate", scenes::duplicate::<H>);
    r.scene("worktree-folder-exists", scenes::folder_exists::<H>);
    r.scene("worktree-inside", scenes::inside_repo::<H>);
    r.scene("worktree-base", scenes::base_list::<H>);
    r.scene("worktree-existing", scenes::existing::<H>);
    r.scene("worktree-existing-picked", scenes::existing_picked::<H>);
    r.scene("worktree-dirty", scenes::dirty::<H>);
    r.area(Area { name: "worktree", about: "the New worktree dialog: every verdict, the base list, existing branches", paths: &["crates/features/worktree/"], scenes: &["worktree*"], stories: &[] });
}
