//! Port of `tests/unit/gen/fallback.test.ts`.
use crate::common;

use common::fixtures::*;
use rundr_explain::generator::fallback::{SummaryMeta, build_summary};
use rundr_explain::generator::validate::Partial;
use rundr_explain::model::*;

fn diff() -> DiffIndex {
    diff_of(vec![
        file_of("src/queue.ts", vec![hunk_of("H1", &[" a", "-b", "+c", "+d"])]),
        with(file_of("package-lock.json", vec![hunk_of("H2", &["-1", "+2"])]), |f| f.is_lock = true),
        with(file_of("logo.png", vec![]), |f| {
            f.binary = true;
            f.status = FileStatus::Added;
        }),
    ])
}

fn reasons() -> Vec<String> {
    vec!["step 1: hunk \"H9\" does not exist in the diff".to_string()]
}

fn meta() -> SummaryMeta {
    SummaryMeta { cli: Cli::Claude, model: Some("claude-fake-1".to_string()), tools_off: None, attempts: 2, generated_at: "2026-11-18T22:00:00.000Z".to_string(), instructions: None }
}

#[test]
fn uses_the_models_own_title_and_summary_when_those_parsed() {
    let partial = Partial { title: Some("Model title".into()), summary: Some("Model summary.".into()) };
    let summary = build_summary(&change_of(), &diff(), &partial, &reasons(), meta());
    let expected: Walkthrough = serde_json::from_value(serde_json::json!({
        "version": 1, "kind": "summary", "title": "Model title", "summary": "Model summary.",
        "nodes": [], "edges": [], "steps": [],
        "meta": {
            "generatedAt": "2026-11-18T22:00:00.000Z", "cli": "claude", "model": "claude-fake-1", "attempts": 2,
            "base": "a".repeat(40), "head": "b".repeat(40), "fallbackReasons": reasons(),
        },
    }))
    .expect("expected walkthrough");
    assert_eq!(summary, expected);
}

#[test]
fn falls_back_to_the_change_title_description_commit_subjects_and_file_stats() {
    let mut change = change_of();
    change.commits = vec![
        Commit { sha: "c".repeat(40), subject: "Add the retry helper".into(), body: String::new() },
        Commit { sha: "b".repeat(40), subject: "Use it in the queue".into(), body: String::new() },
    ];
    let summary = build_summary(&change, &diff(), &Partial::default(), &reasons(), meta());
    assert_eq!(summary.kind, WalkthroughKind::Summary);
    assert_eq!(summary.title, "Retry failed jobs");
    assert_eq!(
        summary.summary,
        [
            "Jobs that fail are now retried before the queue gives up.",
            "",
            "Commits (2):",
            "- Add the retry helper",
            "- Use it in the queue",
            "",
            "Files changed (3), +3 -2:",
            "- modified src/queue.ts (+2 -1)",
            "- modified package-lock.json (+1 -1, lockfile)",
            "- added logo.png (+0 -0, binary)",
        ]
        .join("\n")
    );
    // No model text went into it, so it does not claim a model.
    assert_eq!((summary.meta.cli, summary.meta.model.as_deref(), summary.meta.attempts), (Cli::None, None, 2));
    assert_eq!(summary.meta.fallback_reasons, Some(reasons()));
    assert!(summary.nodes.is_empty() && summary.edges.is_empty() && summary.steps.is_empty());
}

#[test]
fn mixes_them_per_field_and_names_the_change_by_its_label_when_it_has_no_title() {
    let only_title = build_summary(&change_of(), &diff(), &Partial { title: Some("Model title".into()), summary: None }, &reasons(), meta());
    assert_eq!(only_title.title, "Model title");
    assert!(only_title.summary.contains("Files changed (3), +3 -2:"));
    assert_eq!(only_title.meta.cli, Cli::Claude);

    // The summary names the CLI that wrote the text it kept.
    let from_omp = build_summary(
        &change_of(),
        &diff(),
        &Partial { title: Some("Model title".into()), summary: None },
        &reasons(),
        SummaryMeta { cli: Cli::Omp, ..meta() },
    );
    assert_eq!(from_omp.meta.cli, Cli::Omp);
    let mut untitled = change_of();
    untitled.title = "  ".into();
    untitled.description = String::new();
    let summary = build_summary(&untitled, &diff(), &Partial::default(), &reasons(), meta());
    assert_eq!(summary.title, "fixture bbbbbbb");
    assert!(summary.summary.starts_with("Commits (1):"));
}
