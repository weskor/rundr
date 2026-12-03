//! `forge::discussions_of`: what `glab` and `gh` are asked and how their answers become threads. `glab` and `gh` are the shim of
//! `tests/common/shim.rs`. The GitLab answers are `tests/fixtures/glab/discussions_mixed.json` (shaped by t3code's test data and GitLab's documented
//! API: NOT a real GitLab's) and the GitHub ones are real answers of gh 2.104.0 about cli/cli (`tests/fixtures/gh/ORIGIN.md`). Every call is read by
//! `assert_read_only`, which is itself tested: a call that writes must fail it.
use crate::common;

use std::path::PathBuf;
use std::time::Duration;

use common::shim::{Call, World, begin};
use common::{Temp, make_repo};
use rundr_explain::change::parse_origin;
use rundr_explain::forge::{self, Discussions, ForgeError, NOTE_MAX, PAGES_MAX, PER_PAGE, Position, Resolution, Side, Thread, discussions_of};
use rundr_explain::model::Forge;
use serde_json::{Value, json};

const T: Duration = Duration::from_secs(20);
const BASE: &str = "1111111111111111111111111111111111111111";
const START: &str = "2222222222222222222222222222222222222222";
const HEAD: &str = "3333333333333333333333333333333333333333";

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

fn gh_fixture(name: &str) -> String {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "gh", name].iter().collect();
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Nothing the discussions do can change anything on a forge. `glab`: a GET through `api` of a discussions page, no body, no field, the host named.
/// `gh`: `api graphql` with one `query=` that is a query (never a mutation or a subscription) and the variables of the read, nothing else.
fn assert_read_only(calls: &[Call]) {
    const WRITES: [&str; 12] = ["create", "merge", "approve", "comment", "edit", "close", "note", "update", "delete", "rebase", "resolve", "reply"];
    for call in calls {
        for arg in &call.args {
            assert!(!WRITES.contains(&arg.as_str()), "{} {:?} names a write subcommand", call.tool, call.args);
        }
        assert_eq!(call.args.first().map(String::as_str), Some("api"), "{} {:?} is not an api read", call.tool, call.args);
        match call.tool.as_str() {
            "glab" => {
                for arg in &call.args {
                    assert!(!["-f", "-F", "--field", "--raw-field", "--form", "--input", "-X", "POST", "PATCH", "PUT", "DELETE"].contains(&arg.as_str()), "api call with {arg}: {:?}", call.args);
                }
                let method = call.args.iter().position(|a| a == "--method").map(|i| call.args[i + 1].as_str());
                assert_eq!(method, Some("GET"), "{:?}", call.args);
                assert_eq!(call.input, "", "a GET sends no body");
                assert!(call.args.iter().any(|a| a == "--hostname"), "the host is named in every api call: {:?}", call.args);
                assert!(call.args.last().is_some_and(|a| a.contains("/discussions?")), "{:?}", call.args);
            }
            "gh" => {
                assert!(call.args.iter().any(|a| a == "graphql"), "{:?}", call.args);
                assert!(!call.args.iter().any(|a| ["-X", "--method", "--input"].contains(&a.as_str())), "{:?}", call.args);
                let queries: Vec<String> = call.args.iter().filter_map(|a| a.strip_prefix("query=")).map(str::to_lowercase).collect();
                assert_eq!(queries.len(), 1, "one query text: {:?}", call.args);
                assert!(!queries[0].contains("mutation") && !queries[0].contains("subscription"), "no mutation: {}", queries[0]);
                assert!(queries[0].trim_start().starts_with("query"), "a query document: {}", queries[0]);
                for arg in call.args.iter().filter(|a| a.contains('=') && !a.starts_with("query=")) {
                    assert!(["owner=", "name=", "number=", "after="].iter().any(|k| arg.starts_with(k)), "an unexpected variable {arg}");
                }
            }
            tool => panic!("{tool} {:?} is not a read", call.args),
        }
        assert_eq!(call.env, "1 0", "no prompts: GH_PROMPT_DISABLED and GIT_TERMINAL_PROMPT in the child's environment");
    }
}

fn call(tool: &str, args: &[&str], input: &str) -> Call {
    Call { tool: tool.to_string(), args: strings(args), env: "1 0".to_string(), input: input.to_string(), login: String::new() }
}

