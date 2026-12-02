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
    /// The change is the uncommitted state of a worktree (see [`crate::worktree`]): `base` and `head` are both the commit HEAD was at, and the session is
    /// `<head12>..worktree` ([`crate::paths`]). Left out of the file when false, so every other session is written as it was.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub worktree: bool,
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

/// One quoted run of a hunk with the words that say why it is shown (a step has one to four of them; see [`Step::excerpts`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Excerpt {
    pub hunk_id: HunkId,
    pub hunk_ref: String,
    pub path: String,
    /// Inclusive indices into `hunk.lines`, set by the validator.
    pub line_start: u32,
    pub line_end: u32,
    /// `"\n"`-joined lines, each marker + text, equal to `hunk.lines[line_start..=line_end]`.
    pub excerpt: String,
    /// Why this excerpt is shown, at most 120 characters; left out when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    /// Remarks on single lines of the excerpt, at most 4; the UI letters them A, B, C... across the step (the letters are not stored).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<ExcerptNote>,
    /// The excerpt was carried from an older range and its lines are no longer in the change ([`crate::lineage`]): it keeps its old text for
    /// reference, is held to no hunk and counts for nothing. Left out when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub stale: bool,
}

/// A remark on one line of an excerpt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExcerptNote {
    /// Index into this excerpt's lines (0-based), so `0..=line_end - line_start`.
    pub line: u32,
    /// At most 60 characters.
    pub title: String,
    /// At most 280 characters.
    pub body: String,
}

/// What a step is about but does not quote: a file of the diff and, optionally, a sentence on why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlsoFile {
    pub path: String,
    /// At most 120 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One excerpt of a step, borrowed: what [`Step::excerpts`] yields whether the step stores a list or only the single excerpt of its flat fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExcerptRef<'a> {
    pub hunk_id: &'a str,
    pub hunk_ref: &'a str,
    pub path: &'a str,
    pub line_start: u32,
    pub line_end: u32,
    pub excerpt: &'a str,
    pub caption: &'a str,
    pub notes: &'a [ExcerptNote],
    /// Carried from an older range and no longer in the change (see [`Excerpt::stale`]).
    pub stale: bool,
}

impl ExcerptRef<'_> {
    /// How many lines the excerpt has by its range (at least one).
    pub fn line_count(&self) -> usize {
        (self.line_end.saturating_sub(self.line_start) + 1) as usize
    }

    /// The excerpt as it is stored.
    pub fn to_excerpt(&self) -> Excerpt {
        Excerpt {
            hunk_id: self.hunk_id.to_owned(),
            hunk_ref: self.hunk_ref.to_owned(),
            path: self.path.to_owned(),
            line_start: self.line_start,
            line_end: self.line_end,
            excerpt: self.excerpt.to_owned(),
            caption: self.caption.to_owned(),
            notes: self.notes.to_vec(),
            stale: self.stale,
        }
    }
}

/// The letter the UI gives the `n`th note of a step (0-based, in order across its excerpts): A, B, C...
pub fn note_letter(n: usize) -> char {
    char::from(b'A' + u8::try_from(n % 26).unwrap_or(0))
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: String,
    pub title: String,
    /// Plain text transcript.
    pub narration: String,
    /// The flat fields `hunk_id` to `excerpt` always mirror the FIRST excerpt, so a reader that knows one excerpt per step still works, and a
    /// file written before there were several is read as one excerpt built from them.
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
    /// Present when the step needs a reviewer's judgement; absent when it only needs reading. Left out when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// The step's excerpts, 1 to 4, from any files and hunks (two of one step never overlap in a hunk). Empty means the one excerpt of the flat
    /// fields (what a file written before this existed holds, and what is written for one excerpt with no caption and no notes); otherwise the
    /// first one is what the flat fields say. Read them through [`Step::excerpts`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excerpts: Vec<Excerpt>,
    /// Files the step is about without quoting them, 0 to 8. They count as placed for the every-file rule.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<AlsoFile>,
    /// What the reviewer should be able to answer after the step, 0 to 3, each at most 160 characters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<String>,
}

