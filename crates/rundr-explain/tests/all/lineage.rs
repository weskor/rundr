//! A walkthrough that outlives its range: the re-fit of a walkthrough to a newer diff (pure, hand-built diffs), which walkthrough a range is carried
//! from (real git repositories), and the publish that never replaces a file.
use crate::common;

use std::fs;
use std::path::Path;

use common::hunks::{file_at, hunk_at, index_of, sha};
use common::{commit_all, git, make_repo, write};
use rundr_explain::coverage::{Excluded, step_done};
use rundr_explain::lineage::{NEW_SINCE_TITLE, carry, find_source, refit};
use rundr_explain::model::*;
use rundr_git::model::*;
use rundr_explain::paths::session_dir_in;
use rundr_explain::store::{self, WALKTHROUGH_FILE};

const NOW: &str = "2026-11-25T12:00:00.000Z";

fn text_of(hunk: &Hunk, from: usize, to: usize) -> String {
    hunk.lines[from..=to].iter().map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect::<Vec<_>>().join("\n")
}

fn excerpt(path: &str, hunk: &Hunk, from: usize, to: usize) -> Excerpt {
    Excerpt {
        hunk_id: hunk.id.clone(),
        hunk_ref: hunk.ref_.clone(),
        path: path.into(),
        line_start: from as u32,
        line_end: to as u32,
        excerpt: text_of(hunk, from, to),
        caption: String::new(),
        notes: vec![],
        stale: false,
    }
}

fn step(id: &str, list: Vec<Excerpt>) -> Step {
    let mut step = Step { id: id.into(), title: format!("Step {id}"), narration: "n".into(), ..Step::default() };
    step.set_excerpts(list);
    step
}

fn meta(base: &str, head: &str) -> WalkthroughMeta {
    WalkthroughMeta {
        generated_at: "2026-11-20T09:00:00.000Z".into(),
        cli: Cli::Claude,
        model: Some("fixture".into()),
        attempts: 1,
        base: base.into(),
        head: head.into(),
        tools_off: None,
        fallback_reasons: None,
        omitted_hunks: Some(vec!["H9".into()]),
        cut_hunks: None,
        appended_files: None,
        stale_from: None,
        instructions: None,
    }
}

fn walkthrough(steps: Vec<Step>, rest: Vec<RestGroup>, base: &str, head: &str) -> Walkthrough {
    Walkthrough {
        version: Version,
        kind: WalkthroughKind::Walkthrough,
        title: "T".into(),
        summary: "S".into(),
        nodes: vec![],
        edges: vec![],
        steps,
        rest,
        meta: meta(base, head),
    }
}

fn rows(prefix: &str, n: usize) -> Vec<String> {
    (0..n).map(|i| format!("+{prefix} {i}")).collect()
}

fn hunk(id: &str, start: u32, rows: &[String]) -> Hunk {
    let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
    hunk_at(id, start, &refs)
}

fn old_diff() -> (DiffIndex, Hunk, Hunk) {
    let a = hunk("aaaa", 10, &[vec![" ctx".to_string()], rows("one", 6), vec![" tail".to_string()]].concat());
    let b = hunk("bbbb", 40, &rows("two", 5));
    (index_of(vec![file_at("src/a.rs", vec![a.clone()]), file_at("src/b.rs", vec![b.clone()])]), a, b)
}

fn two_steps(a: &Hunk, b: &Hunk) -> Vec<Step> {
    vec![step("s1", vec![excerpt("src/a.rs", a, 1, 3)]), step("s2", vec![excerpt("src/b.rs", b, 0, 2)])]
}

// ---- re-fitting ---------------------------------------------------------------------------------------------------------------

#[test]
fn an_excerpt_whose_hunk_is_unchanged_stays_where_it_was_and_the_copy_says_where_it_came_from() {
    let (diff, a, b) = old_diff();
    let old = walkthrough(two_steps(&a, &b), vec![], &diff.base, &diff.head);
    let new_diff = DiffIndex { base: sha('c'), head: sha('d'), ..diff.clone() };
    let copy = refit(&old, &new_diff, NOW);
    assert_eq!(copy.stale_excerpts(), 0);
    assert_eq!(copy.steps, old.steps, "nothing moved");
    let from = copy.meta.stale_from.as_ref().expect("staleFrom");
    assert_eq!((from.base.as_str(), from.head.as_str(), from.generated_at.as_str()), (diff.base.as_str(), diff.head.as_str(), "2026-11-20T09:00:00.000Z"));
    assert_eq!((copy.meta.base.as_str(), copy.meta.head.as_str(), copy.meta.generated_at.as_str()), (new_diff.base.as_str(), new_diff.head.as_str(), NOW));
    assert!(copy.meta.omitted_hunks.is_none(), "refs of the old range mean nothing here");
    assert!(copy.is_stale(), "a copy is stale even when every excerpt still matches");
    assert!(!old.is_stale());
}

