//! The merge requests of the workspaces, as **one poller** reads them: the engine's. While an engine runs, the forge is asked about a workspace's request by the engine alone (for the `forge` automations
//! that listen to it, and for the workspaces a window says it shows: [`crate::ipc::Ask::Watch`]); it writes what it found to `engine/requests.json`, and the window's request watcher (the sidebar's
//! request line, the Changes view's Overview) **reads that file** instead of calling `gh` and `glab` itself. With no engine running the window polls by itself, as it always did. A window's "Refresh" asks the
//! engine over the socket (`Ask::Watch { refresh }`); the file says when each workspace was last answered, and the views say how old what they show is.
//!
//! The file is what the engine saw, not a decision: nothing here is sent anywhere, and a window that reads a file it cannot parse shows nothing from it (and polls for itself when no engine runs).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::Ms;
use crate::store::write_atomic;
use rundr_explain::forge::events::Event;
use rundr_explain::forge::{Known, RequestInfo};

/// How long the engine keeps polling for a window that said it shows a workspace: the window says it again every minute while it is open, so a window that is gone stops costing requests in three.
pub const WANTED_FOR: Ms = 180_000;

/// How often a window says which workspaces it shows.
pub const SAY_EVERY: Ms = 60_000;

/// The most events a workspace's entry keeps: what a window that was not looking can still tell.
pub const EVENTS_KEPT: usize = 8;

/// One event of a request, told once: the window toasts the ones whose `seq` it has not seen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Told {
    pub seq: u64,
    pub at: Ms,
    pub event: Event,
}

/// What the engine knows of one workspace's request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fact {
    /// The branch it was asked for: a window on another branch does not take it.
    pub branch: String,
    /// The open request (or the one that just ended), as the last read said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<RequestInfo>,
    /// Where it is: the project and the number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known: Option<Known>,
    /// The account's login on the host, once asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewer: Option<(String, String)>,
    /// When the last poll that landed was answered (a fingerprint that had not moved counts): how fresh the view of it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polled_at: Option<Ms>,
    /// The poll was given up on after repeated failures; a refresh asks again.
    #[serde(default)]
    pub given_up: bool,
    /// Why it is not polled, in words, when it is not (given up on, a CLI missing or signed out).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<String>,
    /// The events told since the engine began (the newest [`EVENTS_KEPT`]), and the number of the last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<Told>,
    #[serde(default)]
    pub seq: u64,
}

/// `requests.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facts {
    /// The engine that wrote it (its process and when it started): what a window compares to be sure the file is of the engine that runs.
    pub pid: u32,
    pub started: Ms,
    pub at: Ms,
    pub workspaces: BTreeMap<String, Fact>,
}

impl Facts {
    /// An event of `workspace`'s request was told: kept with the next number.
    pub fn told(&mut self, workspace: &str, event: Event, now: Ms) {
        let fact = self.workspaces.entry(workspace.to_owned()).or_default();
        fact.seq += 1;
        fact.events.push(Told { seq: fact.seq, at: now, event });
        let over = fact.events.len().saturating_sub(EVENTS_KEPT);
        fact.events.drain(..over);
    }
}

fn path(dir: &Path) -> PathBuf {
    dir.join("requests.json")
}

pub fn write(dir: &Path, facts: &Facts) -> std::io::Result<()> {
    write_atomic(&path(dir), &(serde_json::to_string(facts).map_err(std::io::Error::other)? + "\n"))
}

pub fn read(dir: &Path) -> Option<Facts> {
    serde_json::from_str(&std::fs::read_to_string(path(dir)).ok()?).ok()
}

/// What changes when [`write`] writes: modification time and size.
pub fn signature(dir: &Path) -> Option<(std::time::SystemTime, u64)> {
    let m = std::fs::metadata(path(dir)).ok()?;
    Some((m.modified().ok()?, m.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_keeps_the_next_number_and_only_the_newest_are_kept() {
        let mut facts = Facts::default();
        for n in 0..12 {
            facts.told("w", Event::ChecksPassed { count: n }, n as Ms);
        }
        let fact = &facts.workspaces["w"];
        assert_eq!((fact.seq, fact.events.len()), (12, EVENTS_KEPT));
        assert_eq!(fact.events.first().map(|t| t.seq), Some(5), "the oldest were dropped, the numbers kept");
    }

    #[test]
    fn a_file_the_engine_wrote_reads_back_and_one_that_is_not_json_reads_as_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut facts = Facts { pid: 7, started: 1, at: 5, ..Facts::default() };
        facts.told("w", Event::Conflicts, 5);
        write(dir.path(), &facts).unwrap();
        assert_eq!(read(dir.path()), Some(facts));
        std::fs::write(dir.path().join("requests.json"), "{ not json").unwrap();
        assert_eq!(read(dir.path()), None);
    }
}
