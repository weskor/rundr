//! Git worktrees for work items: where they live, and creating them.

use crate::exec::{self, Cancel, Git, git};
use crate::project::{self, Project};
use std::path::{Path, PathBuf};

/// A branch name as one path-safe word: lowercase letters and digits, runs of anything else become one `-`.
/// `feature/Fix_Login` → `feature-fix-login`. `None` when nothing is left.
pub fn slug(branch: &str) -> Option<String> {
    let mut out = String::new();
    for c in branch.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_owned();
    (!out.is_empty()).then_some(out)
}

/// The worktree of a branch: a sibling of the repo folder, `<repo-dir>-wt-<branch-slug>`.
pub fn path_for(repo: &Path, branch: &str) -> Result<PathBuf, String> {
    let name = repo.file_name().and_then(|n| n.to_str()).ok_or_else(|| format!("{} has no folder name to build a worktree path from", repo.display()))?;
    let slug = slug(branch).ok_or_else(|| format!("the branch name {branch:?} has no letters or digits"))?;
    Ok(repo.with_file_name(format!("{name}-wt-{slug}")))
}

/// A git repository, for making worktrees of it.
pub struct Repo {
    /// The checkout worktrees are made beside and from: the main checkout, also when asked from a linked worktree
    /// (and, of a bare repository, the worktree that was asked).
    pub root: PathBuf,
    /// The folder's name.
    pub name: String,
    pub project: Project,
}

/// The repository containing `dir`; `dir` may be a linked worktree.
pub fn repo_of(dir: &Path) -> Result<Repo, String> {
    let project = project::of_folder(dir).map_err(|e| e.replace("--repo ", ""))?;
    // A bare repository has no checkout of its own: its worktrees are made from the one that was asked.
    let root = if project.repo.to_string_lossy() == project.id {
        PathBuf::from(git(dir, &["rev-parse", "--show-toplevel"])?.trim())
    } else {
        project.repo.clone()
    };
    Ok(Repo { root, name: project.name.clone(), project })
}

#[derive(Debug)]
pub struct Created {
    pub path: PathBuf,
    /// What a new branch was cut from; `None` when the branch existed.
    pub base: Option<String>,
}

fn ok(repo: &Path, args: &[&str]) -> bool {
    exec::run("git", args, Some(repo), exec::TIMEOUT).is_ok_and(|o| o.ok)
}

/// Adds the worktree for `branch` next to the repo. A missing branch is created from `base` (default: where
/// `origin/HEAD` points, else the repo's current commit), without tracking it, so `git push` does not aim at
/// the base branch. An existing branch is checked out as it is, and `base` is then an error: it would be
/// ignored. Refuses to start over an existing folder, or beside a same-named branch on origin that this
/// repo has no copy of (that is work to continue, `--base origin/<branch>`, not to restart).
pub fn create(repo: &Repo, branch: &str, base: Option<&str>) -> Result<Created, String> {
    if branch.starts_with('-') || !ok(&repo.root, &["check-ref-format", "--branch", branch]) {
        return Err(format!("{branch:?} is not a valid branch name"));
    }
    let path = path_for(&repo.root, branch)?;
    if path.exists() {
        return Err(format!("{} exists already (is another work item on this branch?)", path.display()));
    }
    let target = path.to_string_lossy().into_owned();
    let exists = ok(&repo.root, &["show-ref", "--verify", "--quiet", &format!("refs/heads/{branch}")]);
    if exists {
        if let Some(base) = base {
            return Err(format!("branch {branch} exists already, so --base {base} would be ignored; leave --base out to use the branch as it is"));
        }
        git(&repo.root, &["worktree", "add", &target, branch])?;
        return Ok(Created { path, base: None });
    }
    if base.is_none() && ok(&repo.root, &["show-ref", "--verify", "--quiet", &format!("refs/remotes/origin/{branch}")]) {
        return Err(format!("origin/{branch} exists and there is no local {branch}: pass --base origin/{branch} to continue it, or pick another branch name"));
    }
    let base = match base {
        Some(b) => {
            if !ok(&repo.root, &["rev-parse", "--verify", "--quiet", &format!("{b}^{{commit}}")]) {
                return Err(format!("--base {b}: no such commit or branch in {}", repo.root.display()));
            }
            b.to_owned()
        }
        None => git(&repo.root, &["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"]).map(|s| s.trim().to_owned()).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "HEAD".into()),
    };
    git(&repo.root, &["worktree", "add", "--no-track", "-b", branch, &target, &base])?;
    Ok(Created { path, base: Some(base) })
}

/// Undoes [`create`] after a later step failed: the fresh worktree, and the branch if `create` made it.
pub fn rollback(repo: &Repo, branch: &str, created: &Created) {
    let _ = git(&repo.root, &["worktree", "remove", "--force", &created.path.to_string_lossy()]);
    if created.base.is_some() {
        let _ = git(&repo.root, &["branch", "-D", branch]);
    }
}