#[test]
fn lines_that_moved_are_found_in_another_hunk_at_other_indices_and_take_their_new_place() {
    let (diff, a, b) = old_diff();
    let old = walkthrough(two_steps(&a, &b), vec![], &diff.base, &diff.head);
    // Four lines were added above the run, so the hunk has another id and the excerpt starts at index 5.
    let moved = hunk("zzzz", 30, &[rows("new", 4), vec![" ctx".to_string()], rows("one", 6), vec![" tail".to_string()]].concat());
    let new_diff = index_of(vec![file_at("src/a.rs", vec![moved.clone()]), file_at("src/b.rs", vec![b.clone()])]);
    let copy = refit(&old, &new_diff, NOW);
    let e = copy.steps[0].excerpt_at(0).expect("excerpt");
    assert!(!e.stale);
    assert_eq!((e.hunk_id, e.hunk_ref, e.line_start, e.line_end), ("zzzz", "ZZZZ", 5, 7));
    assert_eq!(e.excerpt, text_of(&moved, 5, 7));
    assert_eq!(copy.steps[0].line_start, 5, "the flat fields mirror the first excerpt");
    assert_eq!(copy.stale_excerpts(), 0);
}

#[test]
fn a_hunk_split_in_two_keeps_an_excerpt_inside_one_half_and_stales_one_that_spans_the_cut() {
    let (diff, a, b) = old_diff();
    let inside_second = excerpt("src/a.rs", &a, 5, 6);
    let spans = excerpt("src/a.rs", &a, 2, 5);
    let old = walkthrough(vec![step("s1", vec![inside_second]), step("s2", vec![spans.clone()])], vec![], &diff.base, &diff.head);
    let first = hunk("h1h1", 10, &a.lines[..4].iter().map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect::<Vec<_>>());
    let second = hunk("h2h2", 20, &a.lines[4..].iter().map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect::<Vec<_>>());
    let new_diff = index_of(vec![file_at("src/a.rs", vec![first, second.clone()]), file_at("src/b.rs", vec![b])]);
    let copy = refit(&old, &new_diff, NOW);
    let moved = copy.steps[0].excerpt_at(0).expect("moved");
    assert!(!moved.stale);
    assert_eq!((moved.hunk_id, moved.line_start, moved.line_end), ("h2h2", 1, 2));
    let cut = copy.steps[1].excerpt_at(0).expect("cut");
    assert!(cut.stale, "the lines on both sides of the cut are no longer one run");
    assert_eq!(cut.excerpt, spans.excerpt, "the old text stays for reference");
    assert_eq!((cut.hunk_id, cut.line_start, cut.line_end), (spans.hunk_id.as_str(), 2, 5), "and the old place");
}

#[test]
fn an_excerpt_whose_text_changed_is_stale_and_keeps_its_old_text_and_notes() {
    let (diff, a, b) = old_diff();
    let mut with_note = excerpt("src/a.rs", &a, 1, 3);
    with_note.caption = "Why".into();
    with_note.notes = vec![ExcerptNote { line: 1, title: "Look".into(), body: "Here".into() }];
    let old = walkthrough(vec![step("s1", vec![with_note.clone()]), step("s2", vec![excerpt("src/b.rs", &b, 0, 2)])], vec![], &diff.base, &diff.head);
    let edited = hunk("eeee", 10, &[vec![" ctx".to_string(), "+one 0".to_string(), "+one CHANGED".to_string()], rows("one", 6)[2..].to_vec(), vec![" tail".to_string()]].concat());
    let new_diff = index_of(vec![file_at("src/a.rs", vec![edited]), file_at("src/b.rs", vec![b.clone()])]);
    let copy = refit(&old, &new_diff, NOW);
    let e = copy.steps[0].excerpt_at(0).expect("excerpt");
    assert!(e.stale);
    assert_eq!(e.excerpt, with_note.excerpt);
    assert_eq!((e.caption, e.notes.len(), e.notes[0].title.as_str()), ("Why", 1, "Look"));
    assert!(!copy.steps[1].excerpt_at(0).expect("other").stale, "the other step still matches");
    assert_eq!((copy.stale_excerpts(), copy.excerpt_total()), (1, 2));
    assert!(copy.steps[0].is_outdated() && !copy.steps[1].is_outdated());
    assert!(copy.steps[0].lettered_notes().is_empty(), "notes of lines that are gone are not lettered");
}