#[test]
#[should_panic(expected = "no mutation")]
fn a_graphql_mutation_would_fail_the_read_only_check() {
    assert_read_only(&[call("gh", &["api", "graphql", "-f", "query=mutation { resolveReviewThread(input: {threadId: \"x\"}) { thread { id } } }", "-f", "owner=cli"], "")]);
}

#[test]
#[should_panic(expected = "an unexpected variable")]
fn a_variable_the_read_does_not_have_would_fail_the_read_only_check() {
    assert_read_only(&[call("gh", &["api", "graphql", "-f", "query=query { viewer { login } }", "-f", "body=hello"], "")]);
}

#[test]
#[should_panic(expected = "names a write subcommand")]
fn a_write_subcommand_would_fail_the_read_only_check() {
    assert_read_only(&[call("glab", &["api", "--hostname", "gitlab.com", "--method", "GET", "comment", "projects/a%2Fb/merge_requests/1/discussions?per_page=100&page=1"], "")]);
}

#[test]
#[should_panic(expected = "api call with POST")]
fn a_post_through_glab_would_fail_the_read_only_check() {
    assert_read_only(&[call("glab", &["api", "--hostname", "gitlab.com", "--method", "POST", "projects/a%2Fb/merge_requests/1/discussions?per_page=100&page=1"], "")]);
}

fn run(w: &World, origin: &str, number: u64) -> (Result<Discussions, ForgeError>, Vec<Call>, Temp) {
    let repo = make_repo();
    let origin = parse_origin(origin).expect("a forge origin");
    let got = discussions_of(&repo.path, &origin, number, T);
    let calls = w.calls();
    assert_read_only(&calls);
    (got, calls, repo)
}

fn ok(origin: &str, number: u64, w: &World) -> (Discussions, Vec<Call>) {
    let (got, calls, _repo) = run(w, origin, number);
    (got.expect("discussions"), calls)
}

const GITLAB: &str = "https://gitlab.com/acme/widget.git";
const GITHUB: &str = "git@github.com:cli/cli.git";

// ---- GitLab ------------------------------------------------------------------------------------------------------------------------

fn position(path: &str, old_path: Option<&str>, side: Side, line: Option<u32>, start: Option<u32>, shas: bool, base: bool) -> Position {
    let sha = |s: &str, on: bool| on.then(|| s.to_string());
    Position { path: path.to_string(), old_path: old_path.map(String::from), side, line, start, base_sha: sha(BASE, base), start_sha: sha(START, base), head_sha: sha(HEAD, shas) }
}

fn by_id<'a>(d: &'a Discussions, id: &str) -> &'a Thread {
    d.threads.iter().find(|t| t.id == id).unwrap_or_else(|| panic!("no thread {id}: {:?}", d.threads.iter().map(|t| &t.id).collect::<Vec<_>>()))
}

