//! What only the running engine knows, written for the windows and the command line to read: `automations/engine/live.json`.
//!
//! Everything the person's lists show that survives a restart is in the store (definitions, runtime state, held messages, history). What does not is the engine's own present: why a message waits
//! (`Delivering { why }`), the note a list row carries while a run is in flight, what a hold is doing (editing, sending), and the engine itself (which build, since when, which core it is on, whether the
//! core is there). The engine writes that here whenever it changes, at most a few times a second, and a window that watches the file's signature reloads when it moves: one signature, however many
//! files the engine wrote. A window never reads it for correctness, only to show it; what it says is ignored when the engine is not running ([`state_of`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Engine, HeldPhase};
use crate::gate::Why;
use crate::lease::{self, Gone, Seen, Version};
use crate::model::Ms;
use crate::store::write_atomic;

/// The volatile facts of one workspace.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LiveWorkspace {
    /// The note a list row shows as its last output while a run is in flight, by automation.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes: BTreeMap<String, String>,
    /// Why an automation's message waits, by automation.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub waiting: BTreeMap<String, Why>,
    /// What each terminal's hold is doing, when it is not just waiting.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub phases: BTreeMap<String, HeldPhase>,
    /// Why the workspace's merge request is not being polled, when it is not (given up on after repeated failures, a CLI that is missing or signed out), in words: what
    /// [`crate::listening`] reads for a `forge` automation. Written by the process that polls.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<String>,
}

/// What the engine knows that the files do not, by workspace.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Live {
    #[serde(default)]
    pub workspaces: BTreeMap<String, LiveWorkspace>,
    /// The questions a script asks a person while its run waits: every window shows the one in front of it, the first to answer wins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asking: Vec<crate::asking::Waiting>,
}

/// Where the engine's core is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum CoreFact {
    /// Connected: the core's id and version.
    Connected { id: String, version: String },
    /// Not there (yet, or any more): why, and since when. The engine keeps its state and is looking.
    Waiting { why: String, since: Ms },
}

/// The engine itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub owner: String,
    pub pid: u32,
    pub started: Ms,
    pub version: Version,
    pub core: CoreFact,
}

/// `live.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub engine: Fact,
    #[serde(default)]
    pub live: Live,
    pub at: Ms,
    /// Goes up with every change the engine made to what the lists show (a run, a hold, a pause, a command): so the file's signature moves when a history row was added though nothing volatile changed.
    #[serde(default)]
    pub rev: u64,
}

fn path(dir: &Path) -> PathBuf {
    dir.join("live.json")
}

pub fn write(dir: &Path, snapshot: &Snapshot) -> std::io::Result<()> {
    write_atomic(&path(dir), &(serde_json::to_string(snapshot).map_err(std::io::Error::other)? + "\n"))
}

pub fn read(dir: &Path) -> Option<Snapshot> {
    serde_json::from_str(&std::fs::read_to_string(path(dir)).ok()?).ok()
}

