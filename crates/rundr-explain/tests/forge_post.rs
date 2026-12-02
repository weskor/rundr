//! Sending the person's notes to GitLab as one review (`forge/post.rs`): the plan, the refusals, the exact calls and bodies, what a failure leaves
//! behind, and the allowlist (the only calls this module can make). `glab` is the fake of `tests/common/shim.rs`: nothing here reaches a forge.
//! The fixtures' shapes are t3code's and GitLab's documented ones (`tests/fixtures/glab/ORIGIN.md`).
mod common;

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use common::fixtures::change_of;
use common::hunks::{file_at, hunk_at, index_of};
use common::shim::{Call, begin, fixture};
use common::{commit_all, git, make_repo, temp_dir, write};
use rundr_explain::change::parse_origin;
use rundr_explain::credit::CommitNote;
use rundr_explain::forge::post::{self, BODY_MAX, Kind, NoteSet, Place, PostError, Progress, Refusal, ReviewPlan, Run, Source, Why};
use rundr_explain::forge::{self, DiffRefs, ForgeError, RequestDetails, RequestState};
use rundr_explain::model::{DiffIndex, FileStatus, Forge, Hunk, Note, NoteScope, NotesFile, PostMark};
use serde_json::{Value, json};

const HEAD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const BASE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const START: &str = "cccccccccccccccccccccccccccccccccccccccc";
/// sha1("src/b.ts"), as t3code's test has it.
const FILE_HASH: &str = "e55a8d6c5dd26e72538fd71fb7695dd829c8dab5";
const PROJECT: &str = "projects/acme%2Fweb/merge_requests/7/draft_notes";

// ---- the fixture: a renamed file whose hunk is t3code's (`@@ -8,4 +9,4 @@ a b -c +d +e f -g`) and a plain one --------------------------------------

fn renamed_hunk() -> Hunk {
    let mut h = hunk_at("h1", 8, &[" a", " b", "-c", "+d", "+e", " f", "-g"]);
    h.new_start = 9;
    for line in &mut h.lines {
        if let Some(n) = line.new_no.as_mut() {
            *n += 1;
        }
    }
    h
}

fn diff() -> DiffIndex {
    let mut renamed = file_at("src/b.ts", vec![renamed_hunk()]);
    renamed.old_path = Some("src/a.ts".to_string());
    renamed.status = FileStatus::Renamed;
    index_of(vec![renamed, file_at("src/plain.rs", vec![hunk_at("h2", 1, &[" one", "+two", " three"])])])
}

fn mr() -> Value {
    serde_json::from_str(&fixture("mr_view_diff_refs.json")).expect("fixture")
}

fn details() -> RequestDetails {
    forge::gitlab_details(&mr(), None, None, None, "gitlab.com", 7).expect("details")
}

fn note(id: &str, hunk: &str, path: &str, scope: NoteScope, line: Option<u32>, end: Option<u32>, body: &str) -> Note {
    Note {
        id: id.to_string(),
        hunk_id: hunk.to_string(),
        path: path.to_string(),
        scope,
        line_idx: line,
        line_end: end,
        old_no: None,
        new_no: Some(3),
        quote: None,
        body: body.to_string(),
        created_at: "2026-11-20T10:00:00.000Z".to_string(),
        updated_at: "2026-11-20T10:00:00.000Z".to_string(),
        posted: None,
        told: None,
    }
}

fn on_line(id: &str, hunk: &str, path: &str, line: u32, body: &str) -> Note {
    note(id, hunk, path, NoteScope::Line, Some(line), None, body)
}

fn plan_with(own: Vec<Note>, commits: &[CommitNote], worktree: &[Note], again: &[String]) -> ReviewPlan {
    let file = NotesFile { notes: own, ..NotesFile::default() };
    post::plan_review(&change_of(), &diff(), &NoteSet { own: &file, commits, worktree }, &details(), again)
}

fn plan_of(own: Vec<Note>) -> ReviewPlan {
    plan_with(own, &[], &[], &[])
}

fn refs() -> DiffRefs {
    DiffRefs { base_sha: BASE.to_string(), start_sha: START.to_string(), head_sha: HEAD.to_string() }
}

fn origin() -> rundr_explain::change::Origin {
    parse_origin("git@gitlab.com:acme/web.git").expect("origin")
}

fn body_of(item: &post::PlanItem) -> Value {
    serde_json::from_str(post::create_call(&origin(), 7, item, &refs()).body.as_deref().expect("a body")).expect("json")
}

// ---- the plan: every kind of note ---------------------------------------------------------------------------------------------------------

#[test]
fn a_note_on_an_added_line_is_a_comment_on_its_new_line_and_the_body_is_trimmed() {
    let plan = plan_of(vec![on_line("n1", "h1", "src/b.ts", 3, "  Why two?\r\n\n")]);
    assert_eq!(plan.items.len(), 1);
    let item = &plan.items[0];
    assert_eq!((item.label.as_str(), item.body.as_str()), ("src/b.ts:11", "Why two?"));
    let Place::Line(p) = &item.place else { panic!("a comment on a line: {item:?}") };
    assert_eq!((p.path.as_str(), p.old_path.as_str(), p.start, p.end.kind, p.end.new, p.end.old), ("src/b.ts", "src/a.ts", None, Kind::Added, Some(11), None));
    assert_eq!(
        body_of(item),
        json!({ "note": "Why two?", "position": { "base_sha": BASE, "head_sha": HEAD, "start_sha": START, "position_type": "text", "old_path": "src/a.ts", "new_path": "src/b.ts", "new_line": 11 } })
    );
}