#[test]
fn gitlab_discussions_are_one_get_of_the_project_s_discussions_and_the_fixture_reads_as_its_threads() {
    let (w, _g) = begin();
    w.says_fixture("glab_discussions", "discussions_mixed.json");
    let (d, calls) = ok(GITLAB, 7, w);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].tool, "glab");
    assert_eq!(calls[0].args, strings(&["api", "--hostname", "gitlab.com", "--method", "GET", "projects/acme%2Fwidget/merge_requests/7/discussions?per_page=100&page=1"]));
    assert_eq!((d.number, d.forge, d.truncated), (7, Forge::Gitlab, false));

    // A lone comment, a system note, an unknown position type that is not resolvable and a discussion with no notes are not threads.
    let ids: Vec<&str> = d.threads.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["abc123", "ghi789", "jkl012", "file789", "image456", "old001", "range01", "sys002", "bare001"]);
    assert_eq!(d.unresolved(), 7);

    let positioned = by_id(&d, "abc123");
    assert_eq!(positioned.resolution, Resolution::Resolved);
    assert_eq!(positioned.position, Some(position("src/a.ts", Some("src/a.ts"), Side::New, Some(12), None, true, true)));
    let notes: Vec<_> = positioned.notes.iter().map(|n| (n.id.as_str(), n.author.as_str(), n.body.as_str(), n.created_at, n.body_cut)).collect();
    assert_eq!(notes, [("1", "bilal", "rename this", forge::parse_time("2026-07-01T00:00:00Z"), false), ("2", "julius", "done", forge::parse_time("2026-07-01T01:00:00Z"), false)]);
    assert!(notes[0].3.is_some());

    let overview = by_id(&d, "ghi789");
    assert_eq!((overview.resolution, overview.position.as_ref(), overview.notes.len()), (Resolution::Unresolved, None, 2));
    assert_eq!(by_id(&d, "jkl012").resolution, Resolution::Resolved);
    assert_eq!(by_id(&d, "jkl012").position, None);

    let file = by_id(&d, "file789");
    assert_eq!((file.resolution, file.position.clone()), (Resolution::Unresolved, Some(position("src/b.ts", Some("src/b.ts"), Side::New, None, None, true, false))));
    let image = by_id(&d, "image456");
    assert_eq!(image.position, Some(position("assets/logo.png", Some("assets/logo.png"), Side::New, None, None, false, false)));

    // An old-side note names the removed line; the path is the new one where there is one.
    let old = by_id(&d, "old001");
    assert_eq!(old.position, Some(position("src/c.ts", Some("src/a.ts"), Side::Old, Some(4), None, true, true)));

    // A range's first line comes from `line_range.start`, the one on the note's side.
    assert_eq!(by_id(&d, "range01").position, Some(position("src/b.ts", Some("src/b.ts"), Side::New, Some(12), Some(10), true, true)));

    // A system note is dropped from a thread; the thread is the others.
    let after_system = by_id(&d, "sys002");
    assert_eq!(after_system.notes.iter().map(|n| n.body.as_str()).collect::<Vec<_>>(), ["question here"]);
    assert_eq!((after_system.resolution, after_system.position.as_ref()), (Resolution::Unresolved, None));

    // Every field missing: an empty note, still a resolvable thread.
    let bare = by_id(&d, "bare001");
    assert_eq!(bare.resolution, Resolution::Unresolved);
    assert_eq!(bare.notes.len(), 1);
    let n = &bare.notes[0];
    assert_eq!((n.id.as_str(), n.author.as_str(), n.body.as_str(), n.created_at, n.body_cut), ("", "", "", None, false));
}

#[test]
fn a_positioned_note_that_cannot_be_resolved_is_a_thread_that_is_not_resolvable() {
    let (w, _g) = begin();
    let page = json!([{ "id": "p1", "notes": [{ "id": 1, "body": "x", "resolvable": false, "position": { "position_type": "text", "new_path": "a.rs", "new_line": 3 } }] }]);
    w.says("glab_discussions", &page.to_string());
    let (d, _) = ok(GITLAB, 1, w);
    assert_eq!(d.threads.len(), 1);
    assert_eq!(d.threads[0].resolution, Resolution::NotResolvable);
    assert_eq!(d.threads[0].position, Some(position("a.rs", None, Side::New, Some(3), None, false, false)));
    assert_eq!(d.unresolved(), 0);
}

#[test]
fn a_range_start_that_is_not_below_the_line_is_not_kept_and_the_old_side_reads_the_old_lines() {
    let (w, _g) = begin();
    let note = |id: u32, position: Value| json!({ "id": id, "body": "x", "resolvable": true, "resolved": false, "position": position });
    let page = json!([
        { "id": "a", "notes": [note(1, json!({ "position_type": "text", "new_path": "a.rs", "new_line": 5, "line_range": { "start": { "new_line": 5, "old_line": 1 } } }))] },
        { "id": "b", "notes": [note(2, json!({ "position_type": "text", "new_path": "a.rs", "new_line": 5, "line_range": { "start": { "new_line": 9 } } }))] },
        { "id": "c", "notes": [note(3, json!({ "position_type": "text", "old_path": "a.rs", "new_path": "a.rs", "old_line": 8, "line_range": { "start": { "old_line": 6, "new_line": 2 } } }))] },
        { "id": "d", "notes": [note(4, json!({ "position_type": "text", "new_path": "a.rs", "new_line": 5, "line_range": { "start": { "old_line": 1 } } }))] },
        { "id": "e", "notes": [note(5, json!({ "new_path": "a.rs", "new_line": 7 }))] },
        { "id": "f", "notes": [note(6, json!({ "position_type": "text", "new_line": 7 }))] }
    ]);
    w.says("glab_discussions", &page.to_string());
    let (d, _) = ok(GITLAB, 1, w);
    let at = |id: &str| by_id(&d, id).position.as_ref().map(|p| (p.side, p.line, p.start));
    assert_eq!(at("a"), Some((Side::New, Some(5), None)));
    assert_eq!(at("b"), Some((Side::New, Some(5), None)));
    assert_eq!(at("c"), Some((Side::Old, Some(8), Some(6))));
    assert_eq!(at("d"), Some((Side::New, Some(5), None)));
    assert_eq!(at("e"), Some((Side::New, Some(7), None)), "no position_type is a text position");
    assert_eq!(at("f"), None, "a position with no path at all says nothing about where");
    assert_eq!(by_id(&d, "f").resolution, Resolution::Unresolved);
}

