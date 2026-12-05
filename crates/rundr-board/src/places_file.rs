//! `places.json` beside the snapshot: where each claimed task works and what it changed there, written whole as the snapshot is, for the page to read.

use std::io;
use std::path::Path;

use crate::fsutil;
use crate::places::Places;
use crate::read::{self, Loaded};

pub const FILE: &str = "places.json";

pub fn write(dir: &Path, places: &Places) -> io::Result<()> {
    fsutil::write_whole(dir, FILE, &serde_json::to_vec(places).map_err(io::Error::other)?)
}

/// The places as the tolerant reader reads them ([`crate::read`]); none when there is not a file yet; an error in plain words, with the file's name and why, when it does not read at all.
pub fn read(dir: &Path) -> Result<Option<Loaded<Places>>, String> {
    match read::load(dir, FILE)? {
        None => Ok(None),
        Some(bytes) => read::places_of(&bytes).map(Some).map_err(|e| read::unreadable(FILE, &e)),
    }
}
