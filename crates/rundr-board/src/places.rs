//! The places of the tasks that are claimed: where each one works and what it changed there. Types and the file only (`places_file`): a later task computes them, the page reads them.

use serde::{Deserialize, Serialize};

use crate::event::{Id, Ms};

/// What a window reads from `places.json`, as of `at`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Places {
    #[serde(default)]
    pub at: Ms,
    #[serde(default)]
    pub places: Vec<Place>,
}

/// One claimed task's working place: its folder and branch, the base it is compared with, and how much it changed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    #[serde(default)]
    pub task: Id,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub base: String,
    /// Every file the task changed there, committed or not.
    #[serde(default)]
    pub files: u32,
    /// Lines added and removed by the commits on the branch since the base: no file of the working tree is read, so what is not committed has no lines.
    #[serde(default)]
    pub insertions: u32,
    #[serde(default)]
    pub deletions: u32,
    /// Tracked files changed but not committed (staged, or different by their stat from the index) plus untracked files that are not ignored.
    #[serde(default)]
    pub uncommitted: u32,
    /// There are more untracked files than the engine lists (it stops at 2,000 per folder): `uncommitted` counts only those it listed.
    #[serde(default)]
    pub more_untracked: bool,
    /// When this was read; a place the last refresh could not read again keeps the time of the read it comes from.
    #[serde(default)]
    pub at: Ms,
    #[serde(default)]
    pub overlaps: Vec<Overlap>,
}

/// Another task that changed some of the same files.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overlap {
    #[serde(default)]
    pub task: Id,
    /// The files both changed: at most ten.
    #[serde(default)]
    pub files: Vec<String>,
    /// How many more there are than `files` names.
    #[serde(default)]
    pub more: u32,
}