#[test]
fn a_self_hosted_gitlab_is_named_by_hostname_and_a_nested_group_is_one_encoded_segment() {
    let (w, _g) = begin();
    w.says("glab_discussions", "[]");
    let (d, calls) = ok("https://gitlab.corp.example/group/sub/widget.git", 41, w);
    assert_eq!(calls[0].args, strings(&["api", "--hostname", "gitlab.corp.example", "--method", "GET", "projects/group%2Fsub%2Fwidget/merge_requests/41/discussions?per_page=100&page=1"]));
    assert_eq!((d.threads.len(), d.truncated), (0, false));
}

/// A full page of `PER_PAGE` discussions: `threads` of them overview threads and the rest plain comments (no thread).
fn full_page(first_id: usize, threads: usize) -> String {
    let rows: Vec<Value> = (0..PER_PAGE as usize)
        .map(|i| {
            let note = if i < threads { json!({ "id": first_id + i, "body": "t", "resolvable": true, "resolved": false }) } else { json!({ "id": first_id + i, "body": "c", "resolvable": false }) };
            json!({ "id": format!("d{}", first_id + i), "notes": [note] })
        })
        .collect();
    Value::Array(rows).to_string()
}

#[test]
fn a_full_page_asks_for_the_next_and_a_short_one_ends_the_list_and_the_raw_page_length_decides() {
    let (w, _g) = begin();
    // Page 1 is full and holds no thread at all (every row a plain comment): it still counts as full.
    w.says_nth("glab_discussions", 1, &full_page(0, 0)).says_nth("glab_discussions", 2, &full_page(1000, 3)).says_nth("glab_discussions", 3, &json!([{ "id": "last", "notes": [{ "id": 1, "resolvable": true }] }]).to_string());
    let (d, calls) = ok(GITLAB, 3, w);
    let urls: Vec<&str> = calls.iter().map(|c| c.args.last().expect("a url").as_str()).collect();
    assert_eq!(
        urls,
        [
            "projects/acme%2Fwidget/merge_requests/3/discussions?per_page=100&page=1",
            "projects/acme%2Fwidget/merge_requests/3/discussions?per_page=100&page=2",
            "projects/acme%2Fwidget/merge_requests/3/discussions?per_page=100&page=3",
        ]
    );
    assert_eq!(d.threads.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["d1000", "d1001", "d1002", "last"]);
    assert!(!d.truncated);
}

#[test]
fn a_short_first_page_is_the_only_page() {
    let (w, _g) = begin();
    w.says("glab_discussions", &json!([{ "id": "x", "notes": [{ "id": 1, "resolvable": true }] }]).to_string());
    let (d, calls) = ok(GITLAB, 3, w);
    assert_eq!((calls.len(), d.threads.len(), d.truncated), (1, 1, false));
}

#[test]
fn twenty_full_pages_are_read_and_then_the_list_is_called_truncated() {
    let (w, _g) = begin();
    w.says("glab_discussions", &full_page(0, 1));
    let (d, calls) = ok(GITLAB, 3, w);
    assert_eq!(PAGES_MAX, 20);
    assert_eq!(calls.len(), PAGES_MAX as usize);
    for (i, c) in calls.iter().enumerate() {
        assert!(c.args.last().is_some_and(|u| u.ends_with(&format!("discussions?per_page=100&page={}", i + 1))), "{:?}", c.args);
    }
    assert!(d.truncated);
    assert_eq!(d.threads.len(), PAGES_MAX as usize);
}

