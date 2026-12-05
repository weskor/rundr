//! The two files the engine writes for the board's page, `board/snapshot.json` and `board/places.json` in its folder: what a window last read of them. They are looked at with the rest of the
//! engine's files (`client::Look`, on a worker, two stats a turn) and handed over whole (`client::Client::adopt`); nothing here is read on the window's thread after the window's first read.
//!
//! A file is read only when its own signature moved, by `rundr_board::read`, which `rundr board` reads with too: not at all when it is over [`MAX_BYTES`], and its rows one at a time (a task or a place that
//! does not read, a state an older window does not know or a field it lacks, is counted and left out, and the rest are shown: [`Trouble`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use rundr_board::{Places, Snapshot, places_file, snapshot_file};
pub use rundr_board::{MAX_BYTES, Trouble};

/// The folder of the board's files, inside the engine's folder.
pub const DIR: &str = "board";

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

/// Reads the files that `moved` names over `before`, through the board's one tolerant reader (`rundr_board::read`): one that is not there is none, one that does not read leaves what was read of it and says why.
/// The other file is not touched: what was read of it is shared, not copied.
pub fn read(engine_dir: &Path, before: &BoardFiles, moved: [bool; 2]) -> BoardFiles {
    let dir = dir(engine_dir);
    let mut now = before.clone();
    if moved[0] {
        match snapshot_file::read(&dir) {
            Ok(None) => (now.snapshot, now.snapshot_trouble) = (None, Trouble::default()),
            Ok(Some(loaded)) => (now.snapshot, now.snapshot_trouble) = (Some(Arc::new(loaded.value)), loaded.trouble),
            Err(error) => now.snapshot_trouble = Trouble { error: Some(error), ..Trouble::default() },
        }
    }
    if moved[1] {
        match places_file::read(&dir) {
            Ok(None) => (now.places, now.places_trouble) = (None, Trouble::default()),
            Ok(Some(loaded)) => (now.places, now.places_trouble) = (Some(Arc::new(loaded.value)), loaded.trouble),
            Err(error) => now.places_trouble = Trouble { error: Some(error), ..Trouble::default() },
        }
    }
    now
}

#[cfg(test)]
#[path = "boardfiles_tests.rs"]
mod tests;
