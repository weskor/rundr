//! Credit between the range and its commits, without git: links, both directions, the effective coverage and the notes of a commit.
mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::hunks::{file_at, hunk_at, index_of, sha};
use rundr_explain::blame::{Origin, OriginTable};
use rundr_explain::credit::{CommitNote, Credited, Credits, credits, link, map_notes, with_credits};
use rundr_explain::model::{CoverageFile, DiffIndex, FileView, HunkCoverage, Note, NoteScope, Via};

fn c() -> String {
    sha('c')
}
fn d() -> String {
    sha('d')
}

fn origin(commit: String, path: &str, line: u32) -> Option<Origin> {
    Some(Origin { commit, path: path.to_string(), line })
}

fn table(files: Vec<(&str, Vec<Option<Origin>>)>) -> OriginTable {
    OriginTable::from_files(files.into_iter().map(|(p, o)| (p.to_string(), o)).collect())
}

/// The range adds lines 1-3 of `a.rs`, has a context line 4 and a removed one. Commit c added lines 1 and 2 (its hunk also holds a
/// context line), commit d added line 3.
fn range() -> DiffIndex {
    index_of(vec![file_at("a.rs", vec![hunk_at("rh", 1, &["+one", "+two", "+three", " ctx", "-old"])])])
}
fn c_diff() -> DiffIndex {
    index_of(vec![file_at("a.rs", vec![hunk_at("ch", 1, &["+one", "+two", " ctx"])])])
}
fn d_diff() -> DiffIndex {
    index_of(vec![file_at("a.rs", vec![hunk_at("dh", 1, &[" one", " two", "+three"])])])
}
fn origins() -> OriginTable {
    table(vec![("a.rs", vec![origin(c(), "a.rs", 1), origin(c(), "a.rs", 2), origin(d(), "a.rs", 3), None])])
}

fn cov(seen: &[(&str, &[u32])], marked: &[&str]) -> CoverageFile {
    let mut out = CoverageFile::default();
    for (hunk, lines) in seen {
        out.hunks.insert(hunk.to_string(), HunkCoverage { seen: lines.to_vec(), marked: false, via: Via { review: true, ..Via::default() } });
    }
    for hunk in marked {
        out.hunks.entry(hunk.to_string()).or_default().marked = true;
    }
    out
}

fn set(lines: &[u32]) -> BTreeSet<u32> {
    lines.iter().copied().collect()
}

fn credits_of(entries: &[(&str, &[u32])]) -> Credits {
    entries.iter().map(|(h, l)| (h.to_string(), set(l))).collect()
}

fn links() -> rundr_explain::credit::Links {
    link(&range(), &origins(), &[(c(), &c_diff()), (d(), &d_diff())])
}

fn credited(range_cov: &CoverageFile, commit_covs: &[(String, &CoverageFile)]) -> Credited {
    credits(&links(), range_cov, &commit_covs.iter().map(|(s, v)| (s.clone(), *v)).collect::<BTreeMap<_, _>>())
}

#[test]
fn links_each_added_line_of_the_range_to_the_added_line_of_the_commit_that_introduced_it() {
    assert_eq!(links().len(), 3);
    assert!(!links().is_empty());
}

#[test]
fn what_the_range_saw_credits_the_commit_that_introduced_each_line() {
    let out = credited(&cov(&[("rh", &[0, 1, 2])], &[]), &[]);
    assert_eq!(out.commits, BTreeMap::from([(c(), credits_of(&[("ch", &[0, 1])])), (d(), credits_of(&[("dh", &[2])]))]));
    assert!(out.range.is_empty());
}

#[test]
fn a_line_seen_in_one_commit_credits_only_its_own_line_in_the_range() {
    let c_cov = cov(&[("ch", &[1])], &[]);
    let out = credited(&CoverageFile::default(), &[(c(), &c_cov)]);
    assert_eq!(out.range, credits_of(&[("rh", &[1])]));
    assert!(out.commits.is_empty(), "credits come from own coverage only: nothing flows back");
}

#[test]
fn each_commits_own_reading_credits_the_range_and_the_credits_add_up() {
    let (c_cov, d_cov) = (cov(&[("ch", &[0])], &[]), cov(&[("dh", &[2])], &[]));
    let out = credited(&CoverageFile::default(), &[(c(), &c_cov), (d(), &d_cov)]);
    assert_eq!(out.range, credits_of(&[("rh", &[0, 2])]));
}