#[test]
fn a_body_is_cut_at_the_cap_on_a_character_boundary_and_control_characters_are_replaced() {
    let (w, _g) = begin();
    let long = "a".repeat(NOTE_MAX + 10);
    let wide = format!("a{}", "é".repeat(NOTE_MAX));
    let exact = "b".repeat(NOTE_MAX);
    let page = json!([
        { "id": "long", "notes": [{ "id": 1, "body": long, "author": { "username": "bi\nlal\u{7}" }, "resolvable": true }] },
        { "id": "wide", "notes": [{ "id": 2, "body": wide, "resolvable": true }] },
        { "id": "exact", "notes": [{ "id": 3, "body": exact, "resolvable": true }] },
        { "id": "ctl", "notes": [{ "id": 4, "body": "a\u{7}b\r\nc\td\u{1b}[0m\u{85}e", "resolvable": true }] },
    ]);
    w.says("glab_discussions", &page.to_string());
    let (d, _) = ok(GITLAB, 3, w);
    let long = &by_id(&d, "long").notes[0];
    assert_eq!((long.body.len(), long.body_cut, long.author.as_str()), (NOTE_MAX, true, "bi lal"));
    let wide = &by_id(&d, "wide").notes[0];
    // 'a' and 10,239 two-byte characters: the next one would pass the cap, and is not split.
    assert_eq!((wide.body.len(), wide.body_cut), (NOTE_MAX - 1, true));
    assert!(wide.body.starts_with("aé") && wide.body.ends_with('é'));
    let exact = &by_id(&d, "exact").notes[0];
    assert_eq!((exact.body.len(), exact.body_cut), (NOTE_MAX, false));
    let ctl = &by_id(&d, "ctl").notes[0];
    assert_eq!(ctl.body, "a b\nc\td [0m e");
}

