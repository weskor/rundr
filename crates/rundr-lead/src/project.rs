//! Projects: a lead works on one git repository. A project is identified by its repository's **common git
//! directory** (canonical), never by a name: a linked worktree, a bare repository's worktrees, a symlinked path
//! and a subfolder all give the same project, and a submodule is a project of its own. `rundr_lead::project`
//! is the one place that maps a folder to its project; the sidebar (from the answer of its own `git` run, see
//! [`parse_git`]) and the CLI (`of_folder`) both use it.
//!
//! The name of a project's folder under `$RUNDR_HOME/lead/` (its *slug*) is only a folder name: the repo
//! folder's name as one word, claimed by an `ID` file inside, and made unique with a hash of the id when
//! another repository has claimed it. Nothing is keyed by the slug.

use crate::exec::{self, hc_bin};
use crate::worktree;
use std::path::{Path, PathBuf};

/// The label that ties a terminal (a lead, a worker) to its project: its id.
pub const LABEL: &str = "rundr.project";

/// What is asked of git in a folder: its common directory, its checkout and its branch (no flag newer than
/// git 2.5: older gits, as found on remote machines, answer the same way).
pub const GIT_ARGS: [&str; 5] = ["rev-parse", "--git-common-dir", "--show-toplevel", "--abbrev-ref", "HEAD"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    /// The canonical common git directory: what identifies the project.
    pub id: String,
    /// For people: the repo folder's name.
    pub name: String,
    /// The checkout the lead and its workers work from (a bare repository: the bare directory itself).
    pub repo: PathBuf,
}

/// A folder as git placed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// The checkout the folder is in (a linked worktree's own top).
    pub top: String,
    pub branch: Option<String>,
    pub project: Project,
}

/// `a/./b/../c` as `a/c`, without touching the disk (a remote machine's paths).
fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The checkout configured for a git directory that is not `<checkout>/.git` (a submodule's, or one made
/// with `--separate-git-dir`): `core.worktree`, relative to that directory.
fn core_worktree(common: &Path) -> Option<PathBuf> {
    let out = exec::run_ok("git", &["--git-dir".as_ref(), common.as_os_str(), "config".as_ref(), "--get".as_ref(), "core.worktree".as_ref()], None, exec::TIMEOUT).ok()?;
    let rel = out.trim();
    (!rel.is_empty()).then(|| clean(&common.join(rel))).and_then(|p| std::fs::canonicalize(&p).ok().or(Some(p)))
}

/// Maps what git answered to [`GIT_ARGS`] in `folder` to a project: `local`: this computer (paths are made
/// canonical and `core.worktree` is read); else a remote machine's, cleaned lexically. `None` when git did not
/// give the three lines (not a repository, an unborn branch: asked again later).
pub fn parse_git(folder: &str, out: &str, local: bool) -> Option<Placed> {
    let lines: Vec<&str> = out.lines().collect();
    let [common, top, head] = lines.as_slice() else { return None };
    let common = Path::new(common);
    let common = if common.is_absolute() { common.to_owned() } else { Path::new(folder).join(common) };
    let common = if local { std::fs::canonicalize(&common).unwrap_or_else(|_| clean(&common)) } else { clean(&common) };
    let top = if local { std::fs::canonicalize(top).map_or_else(|_| (*top).to_owned(), |p| p.to_string_lossy().into_owned()) } else { (*top).to_owned() };
    let (repo, bare) = if common.file_name().is_some_and(|n| n == ".git") {
        (common.parent()?.to_owned(), false)
    } else if let Some(w) = local.then(|| core_worktree(&common)).flatten() {
        (w, false)
    } else if local {
        (common.clone(), true)
    } else {
        // A remote git directory that is not <checkout>/.git: the checkout the folder is in.
        (PathBuf::from(&top), false)
    };
    let mut name = repo.file_name()?.to_string_lossy().into_owned();
    if bare && let Some(stem) = name.strip_suffix(".git") {
        name = stem.to_owned();
    }
    let branch = (*head != "HEAD").then(|| (*head).to_owned());
    Some(Placed { top, branch, project: Project { id: common.to_string_lossy().into_owned(), name, repo } })
}

/// The project of a folder on this computer; runs `git`.
pub fn of_folder(folder: &Path) -> Result<Project, String> {
    if !folder.is_dir() {
        return Err(format!("{} is not a folder", folder.display()));
    }
    let out = exec::git(folder, &GIT_ARGS).map_err(|e| format!("{} is not inside a git repository ({e})", folder.display()))?;
    parse_git(&folder.to_string_lossy(), &out, true).map(|p| p.project).ok_or_else(|| format!("git did not say which repository {} is in", folder.display()))
}

/// 64-bit FNV-1a: the same on every machine and every run, unlike the std hasher.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100000001b3))
}