#[test]
fn a_note_on_a_removed_line_is_a_comment_on_its_old_line_only() {
    let plan = plan_of(vec![on_line("n1", "h1", "src/b.ts", 2, "why remove?")]);
    let item = &plan.items[0];
    assert_eq!(item.label, "src/b.ts:10 (old)");
    assert_eq!(
        body_of(item),
        json!({ "note": "why remove?", "position": { "base_sha": BASE, "head_sha": HEAD, "start_sha": START, "position_type": "text", "old_path": "src/a.ts", "new_path": "src/b.ts", "old_line": 10 } })
    );
}

#[test]
fn a_note_on_an_unchanged_line_names_both_its_lines_as_t3code_does() {
    let plan = plan_of(vec![on_line("n1", "h1", "src/b.ts", 1, "fine")]);
    let position = &body_of(&plan.items[0])["position"];
    assert_eq!((position["old_line"].clone(), position["new_line"].clone()), (json!(9), json!(10)));
    assert!(position.get("line_range").is_none());
}

#[test]
fn a_selection_is_a_line_range_with_t3codes_line_codes() {
    // b (context, 9/10) to +e (added, 12; GitLab's old counter there is 11, not 0): t3code's own example.
    let plan = plan_of(vec![note("n1", "h1", "src/b.ts", NoteScope::Line, Some(1), Some(4), "this block")]);
    let item = &plan.items[0];
    assert_eq!(item.label, "src/b.ts:10-12");
    let position = &body_of(item)["position"];
    assert_eq!(position["new_line"], 12);
    assert_eq!(
        position["line_range"],
        json!({
            "start": { "line_code": format!("{FILE_HASH}_9_10"), "type": null, "old_line": 9, "new_line": 10 },
            "end": { "line_code": format!("{FILE_HASH}_11_12"), "type": "new", "new_line": 12 },
        })
    );
}

#[test]
fn a_selection_that_starts_on_a_removed_line_has_an_old_start_and_the_new_counter_in_its_code() {
    // -c (old 10; the new counter is 11) to +d (new 11, old counter 11).
    let plan = plan_of(vec![note("n1", "h1", "src/b.ts", NoteScope::Line, Some(2), Some(3), "swap")]);
    let range = &body_of(&plan.items[0])["position"]["line_range"];
    assert_eq!(range["start"], json!({ "line_code": format!("{FILE_HASH}_10_11"), "type": "old", "old_line": 10 }));
    assert_eq!(range["end"], json!({ "line_code": format!("{FILE_HASH}_11_11"), "type": "new", "new_line": 11 }));
}

#[test]
fn a_note_on_a_hunk_goes_on_its_first_changed_line_with_the_prefix() {
    let plan = plan_of(vec![note("n1", "h1", "src/b.ts", NoteScope::Hunk, None, None, "this whole change")]);
    let item = &plan.items[0];
    assert_eq!((item.label.as_str(), item.body.as_str()), ("src/b.ts:10 (hunk)", "(on this hunk)\n\nthis whole change"));
    let position = &body_of(item)["position"];
    assert_eq!((position["old_line"].clone(), position.get("new_line").cloned()), (json!(10), None), "the first changed line is the removed -c");
}

#[test]
fn a_note_with_no_place_in_the_diff_is_a_general_comment_that_quotes_its_place() {
    let gone = note("n1", "gone", "src/old.rs", NoteScope::Line, Some(0), None, "was this ever used?");
    let beyond = on_line("n2", "h2", "src/plain.rs", 40, "past the end");
    let plan = plan_of(vec![gone, beyond]);
    assert_eq!(plan.items.len(), 2);
    for item in &plan.items {
        assert_eq!((item.place.clone(), item.label.as_str()), (Place::General, "note on the request"));
        assert_eq!(body_of(item).as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()), Some(vec!["note".to_string()]));
    }
    let bodies: Vec<&str> = plan.items.iter().map(|i| i.body.as_str()).collect();
    assert!(bodies.contains(&"`src/plain.rs:3`\n\npast the end"), "the stored line is quoted: {bodies:?}");
    assert!(bodies.contains(&"`src/old.rs:3`\n\nwas this ever used?"), "the stored line is quoted: {bodies:?}");
}

#[test]
fn empty_notes_are_left_out_and_a_long_note_is_cut_at_60_kb_and_says_so() {
    let long = "é".repeat(BODY_MAX);
    let plan = plan_of(vec![on_line("n1", "h1", "src/b.ts", 3, " \n\t "), on_line("n2", "h1", "src/b.ts", 4, &long)]);
    assert_eq!(plan.items.len(), 1);
    assert_eq!(plan.unsent.len(), 1);
    assert_eq!((plan.unsent[0].why, plan.unsent[0].note.id.as_str()), (Why::Empty, "n1"));
    let item = &plan.items[0];
    assert!(item.cut && item.body.len() <= BODY_MAX && item.body.ends_with("(cut by rundr at 60 KB)"), "{}", item.body.len());
    assert!(item.body.is_char_boundary(item.body.len()), "cut at a character");
}

#[test]
fn notes_come_in_the_diffs_order() {
    let plan = plan_of(vec![on_line("n1", "h2", "src/plain.rs", 1, "second file"), on_line("n2", "h1", "src/b.ts", 4, "first file, later line"), on_line("n3", "h1", "src/b.ts", 3, "first file")]);
    let ids: Vec<&str> = plan.items.iter().map(|i| i.note.id.as_str()).collect();
    assert_eq!(ids, ["n3", "n2", "n1"]);
}