#[test]
fn glab_failures_are_the_forge_errors_the_other_reads_have() {
    let (w, _g) = begin();
    w.fails("glab_discussions", 1, "404 Not Found");
    let (got, calls, _r) = run(w, GITLAB, 9);
    assert_eq!(got, Err(ForgeError::NotFound(Forge::Gitlab)));
    assert_eq!(calls.len(), 1);

    w.reset();
    w.says("glab_discussions", "not json");
    let (got, _, _r) = run(w, GITLAB, 9);
    assert!(matches!(got, Err(ForgeError::Failed(_))), "{got:?}");

    w.reset();
    w.says("glab_discussions", r#"{"message": "404 Not Found"}"#);
    let (got, _, _r) = run(w, GITLAB, 9);
    assert!(matches!(got, Err(ForgeError::Failed(_))), "an object is not a list: {got:?}");

    w.reset();
    w.says_nth("glab_discussions", 1, &full_page(0, 1)).fails_nth("glab_discussions", 2, 1, "403 Forbidden");
    let (got, calls, _r) = run(w, GITLAB, 9);
    assert!(matches!(got, Err(ForgeError::Failed(_))), "{got:?}");
    assert_eq!(calls.len(), 2);
}

// ---- GitHub ------------------------------------------------------------------------------------------------------------------------

const H: &str = "0f95a906f44f80ce4c718d664bc238e4e8cee8b6";
const O: &str = "9532b97c64f0f91541122d27eb24339ae74feddd";

fn github_at(d: &Discussions, id: &str) -> Thread {
    by_id(d, &format!("PRRT_kwDODKw3uc{id}")).clone()
}

#[test]
fn github_threads_are_one_graphql_query_and_a_real_answer_reads_as_its_threads() {
    let (w, _g) = begin();
    w.says("gh_graphql", &gh_fixture("graphql_threads_cli_14952.json"));
    let (d, calls) = ok(GITHUB, 14952, w);
    assert_eq!(calls.len(), 1);
    let args = &calls[0].args;
    assert_eq!(args[..2], strings(&["api", "graphql"])[..]);
    assert!(args[3].starts_with("query=query("), "{}", args[3]);
    assert_eq!(args[4..], strings(&["-f", "owner=cli", "-f", "name=cli", "-F", "number=14952"])[..]);
    assert!(args[3].contains("reviewThreads(first: 100, after: $after)") && args[3].contains("comments(first: 100)"));
    assert_eq!((d.number, d.forge, d.truncated, d.threads.len(), d.unresolved()), (14952, Forge::Github, false, 4, 0));

    // Not outdated: the line is the head's, and the commit it stands at is the head.
    let moved = github_at(&d, "60TZz0");
    assert_eq!(moved.resolution, Resolution::Resolved);
    let p = moved.position.expect("a position");
    assert_eq!((p.path.as_str(), p.old_path.as_deref(), p.side, p.line, p.start), ("script/ghmock/graphqlcheck.go", None, Side::New, Some(243), Some(241)));
    assert_eq!((p.base_sha, p.start_sha, p.head_sha.as_deref()), (None, None, Some(H)));
    assert_eq!(moved.notes.len(), 2);
    assert_eq!(moved.notes[0].author, "copilot-pull-request-reviewer");
    assert_eq!(moved.notes[1].author, "B…");
    assert_eq!(moved.notes[0].created_at, forge::parse_time("2026-11-05T22:43:09Z"));
    assert!(moved.notes[0].body.starts_with("🛑 Requirement: Guard against cyclic fragment expansion"));
    assert_eq!(moved.notes[0].id, "PRRC_kwDODKw3uc8AAAABC3F7BA");

    // Outdated: `line` is null, so the original line and the commit it was made at.
    let outdated = github_at(&d, "60TZ0q").position.expect("a position");
    assert_eq!((outdated.line, outdated.start, outdated.head_sha.as_deref()), (Some(117), Some(116), Some(O)));
    assert_eq!(outdated.path, "script/ghmock/checker.go");

    // Outdated and still with a line: the line and the commit of the first comment as GitHub says them.
    let middle = github_at(&d, "60TZ1w").position.expect("a position");
    assert_eq!((middle.line, middle.start, middle.head_sha.as_deref().map(|s| &s[..8])), (Some(205), None, Some("3138921e")));

    let ranged = github_at(&d, "60TZ23").position.expect("a position");
    assert_eq!((ranged.line, ranged.start, ranged.head_sha.as_deref()), (Some(344), Some(219), Some(H)));
}

#[test]
fn an_unresolved_github_thread_on_a_range() {
    let (w, _g) = begin();
    w.says("gh_graphql", &gh_fixture("graphql_threads_cli_15081.json"));
    let (d, _) = ok(GITHUB, 15081, w);
    assert_eq!((d.threads.len(), d.unresolved()), (2, 1));
    let open = github_at(&d, "64kEVt");
    assert_eq!(open.resolution, Resolution::Unresolved);
    let p = open.position.expect("a position");
    assert_eq!((p.path.as_str(), p.line, p.start, p.side), ("pkg/cmd/event/shared/hint.go", Some(35), Some(33), Side::New));
    assert_eq!(github_at(&d, "64kEXm").notes[1].author, "b…");
}

#[test]
fn github_enterprise_is_named_by_hostname_and_the_cursor_is_asked_for_by_name() {
    let (w, _g) = begin();
    let first = gh_page(&[gh_thread("t1", json!({}))], Some("CUR1"));
    let second = gh_page(&[gh_thread("t2", json!({}))], None);
    w.says_nth("gh_graphql", 1, &first).says_nth("gh_graphql", 2, &second);
    let (d, calls) = ok("https://github.corp.example/acme/widget.git", 4, w);
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].args[..4], strings(&["api", "--hostname", "github.corp.example", "graphql"])[..]);
    assert!(!calls[0].args.iter().any(|a| a.starts_with("after=")), "the first page has no cursor: {:?}", calls[0].args);
    assert_eq!(calls[0].args[6..], strings(&["-f", "owner=acme", "-f", "name=widget", "-F", "number=4"])[..]);
    assert_eq!(calls[1].args[calls[1].args.len() - 2..], strings(&["-f", "after=CUR1"])[..]);
    assert_eq!(d.threads.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t1", "t2"]);
    assert!(!d.truncated);
}