fn id_file(folder: &Path) -> PathBuf {
    folder.join("ID")
}

/// The repositories that have a lead folder, as `(id, folder)`.
pub fn folders(home: &Path) -> Vec<(String, PathBuf)> {
    let Ok(dirs) = std::fs::read_dir(crate::registry::lead_dir(home)) else { return Vec::new() };
    let mut out: Vec<(String, PathBuf)> = dirs.filter_map(|d| d.ok()).filter_map(|d| Some((std::fs::read_to_string(id_file(&d.path())).ok()?.trim().to_owned(), d.path()))).collect();
    out.sort();
    out
}

/// The lead folder of a project: the one whose `ID` says so. With none, `create` makes one (named by the repo
/// folder, or with eight hex digits of the id when another repository has that name) and claims it with an `ID`
/// file; without `create` it says where it would be. Whichever repository is met first, each only ever gets a
/// folder that names it.
pub fn folder(home: &Path, p: &Project, create: bool) -> Result<PathBuf, String> {
    if let Some((_, dir)) = folders(home).into_iter().find(|(id, _)| *id == p.id) {
        return Ok(dir);
    }
    let base = worktree::slug(&p.name).unwrap_or_else(|| "project".to_owned());
    let lead = crate::registry::lead_dir(home);
    let candidates = [lead.join(&base), lead.join(format!("{base}-{:08x}", fnv(p.id.as_bytes()) & 0xffff_ffff))];
    if !create {
        return Ok(candidates.iter().find(|c| !c.exists()).cloned().unwrap_or_else(|| candidates[1].clone()));
    }
    std::fs::create_dir_all(&lead).map_err(|e| format!("cannot create {}: {e}", lead.display()))?;
    for dir in &candidates {
        match std::fs::create_dir(dir) {
            Ok(()) => {
                std::fs::write(id_file(dir), format!("{}\n", p.id)).map_err(|e| format!("cannot write {}: {e}", id_file(dir).display()))?;
                return Ok(dir.clone());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // Taken: by this project's own earlier claim that was not read yet, or by another.
                if std::fs::read_to_string(id_file(dir)).is_ok_and(|id| id.trim() == p.id) {
                    return Ok(dir.clone());
                }
            }
            Err(e) => return Err(format!("cannot create {}: {e}", dir.display())),
        }
    }
    Err(format!("no folder name was free for {}", p.name))
}

/// Who is calling: the project of the hc terminal (its `rundr.project` label) and whether it is a worker (it
/// carries `rundr.work`). No terminal, or one without labels (a person's shell): neither.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Caller {
    pub project: Option<String>,
    pub worker: bool,
}

/// Asks the core who the calling terminal is. An error when asking fails inside an hc terminal: guessing "a
/// person" would lift the limits.
pub fn caller() -> Result<Caller, String> {
    let Some(me) = std::env::var("HC_TERMINAL_ID").ok().filter(|t| !t.is_empty()) else { return Ok(Caller::default()) };
    let out = exec::run_ok(hc_bin(), &["get", &me, "--json"], None, exec::TIMEOUT).map_err(|e| format!("cannot tell which project terminal {me} belongs to: {e}"))?;
    let v: serde_json::Value = serde_json::from_str(out.trim()).map_err(|e| format!("unexpected `hc get` output ({e})"))?;
    Ok(Caller { project: v["labels"][LABEL].as_str().filter(|s| !s.is_empty()).map(str::to_owned), worker: v["labels"]["rundr.work"].as_str().is_some_and(|w| !w.is_empty()) })
}

