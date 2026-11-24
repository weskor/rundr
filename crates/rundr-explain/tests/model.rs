//! JSON written by the TypeScript code (literal fixtures written from `shared/types.ts`) must load, and writing it
//! back must give equivalent JSON.
use rundr_explain::model::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

fn round_trip<T: Serialize + DeserializeOwned>(fixture: Value) -> T {
    let loaded: T = serde_json::from_value(fixture.clone()).expect("the fixture loads");
    assert_eq!(serde_json::to_value(&loaded).expect("serializes"), fixture);
    // Through text as well, the way a file travels.
    let text = serde_json::to_string_pretty(&loaded).expect("text");
    let again: T = serde_json::from_str(&text).expect("text loads");
    assert_eq!(serde_json::to_value(&again).expect("serializes"), fixture);
    loaded
}

fn sha(c: char) -> String {
    c.to_string().repeat(40)
}

#[test]
fn diff_index_round_trips_with_and_without_the_optional_fields() {
    let fixture = json!({
        "base": sha('a'), "head": sha('b'),
        "files": [
            {
                "path": "src/app.ts", "oldPath": null, "status": "modified", "binary": false, "isLock": false,
                "additions": 1, "deletions": 1,
                "hunks": [{
                    "id": "0123456789ab", "ref": "H1", "header": "@@ -1,3 +1,3 @@ function f() {",
                    "oldStart": 1, "oldLines": 3, "newStart": 1, "newLines": 3, "section": "function f() {",
                    "lines": [
                        { "marker": " ", "text": "one", "oldNo": 1, "newNo": 1 },
                        { "marker": "-", "text": "two", "oldNo": 2, "newNo": null, "noEol": true },
                        { "marker": "+", "text": "TWO", "oldNo": null, "newNo": 2 }
                    ]
                }]
            },
            {
                "path": "new name.txt", "oldPath": "old name.txt", "status": "renamed", "binary": false, "isLock": false,
                "additions": 0, "deletions": 0, "hunks": []
            },
            {
                "path": "Cargo.lock", "oldPath": null, "status": "added", "binary": false, "isLock": true,
                "additions": 0, "deletions": 0, "hunks": []
            },
            {
                "path": "gone.bin", "oldPath": null, "status": "deleted", "binary": true, "isLock": false,
                "additions": 0, "deletions": 0, "hunks": []
            }
        ]
    });
    let index: DiffIndex = round_trip(fixture);
    let line = &index.files[0].hunks[0].lines;
    assert_eq!(line[0].marker, Marker::Context);
    assert!(line[1].no_eol && !line[2].no_eol);
    assert_eq!(index.files[0].hunks[0].ref_, "H1");
    assert_eq!(index.files[1].old_path.as_deref(), Some("old name.txt"));
}

#[test]
fn resolved_change_round_trips() {
    let fixture = json!({
        "repoRoot": "/home/wes/workspace/nudge", "repoKey": "nudge-12345678", "base": sha('a'), "head": sha('b'),
        "title": "Add retry", "description": "Body.\n\nMore.",
        "commits": [{ "sha": sha('b'), "subject": "Add retry", "body": "Body." }],
        "pr": 12, "forge": "github", "label": "nudge #12"
    });
    let change: ResolvedChange = round_trip(fixture);
    assert_eq!((change.pr, change.forge), (Some(12), Some(Forge::Github)));

    let local = json!({
        "repoRoot": "/r", "repoKey": "rundr-0a1b2c3d", "base": sha('a'), "head": sha('b'), "title": "", "description": "",
        "commits": [], "pr": null, "forge": null, "label": "rundr 479b583"
    });
    let change: ResolvedChange = round_trip(local);
    assert_eq!((change.pr, change.forge), (None, None));
    let gitlab = json!({
        "repoRoot": "/r", "repoKey": "w-0a1b2c3d", "base": sha('a'), "head": sha('b'), "title": "t", "description": "d",
        "commits": [], "pr": 4, "forge": "gitlab", "label": "w #4"
    });
    assert_eq!(round_trip::<ResolvedChange>(gitlab).forge, Some(Forge::Gitlab));
}