fn gh_thread(id: &str, extra: Value) -> Value {
    let mut thread = json!({
        "id": id, "isResolved": false, "isOutdated": false, "path": "a.go", "line": 5, "originalLine": 5, "startLine": null, "originalStartLine": null,
        "diffSide": "RIGHT", "startDiffSide": null, "subjectType": "LINE",
        "comments": { "pageInfo": { "hasNextPage": false }, "nodes": [{ "id": "c1", "author": { "login": "x" }, "createdAt": "2026-07-01T00:00:00Z", "body": "hi", "commit": { "oid": H }, "originalCommit": { "oid": H } }] }
    });
    for (k, v) in extra.as_object().expect("an object") {
        thread[k] = v.clone();
    }
    thread
}

fn gh_page(threads: &[Value], next: Option<&str>) -> String {
    json!({ "data": { "repository": { "pullRequest": { "headRefOid": H, "reviewThreads": { "pageInfo": { "hasNextPage": next.is_some(), "endCursor": next }, "nodes": threads } } } } }).to_string()
}

#[test]
fn github_paging_follows_the_cursor_until_there_is_none_and_stops_at_the_cap() {
    let (w, _g) = begin();
    w.says("gh_graphql", &gh_page(&[gh_thread("t", json!({}))], Some("MORE")));
    let (d, calls) = ok(GITHUB, 1, w);
    assert_eq!(calls.len(), PAGES_MAX as usize);
    assert!(calls[0].args.iter().all(|a| !a.starts_with("after=")));
    for c in &calls[1..] {
        assert_eq!(c.args[c.args.len() - 2..], strings(&["-f", "after=MORE"])[..]);
    }
    assert!(d.truncated);
    assert_eq!(d.threads.len(), PAGES_MAX as usize);
}

#[test]
fn a_github_thread_with_more_comments_than_a_page_makes_the_list_truncated() {
    let (w, _g) = begin();
    let mut thread = gh_thread("t", json!({}));
    thread["comments"]["pageInfo"]["hasNextPage"] = json!(true);
    w.says("gh_graphql", &gh_page(&[thread, gh_thread("u", json!({}))], None));
    let (d, calls) = ok(GITHUB, 1, w);
    assert_eq!((calls.len(), d.threads.len(), d.truncated), (1, 2, true));
}

#[test]
fn github_sides_files_and_missing_fields() {
    let (w, _g) = begin();
    let no_comments = {
        let mut t = gh_thread("empty", json!({}));
        t["comments"]["nodes"] = json!([]);
        t
    };
    let threads = [
        gh_thread("left", json!({ "diffSide": "LEFT", "line": 8, "startLine": 6 })),
        gh_thread("file", json!({ "subjectType": "FILE", "line": null, "originalLine": null, "startLine": null })),
        gh_thread("nopath", json!({ "path": null })),
        gh_thread("flat", json!({ "line": 5, "startLine": 5 })),
        gh_thread("old", json!({ "isOutdated": true, "line": null, "originalLine": 9, "originalStartLine": 7, "diffSide": null })),
        no_comments,
    ];
    w.says("gh_graphql", &gh_page(&threads, None));
    let (d, _) = ok(GITHUB, 1, w);
    assert_eq!(d.threads.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["left", "file", "nopath", "flat", "old"], "a thread with no comment is not one");
    let p = |id: &str| by_id(&d, id).position.clone();
    assert_eq!(p("left"), Some(Position { path: "a.go".into(), old_path: None, side: Side::Old, line: Some(8), start: Some(6), base_sha: None, start_sha: None, head_sha: Some(H.into()) }));
    assert_eq!(p("file"), Some(Position { path: "a.go".into(), old_path: None, side: Side::New, line: None, start: None, base_sha: None, start_sha: None, head_sha: Some(H.into()) }));
    assert_eq!(p("nopath"), None);
    assert_eq!(p("flat").map(|p| p.start), Some(None), "a range that starts at its last line is no range");
    assert_eq!(p("old").map(|p| (p.line, p.start, p.side)), Some((Some(9), Some(7), Side::New)));
}

