//! What is read of a repository, as serde structs: a change (two commits), its commits, and its diff as files, hunks and lines. The JSON is part of the session
//! files `rundr-explain` keeps: `camelCase` names, optional fields left out when empty (`ref` is the field `ref_`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

fn is_false(b: &bool) -> bool {
    !*b
}

/// A full 40-hex commit id.
pub type Sha = String;

/// 12 hex: `sha1(path + "\n" + header + "\n" + raw body lines joined by "\n")`.
pub type HunkId = String;

/// The first character of a diff line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Marker {
    #[serde(rename = " ")]
    Context,
    #[serde(rename = "+")]
    Add,
    #[serde(rename = "-")]
    Del,
}

impl Marker {
    /// The character git prints.
    pub fn as_char(self) -> char {
        match self {
            Marker::Context => ' ',
            Marker::Add => '+',
            Marker::Del => '-',
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub marker: Marker,
    pub text: String,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    /// `\ No newline at end of file` followed this line.
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_eol: bool,
}

impl DiffLine {
    /// A `+` or `-` line: the unit coverage counts.
    pub fn is_changed(&self) -> bool {
        self.marker != Marker::Context
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub id: HunkId,
    /// `H1`..`Hn`, numbered over the whole diff in order.
    #[serde(rename = "ref")]
    pub ref_: String,
    /// The full `@@ -a,b +c,d @@ section` line.
    pub header: String,
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    /// The text after the second `@@`: what git's funcname match found.
    pub section: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffFile {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub binary: bool,
    pub is_lock: bool,
    /// The file's type changed (a file became a symlink or the reverse; raw status `T`). git prints it as two sections the
    /// kit's parser reads as two files, so no view can show it as one: like a binary file it is shown and not counted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub typechange: bool,
    pub additions: u32,
    pub deletions: u32,
    pub hunks: Vec<Hunk>,
}

/// The diff between two commits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffIndex {
    pub base: Sha,
    pub head: Sha,
    pub files: Vec<DiffFile>,
}

/// What to review: one commit, a range (`a..b`, `a...b`) or a PR/MR number, in the repository at `repo`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeSpec {
    pub repo: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(flatten)]
    pub target: Target,
}

/// The one of `range`, `pr`, `commit` a [`ChangeSpec`] carries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    Range(String),
    Pr(String),
    Commit(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit {
    pub sha: Sha,
    pub subject: String,
    pub body: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Forge {
    Github,
    Gitlab,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedChange {
    pub repo_root: String,
    pub repo_key: String,
    pub base: Sha,
    pub head: Sha,
    pub title: String,
    pub description: String,
    pub commits: Vec<Commit>,
    pub pr: Option<u32>,
    pub forge: Option<Forge>,
    /// For example `nudge #12` or `rundr 479b583`.
    pub label: String,
    /// What a worktree's work is compared against, for example `origin/main` (the branch it will merge into). `None` for a change that
    /// was not made from a worktree, for the default branch with nothing to compare against, and for sessions saved before this was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub against: Option<String>,
    /// The branch the worktree was on when the change was made from it (`None` for a detached head, a change that was not made from a worktree, and
    /// sessions saved before this was kept). It is what a walkthrough is carried across a rebase by ([`crate::lineage`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The change is the uncommitted state of a worktree (see [`rundr_git::worktree`]): `base` and `head` are both the commit HEAD was at, and the session is
    /// `<head12>..worktree` ([`crate::paths`]). Left out of the file when false, so every other session is written as it was.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub worktree: bool,
}
