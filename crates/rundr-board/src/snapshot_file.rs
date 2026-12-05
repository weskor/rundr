//! The snapshot a window reads: `snapshot.json` beside the log, written whole or not at all (a temporary file of its own in the same folder, then a rename), readable by its user only.

use std::io;
use std::path::Path;

use crate::command::Snapshot;
use crate::fsutil;

pub const FILE: &str = "snapshot.json";

pub fn write(dir: &Path, snapshot: &Snapshot) -> io::Result<()> {
    fsutil::write_whole(dir, FILE, &serde_json::to_vec(snapshot).map_err(io::Error::other)?)
}

/// The snapshot; none when there is not one yet; an error, with the file's name and why, when it is there and does not read (the writer renames it whole, so a half-written one is not seen:
/// it is one another version wrote).
pub fn read(dir: &Path) -> io::Result<Option<Snapshot>> {
    fsutil::read_json(dir, FILE)
}