impl Step {
    /// How many excerpts the step has (at least one).
    pub fn excerpt_count(&self) -> usize {
        self.excerpts.len().max(1)
    }

    /// Excerpt `i`: of the stored list, or, for a step that has none stored, the one the flat fields are.
    pub fn excerpt_at(&self, i: usize) -> Option<ExcerptRef<'_>> {
        match self.excerpts.get(i) {
            Some(e) => Some(ExcerptRef {
                hunk_id: &e.hunk_id,
                hunk_ref: &e.hunk_ref,
                path: &e.path,
                line_start: e.line_start,
                line_end: e.line_end,
                excerpt: &e.excerpt,
                caption: &e.caption,
                notes: &e.notes,
                stale: e.stale,
            }),
            None if i == 0 && self.excerpts.is_empty() => Some(ExcerptRef {
                hunk_id: &self.hunk_id,
                hunk_ref: &self.hunk_ref,
                path: &self.path,
                line_start: self.line_start,
                line_end: self.line_end,
                excerpt: &self.excerpt,
                caption: "",
                notes: &[],
                stale: false,
            }),
            None => None,
        }
    }

    /// Every excerpt in order, the first one first.
    pub fn excerpts(&self) -> impl Iterator<Item = ExcerptRef<'_>> {
        (0..self.excerpt_count()).filter_map(|i| self.excerpt_at(i))
    }

    /// The excerpts that are still in the change: what coverage, jumps and the rail's checks look at.
    pub fn live_excerpts(&self) -> impl Iterator<Item = ExcerptRef<'_>> {
        self.excerpts().filter(|e| !e.stale)
    }

    /// Every one of its excerpts is stale: the step is outdated, and counts for nothing.
    pub fn is_outdated(&self) -> bool {
        self.excerpts().all(|e| e.stale)
    }

    /// Every note of the step with its letter and the index of the excerpt it is in, in order: A, B, C... A stale excerpt's notes are not lettered: they are
    /// about lines the change no longer has.
    pub fn lettered_notes(&self) -> Vec<(char, usize, &ExcerptNote)> {
        let mut out = Vec::new();
        for (i, e) in self.excerpts().enumerate().filter(|(_, e)| !e.stale) {
            for note in e.notes {
                out.push((note_letter(out.len()), i, note));
            }
        }
        out
    }

    /// Every path the step puts a file in: those of its excerpts, then its `also` files, each once.
    pub fn paths(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for path in self.excerpts().map(|e| e.path).chain(self.also.iter().map(|a| a.path.as_str())) {
            if !out.contains(&path) {
                out.push(path);
            }
        }
        out
    }

    /// Makes the flat fields say what the first stored excerpt says (a no-op for a step that stores none), so the mirror rule holds whatever
    /// a file said.
    pub fn mirror_first(&mut self) {
        let Some(first) = self.excerpts.first() else { return };
        self.hunk_id.clone_from(&first.hunk_id);
        self.hunk_ref.clone_from(&first.hunk_ref);
        self.path.clone_from(&first.path);
        self.line_start = first.line_start;
        self.line_end = first.line_end;
        self.excerpt.clone_from(&first.excerpt);
    }

    /// Sets the excerpts and the flat fields with them (the first one). One excerpt with no caption and no notes is what the flat fields already
    /// say, so it is not stored twice: the file then reads as it did before there were several.
    pub fn set_excerpts(&mut self, list: Vec<Excerpt>) {
        if list.is_empty() {
            return;
        }
        self.excerpts = list;
        self.mirror_first();
        if self.excerpts.len() == 1 && self.excerpts[0].caption.is_empty() && self.excerpts[0].notes.is_empty() && !self.excerpts[0].stale {
            self.excerpts.clear();
        }
    }
}

/// What kind of judgement a step asks of the reviewer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LookKind {
    Tradeoff,
    Contract,
    Product,
    /// What a `look` with no kind is.
    #[default]
    Risk,
    Accessibility,
}

impl LookKind {
    /// Every kind, in the order the prompt and the validator name them.
    pub const ALL: [LookKind; 5] = [LookKind::Tradeoff, LookKind::Contract, LookKind::Product, LookKind::Risk, LookKind::Accessibility];

