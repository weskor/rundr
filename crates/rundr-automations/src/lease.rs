//! One engine per user: a **leader lease** in rundr's store, OpenCode's `LeaderLease` (`packages/core/src/kv/lease.ts`: an owner, a TTL, a claim that succeeds when the lease is free, expired or already
//! the claimer's, a release that only the owner can make) over a file instead of a database.
//!
//! `automations/engine/lease.json` holds who the engine is: its owner id, its pid (a diagnostic, and the way to take the lease over at once from a process that is gone: a lease whose pid is dead is
//! free without waiting for the TTL), when it started, its [`Version`], the core it is on, the command socket's path and its heartbeat. A claim, a renewal and a release are each a read, a decision and an
//! atomic write **under an exclusive `flock` of `lease.lock`**, held for the length of that one step, so two claimers cannot both read "free" and both win. The engine renews every [`RENEW`] and
//! claims again before each run ([`Lease::confirm`]: "the lease may have passed to another process since the tick began"); a renewal or a confirmation that finds another owner means the engine
//! stands down.
//!
//! Why a lease and not a bare pid lock: a process that is alive and stuck (stopped, blocked on a dead disk) keeps a pid lock for ever; its heartbeat stops and the lease passes after [`TTL`].
//!
//! The clock is a parameter and liveness of a pid is a closure, so a test drives both.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::Ms;
use crate::store::write_atomic;

/// How long a claim holds without a heartbeat.
pub const TTL: Ms = 60_000;
/// How often the engine renews.
pub const RENEW: Ms = 20_000;

/// Which build an engine is: the package's version and when its executable was built (its modification time). A window whose build is newer than the engine's asks it to hand over.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub semver: String,
    pub built: Ms,
}

impl Version {
    /// Whether `self` is an older build than `other`.
    pub fn older_than(&self, other: &Version) -> bool {
        (semver(&self.semver), self.built) < (semver(&other.semver), other.built)
    }

    pub fn words(&self) -> String {
        let built = crate::model::iso(self.built);
        format!("{} (built {})", self.semver, built.get(..10).unwrap_or(&built))
    }
}

fn semver(v: &str) -> (u64, u64, u64) {
    let mut p = v.trim().split(['.', '-', '+']).map(|n| n.parse::<u64>().unwrap_or(0));
    (p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0))
}

/// What the lease file says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub owner: String,
    pub pid: u32,
    pub started: Ms,
    pub heartbeat: Ms,
    pub version: Version,
    /// The core the engine is on (its id), once it has connected to one.
    #[serde(default)]
    pub core: Option<String>,
    /// The command socket (see [`crate::ipc`]).
    #[serde(default)]
    pub socket: Option<String>,
    /// The engine is handing over or stopping: it takes no new run and will release the lease.
    #[serde(default)]
    pub draining: bool,
    /// The number of the board's rules the engine plays by ([`rundr_board::RULES`]); an engine from before had none: 0.
    #[serde(default)]
    pub rules: u32,
}

impl Record {
    /// Whether this record still holds the lease at `now`: heartbeat within the TTL.
    pub fn fresh(&self, now: Ms) -> bool {
        now.saturating_sub(self.heartbeat) < TTL
    }
}

/// What a look at the lease finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// No engine has ever claimed it, or the last one released it.
    Absent,
    /// An engine holds it: alive and heartbeating.
    Running(Record),
    /// A record that no longer holds anything: its heartbeat is older than the TTL, or its process is gone. Said why.
    Stale(Record, Gone),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gone {
    /// Its process does not exist.
    Dead,
    /// It exists but has not renewed within the TTL.
    Silent,
}

impl Seen {
    pub fn running(&self) -> Option<&Record> {
        match self {
            Seen::Running(r) => Some(r),
            _ => None,
        }
    }
}

/// Where the lease and the engine's other files live under the store's root (`automations/`).
pub fn dir_of(store_root: &Path) -> PathBuf {
    store_root.join("engine")
}

fn path(dir: &Path) -> PathBuf {
    dir.join("lease.json")
}

/// The exclusive lock around one step of the lease.
#[derive(Debug)]
struct Step {
    _file: fs::File,
}

impl Step {
    fn take(dir: &Path) -> std::io::Result<Step> {
        fs::create_dir_all(dir)?;
        let file = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("lease.lock"))?;
        file.lock()?;
        Ok(Step { _file: file })
    }
}

fn read(dir: &Path) -> Option<Record> {
    serde_json::from_str(&fs::read_to_string(path(dir)).ok()?).ok()
}

fn write(dir: &Path, record: &Record) -> std::io::Result<()> {
    write_atomic(&path(dir), &(serde_json::to_string_pretty(record).map_err(std::io::Error::other)? + "\n"))
}

/// Whether a process exists: `/proc/<pid>` where there is one, else `kill -0`.
pub fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    if Path::new("/proc/self").exists() {
        return Path::new(&format!("/proc/{pid}")).exists();
    }
    std::process::Command::new("kill").args(["-0", &pid.to_string()]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
}

