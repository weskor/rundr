//! The scenes of the New worktree dialog (`--scene worktree…`), registered by [`crate::register`]: the window it opens over, and one scene for each thing the dialog shows. The git they hold in place of the
//! real one, and the repository it stands for, are the feature's ([`crate::fixture`]): no process is run and no folder is read, so a render does not
//! depend on the machine's repositories, its home folder or its git.

use crate::dialog;
use crate::fixture::{HOME, ROOT, git};
use crate::model::Mode;
use crate::WorktreeHost;
use rundr_kernel::host::SceneHost;
use rundr_core::model::{FolderInfo, Tab};
use serde_json::json;

const SHELL: &str = "\x1b[1m$\x1b[0m git status\r\nOn branch design-system-kit\r\nYour branch is up to date with 'origin/design-system-kit'.\r\n\r\nnothing to commit, working tree clean\r\n\x1b[1m$\x1b[0m ";
const SHELL_DIRTY: &str = "\x1b[1m$\x1b[0m git status --short\r\n\x1b[31m M\x1b[0m app/src/views/palette.rs\r\n\x1b[31m M\x1b[0m app/src/theme.rs\r\n\x1b[31m??\x1b[0m notes.md\r\n\x1b[1m$\x1b[0m ";

/// The window the dialog opens over: `rundr` (a main checkout, in `folder`) with its worktree `explain-mr` nested under it, a folder that is no repository, and a
/// space on another machine.
pub fn world<H: Scene>(s: &mut H, folder: &str) {
    s.scene_base();
    let shell = |t: &str, title: &str| json!({ "address": t, "argv": ["/bin/zsh"], "title": title, "state": "live", "status": "idle" });
    s.scene_listing(json!([shell("t1", "rundr"), shell("t2", "explain-mr"), shell("t3", "scratch"), shell("vps/t4", "edge")]));
    s.model_mut().add_space("sp1", "rundr", folder, Tab::new("tab1", "main", "p1", "t1"));
    s.model_mut().add_space("sp2", "explain-mr", &format!("{ROOT}/rundr/explain-mr"), Tab::new("tab2", "main", "p2", "t2"));
    s.model_mut().add_space("sp3", "scratch", "/work/scratch", Tab::new("tab3", "main", "p3", "t3"));
    s.model_mut().add_space("vps/sp4", "edge", "/srv/edge", Tab::new("vps/tab4", "main", "vps/p4", "vps/t4"));
    s.model_mut().space_mut("vps/sp4").unwrap().machine = Some("vps".into());
    *s.machines_mut() = vec![json!({ "name": "vps", "state": "connected" })];
    s.scene_repo("t1", folder, "/work/rundr", "design-system-kit");
    s.scene_repo("t2", &format!("{ROOT}/rundr/explain-mr"), "/work/rundr", "explain-mr");
    s.model_mut().folder_info.insert("t3".into(), FolderInfo { top: "/work/scratch".into(), ..Default::default() });
    s.scene_repo("vps/t4", "/srv/edge", "/srv/edge", "main");
    s.model_mut().active = Some("sp1".into());
    s.scene_screen("p1", "t1", if folder.ends_with("-dirty") { SHELL_DIRTY } else { SHELL });
    s.scene_focus("p1");
}

/// The dialog open on `sp1`, git having answered (the fixture's: what a scene holds, whatever this process is).
pub fn open<H: Scene>(s: &mut H, folder: &str) {
    world(s, folder);
    s.worktree_mut().git = git();
    dialog::open(s, Some("sp1")).expect("sp1 is on this computer");
    let (folder, token) = (s.worktree().folder.clone(), s.worktree().token);
    let answer = (s.worktree().git.inspect)(&folder, ROOT, HOME);
    dialog::read(s, token, answer);
}

fn typed<H: Scene>(s: &mut H, name: &str) {
    s.worktree_mut().name = rune::TextEdit::new(name);
}

/// New branch, nothing typed yet.
pub fn empty<H: Scene>(s: &mut H) {
    open(s, "/work/rundr");
}

/// A name that is free and a folder that is: the button is on.
pub fn valid<H: Scene>(s: &mut H) {
    open(s, "/work/rundr");
    typed(s, "feature/login");
}

/// A name git does not take.
pub fn bad_name<H: Scene>(s: &mut H) {
    open(s, "/work/rundr");
    typed(s, "my feature..login");
}

/// A name that is a branch already.
pub fn duplicate<H: Scene>(s: &mut H) {
    open(s, "/work/rundr");
    typed(s, "main");
}

/// A name whose folder is taken by something else.
pub fn folder_exists<H: Scene>(s: &mut H) {
    open(s, "/work/rundr");
    typed(s, "feature/palette");
}

/// A repository whose worktrees would go inside its own working tree.
pub fn inside_repo<H: Scene>(s: &mut H) {
    open(s, "/work/rundr-inside");
    typed(s, "feature/login");
}

/// The list of branches a new one can start from, open.
pub fn base_list<H: Scene>(s: &mut H) {
    open(s, "/work/rundr");
    typed(s, "feature/login");
    dialog::picker_toggle(s);
}

/// Existing branch: the list is open, and the branch another worktree has is off with where it is.
pub fn existing<H: Scene>(s: &mut H) {
    open(s, "/work/rundr");
    dialog::set_mode(s, Mode::Existing);
}

/// Existing branch, one of the branches taken.
pub fn existing_picked<H: Scene>(s: &mut H) {
    open(s, "/work/rundr");
    dialog::set_mode(s, Mode::Existing);
    dialog::choose(s, "feature/palette-recents");
}

/// The checkout has changes that are not committed: the quiet note says they stay.
pub fn dirty<H: Scene>(s: &mut H) {
    open(s, "/work/rundr-dirty");
    typed(s, "feature/login");
}

/// A folder that is no repository.
pub fn not_a_repo<H: Scene>(s: &mut H) {
    open(s, "/work/scratch");
}

/// A bare repository.
pub fn bare<H: Scene>(s: &mut H) {
    open(s, "/work/bare.git");
}

/// A repository with no commits.
pub fn unborn<H: Scene>(s: &mut H) {
    open(s, "/work/fresh");
}

/// What a scene of the dialog needs of the window.
pub trait Scene: WorktreeHost + SceneHost {}

impl<T: WorktreeHost + SceneHost> Scene for T {}
