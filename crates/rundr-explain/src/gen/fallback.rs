//! The plain summary a run falls back to when both answers failed the checks. No model call: the model's own title
//! and summary when those parsed, otherwise the change's title, description, commit subjects and file stats. Pure.
//! Port of `tools/explain-mr/src/core/gen/fallback.ts`.

use crate::model::{
    Cli, DiffFile, DiffIndex, FileStatus, InstructionsMeta, ResolvedChange, ToolsOff, Walkthrough, WalkthroughKind, WalkthroughMeta, Version,
};

use super::validate::Partial;

const MAX_DESCRIPTION_CHARS: usize = 1_200;
const MAX_COMMITS: usize = 12;
const MAX_FILES: usize = 20;

/// What a run knows besides the change when it falls back.
#[derive(Clone, Debug)]
pub struct SummaryMeta {
    /// The CLI that wrote the answers the partial text came from.
    pub cli: Cli,
    /// Model name(s) of the answers the partial text came from.
    pub model: Option<String>,
    /// How it was shown that omp sent no tools in the run that made them.
    pub tools_off: Option<ToolsOff>,
    /// Model calls made in the run.
    pub attempts: u32,
    /// `meta.generatedAt`, an ISO timestamp.
    pub generated_at: String,
    /// The custom instructions the run was given, as the file records them.
    pub instructions: Option<InstructionsMeta>,
}

pub(crate) fn status_text(status: FileStatus) -> &'static str {
    match status {
        FileStatus::Added => "added",
        FileStatus::Modified => "modified",
        FileStatus::Deleted => "deleted",
        FileStatus::Renamed => "renamed",
    }
}

fn file_row(file: &DiffFile) -> String {
    let kind = if file.binary {
        ", binary"
    } else if file.typechange {
        ", type changed"
    } else if file.is_lock {
        ", lockfile"
    } else {
        ""
    };
    format!("- {} {} (+{} -{}{kind})", status_text(file.status), file.path, file.additions, file.deletions)
}

fn describe_change(change: &ResolvedChange, diff: &DiffIndex) -> String {
    let mut parts: Vec<String> = Vec::new();
    let description = change.description.trim();
    if !description.is_empty() {
        if description.chars().count() > MAX_DESCRIPTION_CHARS {
            let cut: String = description.chars().take(MAX_DESCRIPTION_CHARS).collect();
            parts.push(format!("{cut}…"));
        } else {
            parts.push(description.to_string());
        }
    }

    if !change.commits.is_empty() {
        let mut rows: Vec<String> = change.commits.iter().take(MAX_COMMITS).map(|c| format!("- {}", c.subject)).collect();
        if change.commits.len() > MAX_COMMITS {
            rows.push(format!("- and {} more", change.commits.len() - MAX_COMMITS));
        }
        parts.push(format!("Commits ({}):\n{}", change.commits.len(), rows.join("\n")));
    }

    let additions: u32 = diff.files.iter().map(|f| f.additions).sum();
    let deletions: u32 = diff.files.iter().map(|f| f.deletions).sum();
    let mut rows: Vec<String> = diff.files.iter().take(MAX_FILES).map(file_row).collect();
    if diff.files.len() > MAX_FILES {
        rows.push(format!("- and {} more", diff.files.len() - MAX_FILES));
    }
    parts.push(format!("Files changed ({}), +{additions} -{deletions}:\n{}", diff.files.len(), rows.join("\n")));
    parts.join("\n\n")
}

/// A `kind: summary` walkthrough: no nodes, edges or steps. `partial` is what parsed of the model's answers;
/// `reasons` are the failed checks, kept in `meta.fallbackReasons`.
pub fn build_summary(
    change: &ResolvedChange,
    diff: &DiffIndex,
    partial: &Partial,
    reasons: &[String],
    meta: SummaryMeta,
) -> Walkthrough {
    let from_model = partial.title.is_some() || partial.summary.is_some();
    let title = partial.title.clone().unwrap_or_else(|| {
        let own = change.title.trim();
        if own.is_empty() { change.label.clone() } else { own.to_string() }
    });
    Walkthrough {
        version: Version,
        kind: WalkthroughKind::Summary,
        title,
        summary: partial.summary.clone().unwrap_or_else(|| describe_change(change, diff)),
        nodes: Vec::new(),
        edges: Vec::new(),
        steps: Vec::new(),
        rest: Vec::new(),
        meta: WalkthroughMeta {
            generated_at: meta.generated_at,
            cli: if from_model { meta.cli } else { Cli::None },
            model: if from_model { meta.model } else { None },
            attempts: meta.attempts,
            base: change.base.clone(),
            head: change.head.clone(),
            tools_off: if from_model { meta.tools_off } else { None },
            fallback_reasons: Some(reasons.to_vec()),
            omitted_hunks: None,
            cut_hunks: None,
            appended_files: None,
            stale_from: None,
            instructions: meta.instructions,
        },
    }
}