/// `git worktree remove`, which refuses a worktree with uncommitted changes.
pub fn remove(repo_root: &Path, worktree: &Path) -> Result<(), String> {
    git(repo_root, &["worktree", "remove", &worktree.to_string_lossy()]).map(|_| ())
}

/// Ignored folders that are build output or caches: removing the worktree loses nothing that cannot be rebuilt.
const BUILD_OUTPUT: &[&str] = &[
    "target",
    "node_modules",
    "build",
    "dist",
    "out",
    "coverage",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".parcel-cache",
    ".angular",
    ".cache",
    ".gradle",
    ".dart_tool",
    ".venv",
    "venv",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".tox",
];

/// Refuses a worktree whose removal would throw work away, before anything is stopped:
/// - uncommitted or untracked files: always;
/// - ignored files that are not build output (`.env`, local config, editor settings: things nothing can rebuild):
///   unless `discard_ignored`. They are named in the error.
pub fn ensure_clean(worktree: &Path, project: &Path, discard_ignored: bool) -> Result<(), String> {
    if !worktree.is_dir() {
        return Ok(());
    }
    // The worktree is an agent's: read through the hardened `Git` (a worktree of another repository is refused).
    let status = Git::open(worktree, project, Cancel::default())?.out(&["status", "--porcelain", "-z", "--ignored"])?;
    let (mut dirty, mut ignored) = (Vec::new(), Vec::new());
    for entry in status.split('\0').filter(|e| !e.is_empty()) {
        match entry.strip_prefix("!! ") {
            Some(path) if BUILD_OUTPUT.contains(&path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)) => {}
            Some(path) => ignored.push(path),
            None => dirty.push(entry),
        }
    }
    let list = |v: &[&str]| v.iter().take(8).map(|p| p.to_string()).collect::<Vec<_>>().join("\n  ");
    if !dirty.is_empty() {
        return Err(format!("{} has uncommitted changes, so it is kept and nothing was stopped:\n  {}\ncommit or discard them, then run this again", worktree.display(), list(&dirty)));
    }
    if !ignored.is_empty() && !discard_ignored {
        return Err(format!(
            "{} has ignored files that are not build output and would be deleted with it, so it is kept and nothing was stopped:\n  {}\ncopy out what you want to keep, or run this again with --discard-ignored to lose them",
            worktree.display(),
            list(&ignored)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_becomes_one_lowercase_word() {
        assert_eq!(slug("feature/Fix_Login").as_deref(), Some("feature-fix-login"));
        assert_eq!(slug("  --weird//name--").as_deref(), Some("weird-name"));
        assert_eq!(slug("JIRA-123.fix").as_deref(), Some("jira-123-fix"));
        assert_eq!(slug("é/ü"), None);
        assert_eq!(slug("///"), None);
    }

    #[test]
    fn the_worktree_is_a_sibling_of_the_repo_folder() {
        assert_eq!(path_for(Path::new("/home/me/code/app"), "feat/x").unwrap(), Path::new("/home/me/code/app-wt-feat-x"));
        assert_eq!(path_for(Path::new("/home/me/code/app/"), "x").unwrap(), Path::new("/home/me/code/app-wt-x"));
        assert!(path_for(Path::new("/"), "x").is_err());
        assert!(path_for(Path::new("/a/b"), "///").is_err());
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rundr-lead-{name}-{}-{:x}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git_in(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    /// A repo with one commit on main and an `origin` with a `dev` branch only the remote knows.
    fn repo_with_origin() -> (PathBuf, PathBuf) {
        let root = scratch("wt");
        let origin = root.join("origin.git");
        std::fs::create_dir_all(&origin).unwrap();
        git_in(&origin, &["init", "--bare", "-b", "main"]);
        let repo = root.join("app");
        std::fs::create_dir_all(&repo).unwrap();
        git_in(&repo, &["init", "-b", "main"]);
        git_in(&repo, &["commit", "--allow-empty", "-m", "first"]);
        git_in(&repo, &["remote", "add", "origin", origin.to_str().unwrap()]);
        git_in(&repo, &["push", "origin", "main", "main:dev"]);
        git_in(&repo, &["fetch", "origin"]);
        git_in(&repo, &["commit", "--allow-empty", "-m", "second, only local"]);
        (root, repo)
    }

    #[test]
    fn a_new_branch_is_cut_from_the_base_untracked_and_an_existing_one_is_taken_as_it_is() {
        let (root, repo) = repo_with_origin();
        let r = repo_of(&repo).unwrap();
        assert_eq!(r.name, "app");
        let made = create(&r, "feat/one", Some("origin/main")).unwrap();
        assert_eq!(made.path, root.join("app-wt-feat-one"));
        assert_eq!(made.base.as_deref(), Some("origin/main"));
        // Cut from origin/main (first commit), not from the repo's own newer HEAD.
        assert_eq!(git_in(&made.path, &["log", "--format=%s"]), "first");
        // `--no-track`: a push must not aim at origin/main.
        assert!(!ok(&made.path, &["config", "--get", "branch.feat/one.remote"]));
        // Asked from the linked worktree, the repo is still the main checkout.
        assert_eq!(repo_of(&made.path).unwrap().root, repo);
        // The branch exists now: taking it again in a new folder is refused only through the folder name.
        assert!(create(&r, "feat/one", None).unwrap_err().contains("exists already"));
        git_in(&repo, &["branch", "old"]);
        let old = create(&r, "old", None).unwrap();
        assert!(old.base.is_none());
        assert!(create(&r, "feat/two", Some("origin/main")).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn bad_input_is_refused_before_anything_is_created() {
        let (root, repo) = repo_with_origin();
        let r = repo_of(&repo).unwrap();
        assert!(create(&r, "bad..name", None).unwrap_err().contains("not a valid branch"));
        assert!(create(&r, "--force", None).unwrap_err().contains("not a valid branch"));
        assert!(create(&r, "x", Some("no-such-ref")).unwrap_err().contains("no such commit"));
        git_in(&repo, &["branch", "taken"]);
        assert!(create(&r, "taken", Some("main")).unwrap_err().contains("would be ignored"));
        // `dev` is only on origin: silently starting a different `dev` would diverge from it.
        assert!(create(&r, "dev", None).unwrap_err().contains("origin/dev exists"));
        assert!(create(&r, "dev", Some("origin/dev")).is_ok());
        assert!(!root.join("app-wt-bad-name").exists());
        assert!(repo_of(&root).is_err(), "a folder that is no repository");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_rolled_back_worktree_leaves_no_folder_and_no_new_branch() {
        let (root, repo) = repo_with_origin();
        let r = repo_of(&repo).unwrap();
        let made = create(&r, "feat/gone", Some("main")).unwrap();
        rollback(&r, "feat/gone", &made);
        assert!(!made.path.exists());
        assert!(!ok(&repo, &["show-ref", "--verify", "--quiet", "refs/heads/feat/gone"]));
        git_in(&repo, &["branch", "keep"]);
        let kept = create(&r, "keep", None).unwrap();
        rollback(&r, "keep", &kept);
        assert!(ok(&repo, &["show-ref", "--verify", "--quiet", "refs/heads/keep"]), "a branch that was there before must survive");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_worktree_with_work_in_it_is_not_removed() {
        let (root, repo) = repo_with_origin();
        let r = repo_of(&repo).unwrap();
        let made = create(&r, "feat/busy", Some("main")).unwrap();
        assert!(ensure_clean(&made.path, &repo.join(".git"), false).is_ok());
        std::fs::write(made.path.join("notes.txt"), "unsaved thought").unwrap();
        assert!(ensure_clean(&made.path, &repo.join(".git"), false).unwrap_err().contains("notes.txt"));
        assert!(remove(&repo, &made.path).is_err(), "git itself refuses too");
        assert!(made.path.join("notes.txt").exists());
        std::fs::remove_file(made.path.join("notes.txt")).unwrap();
        remove(&repo, &made.path).unwrap();
        assert!(!made.path.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ignored_files_that_nothing_can_rebuild_are_named_and_need_a_flag_but_build_output_does_not() {
        let (root, repo) = repo_with_origin();
        std::fs::write(repo.join(".gitignore"), ".env\ntarget/\nnode_modules/\n.idea/\n").unwrap();
        git_in(&repo, &["add", ".gitignore"]);
        git_in(&repo, &["commit", "-m", "ignore"]);
        let r = repo_of(&repo).unwrap();
        let made = create(&r, "feat/ign", Some("main")).unwrap();
        std::fs::create_dir_all(made.path.join("target/debug")).unwrap();
        std::fs::write(made.path.join("target/debug/x"), "o").unwrap();
        std::fs::create_dir_all(made.path.join("node_modules/a")).unwrap();
        std::fs::write(made.path.join("node_modules/a/i.js"), "j").unwrap();
        assert!(ensure_clean(&made.path, &repo.join(".git"), false).is_ok(), "build output alone is fine to lose");
        std::fs::write(made.path.join(".env"), "TOKEN=secret").unwrap();
        std::fs::create_dir_all(made.path.join(".idea")).unwrap();
        std::fs::write(made.path.join(".idea/workspace.xml"), "x").unwrap();
        let err = ensure_clean(&made.path, &repo.join(".git"), false).unwrap_err();
        assert!(err.contains(".env") && err.contains(".idea/") && err.contains("--discard-ignored"), "{err}");
        assert!(!err.contains("target") && !err.contains("node_modules"), "build output is not worth naming: {err}");
        assert!(ensure_clean(&made.path, &repo.join(".git"), true).is_ok());
        // Untracked work is never discarded by the flag.
        std::fs::write(made.path.join("new.rs"), "fn main() {}").unwrap();
        assert!(ensure_clean(&made.path, &repo.join(".git"), true).unwrap_err().contains("new.rs"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
