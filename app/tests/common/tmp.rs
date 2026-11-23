//! Scratch folders for tests: one owned guard that removes its folder when it is dropped, panicking test or not.
//!
//! This file is the only place a test makes a folder under the system temp dir. It is shared by the integration tests
//! (`mod common`) and the unit tests (`#[path]` in `main.rs`), so both make and remove folders the same way. Folders are
//! named `rundr-<tag>-<random>`, so a leftover can be traced to the test that made it.
//!
//! A test that hands the folder to a process it started (the headless app, a fake CLI) must end that process before the guard goes
//! out of scope: declare the guard first, so it is dropped last.
#![allow(dead_code)] // each test binary uses its own part of this module

use std::ffi::OsStr;
use std::ops::Deref;
use std::path::Path;

pub struct Tmp {
    dir: tempfile::TempDir,
}

impl Tmp {
    /// A new, empty folder named `rundr-<tag>-<random>`.
    pub fn new(tag: &str) -> Tmp {
        let dir = tempfile::Builder::new().prefix(&format!("rundr-{tag}-")).tempdir().expect("make a scratch folder");
        Tmp { dir }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }
}

impl Deref for Tmp {
    type Target = Path;
    fn deref(&self) -> &Path {
        self.dir.path()
    }
}

impl AsRef<Path> for Tmp {
    fn as_ref(&self) -> &Path {
        self.dir.path()
    }
}

impl AsRef<OsStr> for Tmp {
    fn as_ref(&self) -> &OsStr {
        self.dir.path().as_os_str()
    }
}

impl Drop for Tmp {
    /// A test may have made a folder it cannot read or enter (mode 000) on purpose: give every folder below back its owner's access, so
    /// the removal that follows (the `TempDir`'s own drop) can reach everything. Links are not followed, a dangling one is just removed.
    fn drop(&mut self) {
        reopen(self.dir.path());
    }
}

fn reopen(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::symlink_metadata(dir) else { return };
    if !meta.is_dir() {
        return;
    }
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        reopen(&entry.path());
    }
}
