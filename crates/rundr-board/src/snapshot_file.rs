//! The snapshot a window reads: `snapshot.json` beside the log, written whole or not at all (a temporary file of its own in the same folder, then a rename), readable by its user only.

use std::io;
use std::path::Path;

use crate::command::Snapshot;
use crate::fsutil;
use crate::read::{self, Loaded};

pub const FILE: &str = "snapshot.json";

pub fn write(dir: &Path, snapshot: &Snapshot) -> io::Result<()> {
    fsutil::write_whole(dir, FILE, &serde_json::to_vec(snapshot).map_err(io::Error::other)?)
}

/// The snapshot as the tolerant reader reads it ([`crate::read`]); none when there is not one yet; an error in plain words, with the file's name and why, when it is there and does not read at all.
pub fn read(dir: &Path) -> Result<Option<Loaded<Snapshot>>, String> {
    match read::load(dir, FILE)? {
        None => Ok(None),
        Some(bytes) => read::snapshot_of(&bytes).map(Some).map_err(|e| read::unreadable(FILE, &e)),
    }
}
