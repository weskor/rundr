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

fn walkthrough_with_look_and_rest() -> Value {
    let mut w = walkthrough_fixture();
    w["steps"][0]["look"] = json!({ "reason": "Callers relied on endless retries." });
    w["rest"] = json!([{ "title": "Snapshots", "note": "Regenerated output.", "files": ["a.snap", "b.snap"] }]);
    w
}

#[test]
fn look_and_rest_round_trip() {
    let w: Walkthrough = round_trip(walkthrough_with_look_and_rest());
    assert_eq!(w.steps[0].look, Some(Look::new("Callers relied on endless retries.")));
    assert_eq!(w.rest, vec![RestGroup { title: "Snapshots".into(), note: "Regenerated output.".into(), files: vec!["a.snap".into(), "b.snap".into()] }]);
}

#[test]
fn an_old_walkthrough_loads_without_look_or_rest_and_is_written_back_unchanged() {
    let old = walkthrough_fixture();
    let w: Walkthrough = serde_json::from_value(old.clone()).expect("loads");
    assert_eq!(w.steps[0].look, None);
    assert!(w.rest.is_empty());
    let back = serde_json::to_value(&w).expect("serializes");
    assert_eq!(back, old);
    assert!(back.get("rest").is_none() && back["steps"][0].get("look").is_none());

    let compact = concat!(
        r#"{"version":1,"kind":"walkthrough","title":"T","summary":"S","nodes":[],"edges":[],"#,
        r#""steps":[{"id":"s1","title":"A","narration":"N","hunkId":"0123456789ab","hunkRef":"H1","path":"p","lineStart":0,"lineEnd":0,"excerpt":"+x","focus":[],"edges":[]}],"#,
        r#""meta":{"generatedAt":"2026-11-19T10:00:00.000Z","cli":"claude","model":"m","attempts":1,"base":"a","head":"b"}}"#
    );
    let w: Walkthrough = serde_json::from_str(compact).expect("loads");
    assert_eq!(serde_json::to_string(&w).expect("serializes"), compact);
}

