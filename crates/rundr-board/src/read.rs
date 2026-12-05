//! The one tolerant reader of the board's two files (`snapshot.json`, `places.json`): the page's client and `rundr board` both read through it. A file is read only up to [`MAX_BYTES`]; its rows are read
//! one at a time, and a row that does not read (a state an older reader does not know, a field it lacks: written by a newer rundr) is counted and left out, with the first one's reason, while the rest are
//! shown ([`Trouble`]). A file that does not read as a whole is an error in plain words, naming the file.

use std::io::{self, Read};
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

/// The most a file is read of: a bigger one is not read, and the reader says so.
pub const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// What did not read of one file: why the file as a whole did not (what was read of it before stays; the reader of the files sets it), and how many of its rows did not (those are left out; `why` is the first
/// one's reason).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trouble {
    pub error: Option<String>,
    pub unread: usize,
    pub why: Option<String>,
}

/// A file as read: what read of it, and what did not.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded<T> {
    pub value: T,
    pub trouble: Trouble,
}

/// The file's bytes; none when it is not there; an error in plain words when it is over [`MAX_BYTES`] or cannot be read.
pub(crate) fn load(dir: &Path, file: &str) -> Result<Option<Vec<u8>>, String> {
    let f = match std::fs::File::open(dir.join(file)) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{file} cannot be read: {e}")),
    };
    let mut bytes = Vec::new();
    f.take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|e| format!("{file} cannot be read: {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("{file} is over {} MiB, which is not read", MAX_BYTES / (1024 * 1024)));
    }
    Ok(Some(bytes))
}

pub(crate) fn unreadable(file: &str, why: &serde_json::Error) -> String {
    format!("{file} does not read ({why}): it is written whole, so another version of rundr made it, or someone edited it")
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

#[derive(Deserialize)]
struct RawSnapshot {
    #[serde(default)]
    cursor: String,
    #[serde(default)]
    at: crate::Ms,
    #[serde(default)]
    tasks: Vec<Value>,
    #[serde(default)]
    omitted: usize,
}

#[derive(Deserialize)]
struct RawPlaces {
    #[serde(default)]
    at: crate::Ms,
    #[serde(default)]
    places: Vec<Value>,
}

pub(crate) fn snapshot_of(bytes: &[u8]) -> Result<Loaded<crate::Snapshot>, serde_json::Error> {
    let raw: RawSnapshot = serde_json::from_slice(bytes)?;
    let (tasks, trouble) = rows::<crate::TaskRow>(raw.tasks);
    Ok(Loaded { value: crate::Snapshot { cursor: raw.cursor, at: raw.at, tasks, omitted: raw.omitted }, trouble })
}

pub(crate) fn places_of(bytes: &[u8]) -> Result<Loaded<crate::Places>, serde_json::Error> {
    let raw: RawPlaces = serde_json::from_slice(bytes)?;
    let (places, trouble) = rows::<crate::Place>(raw.places);
    Ok(Loaded { value: crate::Places { at: raw.at, places }, trouble })
}