#[test]
fn a_marked_hunk_credits_every_line_it_has_in_the_other_view_and_no_removed_or_context_line() {
    let c_cov = cov(&[], &["ch"]);
    assert_eq!(credited(&CoverageFile::default(), &[(c(), &c_cov)]).range, credits_of(&[("rh", &[0, 1])]));
    let range_cov = cov(&[], &["rh"]);
    let out = credited(&range_cov, &[]);
    assert_eq!(out.commits, BTreeMap::from([(c(), credits_of(&[("ch", &[0, 1])])), (d(), credits_of(&[("dh", &[2])]))]));
    let everything: BTreeSet<u32> = out.commits.values().flat_map(|h| h.values()).flatten().copied().collect();
    assert!(!everything.contains(&3), "the context line of a hunk is never credited");
}

#[test]
fn removed_lines_are_never_credited() {
    // Seen: the removed line (4) and the context line (3) of the range hunk.
    let out = credited(&cov(&[("rh", &[3, 4])], &[]), &[]);
    assert_eq!(out, Credited::default());
}

#[test]
fn a_commit_that_is_not_passed_to_link_gives_and_gets_nothing() {
    let only_c = link(&range(), &origins(), &[(c(), &c_diff())]);
    assert_eq!(only_c.len(), 2);
    let (c_cov, d_cov) = (cov(&[("ch", &[0, 1])], &[]), cov(&[], &["dh"]));
    let covs = BTreeMap::from([(c(), &c_cov), (d(), &d_cov)]);
    let out = credits(&only_c, &cov(&[("rh", &[0, 1, 2])], &[]), &covs);
    assert_eq!(out.range, credits_of(&[("rh", &[0, 1])]), "d's reading gives the range nothing");
    assert_eq!(out.commits, BTreeMap::from([(c(), credits_of(&[("ch", &[0, 1])]))]), "d gets nothing from the range");
}

#[test]
fn a_line_a_later_commit_rewrote_is_credited_to_the_later_commit_only() {
    // c added lines 1 and 2; d rewrote line 2. The range's line 2 is d's.
    let c_diff = index_of(vec![file_at("a.rs", vec![hunk_at("ch", 1, &["+one", "+two"])])]);
    let d_diff = index_of(vec![file_at("a.rs", vec![hunk_at("dh", 1, &[" one", "-two", "+TWO"])])]);
    let range = index_of(vec![file_at("a.rs", vec![hunk_at("rh", 1, &["+one", "+TWO"])])]);
    let origins = table(vec![("a.rs", vec![origin(c(), "a.rs", 1), origin(d(), "a.rs", 2)])]);
    let links = link(&range, &origins, &[(c(), &c_diff), (d(), &d_diff)]);
    // d's diff has its added line at index 2 of its hunk.
    let (c_cov, d_cov) = (cov(&[("ch", &[0, 1])], &[]), CoverageFile::default());
    let covs = BTreeMap::from([(c(), &c_cov), (d(), &d_cov)]);
    let out = credits(&links, &CoverageFile::default(), &covs);
    assert_eq!(out.range, credits_of(&[("rh", &[0])]), "what c's reader saw of the rewritten line gives the range nothing");
    let out = credits(&links, &cov(&[("rh", &[0, 1])], &[]), &BTreeMap::new());
    assert_eq!(out.commits, BTreeMap::from([(c(), credits_of(&[("ch", &[0])])), (d(), credits_of(&[("dh", &[2])]))]));
}

#[test]
fn an_origin_that_is_not_an_added_line_of_that_commits_diff_is_not_linked() {
    let c_diff = index_of(vec![file_at("a.rs", vec![hunk_at("ch", 1, &["+one", "+two", " ctx"])])]);
    let range = index_of(vec![file_at("a.rs", vec![hunk_at("rh", 1, &["+one", "+two", "+three"])])]);
    // Line 1 says c's line 3, which c's diff shows as context; line 2 says another path; line 3 says a line c's diff does not have.
    let origins = table(vec![("a.rs", vec![origin(c(), "a.rs", 3), origin(c(), "other.rs", 2), origin(c(), "a.rs", 99)])]);
    assert!(link(&range, &origins, &[(c(), &c_diff)]).is_empty());
    // A commit's seen line that is not an added line gives nothing even when its hunk is read.
    let c_cov = cov(&[("ch", &[2])], &["ch"]);
    let covs = BTreeMap::from([(c(), &c_cov)]);
    assert_eq!(credits(&link(&range, &origins, &[(c(), &c_diff)]), &CoverageFile::default(), &covs), Credited::default());
}

#[test]
fn lines_with_no_origin_or_an_origin_outside_the_range_are_not_linked() {
    let range = index_of(vec![file_at("a.rs", vec![hunk_at("rh", 1, &["+one", "+two", "+three"])]), file_at("z.rs", vec![hunk_at("zh", 1, &["+z"])])]);
    let origins = table(vec![("a.rs", vec![None, origin(sha('e'), "a.rs", 1)])]);
    assert!(link(&range, &origins, &[(c(), &c_diff())]).is_empty());
}

