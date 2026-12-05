//! The two files the engine writes for the board's page, `board/snapshot.json` and `board/places.json` in its folder: what a window last read of them. They are looked at with the rest of the
//! engine's files (`client::Look`, on a worker, two stats a turn) and handed over whole (`client::Client::adopt`); nothing here is read on the window's thread after the window's first read.
//!
//! A file is read only when its own signature moved, and not at all when it is over [`MAX_BYTES`]. Its rows are read one at a time: a task or a place that does not read (a state an older window
//! does not know, a field it lacks: written by a newer rundr) is counted and left out, and the rest are shown ([`Trouble`]).

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use rundr_board::{Place, Places, Snapshot, TaskRow, places_file, snapshot_file};
use serde::Deserialize;
use serde_json::Value;

/// The folder of the board's files, inside the engine's folder.
pub const DIR: &str = "board";

/// The most a file is read of: a bigger one is not read, and the page says so.
pub const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// What did not read of one file: why the file as a whole did not (what was read of it before stays), and how many of its rows did not (those are left out; `why` is the first one's reason).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trouble {
    pub error: Option<String>,
    pub unread: usize,
    pub why: Option<String>,
}

/// What the page shows of the board: the snapshot and the places as last read (none until the engine has written them), and what did not read of each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardFiles {
    pub snapshot: Option<Arc<Snapshot>>,
    pub places: Option<Arc<Places>>,
    pub snapshot_trouble: Trouble,
    pub places_trouble: Trouble,
}

impl BoardFiles {
    /// Why a file that is there did not read as a whole: the snapshot's reason first.
    pub fn error(&self) -> Option<&str> {
        self.snapshot_trouble.error.as_deref().or(self.places_trouble.error.as_deref())
    }

    /// How many tasks did not read, and the first one's reason: none when every row read.
    pub fn unread_tasks(&self) -> Option<(usize, &str)> {
        let t = &self.snapshot_trouble;
        (t.unread > 0).then(|| (t.unread, t.why.as_deref().unwrap_or("")))
    }
}

/// What the two files looked like: their modification times and sizes, none for a file that is not there.
pub type Sigs = [Option<(SystemTime, u64)>; 2];

pub fn dir(engine_dir: &Path) -> PathBuf {
    engine_dir.join(DIR)
}

/// Two stats.
pub fn sigs(engine_dir: &Path) -> Sigs {
    let dir = dir(engine_dir);
    [snapshot_file::FILE, places_file::FILE].map(|file| {
        let m = std::fs::metadata(dir.join(file)).ok()?;
        Some((m.modified().ok()?, m.len()))
    })
}

/// Which of the two files moved between two looks.
pub fn moved(before: &Sigs, now: &Sigs) -> [bool; 2] {
    [before[0] != now[0], before[1] != now[1]]
}

/// Reads the files that `moved` names over `before`: one that is not there is none, one that does not read leaves what was read of it and says why. The other file is not touched: what was read
/// of it is shared, not copied.
pub fn read(engine_dir: &Path, before: &BoardFiles, moved: [bool; 2]) -> BoardFiles {
    let dir = dir(engine_dir);
    let mut now = before.clone();
    if moved[0] {
        match load(&dir, snapshot_file::FILE) {
            Ok(None) => (now.snapshot, now.snapshot_trouble) = (None, Trouble::default()),
            Ok(Some(bytes)) => match snapshot_of(&bytes) {
                Ok((snapshot, trouble)) => (now.snapshot, now.snapshot_trouble) = (Some(Arc::new(snapshot)), trouble),
                Err(error) => now.snapshot_trouble = Trouble { error: Some(unreadable(snapshot_file::FILE, &error)), ..Trouble::default() },
            },
            Err(error) => now.snapshot_trouble = Trouble { error: Some(error), ..Trouble::default() },
        }
    }
    if moved[1] {
        match load(&dir, places_file::FILE) {
            Ok(None) => (now.places, now.places_trouble) = (None, Trouble::default()),
            Ok(Some(bytes)) => match places_of(&bytes) {
                Ok((places, trouble)) => (now.places, now.places_trouble) = (Some(Arc::new(places)), trouble),
                Err(error) => now.places_trouble = Trouble { error: Some(unreadable(places_file::FILE, &error)), ..Trouble::default() },
            },
            Err(error) => now.places_trouble = Trouble { error: Some(error), ..Trouble::default() },
        }
    }
    now
}

fn unreadable(file: &str, why: &serde_json::Error) -> String {
    format!("{file} does not read ({why}): it is written whole, so another version of rundr made it, or someone edited it")
}

/// The file's bytes; none when it is not there; an error in plain words when it is over [`MAX_BYTES`] or cannot be read.
fn load(dir: &Path, file: &str) -> Result<Option<Vec<u8>>, String> {
    let f = match std::fs::File::open(dir.join(file)) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{file} cannot be read: {e}")),
    };
    let mut bytes = Vec::new();
    f.take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|e| format!("{file} cannot be read: {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("{file} is over {} MiB, which the page does not read: it shows what it read before", MAX_BYTES / (1024 * 1024)));
    }
    Ok(Some(bytes))
}

#[derive(Deserialize)]
struct RawSnapshot {
    #[serde(default)]
    cursor: String,
    #[serde(default)]
    at: rundr_board::Ms,
    #[serde(default)]
    tasks: Vec<Value>,
}

#[derive(Deserialize)]
struct RawPlaces {
    #[serde(default)]
    at: rundr_board::Ms,
    #[serde(default)]
    places: Vec<Value>,
}

/// The rows of a list that read, and how many did not and why the first did not.
fn rows<T: serde::de::DeserializeOwned>(raw: Vec<Value>) -> (Vec<T>, Trouble) {
    let mut trouble = Trouble::default();
    let mut read = Vec::with_capacity(raw.len());
    for row in raw {
        match serde_json::from_value::<T>(row) {
            Ok(row) => read.push(row),
            Err(e) => {
                trouble.unread += 1;
                trouble.why.get_or_insert_with(|| e.to_string());
            }
        }
    }
    (read, trouble)
}

fn snapshot_of(bytes: &[u8]) -> Result<(Snapshot, Trouble), serde_json::Error> {
    let raw: RawSnapshot = serde_json::from_slice(bytes)?;
    let (tasks, trouble) = rows::<TaskRow>(raw.tasks);
    Ok((Snapshot { cursor: raw.cursor, at: raw.at, tasks }, trouble))
}

fn places_of(bytes: &[u8]) -> Result<(Places, Trouble), serde_json::Error> {
    let raw: RawPlaces = serde_json::from_slice(bytes)?;
    let (places, trouble) = rows::<Place>(raw.places);
    Ok((Places { at: raw.at, places }, trouble))
}

#[cfg(test)]
#[path = "boardfiles_tests.rs"]
mod tests;