#[test]
fn a_commit_view_note_goes_only_where_the_origin_table_moved_it_and_an_uncommitted_one_never_does() {
    let moved = CommitNote { commit: "d".repeat(40), mapped: true, note: on_line("c1", "h2", "src/plain.rs", 1, "written in a commit, moved") };
    let loose = CommitNote { commit: "e".repeat(40), mapped: false, note: on_line("c2", "zz", "src/b.ts", 1, "written in a commit, not on a line of the range") };
    let wip = on_line("w1", "w", "src/wip.rs", 0, "written on uncommitted changes");
    let plan = plan_with(vec![on_line("n1", "h1", "src/b.ts", 3, "own")], &[moved, loose], &[wip, on_line("w2", "w", "src/wip.rs", 1, "  ")], &[]);
    let sent: Vec<(&str, &Source)> = plan.items.iter().map(|i| (i.note.id.as_str(), &i.note.source)).collect();
    assert_eq!(sent, [("n1", &Source::Own), ("c1", &Source::Commit("d".repeat(40)))]);
    let left: Vec<(&str, Why)> = plan.unsent.iter().map(|u| (u.note.id.as_str(), u.why)).collect();
    assert_eq!(left, [("c2", Why::Commit), ("w1", Why::Uncommitted)], "an empty uncommitted note is not listed");
    assert!(plan.unsent[0].reason.contains("commit eeeeeee") && plan.unsent[1].reason.contains("uncommitted"), "{:?}", plan.unsent);
}

#[test]
fn when_the_request_has_another_head_than_the_diff_every_note_is_general_and_sending_is_refused() {
    let mut other = details();
    other.head_sha = Some("f".repeat(40));
    let file = NotesFile { notes: vec![on_line("n1", "h1", "src/b.ts", 3, "x")], ..NotesFile::default() };
    let plan = post::plan_review(&change_of(), &diff(), &NoteSet { own: &file, commits: &[], worktree: &[] }, &other, &[]);
    assert_eq!(plan.items[0].place, Place::General);
    assert_eq!(plan.refusal(HEAD), Some(Refusal::HeadMoved { expected: HEAD.to_string(), actual: Some("f".repeat(40)) }));
}

#[test]
fn a_note_sent_before_is_not_sent_again_unless_chosen_and_one_written_to_since_is_listed() {
    let mut sent = on_line("n1", "h1", "src/b.ts", 3, "sent");
    sent.posted = Some(PostMark { at: "2026-11-20T11:00:00.000Z".into(), url: None, request_number: 7, head_sha: HEAD.into() });
    let mut edited = on_line("n2", "h1", "src/b.ts", 4, "sent, then edited");
    edited.posted = sent.posted.clone();
    edited.updated_at = "2026-11-20T12:00:00.000Z".to_string();
    assert!(!sent.edited_since_posted() && edited.edited_since_posted());
    let fresh = on_line("n3", "h2", "src/plain.rs", 1, "new");
    let plan = plan_of(vec![sent.clone(), edited.clone(), fresh.clone()]);
    assert_eq!((plan.items.iter().map(|i| i.note.id.as_str()).collect::<Vec<_>>(), plan.already_sent), (vec!["n3"], 1));
    assert_eq!(plan.unsent.iter().map(|u| (u.note.id.as_str(), u.why)).collect::<Vec<_>>(), [("n2", Why::Edited)]);
    // "Send again" posts a new comment for the edited one.
    let again = plan_with(vec![sent, edited, fresh], &[], &[], &["n2".to_string()]);
    assert_eq!(again.items.iter().map(|i| i.note.id.as_str()).collect::<Vec<_>>(), ["n2", "n3"]);
    assert!(again.unsent.is_empty());
}