#[test]
fn notes_follow_their_excerpt_to_its_new_place() {
    let (diff, a, b) = old_diff();
    let mut noted = excerpt("src/a.rs", &a, 1, 3);
    noted.notes = vec![ExcerptNote { line: 2, title: "T".into(), body: "B".into() }];
    let old = walkthrough(vec![step("s1", vec![noted])], vec![], &diff.base, &diff.head);
    let moved = hunk("zzzz", 30, &[rows("new", 4), vec![" ctx".to_string()], rows("one", 6), vec![" tail".to_string()]].concat());
    let new_diff = index_of(vec![file_at("src/a.rs", vec![moved]), file_at("src/b.rs", vec![b])]);
    let copy = refit(&old, &new_diff, NOW);
    let letters = copy.steps[0].lettered_notes();
    assert_eq!(letters.len(), 1);
    assert_eq!((letters[0].0, letters[0].1, letters[0].2.line), ('A', 0, 2));
    assert_eq!(copy.steps[0].excerpt_at(0).expect("excerpt").line_start, 5);
}

#[test]
fn a_renamed_file_is_followed_for_excerpts_also_and_rest() {
    let (diff, a, b) = old_diff();
    let mut s = step("s1", vec![excerpt("src/a.rs", &a, 1, 3)]);
    s.also = vec![AlsoFile { path: "src/b.rs".into(), note: Some("n".into()) }];
    let old = walkthrough(vec![s], vec![RestGroup { title: "R".into(), note: "r".into(), files: vec!["src/b.rs".into()] }], &diff.base, &diff.head);
    let renamed_a = with_rename(file_at("src/renamed_a.rs", vec![hunk("rena", 10, &a.lines.iter().map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect::<Vec<_>>())]), "src/a.rs");
    let renamed_b = with_rename(file_at("src/renamed_b.rs", vec![b.clone()]), "src/b.rs");
    let copy = refit(&old, &index_of(vec![renamed_a, renamed_b]), NOW);
    let e = copy.steps[0].excerpt_at(0).expect("excerpt");
    assert_eq!((e.path, e.hunk_id, e.stale), ("src/renamed_a.rs", "rena", false));
    assert_eq!(copy.steps[0].path, "src/renamed_a.rs");
    assert_eq!(copy.steps[0].also[0].path, "src/renamed_b.rs");
    assert_eq!(copy.rest[0].files, vec!["src/renamed_b.rs".to_string()]);
    assert!(copy.rest.iter().all(|g| g.title != NEW_SINCE_TITLE), "both files are placed under their new names");
}

fn with_rename(mut file: DiffFile, from: &str) -> DiffFile {
    file.status = FileStatus::Renamed;
    file.old_path = Some(from.into());
    file
}

#[test]
fn a_file_that_left_the_diff_stales_its_excerpts_and_drops_also_and_rest_entries_and_empty_groups() {
    let (diff, a, b) = old_diff();
    let mut s = step("s1", vec![excerpt("src/a.rs", &a, 1, 3)]);
    s.also = vec![AlsoFile { path: "src/b.rs".into(), note: None }, AlsoFile { path: "src/a.rs".into(), note: None }];
    let rest = vec![
        RestGroup { title: "Gone".into(), note: "r".into(), files: vec!["src/b.rs".into()] },
        RestGroup { title: "Half".into(), note: "r".into(), files: vec!["src/b.rs".into(), "src/c.rs".into()] },
    ];
    let old = walkthrough(vec![s, step("s2", vec![excerpt("src/b.rs", &b, 0, 2)])], rest, &diff.base, &diff.head);
    let new_diff = index_of(vec![file_at("src/c.rs", vec![hunk("cccc", 1, &rows("c", 3))])]);
    let copy = refit(&old, &new_diff, NOW);
    assert!(copy.steps.iter().all(|s| s.is_outdated()), "both excerpts' files are gone");
    assert_eq!(copy.steps.len(), 2, "no step is dropped");
    assert!(copy.steps[0].also.is_empty());
    assert_eq!(copy.rest.iter().map(|g| (g.title.as_str(), g.files.clone())).collect::<Vec<_>>(), vec![("Half", vec!["src/c.rs".to_string()])]);
}