/// What changes when [`write`] writes: modification time and size.
pub fn signature(dir: &Path) -> Option<(std::time::SystemTime, u64)> {
    let m = std::fs::metadata(path(dir)).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// What the engine is, as a window or `rundr automation why` says it first.
#[derive(Clone, Debug, PartialEq)]
pub enum EngineState {
    /// An engine holds the lease.
    Running { pid: u32, since: Ms, version: Version, core: Option<CoreFact>, draining: bool, socket: Option<String>, older: bool },
    /// None does, and why: it never ran, it stopped (released the lease), it crashed or was killed (its process is gone), or it stopped answering (its heartbeat is older than the TTL).
    NotRunning(NotRunning),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotRunning {
    Never,
    Stopped,
    Gone { pid: u32, last_seen: Ms },
    Silent { pid: u32, last_seen: Ms },
}

impl NotRunning {
    /// The sentence the page and `why` say.
    pub fn words(&self) -> String {
        self.words_with(&crate::model::iso)
    }

    /// The sentence a person reads in the window, with no process id in it: "It stopped 2 h ago." A command line says [`NotRunning::words_with`], which names the process.
    pub fn person(&self, now: Ms) -> String {
        match self {
            NotRunning::Never => "It has not been started.".to_owned(),
            NotRunning::Stopped => "It was stopped.".to_owned(),
            NotRunning::Gone { last_seen, .. } => format!("It stopped {}.", rundr_when::ago(*last_seen, now)),
            NotRunning::Silent { last_seen, .. } => format!("It stopped answering {}.", rundr_when::ago(*last_seen, now)),
        }
    }

    /// The same sentence with a time said by `when` (the window says "3 hours ago", the command line a timestamp).
    pub fn words_with(&self, when: &dyn Fn(Ms) -> String) -> String {
        match self {
            NotRunning::Never => "it has not been started".to_owned(),
            NotRunning::Stopped => "it was stopped".to_owned(),
            NotRunning::Gone { pid, last_seen } => format!("its process {pid} is gone (last seen {})", when(*last_seen)),
            NotRunning::Silent { pid, last_seen } => format!("its process {pid} has not answered since {}", when(*last_seen)),
        }
    }
}

impl EngineState {
    pub fn is_running(&self) -> bool {
        matches!(self, EngineState::Running { .. })
    }
}

/// The engine's state at `now`, from the lease and what the engine wrote. `mine`: the build that is asking (a window's): an engine that is an older build than it is `older`.
pub fn state_of(store_root: &Path, now: Ms, mine: &Version, alive: &dyn Fn(u32) -> bool) -> EngineState {
    let dir = lease::dir_of(store_root);
    match lease::look(&dir, now, alive) {
        Seen::Absent => {
            // A lease that was released leaves no record; whether an engine ever ran is told by its snapshot.
            EngineState::NotRunning(if read(&dir).is_some() { NotRunning::Stopped } else { NotRunning::Never })
        }
        Seen::Stale(r, Gone::Dead) => EngineState::NotRunning(NotRunning::Gone { pid: r.pid, last_seen: r.heartbeat }),
        Seen::Stale(r, Gone::Silent) => EngineState::NotRunning(NotRunning::Silent { pid: r.pid, last_seen: r.heartbeat }),
        Seen::Running(r) => {
            let core = read(&dir).filter(|s| s.engine.owner == r.owner).map(|s| s.engine.core);
            let older = r.version.older_than(mine);
            EngineState::Running { pid: r.pid, since: r.started, version: r.version, core, draining: r.draining, socket: r.socket, older }
        }
    }
}

impl Engine {
    /// What only this engine knows, for [`write`].
    pub fn live(&self) -> Live {
        let mut out = Live { asking: self.asking(), ..Live::default() };
        for (key, slot) in &self.slots {
            let mut w = LiveWorkspace::default();
            for (id, inst) in &slot.instances {
                if let Some(note) = &inst.note {
                    w.notes.insert(id.clone(), note.clone());
                }
                if let Some(why) = inst.runs.values().find_map(|r| if let crate::run::State::Delivering { why: Some(why), .. } = r { Some(why.clone()) } else { None }) {
                    w.waiting.insert(id.clone(), why);
                }
            }
            for (terminal, hold) in &slot.holds {
                if let Some(phase) = Self::phase_of(hold).filter(|p| *p != HeldPhase::Waiting) {
                    w.phases.insert(terminal.clone(), phase);
                }
            }
            if w != LiveWorkspace::default() {
                out.workspaces.insert(key.clone(), w);
            }
        }
        out
    }

    /// Takes what the running engine knows ([`Engine::live`]) into a read-only copy.
    pub fn apply_live(&mut self, live: &Live) {
        self.remote_asks = live.asking.clone();
        for (key, slot) in &mut self.slots {
            let w = live.workspaces.get(key);
            slot.phases = w.map(|w| w.phases.clone()).unwrap_or_default();
            for (id, inst) in &mut slot.instances {
                inst.note = w.and_then(|w| w.notes.get(id).cloned());
                inst.remote_waiting = w.and_then(|w| w.waiting.get(id).cloned());
            }
        }
    }
}

impl Engine {
    /// Reads the store again, for a read-only copy: the definitions file, every workspace's state and what the running engine says it knows. Cheap enough to run each time a signature moved.
    pub fn reload(&mut self, now: Ms, live: &Live) {
        // The definitions file again, whatever its signature (the caller saw one move).
        self.sig = None;
        self.reload_if_changed();
        let keys: Vec<(String, String)> = self.slots.iter().map(|(k, s)| (k.clone(), s.ws.name.clone())).collect();
        for (key, name) in keys {
            let loaded = self.store.load_state(&key, &name);
            let Some(slot) = self.slots.get_mut(&key) else { continue };
            match loaded {
                Ok(state) => {
                    slot.holds = Engine::load_holds(&state, &mut self.next_hold);
                    slot.state = state;
                    slot.blocked = None;
                }
                Err(e) => slot.blocked = Some(e.0),
            }
        }
        let mut out = Vec::new();
        self.resync(now, &mut out);
        self.apply_live(live);
    }
}