    /// The word the JSON carries.
    pub fn as_str(self) -> &'static str {
        match self {
            LookKind::Tradeoff => "tradeoff",
            LookKind::Contract => "contract",
            LookKind::Product => "product",
            LookKind::Risk => "risk",
            LookKind::Accessibility => "accessibility",
        }
    }

    /// The words the UI says it with.
    pub fn label(self) -> &'static str {
        match self {
            LookKind::Tradeoff => "A tradeoff to weigh",
            LookKind::Contract => "A contract to check",
            LookKind::Product => "A product call",
            LookKind::Risk => "A risk to judge",
            LookKind::Accessibility => "An accessibility call",
        }
    }
}

/// Why a step needs a close look: a behaviour change, a trade-off, a risk, a contract others rely on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    /// 10 to 200 characters.
    pub reason: String,
    /// What kind of judgement it is; absent means [`LookKind::Risk`]. Left out when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<LookKind>,
}

impl Look {
    /// A look with a reason and no stated kind.
    pub fn new(reason: impl Into<String>) -> Look {
        Look { reason: reason.into(), kind: None }
    }

    /// The kind it has: the stated one, else a risk.
    pub fn kind(&self) -> LookKind {
        self.kind.unwrap_or_default()
    }
}

/// A group of files that need no close reading, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestGroup {
    pub title: String,
    /// One sentence saying why these files need no close reading.
    pub note: String,
    /// Paths of the diff's files, in the order the group lists them.
    pub files: Vec<String>,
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
    /// Refs of hunks whose lines were not in the model's prompt because of the size budget (hunks of withheld files are not here: they are in a rest
    /// group). The generator's own record, never asked of the model. Absent when none, and from older files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub omitted_hunks: Option<Vec<String>>,
    /// Refs of hunks that were in the prompt but cut (too many lines, or a line too long), in diff order. Absent when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_hunks: Option<Vec<String>>,
    /// Paths the generator appended to the `rest` groups because the model left them out, in diff order. Absent when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appended_files: Option<Vec<String>>,
    /// Where a walkthrough was carried from: it was written for another range (an earlier head of the branch) and re-fitted to this one by
    /// [`crate::lineage`]. Its presence is what makes a walkthrough "stale", as does any [`Excerpt::stale`]. Absent from a walkthrough written for
    /// the range it is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale_from: Option<StaleFrom>,
    /// The custom instructions the walkthrough was written with (never their text). Absent when none applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<InstructionsMeta>,
}

/// The range and time a carried walkthrough was written for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StaleFrom {
    pub base: Sha,
    pub head: Sha,
    pub generated_at: String,
}

/// Where the instructions a walkthrough was written with came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstructionsScope {
    /// The Settings page's text (`explain_instructions`).
    Global,
    /// The repository's own, kept in rundr's state.
    Repo,
    /// A file named on the command line.
    File,
}

impl InstructionsScope {
    /// The word the JSON carries.
    pub fn as_str(self) -> &'static str {
        match self {
            InstructionsScope::Global => "global",
            InstructionsScope::Repo => "repo",
            InstructionsScope::File => "file",
        }
    }
}

/// What a walkthrough records of the instructions it was written with: where they came from and the SHA-256 of their text (the text itself is
/// not stored, so a walkthrough file can be shared without it).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstructionsMeta {
    pub scope: InstructionsScope,
    pub sha256: String,
}

/// One hunk named by [`WalkthroughMeta::unseen_hunks`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HunkNote {
    pub path: String,
    pub hunk_ref: String,
    pub hunk_id: HunkId,
}

/// The hunks of a diff the model did not see whole.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unseen {
    pub omitted: Vec<HunkNote>,
    pub cut: Vec<HunkNote>,
}