#[test]
fn files_new_in_the_diff_since_the_walkthrough_go_to_one_generated_group_in_diff_order() {
    let (diff, a, b) = old_diff();
    let old = walkthrough(two_steps(&a, &b), vec![], &diff.base, &diff.head);
    let new_diff = index_of(vec![
        file_at("src/a.rs", vec![a.clone()]),
        file_at("src/new1.rs", vec![hunk("n1n1", 1, &rows("x", 2))]),
        file_at("src/b.rs", vec![b.clone()]),
        file_at("src/new2.rs", vec![hunk("n2n2", 1, &rows("y", 2))]),
    ]);
    let copy = refit(&old, &new_diff, NOW);
    assert_eq!(copy.rest.len(), 1);
    assert_eq!(copy.rest[0].title, NEW_SINCE_TITLE);
    assert_eq!(copy.rest[0].files, vec!["src/new1.rs".to_string(), "src/new2.rs".to_string()]);
    assert_eq!(copy.new_files(), 2);
    // A copy of the copy adds to the same group and does not make a second one.
    let again = refit(&copy, &index_of(vec![new_diff.files[0].clone(), new_diff.files[1].clone(), new_diff.files[2].clone(), new_diff.files[3].clone(), file_at("src/new3.rs", vec![hunk("n3n3", 1, &rows("z", 2))])]), NOW);
    assert_eq!(again.rest.len(), 1);
    assert_eq!(again.rest[0].files.len(), 3);
    assert_eq!(again.meta.stale_from, copy.meta.stale_from, "it still says where it was first written");
}

#[test]
fn a_re_fit_is_deterministic_and_does_not_touch_the_original() {
    let (diff, a, b) = old_diff();
    let old = walkthrough(two_steps(&a, &b), vec![], &diff.base, &diff.head);
    let before = old.clone();
    let moved = hunk("zzzz", 30, &[rows("new", 4), vec![" ctx".to_string()], rows("one", 6), vec![" tail".to_string()]].concat());
    let new_diff = index_of(vec![file_at("src/a.rs", vec![moved]), file_at("src/b.rs", vec![b]), file_at("src/new.rs", vec![hunk("nnnn", 1, &rows("q", 1))])]);
    let (one, two) = (refit(&old, &new_diff, NOW), refit(&old, &new_diff, NOW));
    assert_eq!(serde_json::to_string(&one).expect("json"), serde_json::to_string(&two).expect("json"));
    assert_eq!(old, before);
}

#[test]
fn a_stale_excerpt_is_found_again_when_its_lines_come_back() {
    let (diff, a, b) = old_diff();
    let old = walkthrough(two_steps(&a, &b), vec![], &diff.base, &diff.head);
    let gone = index_of(vec![file_at("src/a.rs", vec![hunk("xxxx", 10, &rows("other", 4))]), file_at("src/b.rs", vec![b.clone()])]);
    let stale = refit(&old, &gone, NOW);
    assert_eq!(stale.stale_excerpts(), 1);
    let back = refit(&stale, &old_diff().0, NOW);
    assert_eq!(back.stale_excerpts(), 0);
    assert!(back.is_stale(), "still a carried copy");
}

#[test]
fn stale_and_stale_from_are_written_only_when_they_are_set_and_survive_the_store() {
    let (diff, a, b) = old_diff();
    let old = walkthrough(two_steps(&a, &b), vec![], &diff.base, &diff.head);
    let plain = serde_json::to_string(&old).expect("json");
    assert!(!plain.contains("stale") && !plain.contains("staleFrom"), "a fresh file has neither: {plain}");
    let gone = index_of(vec![file_at("src/a.rs", vec![hunk("xxxx", 10, &rows("other", 4))]), file_at("src/b.rs", vec![b])]);
    let copy = refit(&old, &gone, NOW);
    let json = serde_json::to_string(&copy).expect("json");
    assert!(json.contains("\"stale\":true") && json.contains("\"staleFrom\""), "{json}");
    let dir = common::temp_dir();
    store::save_walkthrough(&dir.path, &copy).expect("save");
    let read = store::read_walkthrough(&dir.path, &gone).expect("read").expect("a walkthrough");
    assert_eq!(read.kind, WalkthroughKind::Walkthrough, "a stale step is not dropped for quoting lines the diff lacks");
    assert_eq!(read.steps, copy.steps);
    assert_eq!(read.stale_excerpts(), 1);
}

