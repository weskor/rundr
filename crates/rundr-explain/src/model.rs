//! The data of a change review, as serde structs that read and write the same JSON as the TypeScript
//! reference (`tools/explain-mr/src/shared/types.ts`): same field names, `camelCase` where the TS has it,
//! optional fields left out when empty. A file written by either side loads on the other.
//!
//! Three differences from the TS types, none visible in the JSON: `DiffModel` is [`DiffIndex`], `Hunk.ref` is the
//! field `ref_`, and `version: 1` is the type [`Version`], which only accepts that one number.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

/// A full 40-hex commit id.
pub type Sha = String;
/// 12 hex: `sha1(path + "\n" + header + "\n" + raw body lines joined by "\n")`.
pub type HunkId = String;

/// The `version` field of every stored file: always 1, and a file with any other number does not load.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Version;

impl Serialize for Version {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u8(1)
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let n = u64::deserialize(d)?;
        if n == 1 { Ok(Version) } else { Err(de::Error::custom(format!("unsupported version {n}, expected 1"))) }
    }
}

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

fn is_false(b: &bool) -> bool {
    !*b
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

/// The diff between two commits (`DiffModel` in the TS).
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    File,
    Module,
    Function,
    Type,
    Data,
    Actor,
    External,
    Test,
    Config,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WNode {
    pub id: String,
    pub label: String,
    pub kind: NodeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WEdge {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: String,
    pub title: String,
    /// Plain text transcript.
    pub narration: String,
    pub hunk_id: HunkId,
    pub hunk_ref: String,
    pub path: String,
    /// Inclusive indices into `hunk.lines`, set by the validator.
    pub line_start: u32,
    pub line_end: u32,
    /// `"\n"`-joined lines, each marker + text, equal to `hunk.lines[line_start..=line_end]`.
    pub excerpt: String,
    /// Node ids lit in this step.
    pub focus: Vec<String>,
    /// Edges active in this step (a subset of `Walkthrough.edges`).
    pub edges: Vec<(String, String)>,
}

/// The model CLI that wrote a walkthrough (`none`: a summary with no model text in it). A file written before `omp` existed only says
/// `claude` or `none` and still loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cli {
    Claude,
    Omp,
    None,
}

/// How it was verified that a model ran with no tools. Only omp is verified (`claude` is run with `--tools ""` and nothing is checked).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolsOff {
    /// omp's own events (`requestControls.tools` of each assistant message) said which tools the request declared, and there were none.
    Reported,
    /// omp does not report them for this provider, so the same flags, overlay and configuration were run against a local endpoint that recorded the
    /// request omp really sent ([`crate::generator::loopback`]), and it carried none.
    Loopback,
}

impl ToolsOff {
    /// The word the JSON carries.
    pub fn as_str(self) -> &'static str {
        match self {
            ToolsOff::Reported => "reported",
            ToolsOff::Loopback => "loopback",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalkthroughMeta {
    pub generated_at: String,
    pub cli: Cli,
    pub model: Option<String>,
    pub attempts: u32,
    pub base: Sha,
    pub head: Sha,
    /// How it was shown that omp sent no tools (omp only; `claude` has its own flag and nothing is checked): `reported`, omp said so in its own events;
    /// `loopback`, omp's request was seen on a local endpoint because the provider's own events do not say. Absent from older files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools_off: Option<ToolsOff>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_reasons: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WalkthroughKind {
    Walkthrough,
    Summary,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Walkthrough {
    pub version: Version,
    pub kind: WalkthroughKind,
    pub title: String,
    pub summary: String,
    /// Empty for kind `summary`, like `edges` and `steps`.
    pub nodes: Vec<WNode>,
    pub edges: Vec<WEdge>,
    pub steps: Vec<Step>,
    pub meta: WalkthroughMeta,
}

/// Where a hunk's lines were seen from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Via {
    #[serde(default, skip_serializing_if = "is_false")]
    pub review: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub walkthrough: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HunkCoverage {
    /// Sorted indices into `hunk.lines`, changed lines only.
    pub seen: Vec<u32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub marked: bool,
    #[serde(default)]
    pub via: Via,
}

/// One file's viewed record in coverage.json: `{ "viewed": true, "digest": "<12 hex>" }`. The digest says which hunks
/// the person had read when they ticked the file, so a later edit shows as Changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileView {
    pub viewed: bool,
    pub digest: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageFile {
    pub version: Version,
    pub hunks: BTreeMap<HunkId, HunkCoverage>,
    /// By path. Left out when empty, so files written before it existed load and save unchanged.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, FileView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoteScope {
    Line,
    Hunk,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub hunk_id: HunkId,
    pub path: String,
    pub scope: NoteScope,
    pub line_idx: Option<u32>,
    /// A selection: the index in the hunk's lines of its last line (inclusive), after `line_idx`. Left out of the file
    /// for a note on one line, so files written before selections existed load unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_end: Option<u32>,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    /// The marker + text of the line for scope `line`.
    pub quote: Option<String>,
    pub body: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotesFile {
    pub version: Version,
    pub notes: Vec<Note>,
}