#[test]
fn notes_written_before_sending_existed_load_and_are_written_back_unchanged() {
    let old = r#"{"id":"n1","hunkId":"h1","path":"a","scope":"line","lineIdx":1,"oldNo":null,"newNo":2,"quote":null,"body":"b","createdAt":"t","updatedAt":"t"}"#;
    let loaded: Note = serde_json::from_str(old).expect("an old note loads");
    assert_eq!(loaded.posted, None);
    assert!(!serde_json::to_string(&loaded).unwrap().contains("posted"), "an unsent note has no `posted` in its file");
    let mut sent = loaded;
    sent.posted = Some(PostMark { at: "t2".into(), url: Some("https://gitlab.com/a/b/-/merge_requests/7".into()), request_number: 7, head_sha: HEAD.into() });
    let text = serde_json::to_string(&sent).unwrap();
    assert!(text.contains(r#""posted":{"at":"t2","url":"https://gitlab.com/a/b/-/merge_requests/7","requestNumber":7,"headSha":"#), "{text}");
    assert_eq!(serde_json::from_str::<Note>(&text).unwrap(), sent);
}

// ---- the allowlist: every call this module can build ---------------------------------------------------------------------------------------

fn as_strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

fn keys_within(v: &Value, allowed: &[&str], what: &str) -> Result<(), String> {
    let object = v.as_object().ok_or_else(|| format!("{what} is not an object"))?;
    match object.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(format!("{what} has the field {k}")),
        None => Ok(()),
    }
}

/// Exactly four calls may be made for this project and request, and no other: the person's own drafts listed, a draft made (a `note` and, for a line,
/// a `position` of the documented fields), a draft deleted, and the drafts published. Nothing else: no other method, path or field.
fn allowed(args: &[String], body: Option<&str>) -> Result<(), String> {
    if args.len() < 6 || args[..4] != as_strings(&["api", "--hostname", "gitlab.com", "--method"])[..] {
        return Err(format!("not an `api --hostname gitlab.com --method …` call: {args:?}"));
    }
    let (method, path) = (args[4].as_str(), args.last().unwrap().as_str());
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match (method, path) {
        ("GET", p) if p == format!("{PROJECT}?per_page=100") && args.len() == 6 && body.is_none() => Ok(()),
        ("DELETE", p) if p.strip_prefix(&format!("{PROJECT}/")).is_some_and(digits) && args.len() == 6 && body.is_none() => Ok(()),
        ("POST", p) if p == format!("{PROJECT}/bulk_publish") && args.len() == 6 && body.is_none() => Ok(()),
        ("POST", p) if p == PROJECT => {
            if args[5..9] != as_strings(&["--input", "-", "--header", "Content-Type: application/json"])[..] || args.len() != 10 {
                return Err(format!("a create names its body on stdin: {args:?}"));
            }
            let v: Value = serde_json::from_str(body.ok_or("a create has a body")?).map_err(|e| e.to_string())?;
            keys_within(&v, &["note", "position"], "the body")?;
            let text = v["note"].as_str().ok_or("note is text")?;
            if text.is_empty() || text.len() > BODY_MAX {
                return Err(format!("a note of {} bytes", text.len()));
            }
            let Some(position) = v.get("position") else { return Ok(()) };
            keys_within(position, &["base_sha", "head_sha", "start_sha", "position_type", "old_path", "new_path", "old_line", "new_line", "line_range"], "the position")?;
            if position["position_type"] != "text" || position["base_sha"] != BASE || position["head_sha"] != HEAD || position["start_sha"] != START {
                return Err(format!("a position of another request or kind: {position}"));
            }
            if let Some(range) = position.get("line_range") {
                keys_within(range, &["start", "end"], "the range")?;
                for end in ["start", "end"] {
                    keys_within(&range[end], &["line_code", "type", "old_line", "new_line"], "an end of the range")?;
                }
            }
            Ok(())
        }
        _ => Err(format!("{method} {path} is not one of the four calls")),
    }
}

#[test]
fn the_allowlist_refuses_what_it_is_there_to_refuse() {
    for (args, body) in [
        (as_strings(&["api", "--hostname", "gitlab.com", "--method", "POST", "projects/acme%2Fweb/merge_requests/7/approve"]), None),
        (as_strings(&["api", "--hostname", "gitlab.com", "--method", "PUT", "projects/acme%2Fweb/merge_requests/7/merge"]), None),
        (as_strings(&["api", "--hostname", "gitlab.com", "--method", "PUT", "projects/acme%2Fweb/merge_requests/7"]), Some("{}")),
        (as_strings(&["api", "--hostname", "gitlab.com", "--method", "POST", "projects/acme%2Fweb/merge_requests/7/discussions/abc/notes"]), Some("{}")),
        (as_strings(&["api", "--hostname", "gitlab.com", "--method", "PUT", "projects/acme%2Fweb/merge_requests/7/discussions/abc"]), Some("{}")),
        (as_strings(&["api", "--hostname", "gitlab.com", "--method", "DELETE", &format!("{PROJECT}/x")]), None),
        (as_strings(&["api", "--hostname", "gitlab.com", "--method", "POST", &format!("{PROJECT}/bulk_publish"), "--field", "note=hi"]), None),
        (as_strings(&["api", "--hostname", "gitlab.com", "--method", "POST", "projects/other%2Fproject/merge_requests/7/draft_notes/bulk_publish"]), None),
    ] {
        assert!(allowed(&args, body).is_err(), "{args:?} must be refused");
    }
    let body = json!({ "note": "x", "labels": "bug" }).to_string();
    assert!(allowed(&post::create_call(&origin(), 7, &plan_of(vec![on_line("n", "h1", "src/b.ts", 3, "x")]).items[0], &refs()).args, Some(&body)).is_err(), "a field that is not the draft's");
}

/// A deterministic source of numbers (xorshift): the same notes on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u32 {
        (self.next() % n) as u32
    }
}

const WORDS: [&str; 12] = ["fine", "why?", "\"quoted\"", "back\\slash", "line\nbreak", "tab\there", "é ü 日本語 🙂", "`code`", "{\"note\":\"x\"}", "a/b%2F", "--method DELETE", "../merge"];

#[test]
fn whatever_the_notes_hold_every_call_built_is_one_of_the_four() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let origin = origin();
    let lines = |h: &str| -> u32 {
        match h {
            "h1" => 7,
            "h2" => 3,
            _ => 0,
        }
    };
    let mut positioned = 0;
    for round in 0..400 {
        let count = rng.below(9) as usize;
        let mut notes = Vec::new();
        for i in 0..count {
            let hunk = ["h1", "h2", "gone"][rng.below(3) as usize];
            let path = if hunk == "h1" { "src/b.ts" } else if hunk == "h2" { "src/plain.rs" } else { "src/gone.rs" };
            let scope = if rng.below(4) == 0 { NoteScope::Hunk } else { NoteScope::Line };
            let line = (rng.below(5) != 0).then(|| rng.below(u64::from(lines(hunk)) + 3));
            let end = (rng.below(3) == 0).then(|| rng.below(u64::from(lines(hunk)) + 3));
            let mut body: String = (0..rng.below(4)).map(|_| WORDS[rng.below(12) as usize]).collect::<Vec<_>>().join(if rng.below(2) == 0 { " " } else { "\n\n" });
            if rng.below(40) == 0 {
                body = "x".repeat(BODY_MAX + 1 + rng.below(500) as usize);
            }
            if rng.below(6) == 0 {
                body = format!("  {body}\r\n ");
            }
            let mut n = note(&format!("n{round}-{i}"), hunk, path, scope, line, end, &body);
            if rng.below(8) == 0 {
                n.posted = Some(PostMark { at: "2026-11-20T11:00:00.000Z".into(), url: None, request_number: 7, head_sha: HEAD.into() });
            }
            notes.push(n);
        }
        let total = notes.len();
        let plan = plan_of(notes);
        assert_eq!(plan.items.len() + plan.unsent.len() + plan.already_sent, total, "every note is sent or accounted for (round {round})");
        for item in &plan.items {
            assert!(!item.body.trim().is_empty() && item.body.len() <= BODY_MAX, "round {round}: {} bytes", item.body.len());
            let call = post::create_call(&origin, 7, item, &refs());
            allowed(&call.args, call.body.as_deref()).unwrap_or_else(|why| panic!("round {round}: {why}\n{call:?}"));
            positioned += usize::from(matches!(item.place, Place::Line(_)));
        }
        for call in [post::list_call(&origin, 7), post::delete_call(&origin, 7, rng.next() % 100_000), post::publish_call(&origin, 7)] {
            allowed(&call.args, call.body.as_deref()).unwrap_or_else(|why| panic!("round {round}: {why}\n{call:?}"));
        }
    }
    assert!(positioned > 200, "the notes were placed on lines often enough to mean something ({positioned})");
}