#[test]
fn a_step_with_no_live_excerpt_is_never_done_and_only_live_excerpts_decide_the_others() {
    let (diff, a, b) = old_diff();
    let old = walkthrough(vec![step("s1", vec![excerpt("src/a.rs", &a, 1, 3), excerpt("src/b.rs", &b, 0, 2)])], vec![], &diff.base, &diff.head);
    let both_gone = index_of(vec![file_at("src/x.rs", vec![hunk("xxxx", 1, &rows("x", 2))])]);
    let outdated = refit(&old, &both_gone, NOW);
    let mut coverage = CoverageFile::default();
    coverage.hunks.insert("xxxx".into(), HunkCoverage { seen: vec![0, 1], marked: true, via: Via::default() });
    assert!(!step_done(&outdated.steps[0], &both_gone, &coverage, &Excluded::new()), "marking an unrelated hunk finishes nothing");
    // One of two excerpts still matches: arriving at that one by hand finishes the step, whatever the stale one said.
    let a_only = index_of(vec![file_at("src/a.rs", vec![a.clone()])]);
    let half = refit(&old, &a_only, NOW);
    assert_eq!((half.stale_excerpts(), half.excerpt_total()), (1, 2));
    assert!(!step_done(&half.steps[0], &a_only, &CoverageFile::default(), &Excluded::new()));
    let mut seen = CoverageFile::default();
    seen.hunks.insert(a.id.clone(), HunkCoverage { seen: vec![1, 2, 3], marked: false, via: Via { walkthrough: true, ..Via::default() } });
    assert!(step_done(&half.steps[0], &a_only, &seen, &Excluded::new()));
}

// ---- which walkthrough a range is carried from --------------------------------------------------------------------------------

struct Repo {
    repo: common::Temp,
    home: common::Temp,
    key: String,
}

impl Repo {
    fn new() -> Repo {
        let repo = make_repo();
        git(&repo.path, &["checkout", "-q", "-b", "feature"]);
        write(&repo.path, "a.txt", rows("base", 3).join("\n") + "\n");
        commit_all(&repo.path, "base");
        Repo { repo, home: common::temp_dir(), key: "repo-0a1b2c3d".into() }
    }

    fn head(&self) -> String {
        git(&self.repo.path, &["rev-parse", "HEAD"])
    }

    fn change(&self, base: &str, head: &str, branch: Option<&str>) -> ResolvedChange {
        ResolvedChange {
            repo_root: self.repo.path.display().to_string(),
            repo_key: self.key.clone(),
            base: base.into(),
            head: head.into(),
            title: "t".into(),
            description: String::new(),
            commits: vec![],
            pr: None,
            forge: None,
            label: "l".into(),
            against: None,
            branch: branch.map(str::to_owned),
            worktree: false,
        }
    }

    /// Writes the session of `change` with a walkthrough written at `at` of kind `kind`.
    fn session(&self, change: &ResolvedChange, at: &str, kind: WalkthroughKind) -> std::path::PathBuf {
        let dir = session_dir_in(self.home.path.as_path(), change).expect("dir");
        store::write_session_file(&dir, change).expect("session");
        let (_, a, b) = old_diff();
        let mut w = walkthrough(two_steps(&a, &b), vec![], &change.base, &change.head);
        w.kind = kind;
        w.meta.generated_at = at.into();
        w.title = format!("written at {at}");
        store::save_walkthrough(&dir, &w).expect("walkthrough");
        dir
    }

    fn found(&self, change: &ResolvedChange) -> Option<String> {
        find_source(self.home.path.as_path(), change).map(|s| s.walkthrough.title)
    }
}

#[test]
fn a_walkthrough_is_carried_from_a_session_whose_head_is_an_ancestor_of_the_new_head() {
    let r = Repo::new();
    let base = r.head();
    write(&r.repo.path, "b.txt", "one\n");
    let first = commit_all(&r.repo.path, "first");
    r.session(&r.change(&base, &first, Some("feature")), "2026-11-20T09:00:00.000Z", WalkthroughKind::Walkthrough);
    write(&r.repo.path, "b.txt", "two\n");
    let second = commit_all(&r.repo.path, "second");
    assert_eq!(r.found(&r.change(&base, &second, None)).as_deref(), Some("written at 2026-11-20T09:00:00.000Z"));
    assert_eq!(r.found(&r.change(&base, &first, None)), None, "a session never carries from itself");
}

