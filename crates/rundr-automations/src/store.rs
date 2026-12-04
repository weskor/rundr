//! Files under `$RUNDR_HOME/automations/`:
//!
//! ```text
//! automations.json         the definitions, the per-workspace overrides and the Settings switches, one human-editable file with a schema version
//! state/<workspace>.json   per workspace: each automation's status, cursor, saved script state, run count, last run and last output
//! history/<workspace>.json per workspace: the last runs (Settings' "history size", 200 by default), newest last
//! ```
//!
//! Writes are atomic (a temporary file in the same folder, synced, renamed over). A file that cannot be read (not JSON, wrong shape, a version newer than this one) is an
//! **error**, never a silent reset: the list shows it, nothing of that file runs, and the file is left exactly as it was for the person to look at or fix.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::model::{File, History, Run, TYPED_BEFORE, VERSION, WorkspaceState};
use crate::workspace::file_id;


/// What a file looked like at a look: its modification time and size (`None`: it is not there). The same signature means the same file.
pub type FileSig = Option<(std::time::SystemTime, u64)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreError(pub String);

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StoreError {}

#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
}

/// Writes `text` to `path` atomically: a temporary file in the same folder, synced, renamed over. The temporary file's name is this process's and this write's own, so two writers (two processes, or two
/// threads of one) never meet in one temporary file.
pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.tmp-{}-{}", path.file_name().and_then(|n| n.to_str()).unwrap_or("file"), std::process::id(), WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

fn read<T: serde::de::DeserializeOwned>(path: &Path, version: impl Fn(&T) -> u32) -> Result<Option<T>, StoreError> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(StoreError(format!("{}: {e}", path.display()))),
    };
    let value: T = serde_json::from_str(&text).map_err(|e| StoreError(format!("{} is not readable: {e}. Nothing in it runs; the file is left as it is.", path.display())))?;
    if version(&value) > VERSION {
        return Err(StoreError(format!("{} was written by a newer rundr (schema version {}, this one reads {VERSION}). Nothing in it runs; the file is left as it is.", path.display(), version(&value))));
    }
    Ok(Some(value))
}

/// Whether a line of the version before the core did the sending says a message was typed into a terminal and was left there ("Typed, waiting for you", "Typed, not sent: ...").
fn typed_and_waiting(output: &str) -> bool {
    output.starts_with("Typed, waiting for you") || output.starts_with("Typed, not sent")
}

impl Store {
    pub fn open(root: impl Into<PathBuf>) -> Store {
        Store { root: root.into() }
    }

    /// `$RUNDR_HOME/automations`, given `$RUNDR_HOME`.
    pub fn at_home(home: &Path) -> Store {
        Store::open(home.join("automations"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The definitions file's modification time and size, to tell whether something else changed it. `None`: it does not exist.
    pub fn signature(&self) -> Option<(std::time::SystemTime, u64)> {
        let m = fs::metadata(self.definitions_path()).ok()?;
        Some((m.modified().ok()?, m.len()))
    }

    pub fn definitions_path(&self) -> PathBuf {
        self.root.join("automations.json")
    }

    pub fn state_path(&self, workspace: &str) -> PathBuf {
        self.root.join("state").join(format!("{}.json", file_id(workspace)))
    }

    pub fn history_path(&self, workspace: &str) -> PathBuf {
        self.root.join("history").join(format!("{}.json", file_id(workspace)))
    }

    /// The definitions file: none yet is an empty one.
    pub fn load(&self) -> Result<File, StoreError> {
        Ok(read::<File>(&self.definitions_path(), |f| f.version)?.unwrap_or_default())
    }

    pub fn save(&self, file: &File) -> Result<(), StoreError> {
        let text = serde_json::to_string_pretty(file).map_err(|e| StoreError(e.to_string()))? + "\n";
        write_atomic(&self.definitions_path(), &text).map_err(|e| StoreError(format!("{}: {e}", self.definitions_path().display())))
    }

    pub fn load_state(&self, workspace: &str, name: &str) -> Result<WorkspaceState, StoreError> {
        let state = read::<WorkspaceState>(&self.state_path(workspace), |s| s.version)?;
        Ok(match state {
            Some(mut state) => {
                if state.version < TYPED_BEFORE {
                    // Written when rundr typed a message into the terminal and left it there for Enter: that line is nobody's to act on now.
                    for rt in state.automations.values_mut() {
                        if let Some(out) = rt.last_output.as_mut().filter(|o| typed_and_waiting(o)) {
                            *out = format!("left in the terminal by the previous version: {out}");
                        }
                    }
                    state.version = VERSION;
                }
                state
            }
            None => WorkspaceState { version: VERSION, workspace: workspace.to_owned(), name: name.to_owned(), automations: Default::default(), held: Vec::new(), inflight: Vec::new(), gates: Default::default() },
        })
    }

    pub fn save_state(&self, state: &WorkspaceState) -> Result<(), StoreError> {
        let text = serde_json::to_string_pretty(state).map_err(|e| StoreError(e.to_string()))? + "\n";
        write_atomic(&self.state_path(&state.workspace), &text).map_err(|e| StoreError(format!("{}: {e}", self.state_path(&state.workspace).display())))
    }

    pub fn load_history(&self, workspace: &str, name: &str) -> Result<History, StoreError> {
        let history = read::<History>(&self.history_path(workspace), |h| h.version)?;
        Ok(match history {
            Some(mut history) => {
                if history.version < TYPED_BEFORE {
                    // A row of the version before the core did the sending that says a message was typed and waits for Enter (or could not be sent): it is not recoverable, so it is marked as what it was.
                    for run in &mut history.runs {
                        if typed_and_waiting(&run.output) {
                            run.previous = true;
                        }
                    }
                    history.version = VERSION;
                }
                history
            }
            None => History { version: VERSION, workspace: workspace.to_owned(), name: name.to_owned(), runs: Vec::new() },
        })
    }

    /// Adds `run` to the workspace's history, which keeps the last `cap` (the Settings' "history size").
    pub fn append_history(&self, workspace: &str, name: &str, run: Run, cap: usize) -> Result<(), StoreError> {
        let mut history = self.load_history(workspace, name)?;
        history.name = name.to_owned();
        history.runs.push(run);
        let extra = history.runs.len().saturating_sub(cap);
        history.runs.drain(..extra);
        let text = serde_json::to_string_pretty(&history).map_err(|e| StoreError(e.to_string()))? + "\n";
        write_atomic(&self.history_path(workspace), &text).map_err(|e| StoreError(format!("{}: {e}", self.history_path(workspace).display())))
    }

    /// Deletes a workspace's state and history files (a file that is not there is fine).
    pub fn forget_workspace(&self, workspace: &str) -> Result<(), StoreError> {
        for path in [self.state_path(workspace), self.history_path(workspace)] {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(StoreError(format!("{}: {e}", path.display()))),
            }
        }
        Ok(())
    }

    /// Every workspace's state file that exists, for the CLI: `(key, name)`.
    pub fn known_workspaces(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let Ok(dir) = fs::read_dir(self.root.join("state")) {
            for entry in dir.flatten() {
                if let Ok(text) = fs::read_to_string(entry.path())
                    && let Ok(state) = serde_json::from_str::<WorkspaceState>(&text)
                {
                    out.push((state.workspace, state.name));
                }
            }
        }
        out.sort();
        out
    }
}
