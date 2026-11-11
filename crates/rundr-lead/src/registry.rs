//! `$RUNDR_HOME/lead/work.json`: the work items the lead has started. Only the `rundr` CLI writes it, always
//! as read-modify-write under a file lock and through a rename, so two CLI calls at once lose nothing and
//! the app, which only reads it, never sees half a file.

use crate::agent::Agent;
use crate::remote::Forge;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

const VERSION: u32 = 1;

/// One piece of work: a branch in its own worktree with a worker agent on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkItem {
    /// `w1`, `w2`, … never reused.
    pub id: String,
    /// The main checkout the worktree belongs to.
    pub repo: PathBuf,
    /// The repo folder's name; also `projects/<repo_name>.md`.
    pub repo_name: String,
    pub branch: String,
    /// What the branch was cut from (`origin/main`); `None` when the branch already existed.
    pub base: Option<String>,
    pub worktree: PathBuf,
    /// The task text as the lead gave it (the worker got it with a short preamble).
    pub task: String,
    pub agent: Agent,
    /// The id of the project (`project::Project::id`, the repository's common git directory) whose lead this item
    /// belongs to. Empty in an item written before projects: it then belongs to no lead.
    #[serde(default)]
    pub project: String,
    /// The worker's hc address (`t12`).
    pub terminal: String,
    /// The `herdr.space` and `herdr.tab` labels the terminal carries: the app adopts it under them.
    pub space: String,
    pub tab: String,
    /// The lead's terminal the worker reports to (`$HC_TERMINAL_ID` when started), if any.
    pub parent: Option<String>,
    /// The `origin` URL when the item was started; reviews are looked up there.
    pub origin: Option<String>,
    pub forge: Option<Forge>,
    /// Unix seconds.
    pub created: u64,
    /// Unix seconds when `rundr work done` closed it; `None` while active.
    pub done: Option<u64>,
}

impl WorkItem {
    pub fn is_active(&self) -> bool {
        self.done.is_none()
    }

    /// The repository this item's worktree must belong to: its project's common git directory (an item from before projects:
    /// the main checkout's own).
    pub fn project_dir(&self) -> PathBuf {
        if self.project.is_empty() { self.repo.join(".git") } else { PathBuf::from(&self.project) }
    }

    #[cfg(test)]
    pub(crate) fn example() -> WorkItem {
        WorkItem {
            id: "w1".into(),
            repo: "/src/app".into(),
            repo_name: "app".into(),
            branch: "feat".into(),
            base: Some("origin/main".into()),
            worktree: "/src/app-wt-feat".into(),
            task: "do it".into(),
            agent: Agent::Claude,
            project: "/src/app/.git".into(),
            terminal: "t1".into(),
            space: "sp1".into(),
            tab: "tb1".into(),
            parent: None,
            origin: Some("git@github.com:o/r.git".into()),
            forge: Some(Forge::Github),
            created: 0,
            done: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Registry {
    pub version: u32,
    /// The number the next id gets.
    pub next: u64,
    pub items: Vec<WorkItem>,
}

impl Default for Registry {
    fn default() -> Self {
        Registry { version: VERSION, next: 1, items: Vec::new() }
    }
}

impl Registry {
    pub fn get(&self, id: &str) -> Option<&WorkItem> {
        self.items.iter().find(|i| i.id == id)
    }

    /// Items not yet closed with `rundr work done`.
    pub fn active(&self) -> impl Iterator<Item = &WorkItem> {
        self.items.iter().filter(|i| i.is_active())
    }
}

/// `$RUNDR_HOME/lead`: the lead agent's working folder.
pub fn lead_dir(home: &Path) -> PathBuf {
    home.join("lead")
}

pub fn path(home: &Path) -> PathBuf {
    lead_dir(home).join("work.json")
}

/// When the file last changed, for a watcher.
pub fn mtime(home: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path(home)).ok()?.modified().ok()
}

fn read(file: &Path) -> Result<Registry, String> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Registry::default()),
        Err(e) => return Err(format!("cannot read {}: {e}", file.display())),
    };
    let reg: Registry = serde_json::from_str(&text).map_err(|e| format!("{} is not valid: {e}", file.display()))?;
    if reg.version > VERSION {
        return Err(format!("{} is version {}, newer than this rundr understands ({VERSION})", file.display(), reg.version));
    }
    Ok(reg)
}