#[test]
fn after_a_rebase_the_branch_name_in_session_json_finds_the_walkthrough() {
    let r = Repo::new();
    let base = r.head();
    write(&r.repo.path, "b.txt", "one\n");
    let first = commit_all(&r.repo.path, "first");
    r.session(&r.change(&base, &first, Some("feature")), "2026-11-20T09:00:00.000Z", WalkthroughKind::Walkthrough);
    // The branch is rewritten: its new head is not a descendant of the old one.
    git(&r.repo.path, &["reset", "-q", "--hard", &base]);
    write(&r.repo.path, "b.txt", "rewritten\n");
    let rewritten = commit_all(&r.repo.path, "first, rewritten");
    assert_eq!(r.found(&r.change(&base, &rewritten, Some("feature"))).as_deref(), Some("written at 2026-11-20T09:00:00.000Z"));
    assert_eq!(r.found(&r.change(&base, &rewritten, Some("other"))), None, "another branch's name finds nothing");
    assert_eq!(r.found(&r.change(&base, &rewritten, None)), None, "no branch name, no ancestor: nothing");
}

#[test]
fn never_from_another_repository_a_summary_or_a_session_that_is_not_in_its_lineage() {
    let r = Repo::new();
    let base = r.head();
    write(&r.repo.path, "b.txt", "one\n");
    let first = commit_all(&r.repo.path, "first");
    write(&r.repo.path, "b.txt", "two\n");
    let second = commit_all(&r.repo.path, "second");
    // A summary of the right lineage.
    r.session(&r.change(&base, &first, Some("feature")), "2026-11-20T09:00:00.000Z", WalkthroughKind::Summary);
    assert_eq!(r.found(&r.change(&base, &second, Some("feature"))), None, "a summary is never carried");
    // Another repository's walkthrough, whatever its commits.
    let foreign = ResolvedChange { repo_key: "elsewhere-ffffffff".into(), ..r.change(&base, &first, Some("feature")) };
    let dir = session_dir_in(r.home.path.as_path(), &foreign).expect("dir");
    store::write_session_file(&dir, &foreign).expect("session");
    let (_, a, b) = old_diff();
    store::save_walkthrough(&dir, &walkthrough(two_steps(&a, &b), vec![], &base, &first)).expect("walkthrough");
    assert_eq!(r.found(&r.change(&base, &second, Some("feature"))), None, "another repoKey is another repository");
    // A branch that went its own way: neither an ancestor nor the same name.
    git(&r.repo.path, &["checkout", "-q", "-b", "side", &base]);
    write(&r.repo.path, "c.txt", "side\n");
    let side = commit_all(&r.repo.path, "side");
    r.session(&r.change(&base, &side, Some("side")), "2026-11-21T09:00:00.000Z", WalkthroughKind::Walkthrough);
    assert_eq!(r.found(&r.change(&base, &second, Some("feature"))), None, "the side branch's walkthrough is not this lineage's");
}

#[test]
fn of_several_the_one_written_most_recently_wins() {
    let r = Repo::new();
    let base = r.head();
    write(&r.repo.path, "b.txt", "one\n");
    let first = commit_all(&r.repo.path, "first");
    write(&r.repo.path, "b.txt", "two\n");
    let second = commit_all(&r.repo.path, "second");
    write(&r.repo.path, "b.txt", "three\n");
    let third = commit_all(&r.repo.path, "third");
    r.session(&r.change(&base, &first, Some("feature")), "2026-11-20T09:00:00.000Z", WalkthroughKind::Walkthrough);
    r.session(&r.change(&base, &second, Some("feature")), "2026-11-22T09:00:00.000Z", WalkthroughKind::Walkthrough);
    assert_eq!(r.found(&r.change(&base, &third, Some("feature"))).as_deref(), Some("written at 2026-11-22T09:00:00.000Z"));
}

// ---- carrying -------------------------------------------------------------------------------------------------------------

fn tracked_walkthrough(dir: &Path) -> Vec<u8> {
    fs::read(dir.join(WALKTHROUGH_FILE)).expect("walkthrough file")
}