#[test]
fn look_is_written_inside_its_step_and_rest_between_steps_and_meta() {
    let w: Walkthrough = serde_json::from_value(walkthrough_with_look_and_rest()).expect("loads");
    let text = serde_json::to_string(&w).expect("serializes");
    let at = |needle: &str| text.find(needle).unwrap_or_else(|| panic!("{needle} is not in {text}"));
    assert!(at(r#""look":{"reason":"Callers relied on endless retries."}"#) > at(r#""steps":["#));
    assert!(at(r#""look""#) < at(r#""rest""#));
    assert!(at(r#""steps""#) < at(r#""rest""#) && at(r#""rest""#) < at(r#""meta""#));
    assert!(text.contains(r#""rest":[{"title":"Snapshots","note":"Regenerated output.","files":["a.snap","b.snap"]}]"#));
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
    assert_eq!(c.hunks["ffffffffffff"].via, Via { review: true, walkthrough: true, ..Via::default() });
    assert!(!c.hunks["0123456789ab"].marked);
}

#[test]
fn via_commit_is_written_only_when_set_and_a_file_without_it_loads() {
    let c: CoverageFile = round_trip(json!({
        "version": 1,
        "hunks": {
            "0123456789ab": { "seen": [1], "via": { "review": true, "commit": true } },
            "ba9876543210": { "seen": [2], "via": { "commit": true } },
            "ffffffffffff": { "seen": [3], "via": { "review": true } }
        }
    }));
    assert_eq!(c.hunks["0123456789ab"].via, Via { review: true, commit: true, ..Via::default() });
    assert_eq!(c.hunks["ba9876543210"].via, Via { commit: true, ..Via::default() });
    assert!(!c.hunks["ffffffffffff"].via.commit);
    assert_eq!(serde_json::to_value(Via::default()).expect("serializes"), json!({}));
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

// ---- steps with several excerpts, look kinds, `also` and questions -------------------------------------------------------------

fn walkthrough_with_a_rich_step() -> Value {
    let mut w = walkthrough_fixture();
    w["steps"][0]["excerpts"] = json!([
        {
            "hunkId": "0123456789ab", "hunkRef": "H1", "path": "src/app.ts", "lineStart": 1, "lineEnd": 2,
            "excerpt": "-send(a);\n+send(a, retry);", "caption": "The call",
            "notes": [{ "line": 1, "title": "Retry here", "body": "The count comes from config." }]
        },
        {
            "hunkId": "ba9876543210", "hunkRef": "H2", "path": "src/util.ts", "lineStart": 0, "lineEnd": 1,
            "excerpt": "+a\n+b", "notes": [{ "line": 0, "title": "A", "body": "B" }, { "line": 1, "title": "C", "body": "D" }]
        }
    ]);
    w["steps"][0]["look"] = json!({ "reason": "Callers relied on endless retries.", "kind": "contract" });
    w["steps"][0]["also"] = json!([{ "path": "docs/retry.md", "note": "Says retries are unlimited." }, { "path": "src/config.ts" }]);
    w["steps"][0]["questions"] = json!(["What does the sixth failure do?"]);
    w
}

#[test]
fn excerpts_captions_notes_a_look_kind_also_and_questions_round_trip() {
    let w: Walkthrough = round_trip(walkthrough_with_a_rich_step());
    let step = &w.steps[0];
    assert_eq!(step.excerpts.len(), 2);
    assert_eq!(step.excerpts[0].caption, "The call");
    assert_eq!(step.excerpts[1].caption, "", "no caption is an empty one");
    assert_eq!(step.excerpts[1].notes.len(), 2);
    assert_eq!(step.look.as_ref().map(|l| l.kind()), Some(LookKind::Contract));
    assert_eq!(step.also[0], AlsoFile { path: "docs/retry.md".into(), note: Some("Says retries are unlimited.".into()) });
    assert_eq!(step.also[1].note, None);
    assert_eq!(step.questions, ["What does the sixth failure do?"]);
    // The views of the step: its two excerpts, the letters across them, and every file it names once.
    assert_eq!(step.excerpt_count(), 2);
    assert_eq!(step.excerpts().map(|e| e.path).collect::<Vec<_>>(), ["src/app.ts", "src/util.ts"]);
    assert_eq!(step.excerpts().map(|e| e.line_count()).collect::<Vec<_>>(), [2, 2]);
    assert_eq!(step.lettered_notes().iter().map(|(letter, at, n)| (*letter, *at, n.line)).collect::<Vec<_>>(), [('A', 0, 1), ('B', 1, 0), ('C', 1, 1)]);
    assert_eq!(step.paths(), ["src/app.ts", "src/util.ts", "docs/retry.md", "src/config.ts"]);
}

#[test]
fn a_step_without_excerpts_is_read_as_one_built_from_its_flat_fields_and_written_back_as_it_was() {
    let old = walkthrough_fixture();
    let w: Walkthrough = serde_json::from_value(old.clone()).expect("loads");
    let step = &w.steps[0];
    assert!(step.excerpts.is_empty() && step.also.is_empty() && step.questions.is_empty());
    let only: Vec<ExcerptRef> = step.excerpts().collect();
    assert_eq!(only.len(), 1);
    assert_eq!((only[0].hunk_id, only[0].hunk_ref, only[0].path, only[0].line_start, only[0].line_end), ("0123456789ab", "H1", "src/app.ts", 1, 2));
    assert_eq!((only[0].excerpt, only[0].caption, only[0].notes.len()), ("-send(a);\n+send(a, retry);", "", 0));
    assert_eq!(step.excerpt_at(1), None);
    assert!(step.lettered_notes().is_empty());
    assert_eq!(step.paths(), ["src/app.ts"]);
    assert_eq!(serde_json::to_value(&w).expect("serializes"), old);
    // And a look with no kind has none to write, and is read as a risk.
    let mut with_look = old;
    with_look["steps"][0]["look"] = json!({ "reason": "Callers relied on endless retries." });
    let w: Walkthrough = round_trip(with_look);
    assert_eq!(w.steps[0].look.as_ref().map(|l| (l.kind, l.kind())), Some((None, LookKind::Risk)));
}

#[test]
fn set_excerpts_makes_the_flat_fields_the_first_one_and_stores_nothing_extra_for_a_plain_single_excerpt() {
    let excerpt = |hunk: &str, path: &str, from: u32, to: u32, text: &str| Excerpt {
        hunk_id: hunk.into(),
        hunk_ref: "H9".into(),
        path: path.into(),
        line_start: from,
        line_end: to,
        excerpt: text.into(),
        caption: String::new(),
        notes: vec![],
        stale: false,
    };
    let mut step = Step { id: "s1".into(), title: "T".into(), narration: "N".into(), ..Step::default() };
    step.set_excerpts(vec![excerpt("aaaaaaaaaaaa", "a.rs", 3, 4, "+x\n+y")]);
    assert!(step.excerpts.is_empty(), "the flat fields already say it");
    assert_eq!((step.hunk_id.as_str(), step.hunk_ref.as_str(), step.path.as_str(), step.line_start, step.line_end, step.excerpt.as_str()), ("aaaaaaaaaaaa", "H9", "a.rs", 3, 4, "+x\n+y"));
    let json = serde_json::to_string(&step).expect("json");
    assert!(!json.contains("excerpts") && !json.contains("caption") && !json.contains("also") && !json.contains("questions"), "{json}");
    // Two excerpts: both stored, the flat fields the first's.
    step.set_excerpts(vec![excerpt("bbbbbbbbbbbb", "b.rs", 0, 0, "+z"), excerpt("cccccccccccc", "c.rs", 5, 6, "+p\n+q")]);
    assert_eq!(step.excerpts.len(), 2);
    assert_eq!((step.hunk_id.as_str(), step.path.as_str(), step.line_start), ("bbbbbbbbbbbb", "b.rs", 0));
    // A caption alone is worth storing.
    let mut captioned = excerpt("dddddddddddd", "d.rs", 1, 1, "+w");
    captioned.caption = "Why".into();
    step.set_excerpts(vec![captioned]);
    assert_eq!(step.excerpts.len(), 1);
    assert_eq!(step.path, "d.rs");
    // The mirror is held on demand too: a file whose flat fields disagree with its first excerpt is made to agree.
    step.path = "elsewhere.rs".into();
    step.mirror_first();
    assert_eq!(step.path, "d.rs");
}

#[test]
fn the_letters_of_notes_run_on_across_a_step_in_order() {
    assert_eq!((0..5).map(note_letter).collect::<String>(), "ABCDE");
}