/// The registry; a missing file is an empty one, a broken one says why. Safe to call while a CLI writes.
pub fn load(home: &Path) -> Result<Registry, String> {
    read(&path(home))
}

/// Changes the registry: locks, reads the file as it is now, runs `change`, and writes the result atomically.
/// Nothing is written when `change` fails. Concurrent callers (other processes too) run one after another.
pub fn update<T>(home: &Path, change: impl FnOnce(&mut Registry) -> Result<T, String>) -> Result<T, String> {
    let file = path(home);
    let dir = lead_dir(home);
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let lock_path = dir.join("work.lock");
    let lock: File = OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path).map_err(|e| format!("cannot open {}: {e}", lock_path.display()))?;
    lock.lock().map_err(|e| format!("cannot lock {}: {e}", lock_path.display()))?;
    let mut reg = read(&file)?;
    let out = change(&mut reg)?;
    let text = serde_json::to_string_pretty(&reg).map_err(|e| e.to_string())? + "\n";
    let tmp = dir.join("work.json.tmp");
    std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &file)).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    // The lock is released when `lock` drops, after the rename.
    Ok(out)
}

/// Reserves the next id (`w3`). Ids are handed out under the lock and never again, so two workers started at
/// the same moment cannot meet, even though one is only recorded once its worktree and terminal exist.
pub fn allocate_id(home: &Path) -> Result<String, String> {
    update(home, |reg| {
        let id = format!("w{}", reg.next);
        reg.next += 1;
        Ok(id)
    })
}

/// Records a started item.
pub fn insert(home: &Path, item: WorkItem) -> Result<(), String> {
    update(home, |reg| {
        if reg.get(&item.id).is_some() {
            return Err(format!("work item {} exists already", item.id));
        }
        reg.items.push(item);
        Ok(())
    })
}

/// An active item by id, or an error that lists what ids there are.
pub fn find_active(reg: &Registry, id: &str) -> Result<WorkItem, String> {
    match reg.get(id) {
        Some(item) if item.is_active() => Ok(item.clone()),
        Some(_) => Err(format!("work item {id} is done already")),
        None => {
            let ids: Vec<&str> = reg.active().map(|i| i.id.as_str()).collect();
            Err(if ids.is_empty() { format!("no work item {id}: none are active (see `rundr work ls`)") } else { format!("no work item {id}; active: {}", ids.join(", ")) })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rundr-lead-{name}-{}-{:x}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn many_cli_calls_at_once_each_get_their_own_id_and_lose_nothing() {
        let home = temp("registry");
        let handles: Vec<_> = (0..24)
            .map(|_| {
                let home = home.clone();
                std::thread::spawn(move || {
                    let id = allocate_id(&home).unwrap();
                    insert(&home, WorkItem { id: id.clone(), ..WorkItem::example() }).unwrap();
                    id
                })
            })
            .collect();
        let mut ids: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 24, "two callers got the same id");
        let reg = load(&home).unwrap();
        assert_eq!(reg.items.len(), 24, "an insert was overwritten");
        assert_eq!(reg.next, 25);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_broken_file_is_reported_and_never_overwritten() {
        let home = temp("broken");
        std::fs::create_dir_all(lead_dir(&home)).unwrap();
        std::fs::write(path(&home), "{ not json").unwrap();
        assert!(load(&home).unwrap_err().contains("work.json"));
        assert!(allocate_id(&home).is_err());
        assert_eq!(std::fs::read_to_string(path(&home)).unwrap(), "{ not json");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_failed_change_writes_nothing_and_done_items_cannot_be_found_again() {
        let home = temp("failed");
        insert(&home, WorkItem::example()).unwrap();
        let before = std::fs::read_to_string(path(&home)).unwrap();
        assert!(
            update(&home, |reg| -> Result<(), String> {
                reg.items.clear();
                Err("no".into())
            })
            .is_err()
        );
        assert_eq!(std::fs::read_to_string(path(&home)).unwrap(), before);
        update(&home, |reg| {
            reg.items[0].done = Some(5);
            Ok(())
        })
        .unwrap();
        let reg = load(&home).unwrap();
        assert!(find_active(&reg, "w1").unwrap_err().contains("done already"));
        assert!(find_active(&reg, "w9").unwrap_err().contains("no work item w9"));
        let _ = std::fs::remove_dir_all(&home);
    }
}