#[test]
fn carry_writes_a_refitted_copy_into_the_new_session_and_leaves_the_original_byte_for_byte() {
    let r = Repo::new();
    let base = r.head();
    write(&r.repo.path, "src/a.rs", ["x", "y", "z"].map(|l| format!("{l}\n")).concat());
    let first = commit_all(&r.repo.path, "first");
    let (_, index) = rundr_git::diff::load(&r.repo.path, &base, &first).expect("diff");
    let hunk = &index.files[0].hunks[0];
    let old = walkthrough(vec![step("s1", vec![excerpt("src/a.rs", hunk, 0, 1)])], vec![], &base, &first);
    let source_change = r.change(&base, &first, Some("feature"));
    let source_dir = session_dir_in(r.home.path.as_path(), &source_change).expect("dir");
    store::write_session_file(&source_dir, &source_change).expect("session");
    store::save_walkthrough(&source_dir, &old).expect("walkthrough");
    let original = tracked_walkthrough(&source_dir);

    write(&r.repo.path, "src/a.rs", ["X", "y", "z"].map(|l| format!("{l}\n")).concat());
    write(&r.repo.path, "new.rs", "n\n");
    let second = commit_all(&r.repo.path, "second");
    let (_, new_index) = rundr_git::diff::load(&r.repo.path, &base, &second).expect("diff");
    let change = r.change(&base, &second, Some("feature"));
    let carried = carry(r.home.path.as_path(), &change, &new_index).expect("carry").expect("something was carried");
    assert_eq!(carried.walkthrough.stale_excerpts(), 1, "the lines it quoted changed");
    assert_eq!(carried.walkthrough.new_files(), 1);
    let target = session_dir_in(r.home.path.as_path(), &change).expect("dir");
    let read: Walkthrough = serde_json::from_slice(&tracked_walkthrough(&target)).expect("json");
    assert_eq!(read, carried.walkthrough);
    assert_eq!((read.meta.base.as_str(), read.meta.head.as_str()), (base.as_str(), second.as_str()));
    assert_eq!(tracked_walkthrough(&source_dir), original, "the original is untouched");
}

#[test]
fn carry_never_replaces_a_file_that_is_there_and_does_not_read_it() {
    let r = Repo::new();
    let base = r.head();
    write(&r.repo.path, "b.txt", "one\n");
    let first = commit_all(&r.repo.path, "first");
    r.session(&r.change(&base, &first, Some("feature")), "2026-11-20T09:00:00.000Z", WalkthroughKind::Walkthrough);
    write(&r.repo.path, "b.txt", "two\n");
    let second = commit_all(&r.repo.path, "second");
    let (_, index) = rundr_git::diff::load(&r.repo.path, &base, &second).expect("diff");
    let change = r.change(&base, &second, Some("feature"));
    let dir = session_dir_in(r.home.path.as_path(), &change).expect("dir");
    fs::create_dir_all(&dir).expect("dir");
    fs::write(dir.join(WALKTHROUGH_FILE), "not even json").expect("file");
    assert!(carry(r.home.path.as_path(), &change, &index).expect("carry").is_none());
    assert_eq!(tracked_walkthrough(&dir), b"not even json", "left as it was, and not set aside as damaged either");
    assert_eq!(fs::read_dir(&dir).expect("dir").count(), 1);
    // A dangling link is a file that is there too.
    fs::remove_file(dir.join(WALKTHROUGH_FILE)).expect("remove");
    std::os::unix::fs::symlink(dir.join("nowhere"), dir.join(WALKTHROUGH_FILE)).expect("link");
    assert!(carry(r.home.path.as_path(), &change, &index).expect("carry").is_none());
    assert!(fs::symlink_metadata(dir.join(WALKTHROUGH_FILE)).expect("link").file_type().is_symlink());
}

#[test]
fn the_publish_is_one_step_so_a_file_that_appears_first_wins() {
    let dir = common::temp_dir();
    let path = dir.path.join(WALKTHROUGH_FILE);
    fs::write(&path, "first").expect("file");
    let (_, a, b) = old_diff();
    let err = store::write_json_new(&path, &walkthrough(two_steps(&a, &b), vec![], &sha('a'), &sha('b'))).expect_err("a file is there");
    assert!(matches!(err, store::StoreError::Io(e) if e.kind() == std::io::ErrorKind::AlreadyExists));
    assert_eq!(fs::read(&path).expect("file"), b"first");
}