#[test]
fn with_credits_adds_the_lines_as_seen_sorted_and_marks_the_hunks_that_gained() {
    let mut base = cov(&[("rh", &[2])], &[]);
    base.files.insert("a.rs".into(), FileView { viewed: true, digest: "0123456789ab".into() });
    let out = with_credits(&base, &credits_of(&[("rh", &[2, 0]), ("other", &[5, 4])]));
    assert_eq!(out.hunks["rh"], HunkCoverage { seen: vec![0, 2], marked: false, via: Via { review: true, commit: true, ..Via::default() } });
    assert_eq!(out.hunks["other"], HunkCoverage { seen: vec![4, 5], marked: false, via: Via { commit: true, ..Via::default() } });
    assert_eq!(out.files, base.files, "files are not touched");
    assert_eq!(base.hunks["rh"].seen, vec![2], "the input is not changed");
    assert!(!base.hunks["rh"].via.commit);
}

#[test]
fn with_credits_leaves_a_hunk_that_gained_nothing_and_a_marked_hunk_alone() {
    let mut base = cov(&[("rh", &[0, 1])], &["m"]);
    base.hunks.get_mut("m").unwrap().seen = vec![7];
    let out = with_credits(&base, &credits_of(&[("rh", &[0, 1]), ("m", &[3, 4]), ("empty", &[])]));
    assert_eq!(out, base, "nothing was new: no via.commit, no new entry");
    assert!(!out.hunks["m"].via.commit && out.hunks["m"].marked && out.hunks["m"].seen == vec![7]);
    assert_eq!(with_credits(&base, &Credits::new()), base);
}

fn note(id: &str, hunk: &str, f: impl FnOnce(&mut Note)) -> Note {
    let mut n = Note {
        id: id.to_string(),
        hunk_id: hunk.to_string(),
        path: "a.rs".to_string(),
        scope: NoteScope::Line,
        line_idx: None,
        line_end: None,
        old_no: None,
        new_no: None,
        quote: None,
        body: format!("body of {id}"),
        created_at: "2026-11-18T10:00:00.000Z".to_string(),
        updated_at: "2026-11-19T10:00:00.000Z".to_string(),
        posted: None,
        told: None,
    };
    f(&mut n);
    n
}

#[test]
fn a_note_on_an_added_line_with_a_link_is_rewritten_for_the_range() {
    let n = note("n1", "ch", |n| {
        n.line_idx = Some(1);
        n.new_no = Some(2);
        n.quote = Some("+two".into());
    });
    let out = map_notes(&links(), &c(), std::slice::from_ref(&n), &range());
    assert_eq!(out.len(), 1);
    assert!(out[0].mapped);
    assert_eq!(out[0].commit, c());
    let mapped = &out[0].note;
    assert_eq!((mapped.hunk_id.as_str(), mapped.path.as_str(), mapped.line_idx, mapped.line_end), ("rh", "a.rs", Some(1), None));
    assert_eq!((mapped.new_no, mapped.old_no, mapped.quote.as_deref()), (Some(2), None, Some("+two")));
    assert_eq!((&mapped.id, &mapped.body, &mapped.created_at, &mapped.updated_at), (&n.id, &n.body, &n.created_at, &n.updated_at));
    assert_eq!(mapped.scope, NoteScope::Line);
}

#[test]
fn the_range_line_is_where_the_origin_says_not_where_the_commit_numbers_it() {
    // The range holds line 5 of the file where c wrote its line 1: the note moves to that line, and the quote is the range's text.
    let range = index_of(vec![file_at("a.rs", vec![hunk_at("rh", 5, &["+five"])])]);
    let c_diff = index_of(vec![file_at("a.rs", vec![hunk_at("ch", 1, &["+five"])])]);
    let origins = table(vec![("a.rs", vec![None, None, None, None, origin(c(), "a.rs", 1)])]);
    let links = link(&range, &origins, &[(c(), &c_diff)]);
    let n = note("n1", "ch", |n| {
        n.line_idx = Some(0);
        n.new_no = Some(1);
        n.old_no = Some(9);
        n.quote = Some("+stale".into());
    });
    let mapped = &map_notes(&links, &c(), &[n], &range)[0];
    assert!(mapped.mapped);
    assert_eq!((mapped.note.new_no, mapped.note.old_no, mapped.note.quote.as_deref()), (Some(5), None, Some("+five")));
}

#[test]
fn a_selection_is_mapped_when_both_ends_land_in_one_range_hunk_in_order() {
    let n = note("n1", "ch", |n| {
        n.line_idx = Some(0);
        n.line_end = Some(1);
        n.new_no = Some(1);
        n.quote = Some("+one".into());
    });
    let out = map_notes(&links(), &c(), &[n], &range());
    assert!(out[0].mapped);
    assert_eq!((out[0].note.hunk_id.as_str(), out[0].note.line_idx, out[0].note.line_end), ("rh", Some(0), Some(1)));
    assert_eq!((out[0].note.new_no, out[0].note.quote.as_deref()), (Some(1), Some("+one")));
}