#[test]
fn change_spec_round_trips_each_target_and_leaves_absent_options_out() {
    for (fixture, target) in [
        (json!({ "repo": "/r", "commit": "479b583" }), Target::Commit("479b583".into())),
        (json!({ "repo": "/r", "range": "a..b", "title": "T" }), Target::Range("a..b".into())),
        (json!({ "repo": "/r", "pr": "12", "title": "T", "description": "D" }), Target::Pr("12".into())),
    ] {
        let spec: ChangeSpec = round_trip(fixture);
        assert_eq!(spec.target, target);
    }
}

fn walkthrough_fixture() -> Value {
    json!({
        "version": 1, "kind": "walkthrough", "title": "Retry", "summary": "Adds a retry.",
        "nodes": [
            { "id": "send", "label": "send()", "kind": "function", "detail": "src/app.ts" },
            { "id": "cfg", "label": "retry config", "kind": "config" }
        ],
        "edges": [{ "from": "send", "to": "cfg", "label": "reads" }, { "from": "cfg", "to": "send" }],
        "steps": [{
            "id": "s1", "title": "The call", "narration": "Words words words.",
            "hunkId": "0123456789ab", "hunkRef": "H1", "path": "src/app.ts", "lineStart": 1, "lineEnd": 2,
            "excerpt": "-send(a);\n+send(a, retry);", "focus": ["send"], "edges": [["send", "cfg"]]
        }],
        "meta": {
            "generatedAt": "2026-11-19T10:00:00.000Z", "cli": "claude", "model": "claude-sonnet-5", "attempts": 1,
            "base": sha('a'), "head": sha('b')
        }
    })
}

#[test]
fn walkthrough_round_trips() {
    let w: Walkthrough = round_trip(walkthrough_fixture());
    assert_eq!(w.kind, WalkthroughKind::Walkthrough);
    assert_eq!(w.nodes[0].kind, NodeKind::Function);
    assert_eq!(w.nodes[1].detail, None);
    assert_eq!(w.edges[1].label, None);
    assert_eq!(w.steps[0].edges, vec![("send".to_string(), "cfg".to_string())]);
    assert_eq!(w.meta.cli, Cli::Claude);
}

#[test]
fn a_fallback_summary_round_trips() {
    let fixture = json!({
        "version": 1, "kind": "summary", "title": "T", "summary": "S", "nodes": [], "edges": [], "steps": [],
        "meta": {
            "generatedAt": "2026-11-19T10:00:00.000Z", "cli": "none", "model": null, "attempts": 2,
            "base": sha('a'), "head": sha('b'), "fallbackReasons": ["step 1: hunk H9 does not exist", "no JSON object found"]
        }
    });
    let w: Walkthrough = round_trip(fixture);
    assert_eq!(w.kind, WalkthroughKind::Summary);
    assert_eq!(w.meta.fallback_reasons.as_ref().map(Vec::len), Some(2));
}

#[test]
fn every_node_kind_has_its_ts_spelling() {
    for kind in ["file", "module", "function", "type", "data", "actor", "external", "test", "config"] {
        let node: WNode = serde_json::from_value(json!({ "id": "n", "label": "l", "kind": kind })).expect(kind);
        assert_eq!(serde_json::to_value(&node).expect("serializes")["kind"], kind);
    }
}

#[test]
fn coverage_round_trips_including_marked_and_via() {
    let fixture = json!({
        "version": 1,
        "hunks": {
            "0123456789ab": { "seen": [1, 2], "via": { "review": true } },
            "ba9876543210": { "seen": [], "marked": true, "via": {} },
            "ffffffffffff": { "seen": [0, 4, 7], "marked": true, "via": { "review": true, "walkthrough": true } }
        }
    });
    let c: CoverageFile = round_trip(fixture);
    assert!(c.hunks["ba9876543210"].marked);
    assert_eq!(c.hunks["ffffffffffff"].via, Via { review: true, walkthrough: true });
    assert!(!c.hunks["0123456789ab"].marked);
}

