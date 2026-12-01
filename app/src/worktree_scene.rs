//! The scenes of the New worktree dialog (`--scene worktree…`) and the git a scene (and a test that wants a fixed repository) holds: no process is run and no folder
//! is read, so a render does not depend on the machine's repositories, its home folder or its git.
//!
//! The repository the fixture stands for is `rundr` in `/work/rundr` (on `design-system-kit`, with `main` as its default branch, a worktree `explain-mr` and
//! another, `fix-term-reflow`, that holds `fix/term-reflow`), its worktrees going to `/home/dev/.herdr/worktrees/rundr/`. What a folder is decides what git says
//! of it: `scratch` is no repository, `bare.git` is a bare one, `fresh` has no commits, `rundr-dirty` has changes that are not committed and `rundr-inside` is a
//! repository whose worktrees would go inside it. What `git worktree add` does is `RUNDR_WORKTREE_OUTCOME`'s (a scene only): `ok` (the default), `fail` (git
//! refuses with a message), `left` (the same, and a folder is left behind) or `forever` (it never ends, so a picture can be taken of it at work).

use crate::scenes::{base, focus, listing, repo, screen};
use crate::state::Rundr;
use crate::worktree::{Branch, Checkout, Facts, Failed, Git, Mode, Plan, Refusal, leaf};
use rundr_core::model::{FolderInfo, Tab};
use serde_json::json;

pub const HOME: &str = "/home/dev";
pub const ROOT: &str = "/home/dev/.herdr/worktrees";

/// What a scene holds in place of git.
pub fn git() -> Git {
    Git { inspect, add }
}

fn branch(name: &str, short: &str) -> Branch {
    Branch { name: name.to_owned(), short: short.to_owned() }
}

fn checkout(path: &str, branch: &str) -> Checkout {
    Checkout { path: path.to_owned(), branch: Some(branch.to_owned()), bare: false }
}

/// What git says of `folder`.
pub fn inspect(folder: &str, _root: &str, _home: &str) -> Result<Facts, Refusal> {
    match leaf(folder) {
        "scratch" => Err(Refusal::NotARepository),
        "bare.git" => Err(Refusal::Bare),
        "fresh" => Err(Refusal::NoCommits),
        kind => Ok(facts(folder, kind)),
    }
}

fn facts(folder: &str, kind: &str) -> Facts {
    let top = "/work/rundr";
    Facts {
        folder: folder.to_owned(),
        top: top.to_owned(),
        repo: format!("{top}/.git"),
        name: "rundr".to_owned(),
        branch: Some("design-system-kit".to_owned()),
        head: "9fceb02".to_owned(),
        dirty: kind == "rundr-dirty",
        locals: vec![
            branch("design-system-kit", "9fceb02"),
            branch("explain-mr", "4c1a7d9"),
            branch("fix/term-reflow", "b03e5a1"),
            branch("main", "e71d0c4"),
            branch("feature/palette-recents", "2ab9f60"),
            branch("release/0.9", "7d4402e"),
        ],
        remotes: vec![branch("origin/main", "e71d0c4"), branch("origin/feature/sidebar-groups", "c5f2d83"), branch("origin/release/0.9", "7d4402e"), branch("origin/fix/osc-title", "a8e1b37")],
        checkouts: vec![
            checkout(top, "design-system-kit"),
            checkout(&format!("{ROOT}/rundr/explain-mr"), "explain-mr"),
            checkout(&format!("{ROOT}/rundr/fix-term-reflow"), "fix/term-reflow"),
        ],
        default_branch: Some("main".to_owned()),
        root: if kind == "rundr-inside" { format!("{top}/.worktrees") } else { ROOT.to_owned() },
        home: HOME.to_owned(),
        taken: ["feature-palette", "explain-mr", "fix-term-reflow"].map(str::to_owned).into(),
    }
}

/// What `git worktree add` does here.
pub fn add(plan: &Plan) -> Result<(), Failed> {
    let outcome = crate::scenes::seam("RUNDR_WORKTREE_OUTCOME").unwrap_or_else(|| "ok".to_owned());
    let refused = |left| Failed { message: format!("Preparing worktree (new branch '{}')\nfatal: could not create leading directories of '{}': Permission denied", plan.branch(), plan.path), left, branch: left.then(|| plan.branch().to_owned()) };
    match outcome.as_str() {
        "fail" => Err(refused(false)),
        "left" => Err(refused(true)),
        "forever" => loop {
            std::thread::sleep(std::time::Duration::from_millis(50));
        },
        _ => Ok(()),
    }
}

const SHELL: &str = "\x1b[1m$\x1b[0m git status\r\nOn branch design-system-kit\r\nYour branch is up to date with 'origin/design-system-kit'.\r\n\r\nnothing to commit, working tree clean\r\n\x1b[1m$\x1b[0m ";
const SHELL_DIRTY: &str = "\x1b[1m$\x1b[0m git status --short\r\n\x1b[31m M\x1b[0m app/src/views/palette.rs\r\n\x1b[31m M\x1b[0m app/src/theme.rs\r\n\x1b[31m??\x1b[0m notes.md\r\n\x1b[1m$\x1b[0m ";