// ---- sending, through the fake `glab` ---------------------------------------------------------------------------------------------------------

struct Rig {
    root: common::Temp,
}

fn rig(w: &common::shim::World) -> Rig {
    w.says_fixture("glab_view", "mr_view_diff_refs.json").says("glab_drafts", "[]").says("glab_publish", "{}");
    Rig { root: temp_dir() }
}

fn created(id: u64) -> String {
    let mut v: Value = serde_json::from_str(&fixture("draft_note_created.json")).unwrap();
    v["id"] = json!(id);
    v.to_string()
}

/// Draft `n` of this send is answered with the id `100 + n`.
fn drafts_answer(w: &common::shim::World, count: u32) {
    for n in 1..=count {
        w.says_nth("glab_draft_create", n, &created(100 + u64::from(n)));
    }
}

fn five_notes() -> Vec<Note> {
    vec![
        on_line("n1", "h1", "src/b.ts", 3, "Why two?"),
        on_line("n2", "h1", "src/b.ts", 2, "why remove?"),
        note("n3", "h1", "src/b.ts", NoteScope::Line, Some(1), Some(4), "this block"),
        note("n4", "h1", "src/b.ts", NoteScope::Hunk, None, None, "the whole change"),
        on_line("n5", "gone", "src/old.rs", 0, "was this used?"),
    ]
}

fn writes(calls: &[Call]) -> Vec<(String, String)> {
    calls.iter().filter(|c| c.args.first().map(String::as_str) == Some("api")).map(|c| (c.what(), c.args[4].clone())).collect()
}

fn submit(w: &common::shim::World, plan: &ReviewPlan) -> Result<post::Posted, PostError> {
    let rig = rig(w);
    post::submit_review_at(&rig.root.path, &origin(), 7, plan, HEAD, &Run::quiet())
}

#[test]
fn a_five_note_review_is_five_drafts_in_order_then_one_publish_with_the_exact_calls() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    assert_eq!(plan.items.len(), 5);
    drafts_answer(w, 5);
    let rig = rig(w);
    let seen = RefCell::new(Vec::new());
    let run = Run { timeout: forge::TIMEOUT, cancel: None, progress: &|p| seen.borrow_mut().push(p) };
    let posted = post::submit_review_at(&rig.root.path, &origin(), 7, &plan, HEAD, &run).expect("sent");
    let calls = w.calls();
    let what: Vec<String> = calls.iter().map(Call::what).collect();
    assert_eq!(what, ["mr view", "api projects/acme%2Fweb/merge_requests/7/draft_notes?per_page=100", &format!("api {PROJECT}"), &format!("api {PROJECT}"), &format!("api {PROJECT}"), &format!("api {PROJECT}"), &format!("api {PROJECT}"), &format!("api {PROJECT}/bulk_publish")]);
    assert_eq!(calls[0].args, as_strings(&["mr", "view", "--output", "json", "-R", "acme/web", "--", "7"]));
    assert_eq!(calls[1].args, as_strings(&["api", "--hostname", "gitlab.com", "--method", "GET", &format!("{PROJECT}?per_page=100")]));
    let create_args = as_strings(&["api", "--hostname", "gitlab.com", "--method", "POST", "--input", "-", "--header", "Content-Type: application/json", PROJECT]);
    for call in &calls[2..7] {
        assert_eq!(call.args, create_args);
    }
    assert_eq!(calls[7].args, as_strings(&["api", "--hostname", "gitlab.com", "--method", "POST", &format!("{PROJECT}/bulk_publish")]));
    assert_eq!(calls[7].input, "", "the publish has no body");
    let position = |extra: Value| {
        let mut p = json!({ "base_sha": BASE, "head_sha": HEAD, "start_sha": START, "position_type": "text", "old_path": "src/a.ts", "new_path": "src/b.ts" });
        p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        p
    };
    let sent: Vec<Value> = calls[2..7].iter().map(|c| serde_json::from_str(&c.input).expect("a JSON body")).collect();
    // The reading order: a note on a hunk first, then the lines in the diff's order, then the note with no place in it.
    assert_eq!(sent[0], json!({ "note": "(on this hunk)\n\nthe whole change", "position": position(json!({ "old_line": 10 })) }));
    assert_eq!(
        sent[1],
        json!({ "note": "this block", "position": position(json!({ "new_line": 12, "line_range": {
            "start": { "line_code": format!("{FILE_HASH}_9_10"), "type": null, "old_line": 9, "new_line": 10 },
            "end": { "line_code": format!("{FILE_HASH}_11_12"), "type": "new", "new_line": 12 } } })) })
    );
    assert_eq!(sent[2], json!({ "note": "why remove?", "position": position(json!({ "old_line": 10 })) }));
    assert_eq!(sent[3], json!({ "note": "Why two?", "position": position(json!({ "new_line": 11 })) }));
    assert_eq!(sent[4], json!({ "note": "`src/old.rs:3`\n\nwas this used?" }));
    for call in &calls[1..] {
        allowed(&call.args, (!call.input.is_empty()).then_some(call.input.as_str())).unwrap_or_else(|why| panic!("{why}"));
    }
    assert_eq!(posted.url, "https://gitlab.com/acme/web/-/merge_requests/7");
    assert_eq!((posted.number, posted.head_sha.as_str()), (7, HEAD));
    assert_eq!(posted.results.iter().map(|s| (s.note.id.as_str(), s.draft)).collect::<Vec<_>>(), [("n4", 101), ("n3", 102), ("n2", 103), ("n1", 104), ("n5", 105)]);
    assert_eq!(*seen.borrow(), [Progress::Checking, Progress::Creating { n: 1, of: 5 }, Progress::Creating { n: 2, of: 5 }, Progress::Creating { n: 3, of: 5 }, Progress::Creating { n: 4, of: 5 }, Progress::Creating { n: 5, of: 5 }, Progress::Publishing]);
    assert_eq!(posted.mark().request_number, 7);
}

