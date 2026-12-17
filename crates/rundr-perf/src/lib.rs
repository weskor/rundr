//! `rundr-perf`: what a frame costs, how long the window takes to be there, and the ring of frame times the developer overlay draws. The performance rules are in `docs/architecture.md`, "Performance".
//!
//! - [`measure`]: `rundr --scene NAME --measure`, rune's headless run with a frame hook (the phases of each frame, the CPU clock, the allocations), as JSON, with a calibration loop to state it against.
//! - [`startup`]: `rundr --measure-startup`, the steps of the start against a core of our own.
//! - [`run`]: the window run to its end under either of them.
//! - [`frames`]: the last second of frames as rune reports them, for the overlay.

#![forbid(unsafe_code)]

pub mod frames;
pub mod scripts;
pub mod measure;
pub mod run;
pub mod startup;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Where a measuring run writes its JSON: the file `--measure-out FILE` names, and nowhere else. There is no default and nothing goes to the system's temp folder, so a run that is
/// killed leaves at most `FILE.part` and `FILE.script` beside the file it was told to write (`scripts/perf.sh` keeps them in its own run folder and removes them).
pub fn out_file(argv: &[String]) -> Result<PathBuf, String> {
    argv.iter()
        .position(|a| a == "--measure-out")
        .and_then(|i| argv.get(i + 1))
        .filter(|v| !v.is_empty() && !v.starts_with("--"))
        .map(PathBuf::from)
        .ok_or_else(|| "a measuring run needs --measure-out FILE: where its JSON goes".to_owned())
}

/// `FILE` with `suffix` appended to its name: the file a run keeps beside its result (`.part`, `.script`).
pub fn beside(file: &Path, suffix: &str) -> PathBuf {
    let mut name: OsString = file.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Writes a run's JSON to `file` whole: `FILE.part`, then a rename, so a reader never sees half of it.
pub fn write_out(file: &Path, json: &str) -> Result<(), String> {
    let part = beside(file, ".part");
    std::fs::write(&part, format!("{json}\n")).map_err(|e| format!("{}: {e}", part.display()))?;
    std::fs::rename(&part, file).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        format!("{}: {e}", file.display())
    })
}