/// The window the dialog opens over: `rundr` (a main checkout, in `folder`) with its worktree `explain-mr` nested under it, a folder that is no repository, and a
/// space on another machine.
pub fn world(s: &mut Rundr, folder: &str) {
    base(s);
    let shell = |t: &str, title: &str| json!({ "address": t, "argv": ["/bin/zsh"], "title": title, "state": "live", "status": "idle" });
    listing(s, json!([shell("t1", "rundr"), shell("t2", "explain-mr"), shell("t3", "scratch"), shell("vps/t4", "edge")]));
    s.model.add_space("sp1", "rundr", folder, Tab::new("tab1", "main", "p1", "t1"));
    s.model.add_space("sp2", "explain-mr", &format!("{ROOT}/rundr/explain-mr"), Tab::new("tab2", "main", "p2", "t2"));
    s.model.add_space("sp3", "scratch", "/work/scratch", Tab::new("tab3", "main", "p3", "t3"));
    s.model.add_space("vps/sp4", "edge", "/srv/edge", Tab::new("vps/tab4", "main", "vps/p4", "vps/t4"));
    s.model.space_mut("vps/sp4").unwrap().machine = Some("vps".into());
    s.machines = vec![json!({ "name": "vps", "state": "connected" })];
    repo(s, "t1", folder, "/work/rundr", "design-system-kit");
    repo(s, "t2", &format!("{ROOT}/rundr/explain-mr"), "/work/rundr", "explain-mr");
    s.model.folder_info.insert("t3".into(), FolderInfo { top: "/work/scratch".into(), ..Default::default() });
    repo(s, "vps/t4", "/srv/edge", "/srv/edge", "main");
    s.model.active = Some("sp1".into());
    screen(s, "p1", "t1", if folder.ends_with("-dirty") { SHELL_DIRTY } else { SHELL });
    focus(s, "p1");
}

/// The dialog open on `sp1`, git having answered (the fixture's: what a scene holds, whatever this process is).
pub fn open(s: &mut Rundr, folder: &str) {
    world(s, folder);
    s.worktree.git = git();
    s.open_worktree(Some("sp1".into())).expect("sp1 is on this computer");
    let (folder, token) = (s.worktree.folder.clone(), s.worktree.token);
    let answer = (s.worktree.git.inspect)(&folder, ROOT, HOME);
    s.worktree_read(token, answer);
}

fn typed(s: &mut Rundr, name: &str) {
    s.worktree.name = rune::TextEdit::new(name);
}

/// New branch, nothing typed yet.
pub fn empty(s: &mut Rundr) {
    open(s, "/work/rundr");
}

/// A name that is free and a folder that is: the button is on.
pub fn valid(s: &mut Rundr) {
    open(s, "/work/rundr");
    typed(s, "feature/login");
}

/// A name git does not take.
pub fn bad_name(s: &mut Rundr) {
    open(s, "/work/rundr");
    typed(s, "my feature..login");
}

/// A name that is a branch already.
pub fn duplicate(s: &mut Rundr) {
    open(s, "/work/rundr");
    typed(s, "main");
}

/// A name whose folder is taken by something else.
pub fn folder_exists(s: &mut Rundr) {
    open(s, "/work/rundr");
    typed(s, "feature/palette");
}

/// A repository whose worktrees would go inside its own working tree.
pub fn inside_repo(s: &mut Rundr) {
    open(s, "/work/rundr-inside");
    typed(s, "feature/login");
}

/// The list of branches a new one can start from, open.
pub fn base_list(s: &mut Rundr) {
    open(s, "/work/rundr");
    typed(s, "feature/login");
    s.worktree_picker_toggle();
}

/// Existing branch: the list is open, and the branch another worktree has is off with where it is.
pub fn existing(s: &mut Rundr) {
    open(s, "/work/rundr");
    s.worktree_mode(Mode::Existing);
}

/// Existing branch, one of the branches taken.
pub fn existing_picked(s: &mut Rundr) {
    open(s, "/work/rundr");
    s.worktree_mode(Mode::Existing);
    s.worktree_choose("feature/palette-recents");
}

/// The checkout has changes that are not committed: the quiet note says they stay.
pub fn dirty(s: &mut Rundr) {
    open(s, "/work/rundr-dirty");
    typed(s, "feature/login");
}

/// A folder that is no repository.
pub fn not_a_repo(s: &mut Rundr) {
    open(s, "/work/scratch");
}

/// A bare repository.
pub fn bare(s: &mut Rundr) {
    open(s, "/work/bare.git");
}

/// A repository with no commits.
pub fn unborn(s: &mut Rundr) {
    open(s, "/work/fresh");
}