/// What the lease is at `now` (a read: no lock, a file is replaced atomically). `alive`: whether a pid is a process.
pub fn look(dir: &Path, now: Ms, alive: &dyn Fn(u32) -> bool) -> Seen {
    match read(dir) {
        None => Seen::Absent,
        Some(r) if !alive(r.pid) => Seen::Stale(r, Gone::Dead),
        Some(r) if !r.fresh(now) => Seen::Stale(r, Gone::Silent),
        Some(r) => Seen::Running(r),
    }
}

/// An engine's hold on the lease.
#[derive(Debug)]
pub struct Lease {
    dir: PathBuf,
    record: Record,
}

/// Why a claim did not succeed.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// A live engine holds it.
    Taken(Box<Record>),
    /// The files could not be used.
    Io(String),
}

impl Lease {
    /// Takes the lease for `me` when it is free, stale (silent past the TTL, or its process gone) or already `me`'s. `me.owner` names this engine.
    pub fn claim(dir: &Path, mut me: Record, now: Ms, alive: &dyn Fn(u32) -> bool) -> Result<Lease, Refused> {
        let _step = Step::take(dir).map_err(|e| Refused::Io(format!("{}: {e}", dir.display())))?;
        match look(dir, now, alive) {
            Seen::Running(other) if other.owner != me.owner => return Err(Refused::Taken(Box::new(other))),
            _ => {}
        }
        me.heartbeat = now;
        me.draining = false;
        write(dir, &me).map_err(|e| Refused::Io(format!("{}: {e}", path(dir).display())))?;
        Ok(Lease { dir: dir.to_owned(), record: me })
    }

    pub fn record(&self) -> &Record {
        &self.record
    }

    /// Writes the heartbeat. False when the lease is no longer this engine's (another owner holds it, or the file is gone): the engine stands down.
    pub fn renew(&mut self, now: Ms) -> bool {
        self.rewrite(now, |_| {})
    }

    /// The claim made again before a run: true while the lease is still this engine's. Renews as it confirms, so a run that starts is a heartbeat.
    pub fn confirm(&mut self, now: Ms) -> bool {
        self.rewrite(now, |_| {})
    }

    /// Changes what the record says of the engine (the core it is on, that it is draining) and heartbeats; false when the lease is not this engine's any more.
    pub fn update(&mut self, now: Ms, change: impl FnOnce(&mut Record)) -> bool {
        self.rewrite(now, change)
    }

    fn rewrite(&mut self, now: Ms, change: impl FnOnce(&mut Record)) -> bool {
        let Ok(_step) = Step::take(&self.dir) else { return false };
        match read(&self.dir) {
            Some(on_disk) if on_disk.owner == self.record.owner => {}
            _ => return false,
        }
        change(&mut self.record);
        self.record.heartbeat = now;
        write(&self.dir, &self.record).is_ok()
    }

    /// Gives the lease up, only while it is this engine's.
    pub fn release(self) {
        let Ok(_step) = Step::take(&self.dir) else { return };
        if read(&self.dir).is_some_and(|r| r.owner == self.record.owner) {
            let _ = fs::remove_file(path(&self.dir));
        }
    }
}

/// Why a store-level edit could not begin.
#[derive(Debug, PartialEq, Eq)]
pub enum Busy {
    /// An engine holds the lease: it owns the files, and the change is asked of it.
    Engine(Box<Record>),
    /// The lock could not be taken.
    Io(String),
}

/// A change made over the store by a process that is not the engine (a window or the command line with none running): the lock of the lease, held for as long as the change takes, after a look
/// that finds no engine holding the lease. A claim waits for the lock, so an engine that starts meanwhile starts after the change and loads it, and no other editor is in the files at the same
/// time. Held for a read, a command and a write: never while waiting for a person or the core.
#[derive(Debug)]
pub struct Edit {
    _step: Step,
}

impl Edit {
    /// Takes the lock (waiting for whatever holds it for a step), then looks at the lease: an engine that holds it is not edited around.
    pub fn begin(dir: &Path, now: Ms, alive: &dyn Fn(u32) -> bool) -> Result<Edit, Busy> {
        let step = Step::take(dir).map_err(|e| Busy::Io(format!("{}: {e}", dir.display())))?;
        match look(dir, now, alive) {
            Seen::Running(record) => Err(Busy::Engine(Box::new(record))),
            _ => Ok(Edit { _step: step }),
        }
    }
}

/// A lease left behind as a crash would leave it, for a test.
#[cfg(test)]
pub(crate) fn leave_behind(dir: &Path, record: &Record) {
    use std::io::Write as _;
    fs::create_dir_all(dir).unwrap();
    let mut f = fs::File::create(path(dir)).unwrap();
    f.write_all(serde_json::to_string(record).unwrap().as_bytes()).unwrap();
}
