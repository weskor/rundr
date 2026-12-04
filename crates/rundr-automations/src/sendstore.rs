//! Where send records are kept ([`crate::sendrec`]): `sends.json` in the working tree's folder of rundr's snapshots (`<RUNDR_HOME>/snapshots/<repoKey>/<tree12>/`, [`rundr_explain::snapshot::dir_for`]),
//! beside the snapshots they point at, so the same policy bounds both and nothing is ever written into the repository.
//!
//! Two processes write it (the window for what it sends, the engine for a queued message it delivers): every change is **read, changed and written again under an exclusive `flock` of `sends.lock`**, and
//! the write is atomic, so neither loses the other's. A file that cannot be read is renamed aside (`sends.json.unreadable`) and a new one begins: it is never silently overwritten.
//!
//! **Bound.** At most [`RECORDS_MAX`] records for a working tree; past it, the oldest finished ones go first, and a finished record older than [`KEEP_MS`] goes whatever the count. A record that is still
//! open (queued, sent, working, needing the person) is never dropped for age. The snapshots they point at are bounded by `rundr_explain::snapshot::KEPT_SEND`: a record whose snapshot was pruned
//! says so ([`snapshot_kept`]) and its "Show changes" is off.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::Ms;
use crate::sendrec::{Record, State};

pub const VERSION: u32 = 1;
/// The most records kept for one working tree.
pub const RECORDS_MAX: usize = 100;
/// How long a finished record is kept: 30 days.
pub const KEEP_MS: Ms = 30 * 24 * 3_600_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub records: Vec<Record>,
}

fn path(dir: &Path) -> PathBuf {
    dir.join("sends.json")
}

/// What changes when the file is written: modification time and size.
pub fn signature(dir: &Path) -> Option<(std::time::SystemTime, u64)> {
    let m = std::fs::metadata(path(dir)).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// The records, oldest first; none where there is no file.
pub fn load(dir: &Path) -> File {
    read(dir).unwrap_or_default()
}

fn read(dir: &Path) -> Option<File> {
    let text = std::fs::read_to_string(path(dir)).ok()?;
    match serde_json::from_str::<File>(&text) {
        Ok(f) => Some(f),
        Err(_) => {
            let _ = std::fs::rename(path(dir), dir.join("sends.json.unreadable"));
            None
        }
    }
}

/// Drops what the bound says goes ([`RECORDS_MAX`], [`KEEP_MS`]).
pub fn trim(file: &mut File, now: Ms) {
    file.records.retain(|r| r.state.is_open() || now - r.at <= KEEP_MS);
    while file.records.len() > RECORDS_MAX {
        // The oldest finished one; else (a hundred open ones) the oldest of all.
        let at = file.records.iter().position(|r| !r.state.is_open()).unwrap_or(0);
        file.records.remove(at);
    }
}

/// Reads the records of `dir` under the lock, lets `change` change them, trims and writes them back (when `change` left anything different). What `change` answers is returned.
pub fn update<R>(dir: &Path, now: Ms, change: impl FnOnce(&mut File) -> R) -> std::io::Result<R> {
    std::fs::create_dir_all(dir)?;
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("sends.lock"))?;
    lock.lock()?;
    let mut file = read(dir).unwrap_or_default();
    let before = file.clone();
    let out = change(&mut file);
    file.version = VERSION;
    trim(&mut file, now);
    if file != before {
        crate::store::write_atomic(&path(dir), &(serde_json::to_string(&file).map_err(std::io::Error::other)? + "\n"))?;
    }
    let _ = lock.unlock();
    Ok(out)
}

/// Adds `record`; an earlier record of the same notes that was sent and not finished is [`crate::sendrec::Event::Again`]: superseded.
pub fn add(dir: &Path, now: Ms, record: Record) -> std::io::Result<String> {
    update(dir, now, |file| {
        let notes: Vec<String> = record.notes().into_iter().map(str::to_owned).collect();
        if !notes.is_empty() {
            for old in file.records.iter_mut().filter(|r| r.id != record.id && r.notes() == notes.iter().map(String::as_str).collect::<Vec<_>>()) {
                old.feed(crate::sendrec::Event::Again);
            }
        }
        let id = record.id.clone();
        file.records.push(record);
        id
    })
}

/// Gives record `id` an event; the effects, none for a record that is not there.
pub fn feed(dir: &Path, now: Ms, id: &str, event: crate::sendrec::Event) -> std::io::Result<Vec<crate::sendrec::Effect>> {
    update(dir, now, |file| file.records.iter_mut().find(|r| r.id == id).map(|r| r.feed(event)).unwrap_or_default())
}

/// Whether the snapshot a record points at is still kept.
pub fn snapshot_kept(snapshots: &Path, record: &Record) -> bool {
    record.snapshot.as_deref().is_some_and(|id| rundr_explain::snapshot::find(snapshots, id).is_some())
}

/// Whether the record is one the machine still follows (and so the window asks the core about).
pub fn follows(record: &Record) -> bool {
    matches!(record.state, State::Sent | State::Working { .. } | State::NeedsYou { .. })
}