#[test]
fn a_second_send_sends_only_the_notes_written_since_and_send_again_posts_an_edited_one_as_new() {
    let (w, _g) = begin();
    let mut notes = five_notes();
    let first = plan_of(notes.clone());
    drafts_answer(w, 5);
    let posted = submit(w, &first).expect("sent");
    for n in &mut notes {
        if posted.results.iter().any(|s| s.note.id == n.id) {
            n.posted = Some(posted.mark());
        }
    }
    // Nothing new: the plan is empty and sending is refused without a single call.
    w.reset();
    let nothing = plan_of(notes.clone());
    assert_eq!((nothing.items.len(), nothing.already_sent), (0, 5));
    assert_eq!(post::submit_review_at(&temp_dir().path, &origin(), 7, &nothing, HEAD, &Run::quiet()), Err(PostError::Refused(Refusal::Empty)));
    assert!(w.calls().is_empty());
    // One new note, and one that was sent and edited since.
    notes.push(on_line("n6", "h2", "src/plain.rs", 1, "brand new"));
    notes[0].body = "Why two? (edited)".to_string();
    notes[0].updated_at = "2999-01-01T00:00:00.000Z".to_string();
    let plan = plan_of(notes.clone());
    assert_eq!(plan.items.iter().map(|i| i.note.id.as_str()).collect::<Vec<_>>(), ["n6"]);
    assert_eq!(plan.unsent.iter().map(|u| (u.note.id.as_str(), u.why)).collect::<Vec<_>>(), [("n1", Why::Edited)]);
    w.reset();
    drafts_answer(w, 1);
    submit(w, &plan).expect("sent");
    let bodies: Vec<String> = w.calls().iter().filter(|c| !c.input.is_empty()).map(|c| c.input.clone()).collect();
    assert_eq!(bodies.len(), 1, "one comment goes: {bodies:?}");
    // Send again: a new comment with the edited text.
    w.reset();
    let again = plan_with(notes, &[], &[], &["n1".to_string()]);
    assert_eq!(again.items.iter().map(|i| i.note.id.as_str()).collect::<Vec<_>>(), ["n1", "n6"]);
    drafts_answer(w, 2);
    submit(w, &again).expect("sent");
    let texts: Vec<String> = w.calls().iter().filter(|c| !c.input.is_empty()).map(|c| serde_json::from_str::<Value>(&c.input).unwrap()["note"].as_str().unwrap().to_string()).collect();
    assert_eq!(texts, ["Why two? (edited)", "brand new"]);
}

#[test]
fn a_failure_at_the_third_of_five_removes_the_two_drafts_made_and_publishes_nothing() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    drafts_answer(w, 5);
    w.fails_nth("glab_draft_create", 3, 1, "422 Unprocessable Entity: line_code is invalid");
    let err = submit(w, &plan).expect_err("fails");
    let PostError::Create { n, of, cause, cleanup } = &err else { panic!("{err:?}") };
    assert_eq!((*n, *of, cleanup.removed, cleanup.left()), (3, 5, 2, 0));
    assert!(matches!(cause, ForgeError::Failed(_)), "{cause:?}");
    let calls = w.calls();
    let what: Vec<(String, String)> = writes(&calls);
    let methods: Vec<&str> = what.iter().map(|(_, m)| m.as_str()).collect();
    assert_eq!(methods, ["GET", "POST", "POST", "POST", "DELETE", "DELETE"]);
    assert_eq!(calls[calls.len() - 2].args.last().unwrap(), &format!("{PROJECT}/101"));
    assert_eq!(calls[calls.len() - 1].args.last().unwrap(), &format!("{PROJECT}/102"));
    assert!(!calls.iter().any(|c| c.args.last().unwrap().ends_with("bulk_publish")), "nothing is published");
    assert!(err.nothing_on_forge() && err.drafts_left() == 0);
    assert_eq!(err.title(), "Nothing was sent");
    assert!(err.explain().contains("comment 3 of 5") && err.explain().contains("2 drafts made so far were removed again"), "{}", err.explain());
}

#[test]
fn a_draft_that_cannot_be_removed_is_reported_with_its_id() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    drafts_answer(w, 5);
    w.fails_nth("glab_draft_create", 3, 1, "500 Internal Server Error");
    w.fails_nth("glab_draft_delete", 2, 1, "403 Forbidden");
    let err = submit(w, &plan).expect_err("fails");
    let PostError::Create { cleanup, .. } = &err else { panic!("{err:?}") };
    assert_eq!((cleanup.removed, cleanup.left(), cleanup.stuck.iter().map(|(id, _)| *id).collect::<Vec<_>>()), (1, 1, vec![102]));
    assert!(!err.nothing_on_forge() && err.drafts_left() == 1);
    assert_eq!(err.title(), "1 draft left on GitLab");
    assert!(err.explain().contains("draft 102") && err.explain().contains("private to your account") && err.explain().contains("Nothing was published"), "{}", err.explain());
}

#[test]
fn an_answer_with_no_draft_id_is_a_failure_that_says_one_draft_may_remain() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    drafts_answer(w, 1);
    w.says_nth("glab_draft_create", 2, "{}");
    let err = submit(w, &plan).expect_err("fails");
    let PostError::Create { n, cleanup, .. } = &err else { panic!("{err:?}") };
    assert_eq!((*n, cleanup.removed, cleanup.unknown, err.drafts_left()), (2, 1, 1, 1));
    assert!(err.explain().contains("whose id GitLab did not give"), "{}", err.explain());
}