/// The lead of a project that a worker can report to: the lowest address (by number) among the live terminals
/// labelled `rundr.role=lead` and `rundr.project=<id>` whose agent runs (it reports a status; a terminal that
/// shows the shell the agent fell back to would type a report into a prompt). `None` when no such lead runs.
pub fn lead_terminal(id: &str) -> Option<String> {
    let args = ["ls", "--json", "--label", "rundr.role=lead", "--label", &format!("{LABEL}={id}")];
    let out = exec::run_ok(hc_bin(), &args, None, exec::TIMEOUT).ok()?;
    let v: serde_json::Value = serde_json::from_str(out.trim()).ok()?;
    pick_lead(v["terminals"].as_array()?)
}

/// [`lead_terminal`]'s choice among `hc ls` records.
fn pick_lead(terminals: &[serde_json::Value]) -> Option<String> {
    let mut found: Vec<&str> = terminals.iter().filter(|t| t["state"] == "live" && t["status"].as_str().is_some_and(|s| !s.is_empty())).filter_map(|t| t["address"].as_str()).collect();
    found.sort_by_key(|a| a.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<u64>().unwrap_or(u64::MAX));
    found.first().map(|a| (*a).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rundr-project-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::canonicalize(&dir).unwrap()
    }

    fn git(dir: &Path, args: &[&str]) {
        let out = std::process::Command::new("git").args(["-c", "user.email=a@b", "-c", "user.name=x", "-c", "protocol.file.allow=always"]).args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    fn repo(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        git(dir, &["init", "-q", "-b", "main"]);
        git(dir, &["commit", "-q", "--allow-empty", "-m", "init"]);
    }

    #[test]
    fn a_worktree_a_subfolder_and_a_symlink_are_all_the_main_checkouts_project() {
        let root = temp("same");
        let main = root.join("shop");
        repo(&main);
        std::fs::create_dir_all(main.join("src/deep")).unwrap();
        let linked = root.join("shop-wt-fix");
        git(&main, &["worktree", "add", "-q", "-b", "fix", linked.to_str().unwrap()]);
        let link = root.join("alias");
        std::os::unix::fs::symlink(&main, &link).unwrap();
        let from_main = of_folder(&main).unwrap();
        assert_eq!((from_main.name.as_str(), &from_main.repo), ("shop", &main));
        for folder in [&linked, &main.join("src/deep"), &link] {
            assert_eq!(of_folder(folder).unwrap(), from_main, "{}", folder.display());
        }
        assert!(of_folder(&temp("plain")).unwrap_err().contains("not inside a git repository"));
    }

    #[test]
    fn the_worktrees_of_a_bare_repository_are_one_project_with_the_bare_directory_as_its_repo() {
        let root = temp("bare");
        let seed = root.join("seed");
        repo(&seed);
        let bare = root.join("hub.git");
        git(&root, &["clone", "-q", "--bare", seed.to_str().unwrap(), bare.to_str().unwrap()]);
        let (a, b) = (root.join("hub-a"), root.join("hub-b"));
        git(&bare, &["worktree", "add", "-q", a.to_str().unwrap(), "main"]);
        git(&bare, &["worktree", "add", "-q", "-b", "other", b.to_str().unwrap()]);
        let (pa, pb) = (of_folder(&a).unwrap(), of_folder(&b).unwrap());
        assert_eq!(pa, pb, "one project, not one per worktree");
        assert_eq!((pa.name.as_str(), &pa.repo), ("hub", &bare));
    }

    #[test]
    fn a_submodule_is_a_project_of_its_own_in_the_sidebars_parse_and_the_clis_run() {
        let root = temp("sub");
        let (inner, outer) = (root.join("inner"), root.join("outer"));
        repo(&inner);
        repo(&outer);
        git(&outer, &["submodule", "add", "-q", inner.to_str().unwrap(), "sub"]);
        let sub = outer.join("sub");
        let cli = of_folder(&sub).unwrap();
        assert_eq!((cli.name.as_str(), &cli.repo), ("sub", &sub), "the checkout, not the git directory under .git/modules");
        assert_ne!(cli.id, of_folder(&outer).unwrap().id, "not the superproject");
        // The sidebar parses git's own answer for the same folder: the same project.
        let said = exec::git(&sub, &GIT_ARGS).unwrap();
        assert_eq!(parse_git(&sub.to_string_lossy(), &said, true).unwrap().project, cli);
    }

    #[test]
    fn an_old_gits_relative_answer_places_a_folder_the_same_way() {
        let root = temp("relative");
        let main = root.join("app");
        repo(&main);
        std::fs::create_dir_all(main.join("src")).unwrap();
        // `git rev-parse --git-common-dir` prints a path relative to where git ran (and old gits only do so).
        let placed = parse_git(main.join("src").to_str().unwrap(), &format!("../.git\n{}\nmain\n", main.display()), true).unwrap();
        assert_eq!((placed.project.name.as_str(), &placed.project.repo, placed.branch.as_deref()), ("app", &main, Some("main")));
        // A remote machine's answer is read lexically.
        let remote = parse_git("/srv/app/src", "../.git\n/srv/app\nfix\n", false).unwrap();
        assert_eq!((remote.project.id.as_str(), remote.project.name.as_str()), ("/srv/app/.git", "app"));
        assert!(parse_git("/x", "not\na repo\n", false).is_none());
    }

    #[test]
    fn two_repositories_with_one_folder_name_get_different_lead_folders_whichever_comes_first() {
        let home = temp("home");
        let root = temp("twins");
        let (a, b) = (root.join("one/api"), root.join("two/api"));
        repo(&a);
        repo(&b);
        let (pa, pb) = (of_folder(&a).unwrap(), of_folder(&b).unwrap());
        assert_ne!(pa.id, pb.id);
        // Before either has a lead folder, asking creates nothing and names nothing it does not own.
        assert_eq!(folder(&home, &pa, false).unwrap(), crate::registry::lead_dir(&home).join("api"));
        // The second repository to start gets the hashed name; the first keeps the plain one, and each finds its own again.
        let fb = folder(&home, &pb, true).unwrap();
        let fa = folder(&home, &pa, true).unwrap();
        assert_ne!(fa, fb);
        assert_eq!(fb, crate::registry::lead_dir(&home).join("api"), "first come, first served, but only the folder's name");
        assert!(fa.file_name().unwrap().to_string_lossy().starts_with("api-"));
        assert_eq!((folder(&home, &pa, true).unwrap(), folder(&home, &pb, true).unwrap()), (fa.clone(), fb.clone()));
        assert_eq!(std::fs::read_to_string(id_file(&fb)).unwrap().trim(), pb.id);
        assert_eq!(folders(&home).len(), 2);
        // The opposite order gives the opposite plain name but never a folder that names the other repository.
        let home2 = temp("home2");
        let (fa2, fb2) = (folder(&home2, &pa, true).unwrap(), folder(&home2, &pb, true).unwrap());
        assert_eq!(fa2, crate::registry::lead_dir(&home2).join("api"));
        assert_eq!(std::fs::read_to_string(id_file(&fb2)).unwrap().trim(), pb.id);
    }

    #[test]
    fn a_worker_reports_only_to_a_lead_whose_agent_runs() {
        use serde_json::json;
        let shell = json!({"address": "t2", "state": "live", "status": null});
        let agent = json!({"address": "t10", "state": "live", "status": "idle"});
        let older = json!({"address": "t9", "state": "live", "status": "working"});
        assert_eq!(pick_lead(std::slice::from_ref(&shell)), None, "a shell is not a lead to type reports into");
        assert_eq!(pick_lead(&[shell, agent, older]).as_deref(), Some("t9"), "by number: t9 before t10");
    }
}