#[test]
fn an_original_commit_is_used_only_where_the_thread_has_no_current_line_and_falls_back_to_the_comment_s_commit() {
    let (w, _g) = begin();
    let mut no_original = gh_thread("fallback", json!({ "isOutdated": true, "line": null, "originalLine": 3 }));
    no_original["comments"]["nodes"][0]["originalCommit"] = Value::Null;
    no_original["comments"]["nodes"][0]["commit"] = json!({ "oid": BASE });
    let mut made = gh_thread("made", json!({ "isOutdated": true, "line": null, "originalLine": 3 }));
    made["comments"]["nodes"][0]["originalCommit"] = json!({ "oid": START });
    let mut current = gh_thread("current", json!({}));
    current["comments"]["nodes"][0]["originalCommit"] = json!({ "oid": START });
    w.says("gh_graphql", &gh_page(&[no_original, made, current], None));
    let (d, _) = ok(GITHUB, 1, w);
    let sha = |id: &str| by_id(&d, id).position.as_ref().and_then(|p| p.head_sha.clone());
    assert_eq!(sha("fallback").as_deref(), Some(BASE));
    assert_eq!(sha("made").as_deref(), Some(START), "no current line: the commit the comment was made at");
    assert_eq!(sha("current").as_deref(), Some(H));
}

#[test]
fn github_answers_that_are_errors_are_forge_errors() {
    let (w, _g) = begin();
    w.says("gh_graphql", r#"{"data": {"repository": {"pullRequest": null}}, "errors": [{"type": "NOT_FOUND", "message": "Could not resolve to a PullRequest with the number of 99999."}]}"#);
    let (got, _, _r) = run(w, GITHUB, 99999);
    assert_eq!(got, Err(ForgeError::NotFound(Forge::Github)));

    w.reset();
    w.says("gh_graphql", r#"{"data": null, "errors": [{"message": "Something\nwent wrong"}]}"#);
    let (got, _, _r) = run(w, GITHUB, 1);
    assert_eq!(got, Err(ForgeError::Failed("gh: Something went wrong".to_string())));

    w.reset();
    w.says("gh_graphql", r#"{"data": {"repository": {"pullRequest": null}}}"#);
    let (got, _, _r) = run(w, GITHUB, 1);
    assert_eq!(got, Err(ForgeError::NotFound(Forge::Github)));

    w.reset();
    w.fails("gh_graphql", 1, "gh: Could not resolve to a PullRequest with the number of 99999. (repository.pullRequest)");
    let (got, _, _r) = run(w, GITHUB, 99999);
    assert_eq!(got, Err(ForgeError::NotFound(Forge::Github)));

    w.reset();
    w.fails("gh_graphql", 4, "To get started with GitHub CLI, please run:  gh auth login");
    let (got, _, _r) = run(w, GITHUB, 1);
    assert_eq!(got, Err(ForgeError::NotLoggedIn(Forge::Github, "github.com".to_string())));

    w.reset();
    w.says("gh_graphql", "<html>");
    let (got, _, _r) = run(w, GITHUB, 1);
    assert!(matches!(got, Err(ForgeError::Failed(_))), "{got:?}");

    w.reset();
    w.says_nth("gh_graphql", 1, &gh_page(&[gh_thread("t", json!({}))], Some("C"))).fails_nth("gh_graphql", 2, 1, "HTTP 502");
    let (got, calls, _r) = run(w, GITHUB, 1);
    assert!(matches!(got, Err(ForgeError::Failed(_))), "{got:?}");
    assert_eq!(calls.len(), 2);
}

#[test]
fn a_page_that_says_there_is_more_without_a_cursor_is_cut_and_not_asked_again_forever() {
    let (w, _g) = begin();
    let mut page: Value = serde_json::from_str(&gh_page(&[gh_thread("t", json!({}))], None)).expect("json");
    page["data"]["repository"]["pullRequest"]["reviewThreads"]["pageInfo"] = json!({ "hasNextPage": true, "endCursor": null });
    w.says("gh_graphql", &page.to_string());
    let (d, calls) = ok(GITHUB, 1, w);
    assert_eq!((calls.len(), d.threads.len(), d.truncated), (1, 1, true));
}

#[test]
fn a_checkout_with_no_forge_origin_has_no_discussions() {
    let (w, _g) = begin();
    let repo = make_repo();
    let got = forge::discussions_within(&repo.path, 1, T);
    assert!(matches!(got, Err(ForgeError::Failed(_))), "{got:?}");
    assert!(w.calls().is_empty());
}
