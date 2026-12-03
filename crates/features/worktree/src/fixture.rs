//! The git a scene (`--scene worktree…`) and a test that wants a fixed repository hold in place of the real one: no process is run and no folder is read, so a render
//! does not depend on the machine's repositories, its home folder or its git.
//!
//! The repository the fixture stands for is `rundr` in `/work/rundr` (on `design-system-kit`, with `main` as its default branch, a worktree `explain-mr` and
//! another, `fix-term-reflow`, that holds `fix/term-reflow`), its worktrees going to `/home/dev/.herdr/worktrees/rundr/`. What a folder is decides what git says
//! of it: `scratch` is no repository, `bare.git` is a bare one, `fresh` has no commits, `rundr-dirty` has changes that are not committed and `rundr-inside` is a
//! repository whose worktrees would go inside it. What `git worktree add` does is `RUNDR_WORKTREE_OUTCOME`'s (read when it is asked, and only a scene or a test holds
//! this git): `ok` (the default), `fail` (git refuses with a message), `left` (the same, and a folder is left behind) or `forever` (it never ends, so a picture
//! can be taken of it at work).

use crate::model::{Branch, Checkout, Facts, Failed, Git, Plan, Refusal, leaf};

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

/// How often the fixture's add that never finishes looks again.
const POLL: std::time::Duration = std::time::Duration::from_millis(50);

/// What `git worktree add` does here.
pub fn add(plan: &Plan) -> Result<(), Failed> {
    let outcome = std::env::var("RUNDR_WORKTREE_OUTCOME").unwrap_or_else(|_| "ok".to_owned());
    let refused = |left| Failed { message: format!("Preparing worktree (new branch '{}')\nfatal: could not create leading directories of '{}': Permission denied", plan.branch(), plan.path), left, branch: left.then(|| plan.branch().to_owned()) };
    match outcome.as_str() {
        "fail" => Err(refused(false)),
        "left" => Err(refused(true)),
        "forever" => loop {
            std::thread::sleep(POLL);
        },
        _ => Ok(()),
    }
}