#[test]
fn a_failed_publish_leaves_the_drafts_says_so_with_the_count_and_is_never_retried() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    drafts_answer(w, 5);
    w.fails("glab_publish", 1, "500 Internal Server Error");
    let err = submit(w, &plan).expect_err("fails");
    assert!(matches!(&err, PostError::Publish { left: 5, .. }), "{err:?}");
    assert!(!err.nothing_on_forge() && err.drafts_left() == 5);
    assert_eq!(err.title(), "5 drafts left on GitLab, not published");
    assert!(err.explain().contains("All 5 comments were made as drafts") && err.explain().contains("unpublished and visible only to you") && err.explain().contains("Nothing was retried"), "{}", err.explain());
    let calls = w.calls();
    assert_eq!(calls.iter().filter(|c| c.args.last().unwrap().ends_with("bulk_publish")).count(), 1, "one publish, no retry");
    assert!(!calls.iter().any(|c| c.args.contains(&"DELETE".to_string())), "the drafts are left where they are");
}

#[test]
fn cancelling_before_the_publish_removes_what_was_made() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    drafts_answer(w, 5);
    let rig = rig(w);
    let flag = AtomicBool::new(false);
    let run = Run {
        timeout: forge::TIMEOUT,
        cancel: Some(&flag),
        progress: &|p| {
            if p == (Progress::Creating { n: 3, of: 5 }) {
                flag.store(true, Ordering::SeqCst);
            }
        },
    };
    let err = post::submit_review_at(&rig.root.path, &origin(), 7, &plan, HEAD, &run).expect_err("cancelled");
    let PostError::Cancelled { cleanup } = &err else { panic!("{err:?}") };
    assert_eq!((cleanup.removed, cleanup.left()), (3, 0), "the third was being made when it was heard");
    let calls = w.calls();
    assert_eq!(calls.iter().filter(|c| c.args.contains(&"DELETE".to_string())).count(), 3);
    assert!(!calls.iter().any(|c| c.args.last().unwrap().ends_with("bulk_publish")));
    assert_eq!(err.title(), "Cancelled, nothing was sent");
}

// ---- refusals: nothing is sent ----------------------------------------------------------------------------------------------------------------

fn nothing_was_written(w: &common::shim::World) {
    assert!(w.calls().iter().all(|c| c.args.first().map(String::as_str) == Some("mr") || c.args.contains(&"GET".to_string())), "{:?}", w.calls());
}

#[test]
fn a_request_that_is_closed_or_merged_is_refused() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    for (state, refusal) in [("closed", Refusal::NotOpen(RequestState::Closed)), ("merged", Refusal::NotOpen(RequestState::Merged))] {
        w.reset();
        let mut v = mr();
        v["state"] = json!(state);
        w.says("glab_view", &v.to_string());
        let err = post::submit_review_at(&temp_dir().path, &origin(), 7, &plan, HEAD, &Run::quiet()).expect_err("refused");
        assert_eq!(err, PostError::Refused(refusal));
        nothing_was_written(w);
        assert_eq!(w.calls().len(), 1, "only the request was read");
    }
    // The plan itself knows when the request it was made from is closed.
    let mut closed = details();
    closed.state = RequestState::Closed;
    let file = NotesFile { notes: five_notes(), ..NotesFile::default() };
    let plan = post::plan_review(&change_of(), &diff(), &NoteSet { own: &file, commits: &[], worktree: &[] }, &closed, &[]);
    assert_eq!(plan.refusal(HEAD), Some(Refusal::NotOpen(RequestState::Closed)));
}

#[test]
fn a_request_with_new_commits_is_refused_and_the_words_say_to_refresh() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    let mut v = mr();
    v["sha"] = json!("f".repeat(40));
    w.says("glab_view", &v.to_string());
    let err = post::submit_review_at(&temp_dir().path, &origin(), 7, &plan, HEAD, &Run::quiet()).expect_err("refused");
    assert_eq!(err, PostError::Refused(Refusal::HeadMoved { expected: HEAD.to_string(), actual: Some("f".repeat(40)) }));
    assert_eq!(err.explain(), "The request has new commits; refresh first. Nothing is sent.");
    nothing_was_written(w);
    // The range the person reviewed is not the one asked for: refused before anything is read.
    w.reset();
    let err = post::submit_review_at(&temp_dir().path, &origin(), 7, &plan, &"d".repeat(40), &Run::quiet()).expect_err("refused");
    assert!(matches!(err, PostError::Refused(Refusal::HeadMoved { .. })));
    assert!(w.calls().is_empty());
}

#[test]
fn a_request_whose_diff_gitlab_has_not_made_yet_is_refused() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    let mut v = mr();
    v.as_object_mut().unwrap().remove("diff_refs");
    w.says("glab_view", &v.to_string());
    assert_eq!(post::submit_review_at(&temp_dir().path, &origin(), 7, &plan, HEAD, &Run::quiet()), Err(PostError::Refused(Refusal::NoDiffRefs)));
    nothing_was_written(w);
}

#[test]
fn an_empty_plan_sends_nothing_and_asks_nothing() {
    let (w, _g) = begin();
    let plan = plan_of(vec![on_line("n1", "h1", "src/b.ts", 3, "   ")]);
    assert!(plan.items.is_empty());
    assert_eq!(post::submit_review_at(&temp_dir().path, &origin(), 7, &plan, HEAD, &Run::quiet()), Err(PostError::Refused(Refusal::Empty)));
    assert!(w.calls().is_empty());
}

