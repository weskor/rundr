//! `places.json` beside the snapshot: where each claimed task works and what it changed there, written whole as the snapshot is, for the page to read.

use std::io;
use std::path::Path;

use crate::fsutil;
use crate::places::Places;

pub const FILE: &str = "places.json";

pub fn write(dir: &Path, places: &Places) -> io::Result<()> {
    fsutil::write_whole(dir, FILE, &serde_json::to_vec(places).map_err(io::Error::other)?)
}

/// The places; none when there is not a file yet; an error, with the file's name and why, when it does not read.
pub fn read(dir: &Path) -> io::Result<Option<Places>> {
    fsutil::read_json(dir, FILE)
}
