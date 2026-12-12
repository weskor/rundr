//! What the engine writes for the windows of the Agent panel (docs/agent-panel.md): `engine/show.json`, the table of what every terminal shows ([`rundr_show::Snapshot`]), with the engine that wrote it.
//!
//! It is a file of its own, not part of `live.json`: sixty-four specs of 64 KiB would be written again with every other change of the engine. It is written whole or not at all (a new file renamed over
//! the old, mode 0600, as the engine's other files are), whenever the table changed. A window reads it when its signature moved ([`crate::client::Look`], on a worker) and reads no file over
//! [`MAX_BYTES`]: such a file counts as empty. **Whose it is:** the file says which engine wrote it (its pid and the time it started, as the lease has them); a window shows it only while the lease says
//! that engine runs, so a file a dead engine left, or another engine's, shows nothing. An engine that starts takes the file away: the table is not kept across a restart.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rundr_show::Snapshot;
use serde::{Deserialize, Serialize};

use crate::model::Ms;

pub const FILE: &str = "show.json";

/// The most a window reads of the file, in bytes: a larger one is not read at all.
pub const MAX_BYTES: u64 = 8 << 20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShowFile {
    /// The engine that wrote it: its process and the time it started.
    pub pid: u32,
    pub started: Ms,
    pub snapshot: Snapshot,
}

fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// Writes the file whole, or not at all: to a new file in the same folder (mode 0600, never over one that is there), synced, then renamed over the old.
pub fn write(dir: &Path, file: &ShowFile) -> std::io::Result<()> {
    use std::io::Write;
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let text = serde_json::to_string(file).map_err(std::io::Error::other)? + "\n";
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{FILE}.tmp-{}-{}", std::process::id(), WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    {
        let mut f = options.open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path(dir)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// The file is taken away (an engine that starts). A file that is not there is as it should be.
pub fn remove(dir: &Path) {
    let _ = std::fs::remove_file(path(dir));
}

/// What changes when [`write`] writes: modification time and size.
pub fn signature(dir: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path(dir)).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// The file, when it is there, is at most [`MAX_BYTES`] and reads. Anything else is none: what is shown from it is nothing.
pub fn read(dir: &Path) -> Option<ShowFile> {
    let file = std::fs::File::open(path(dir)).ok()?;
    if file.metadata().ok()?.len() > MAX_BYTES {
        return None;
    }
    let mut text = String::new();
    file.take(MAX_BYTES + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 > MAX_BYTES {
        return None;
    }
    serde_json::from_str(&text).ok()
}

/// What a window shows: the table the file holds when it is the running engine's (`engine`: its pid and start, from the lease) and within the limits an engine keeps, nothing otherwise. It runs on the
/// look's worker, so that the window never checks more than [`rundr_show::MAX_PANELS`] entries of [`rundr_show::MAX_BYTES`] each: a file with more, or an entry whose spec is longer as JSON, shows nothing.
pub fn shown(dir: &Path, engine: Option<(u32, Ms)>) -> Snapshot {
    let Some(engine) = engine else { return Snapshot::default() };
    read(dir).filter(|f| (f.pid, f.started) == engine).map(|f| f.snapshot).filter(within_limits).unwrap_or_default()
}

fn within_limits(snapshot: &Snapshot) -> bool {
    snapshot.panels.len() <= rundr_show::MAX_PANELS && snapshot.panels.iter().all(|e| serde_json::to_vec(&e.spec).is_ok_and(|json| json.len() <= rundr_show::MAX_BYTES))
}