#[test]
fn drafts_the_person_already_has_on_the_request_stop_the_send_because_publishing_sends_them_all() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    w.says_fixture("glab_view", "mr_view_diff_refs.json").says_fixture("glab_drafts", "draft_notes_list_one.json");
    let err = post::submit_review_at(&temp_dir().path, &origin(), 7, &plan, HEAD, &Run::quiet()).expect_err("refused");
    assert_eq!(err, PostError::Refused(Refusal::Drafts(1)));
    assert!(err.explain().contains("Publishing sends every draft you have there"), "{}", err.explain());
    nothing_was_written(w);
}

#[test]
fn a_request_that_cannot_be_read_sends_nothing() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    w.fails("glab_view", 1, "glab: 401 Unauthorized");
    let err = post::submit_review_at(&temp_dir().path, &origin(), 7, &plan, HEAD, &Run::quiet()).expect_err("fails");
    assert!(matches!(err, PostError::Read(_)) && err.nothing_on_forge(), "{err:?}");
    nothing_was_written(w);
}

#[test]
fn github_can_be_planned_and_cannot_be_sent() {
    let (w, _g) = begin();
    let mut hub = details();
    hub.forge = Forge::Github;
    hub.host = "github.com".to_string();
    let file = NotesFile { notes: five_notes(), ..NotesFile::default() };
    let plan = post::plan_review(&change_of(), &diff(), &NoteSet { own: &file, commits: &[], worktree: &[] }, &hub, &[]);
    assert_eq!((plan.forge, plan.items.len(), plan.reference().as_str()), (Forge::Github, 5, "#7"));
    let github = parse_origin("git@github.com:acme/web.git").expect("origin");
    let err = post::submit_review_at(&temp_dir().path, &github, 7, &plan, HEAD, &Run::quiet()).expect_err("not supported");
    assert_eq!(err, PostError::NotSupported(Forge::Github));
    assert!(err.explain().contains("GitLab only") && err.nothing_on_forge());
    // Through a checkout whose origin is GitHub.
    let repo = make_repo();
    write(&repo.path, "a.txt", "one\n");
    commit_all(&repo.path, "first");
    git(&repo.path, &["remote", "add", "origin", "git@github.com:acme/web.git"]);
    assert_eq!(post::submit_review(&repo.path, 7, &plan, HEAD), Err(PostError::NotSupported(Forge::Github)));
    assert!(w.calls().is_empty(), "not one call, to gh or to glab");
}

#[test]
fn the_checkouts_own_origin_is_the_project_the_calls_name() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    drafts_answer(w, 5);
    rig(w);
    let repo = make_repo();
    write(&repo.path, "a.txt", "one\n");
    commit_all(&repo.path, "first");
    git(&repo.path, &["remote", "add", "origin", "git@gitlab.com:acme/web.git"]);
    post::submit_review(&repo.path, 7, &plan, HEAD).expect("sent");
    let calls = w.calls();
    assert_eq!(calls.len(), 8);
    assert!(calls.iter().skip(1).all(|c| c.args.last().unwrap().starts_with(PROJECT)), "{:?}", calls.iter().map(|c| c.args.clone()).collect::<Vec<_>>());
}

#[test]
fn nothing_that_is_not_one_of_the_four_calls_appears_in_a_whole_run_of_every_outcome() {
    let (w, _g) = begin();
    for (fail_create, fail_publish) in [(None, false), (Some(3), false), (None, true)] {
        w.reset();
        let plan = plan_of(five_notes());
        drafts_answer(w, 5);
        if let Some(n) = fail_create {
            w.fails_nth("glab_draft_create", n, 1, "422 nope");
        }
        if fail_publish {
            w.fails("glab_publish", 1, "500 nope");
        }
        let _ = submit(w, &plan);
        for call in w.calls().iter().filter(|c| c.args.first().map(String::as_str) == Some("api")) {
            allowed(&call.args, (!call.input.is_empty()).then_some(call.input.as_str())).unwrap_or_else(|why| panic!("{why}"));
        }
    }
}

// ---- the transcripts: what the fake `glab` was asked, in order ---------------------------------------------------------------------------------

/// The calls as a person would read them in a terminal: the argument vector (an argument with a space is quoted), and the JSON body that went in on stdin.
fn transcript(calls: &[Call]) -> String {
    let quote = |a: &String| if a.contains(' ') { format!("'{a}'") } else { a.clone() };
    let mut out = String::new();
    for (n, call) in calls.iter().enumerate() {
        out.push_str(&format!("{}. {} {}\n", n + 1, call.tool, call.args.iter().map(quote).collect::<Vec<_>>().join(" ")));
        if !call.input.is_empty() {
            out.push_str(&format!("   stdin: {}\n", call.input));
        }
    }
    out
}

/// `tests/fixtures/glab/<name>` is what `transcript` says; `RUNDR_UPDATE_TRANSCRIPTS=1` writes it again after a change that was meant.
fn is_on_file(name: &str, said: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("glab").join(name);
    if std::env::var("RUNDR_UPDATE_TRANSCRIPTS").as_deref() == Ok("1") {
        std::fs::write(&path, said).expect("write the transcript");
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())), said, "{name} differs from what was asked of the fake glab");
}

#[test]
fn the_calls_of_a_five_note_review_are_the_transcript_on_file() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    drafts_answer(w, 5);
    submit(w, &plan).expect("sent");
    is_on_file("transcript_five_notes.txt", &transcript(&w.calls()));
}

#[test]
fn the_calls_of_a_review_that_fails_at_the_third_note_are_the_transcript_on_file() {
    let (w, _g) = begin();
    let plan = plan_of(five_notes());
    drafts_answer(w, 5);
    w.fails_nth("glab_draft_create", 3, 1, "422 Unprocessable Entity: line_code is invalid");
    submit(w, &plan).expect_err("fails");
    is_on_file("transcript_fail_at_3.txt", &transcript(&w.calls()));
}