/// Commit c's one hunk adds line 1 and line 10 of the file; the range has them in two hunks.
fn two_hunks() -> (DiffIndex, DiffIndex, OriginTable) {
    let mut rows = vec!["+a".to_string()];
    rows.extend((2..=9).map(|i| format!(" ctx{i}")));
    rows.push("+b".to_string());
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let c_diff = index_of(vec![file_at("a.rs", vec![hunk_at("ch", 1, &rows)])]);
    let range = index_of(vec![file_at("a.rs", vec![hunk_at("r1", 1, &["+a"]), hunk_at("r2", 10, &["+b"])])]);
    let mut lines = vec![None; 10];
    lines[0] = origin(c(), "a.rs", 1);
    lines[9] = origin(c(), "a.rs", 10);
    (range, c_diff, table(vec![("a.rs", lines)]))
}

#[test]
fn a_selection_whose_ends_land_in_two_range_hunks_stays_as_stored() {
    let (range, c_diff, origins) = two_hunks();
    let links = link(&range, &origins, &[(c(), &c_diff)]);
    let selection = note("sel", "ch", |n| {
        n.line_idx = Some(0);
        n.line_end = Some(9);
    });
    let single = note("single", "ch", |n| n.line_idx = Some(9));
    let out = map_notes(&links, &c(), &[selection.clone(), single], &range);
    assert!(!out[0].mapped);
    assert_eq!(out[0].note, selection);
    assert!(out[1].mapped);
    assert_eq!((out[1].note.hunk_id.as_str(), out[1].note.line_idx, out[1].note.new_no), ("r2", Some(0), Some(10)));
}

#[test]
fn every_other_note_stays_exactly_as_stored() {
    // c's diff, with a removed line and a line a later commit overwrote (idx 3 has no link).
    let c_diff = index_of(vec![file_at("a.rs", vec![hunk_at("ch", 1, &["+one", "-removed", " ctx", "+overwritten", "+two"])])]);
    let range = index_of(vec![file_at("a.rs", vec![hunk_at("rh", 1, &["+one", "+OVERWRITTEN", "+two"])])]);
    let origins = table(vec![("a.rs", vec![origin(c(), "a.rs", 1), origin(d(), "a.rs", 2), origin(c(), "a.rs", 4)])]);
    let links = link(&range, &origins, &[(c(), &c_diff), (d(), &d_diff())]);
    let stored = vec![
        note("hunk", "ch", |n| {
            n.scope = NoteScope::Hunk;
        }),
        note("removed", "ch", |n| {
            n.line_idx = Some(1);
            n.old_no = Some(2);
            n.quote = Some("-removed".into());
        }),
        note("context", "ch", |n| n.line_idx = Some(2)),
        note("overwritten", "ch", |n| n.line_idx = Some(3)),
        note("selection-to-overwritten", "ch", |n| {
            n.line_idx = Some(0);
            n.line_end = Some(3);
        }),
        note("unknown-hunk", "zzz", |n| n.line_idx = Some(0)),
        note("no-line", "ch", |_| {}),
        note("mapped", "ch", |n| n.line_idx = Some(4)),
    ];
    let out = map_notes(&links, &c(), &stored, &range);
    assert_eq!(out.iter().map(|o| o.note.id.as_str()).collect::<Vec<_>>(), stored.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), "order kept");
    assert_eq!(out.iter().map(|o| o.mapped).collect::<Vec<_>>(), vec![false, false, false, false, false, false, false, true]);
    for (given, got) in stored.iter().zip(&out).filter(|(_, o)| !o.mapped) {
        assert_eq!(&got.note, given);
        assert_eq!(got.commit, c());
    }
    assert_eq!((out[7].note.hunk_id.as_str(), out[7].note.line_idx, out[7].note.new_no), ("rh", Some(2), Some(3)));
}

#[test]
fn a_note_of_another_commit_is_not_mapped_through_this_commits_links() {
    let n = note("n1", "ch", |n| n.line_idx = Some(0));
    let out: Vec<CommitNote> = map_notes(&links(), &d(), std::slice::from_ref(&n), &range());
    assert!(!out[0].mapped);
    assert_eq!(out[0].note, n);
}

#[test]
fn a_selection_end_that_is_not_after_the_start_is_one_line() {
    let n = note("n1", "ch", |n| {
        n.line_idx = Some(1);
        n.line_end = Some(1);
    });
    let out = map_notes(&links(), &c(), &[n], &range());
    assert!(out[0].mapped);
    assert_eq!(out[0].note.line_end, None);
}