impl WalkthroughMeta {
    /// `omitted_hunks` and `cut_hunks` resolved through `diff`; a ref that is not in the diff is skipped.
    pub fn unseen_hunks(&self, diff: &DiffIndex) -> Unseen {
        let resolve = |refs: &Option<Vec<String>>| -> Vec<HunkNote> {
            refs.iter()
                .flatten()
                .filter_map(|r| {
                    diff.files.iter().find_map(|f| {
                        f.hunks.iter().find(|h| h.ref_ == *r).map(|h| HunkNote { path: f.path.clone(), hunk_ref: h.ref_.clone(), hunk_id: h.id.clone() })
                    })
                })
                .collect()
        };
        Unseen { omitted: resolve(&self.omitted_hunks), cut: resolve(&self.cut_hunks) }
    }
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
    /// The mechanical remainder of the change, in groups: renames, moves, generated files, snapshots, lockfiles. Left out when empty, so a file
    /// written before it existed loads and saves unchanged. Every changed file is in a step or in one group of this list (the generator completes
    /// what the model left out, see `generator::rest`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rest: Vec<RestGroup>,
    pub meta: WalkthroughMeta,
}

impl Walkthrough {
    /// How many excerpts the steps hold in all.
    pub fn excerpt_total(&self) -> usize {
        self.steps.iter().map(Step::excerpt_count).sum()
    }

    /// How many of them are stale ([`Excerpt::stale`]).
    pub fn stale_excerpts(&self) -> usize {
        self.steps.iter().flat_map(Step::excerpts).filter(|e| e.stale).count()
    }

    /// It was written for another range (`meta.staleFrom`) or has an excerpt that no longer matches the change.
    pub fn is_stale(&self) -> bool {
        self.meta.stale_from.is_some() || self.stale_excerpts() > 0
    }

    /// How many files the group of the files that came after the walkthrough was written holds (see [`crate::lineage::NEW_SINCE_TITLE`]).
    pub fn new_files(&self) -> usize {
        self.rest.iter().filter(|g| g.title == crate::lineage::NEW_SINCE_TITLE).map(|g| g.files.len()).sum()
    }
}

/// Where a hunk's lines were seen from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Via {
    #[serde(default, skip_serializing_if = "is_false")]
    pub review: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub walkthrough: bool,
    /// Some of the hunk's lines count as seen because the same lines (by origin, see [`crate::credit`]) were read in another view of
    /// the change: the whole range or one of its commits. The app never stores it: it only exists on the effective coverage
    /// [`crate::credit::with_credits`] returns.
    #[serde(default, skip_serializing_if = "is_false")]
    pub commit: bool,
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
    /// Set once a review that held this note was sent to the forge (see [`crate::forge::post`]). Left out of the file for a note that was never sent, so
    /// every file written before sending existed loads and is written back unchanged. Editing the note afterwards clears nothing here:
    /// [`Note::edited_since_posted`] says it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posted: Option<PostMark>,
    /// Set once the note was typed into an agent's terminal (or copied for it, where no terminal could take it): see `TellMark`. Left out of the file for a note
    /// that was never sent to an agent, so every older file loads and is written back unchanged. It is never cleared: the note can be sent again, which
    /// stamps it anew, and [`Note::edited_since_told`] says it was written to after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub told: Option<TellMark>,
}

/// Where and when a note was sent as part of a review.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostMark {
    /// When the sending began (`YYYY-MM-DDTHH:MM:SS.mmmZ`, [`crate::store::now_iso`]): a note whose `updated_at` is later was changed after it was sent.
    pub at: String,
    /// The request's address, where it was known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub request_number: u64,
    /// The request's head the review was placed on.
    pub head_sha: String,
}

/// When a note was sent to an agent, and to which.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TellMark {
    /// When (`YYYY-MM-DDTHH:MM:SS.mmmZ`): a note whose `updated_at` is later was changed after it was sent.
    pub at: String,
    /// The agent program's name as the person sees it ("Claude Code").
    pub agent: String,
}

impl Note {
    /// The note was sent and has been written to since. It is not sent again by itself: the person chooses "Send again", which posts a new comment.
    pub fn edited_since_posted(&self) -> bool {
        self.posted.as_ref().is_some_and(|p| self.updated_at > p.at)
    }

    /// The note was sent to an agent and has been written to since.
    pub fn edited_since_told(&self) -> bool {
        self.told.as_ref().is_some_and(|t| self.updated_at > t.at)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotesFile {
    pub version: Version,
    pub notes: Vec<Note>,
}