#[test]
fn notes_round_trip() {
    let fixture = json!({
        "version": 1,
        "notes": [
            {
                "id": "n1", "hunkId": "0123456789ab", "path": "src/app.ts", "scope": "line", "lineIdx": 2,
                "oldNo": null, "newNo": 11, "quote": "+send(a, retry);", "body": "Why?",
                "createdAt": "2026-11-18T22:00:00.000Z", "updatedAt": "2026-11-18T22:00:00.000Z"
            },
            {
                "id": "n2", "hunkId": "0123456789ab", "path": "src/app.ts", "scope": "hunk", "lineIdx": null,
                "oldNo": null, "newNo": null, "quote": null, "body": "Whole hunk.",
                "createdAt": "2026-11-18T22:00:00.000Z", "updatedAt": "2026-11-18T22:05:00.000Z"
            }
        ]
    });
    let n: NotesFile = round_trip(fixture);
    assert_eq!(n.notes[0].scope, NoteScope::Line);
    assert_eq!(n.notes[1].line_idx, None);
}

#[test]
fn a_note_on_a_selection_keeps_its_last_line_and_one_on_a_single_line_writes_none() {
    let fixture = json!({
        "version": 1,
        "notes": [{
            "id": "n1", "hunkId": "0123456789ab", "path": "src/app.ts", "scope": "line", "lineIdx": 2, "lineEnd": 4,
            "oldNo": null, "newNo": 11, "quote": "+send(a, retry);", "body": "Why?",
            "createdAt": "2026-11-18T22:00:00.000Z", "updatedAt": "2026-11-18T22:00:00.000Z"
        }]
    });
    let n: NotesFile = round_trip(fixture);
    assert_eq!(n.notes[0].line_end, Some(4));
    let mut single = n.notes[0].clone();
    single.line_end = None;
    assert!(!serde_json::to_string(&single).unwrap().contains("lineEnd"), "a note on one line has no lineEnd, as before selections existed");
}

#[test]
fn a_file_with_another_version_does_not_load() {
    for version in [0, 2, 10] {
        let text = json!({ "version": version, "hunks": {} });
        assert!(serde_json::from_value::<CoverageFile>(text).is_err(), "version {version}");
    }
    assert!(serde_json::from_value::<NotesFile>(json!({ "version": "1", "notes": [] })).is_err());
}

#[test]
fn defaults_are_the_empty_files_the_ts_writes() {
    assert_eq!(serde_json::to_value(CoverageFile::default()).expect("serializes"), json!({ "version": 1, "hunks": {} }));
    assert_eq!(serde_json::to_value(NotesFile::default()).expect("serializes"), json!({ "version": 1, "notes": [] }));
}

#[test]
fn coverage_without_files_loads_and_one_with_files_round_trips() {
    let old: CoverageFile = serde_json::from_str(r#"{"version":1,"hunks":{"0123456789ab":{"seen":[1]}}}"#).expect("loads");
    assert!(old.files.is_empty());
    let fixture = json!({
        "version": 1,
        "hunks": {},
        "files": { "src/app.ts": { "viewed": true, "digest": "0123456789ab" } }
    });
    let c: CoverageFile = round_trip(fixture);
    assert_eq!(c.files["src/app.ts"], FileView { viewed: true, digest: "0123456789ab".into() });
}

#[test]
fn an_empty_files_map_serialises_to_the_exact_previous_bytes() {
    let mut c = CoverageFile::default();
    assert_eq!(serde_json::to_string(&c).expect("serializes"), r#"{"version":1,"hunks":{}}"#);
    c.files.insert("a".into(), FileView { viewed: true, digest: "x".into() });
    assert!(serde_json::to_string(&c).expect("serializes").contains(r#""files":{"a":{"viewed":true,"digest":"x"}}"#));
}
