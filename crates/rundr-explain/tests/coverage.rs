//! Port of `tests/unit/shared/coverage.test.ts`, plus `step_covered` and `closing_summary`.
use rundr_explain::coverage::{
    ClosingSummary, Excluded, SeenVia, Tally, closing_summary, is_countable, look_entries, look_read, mark_seen, step_covered, summarize, toggle_marked,
};
use rundr_explain::model::{
    CoverageFile, DiffFile, DiffIndex, DiffLine, FileStatus, Hunk, HunkCoverage, Marker, NotesFile, Step, Via,
};

/// A hunk from a string of markers: "  +-+ " is context, context, add, delete, add, context.
fn hunk(id: &str, markers: &str) -> Hunk {
    let lines = markers
        .chars()
        .enumerate()
        .map(|(i, c)| {
            let marker = match c {
                '+' => Marker::Add,
                '-' => Marker::Del,
                _ => Marker::Context,
            };
            DiffLine {
                marker,
                text: format!("line {i}"),
                old_no: (marker != Marker::Add).then_some(i as u32 + 1),
                new_no: (marker != Marker::Del).then_some(i as u32 + 1),
                no_eol: false,
            }
        })
        .collect();
    Hunk {
        id: id.to_string(),
        ref_: id.to_string(),
        header: "@@ -1,1 +1,1 @@".to_string(),
        old_start: 1,
        old_lines: 1,
        new_start: 1,
        new_lines: 1,
        section: String::new(),
        lines,
    }
}

fn file(path: &str, hunks: Vec<Hunk>) -> DiffFile {
    DiffFile {
        path: path.to_string(),
        old_path: None,
        status: FileStatus::Modified,
        binary: false,
        is_lock: false,
        typechange: false,
        additions: 0,
        deletions: 0,
        hunks,
    }
}

fn diff_of(files: Vec<DiffFile>) -> DiffIndex {
    DiffIndex { base: "a".repeat(40), head: "b".repeat(40), files }
}

fn tally(seen: u32, total: u32, read: u32, hunks: u32) -> Tally {
    Tally { lines_seen: seen, lines_total: total, hunks_read: read, hunks_total: hunks }
}

// h1: changed lines at 1, 2; h2: changed lines at 0, 2, 3.
fn h1() -> Hunk {
    hunk("h1", " +- ")
}
fn h2() -> Hunk {
    hunk("h2", "+ ++")
}
fn source() -> DiffFile {
    file("src/app.ts", vec![h1(), h2()])
}

fn empty() -> CoverageFile {
    CoverageFile::default()
}

#[test]
fn is_countable_excludes_lockfiles_deleted_files_and_binary_files() {
    assert!(is_countable(&source()));
    assert!(is_countable(&DiffFile { status: FileStatus::Added, ..file("new.ts", vec![]) }));
    assert!(is_countable(&DiffFile { status: FileStatus::Renamed, old_path: Some("old.ts".into()), ..file("moved.ts", vec![]) }));
    assert!(!is_countable(&DiffFile { is_lock: true, ..file("Cargo.lock", vec![]) }));
    assert!(!is_countable(&DiffFile { status: FileStatus::Deleted, ..file("gone.ts", vec![]) }));
    assert!(!is_countable(&DiffFile { binary: true, ..file("logo.png", vec![]) }));
}

#[test]
fn mark_seen_keeps_only_indices_of_changed_lines_sorted_and_without_duplicates() {
    let mut c = empty();
    assert!(mark_seen(&mut c, &h1(), &[3, 2, 0, 1, 2], SeenVia::Review));
    assert_eq!(c.hunks["h1"], HunkCoverage { seen: vec![1, 2], marked: false, via: Via { review: true, ..Via::default() } });
}

#[test]
fn mark_seen_drops_context_line_and_out_of_range_indices() {
    let mut c = empty();
    assert!(!mark_seen(&mut c, &h1(), &[0, 3], SeenVia::Review));
    assert!(!mark_seen(&mut c, &h1(), &[4, 99, u32::MAX], SeenVia::Review));
    assert_eq!(c, empty(), "nothing was recorded, not even an empty entry");
}

#[test]
fn mark_seen_records_a_second_source_and_keeps_the_first() {
    let mut c = empty();
    mark_seen(&mut c, &h1(), &[1], SeenVia::Review);
    assert!(mark_seen(&mut c, &h1(), &[2], SeenVia::Walkthrough));
    assert_eq!(c.hunks["h1"], HunkCoverage { seen: vec![1, 2], marked: false, via: Via { review: true, walkthrough: true, ..Via::default() } });
}

#[test]
fn mark_seen_reports_no_change_when_nothing_new_was_seen() {
    let mut c = empty();
    mark_seen(&mut c, &h1(), &[1, 2], SeenVia::Review);
    let before = c.clone();
    assert!(!mark_seen(&mut c, &h1(), &[2, 1], SeenVia::Review));
    assert_eq!(c, before);
}

#[test]
fn mark_seen_records_a_new_source_for_lines_already_seen() {
    let mut c = empty();
    mark_seen(&mut c, &h1(), &[1], SeenVia::Review);
    assert!(mark_seen(&mut c, &h1(), &[1], SeenVia::Walkthrough));
    assert_eq!(c.hunks["h1"].via, Via { review: true, walkthrough: true, ..Via::default() });
    assert_eq!(c.hunks["h1"].seen, vec![1]);
}

#[test]
fn mark_seen_keeps_the_marked_flag() {
    let mut c = empty();
    toggle_marked(&mut c, &["h1"]);
    mark_seen(&mut c, &h1(), &[1], SeenVia::Review);
    assert_eq!(c.hunks["h1"], HunkCoverage { seen: vec![1], marked: true, via: Via { review: true, ..Via::default() } });
}

#[test]
fn toggle_marked_marks_then_unmarks_one_hunk() {
    let mut c = empty();
    assert!(toggle_marked(&mut c, &["h1"]));
    assert_eq!(c.hunks["h1"], HunkCoverage { seen: vec![], marked: true, via: Via::default() });
    assert!(toggle_marked(&mut c, &["h1"]));
    assert!(c.hunks.is_empty());
}

#[test]
fn toggle_marked_keeps_seen_lines_when_unmarking() {
    let mut c = empty();
    mark_seen(&mut c, &h1(), &[1], SeenVia::Review);
    toggle_marked(&mut c, &["h1"]);
    toggle_marked(&mut c, &["h1"]);
    assert_eq!(c.hunks["h1"], HunkCoverage { seen: vec![1], marked: false, via: Via { review: true, ..Via::default() } });
}

#[test]
fn toggle_marked_marks_every_hunk_of_a_group_unless_all_are_marked_already() {
    let mut c = empty();
    toggle_marked(&mut c, &["h1"]);
    toggle_marked(&mut c, &["h1", "h2"]);
    assert!(c.hunks["h1"].marked && c.hunks["h2"].marked);
    toggle_marked(&mut c, &["h1", "h2"]);
    assert!(c.hunks.is_empty());
}

#[test]
fn toggle_marked_does_nothing_for_an_empty_group() {
    let mut c = empty();
    assert!(!toggle_marked::<&str>(&mut c, &[]));
    assert_eq!(c, empty());
}

#[test]
fn summarize_counts_changed_lines_and_hunks_per_hunk_per_file_and_overall() {
    let mut c = empty();
    mark_seen(&mut c, &h1(), &[1, 2], SeenVia::Review);
    mark_seen(&mut c, &h2(), &[0], SeenVia::Walkthrough);
    let s = summarize(&diff_of(vec![source()]), &c, &Excluded::new());
    assert_eq!(s.hunks["h1"].tally, tally(2, 2, 1, 1));
    assert!(s.hunks["h1"].read && s.hunks["h1"].countable);
    assert_eq!(s.hunks["h2"].tally, tally(1, 3, 0, 1));
    assert!(!s.hunks["h2"].read);
    assert_eq!(s.files["src/app.ts"], tally(3, 5, 1, 2));
    assert_eq!(s.total, tally(3, 5, 1, 2));
}

#[test]
fn summarize_starts_at_zero_with_empty_coverage() {
    let s = summarize(&diff_of(vec![source()]), &empty(), &Excluded::new());
    assert_eq!(s.total, tally(0, 5, 0, 2));
    assert!(!s.hunks["h1"].read);
}

#[test]
fn summarize_counts_every_changed_line_of_a_marked_hunk_as_seen() {
    let mut c = empty();
    toggle_marked(&mut c, &["h2"]);
    let s = summarize(&diff_of(vec![source()]), &c, &Excluded::new());
    assert_eq!(s.hunks["h2"].tally, tally(3, 3, 1, 1));
    assert!(s.hunks["h2"].read);
    assert_eq!(s.total, tally(3, 5, 1, 2));
}

#[test]
fn summarize_ignores_context_line_and_stale_indices_found_in_a_stored_file() {
    let mut c = empty();
    c.hunks.insert("h1".into(), HunkCoverage { seen: vec![0, 1, 1, 3, 42], marked: false, via: Via { review: true, ..Via::default() } });
    let s = summarize(&diff_of(vec![source()]), &c, &Excluded::new());
    assert_eq!(s.hunks["h1"].tally, tally(1, 2, 0, 1));
    assert!(!s.hunks["h1"].read);
    assert_eq!(s.total.lines_seen, 1);
}

#[test]
fn summarize_ignores_coverage_for_hunks_that_are_not_in_the_diff() {
    let mut c = empty();
    c.hunks.insert("gone".into(), HunkCoverage { seen: vec![0, 1], marked: true, via: Via::default() });
    let s = summarize(&diff_of(vec![source()]), &c, &Excluded::new());
    assert_eq!(s.total, tally(0, 5, 0, 2));
    assert!(!s.hunks.contains_key("gone"));
}

#[test]
fn summarize_keeps_lockfiles_deleted_files_and_binary_files_outside_totals() {
    let lock = DiffFile { is_lock: true, ..file("Cargo.lock", vec![hunk("lock", "++++++++")]) };
    let deleted = DiffFile { status: FileStatus::Deleted, ..file("old.ts", vec![hunk("del", "----")]) };
    let binary = DiffFile { binary: true, ..file("logo.png", vec![hunk("bin", "+")]) };
    // Even fully seen and marked, they add nothing.
    let mut c = empty();
    mark_seen(&mut c, &lock.hunks[0], &[0, 1, 2, 3, 4, 5, 6, 7], SeenVia::Review);
    toggle_marked(&mut c, &["del", "bin"]);
    let s = summarize(&diff_of(vec![source(), lock, deleted, binary]), &c, &Excluded::new());

    assert_eq!(s.total, tally(0, 5, 0, 2));
    for path in ["Cargo.lock", "old.ts", "logo.png"] {
        assert_eq!(s.files[path], tally(0, 0, 0, 0), "{path}");
    }
    // The hunks still report their own state, flagged as not countable.
    assert_eq!((s.hunks["lock"].tally.lines_seen, s.hunks["lock"].tally.lines_total), (8, 8));
    for id in ["lock", "del", "bin"] {
        assert!(s.hunks[id].read && !s.hunks[id].countable, "{id}");
    }
}

#[test]
fn summarize_keeps_files_with_zero_changed_lines_outside_totals() {
    let mode_only = file("bin/run.sh", vec![]);
    let rename_only = DiffFile { status: FileStatus::Renamed, old_path: Some("src/old-name.ts".into()), ..file("src/new-name.ts", vec![]) };
    let s = summarize(&diff_of(vec![source(), mode_only, rename_only]), &empty(), &Excluded::new());
    assert_eq!(s.files["bin/run.sh"], tally(0, 0, 0, 0));
    assert_eq!(s.files["src/new-name.ts"], tally(0, 0, 0, 0));
    assert_eq!(s.total, tally(0, 5, 0, 2));
}

#[test]
fn summarize_gives_an_empty_diff_an_empty_summary() {
    let s = summarize(&diff_of(vec![]), &empty(), &Excluded::new());
    assert_eq!(s.total, tally(0, 0, 0, 0));
    assert!(s.files.is_empty() && s.hunks.is_empty());
}

// ---- step_covered ----

fn step(hunk_id: &str, line_start: u32, line_end: u32) -> Step {
    Step {
        id: "s1".into(),
        title: "t".into(),
        narration: "n".into(),
        hunk_id: hunk_id.into(),
        hunk_ref: "H1".into(),
        path: "src/app.ts".into(),
        line_start,
        line_end,
        excerpt: String::new(),
        focus: vec!["a".into()],
        edges: vec![],
        look: None,
        ..Step::default()
    }
}

#[test]
fn a_step_is_covered_when_every_changed_line_of_its_excerpt_is_seen() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    // h2 is "+ ++": changed lines 0, 2, 3. The excerpt 0..=2 holds changed lines 0 and 2.
    let s = step("h2", 0, 2);
    assert!(!step_covered(&s, &d, &c, &Excluded::new()));
    mark_seen(&mut c, &h2(), &[0], SeenVia::Walkthrough);
    assert!(!step_covered(&s, &d, &c, &Excluded::new()), "line 2 is still unseen");
    mark_seen(&mut c, &h2(), &[2], SeenVia::Review);
    assert!(step_covered(&s, &d, &c, &Excluded::new()), "lines seen from any source count");
    assert!(!step_covered(&step("h2", 0, 3), &d, &c, &Excluded::new()), "an excerpt that reaches line 3 needs it too");
}

#[test]
fn a_context_line_in_the_excerpt_needs_no_seeing() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    mark_seen(&mut c, &h1(), &[1, 2], SeenVia::Walkthrough);
    // h1 is " +- ": the excerpt 0..=3 has context at both ends.
    assert!(step_covered(&step("h1", 0, 3), &d, &c, &Excluded::new()));
}

#[test]
fn a_marked_hunk_covers_its_steps() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    toggle_marked(&mut c, &["h2"]);
    assert!(step_covered(&step("h2", 0, 3), &d, &c, &Excluded::new()));
    assert!(!step_covered(&step("h1", 0, 3), &d, &c, &Excluded::new()));
}

#[test]
fn a_step_with_no_changed_line_or_an_unknown_hunk_is_not_covered_by_seeing() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    mark_seen(&mut c, &h1(), &[1, 2], SeenVia::Review);
    assert!(!step_covered(&step("h1", 0, 0), &d, &c, &Excluded::new()), "an excerpt of one context line has nothing to see");
    assert!(!step_covered(&step("nope", 0, 3), &d, &c, &Excluded::new()));
}

#[test]
fn a_stale_line_range_is_clamped_to_the_hunk() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    mark_seen(&mut c, &h1(), &[1, 2], SeenVia::Review);
    assert!(step_covered(&step("h1", 1, 99), &d, &c, &Excluded::new()));
    assert!(!step_covered(&step("h1", 50, 99), &d, &c, &Excluded::new()));
}

// ---- closing_summary ----

fn notes(n: usize) -> NotesFile {
    use rundr_explain::model::{Note, NoteScope};
    NotesFile {
        notes: (0..n)
            .map(|i| Note {
                id: format!("n{i}"),
                hunk_id: "h1".into(),
                path: "src/app.ts".into(),
                scope: NoteScope::Hunk,
                line_idx: None,
                line_end: None,
                old_no: None,
                new_no: None,
                quote: None,
                body: "b".into(),
                created_at: "2026-11-19T00:00:00.000Z".into(),
                posted: None,
                updated_at: "2026-11-19T00:00:00.000Z".into(),
            })
            .collect(),
        ..NotesFile::default()
    }
}

fn four_hunk_diff() -> DiffIndex {
    let lock = DiffFile { is_lock: true, ..file("Cargo.lock", vec![hunk("lock", "++")]) };
    let gone = DiffFile { status: FileStatus::Deleted, ..file("gone.ts", vec![hunk("del", "--")]) };
    diff_of(vec![file("src/a.ts", vec![hunk("a1", " +- "), hunk("a2", "++"), hunk("a3", "+-")]), file("src/b.ts", vec![hunk("b1", "+++"), hunk("ctx", "  ")]), lock, gone])
}

#[test]
fn closing_summary_of_an_untouched_diff_is_all_pending() {
    let c = closing_summary(&four_hunk_diff(), &empty(), &notes(0), &Excluded::new());
    assert_eq!(
        c,
        ClosingSummary { hunks_reviewed: 0, hunks_scrolled: 0, hunks_pending: 4, lines_seen: 0, lines_total: 9, notes: 0 }
    );
}

#[test]
fn closing_summary_tells_marked_and_walkthrough_hunks_from_scrolled_past_ones() {
    let d = four_hunk_diff();
    let find = |id: &str| d.files.iter().flat_map(|f| &f.hunks).find(|h| h.id == id).cloned().expect("hunk");
    let mut c = empty();
    // a1: all lines seen in review only -> scrolled.
    mark_seen(&mut c, &find("a1"), &[1, 2], SeenVia::Review);
    // a2: marked with `m` -> reviewed.
    toggle_marked(&mut c, &["a2"]);
    // a3: both lines seen through a manual walkthrough step -> reviewed.
    mark_seen(&mut c, &find("a3"), &[0, 1], SeenVia::Walkthrough);
    // b1: one of three lines seen in review -> scrolled.
    mark_seen(&mut c, &find("b1"), &[0], SeenVia::Review);
    // The lockfile and the deleted file are outside every figure, seen or not.
    toggle_marked(&mut c, &["lock", "del"]);

    let summary = closing_summary(&d, &c, &notes(2), &Excluded::new());
    assert_eq!(
        summary,
        ClosingSummary { hunks_reviewed: 2, hunks_scrolled: 2, hunks_pending: 0, lines_seen: 2 + 2 + 2 + 1, lines_total: 9, notes: 2 }
    );
    let total = summarize(&d, &c, &Excluded::new()).total;
    assert_eq!(summary.hunks_reviewed + summary.hunks_scrolled + summary.hunks_pending, total.hunks_total);
}

#[test]
fn closing_summary_puts_a_partly_walked_hunk_with_the_scrolled_ones_so_the_figures_add_up() {
    let d = four_hunk_diff();
    let b1 = d.files[1].hunks[0].clone();
    let mut c = empty();
    mark_seen(&mut c, &b1, &[0], SeenVia::Walkthrough);
    let s = closing_summary(&d, &c, &notes(0), &Excluded::new());
    assert_eq!((s.hunks_reviewed, s.hunks_scrolled, s.hunks_pending), (0, 1, 3));
}

#[test]
fn closing_summary_counts_a_hunk_seen_fully_in_review_and_walkthrough_as_reviewed() {
    let d = four_hunk_diff();
    let a2 = d.files[0].hunks[1].clone();
    let mut c = empty();
    mark_seen(&mut c, &a2, &[0], SeenVia::Review);
    mark_seen(&mut c, &a2, &[1], SeenVia::Walkthrough);
    let s = closing_summary(&d, &c, &notes(0), &Excluded::new());
    assert_eq!((s.hunks_reviewed, s.hunks_scrolled, s.hunks_pending), (1, 0, 3));
}

#[test]
fn the_standings_list_the_same_hunks_the_closing_figures_count_and_leave_out_what_does_not_count() {
    use rundr_explain::coverage::{Standing, hunk_standings};
    let d = four_hunk_diff();
    let find = |id: &str| d.files.iter().flat_map(|f| &f.hunks).find(|h| h.id == id).cloned().expect("hunk");
    let mut c = empty();
    mark_seen(&mut c, &find("a1"), &[1, 2], SeenVia::Review);
    toggle_marked(&mut c, &["a2", "lock"]);
    let standings = hunk_standings(&d, &c, &Excluded::new());
    // The lockfile, the deleted file and the hunk with no changed line (`ctx`) are not there; the rest are in diff order.
    assert_eq!(
        standings,
        vec![(0, 0, Standing::Scrolled), (0, 1, Standing::Reviewed), (0, 2, Standing::Pending), (1, 0, Standing::Pending)]
    );
    let figures = closing_summary(&d, &c, &notes(0), &Excluded::new());
    let count = |s: Standing| standings.iter().filter(|(_, _, standing)| *standing == s).count() as u32;
    assert_eq!((figures.hunks_reviewed, figures.hunks_scrolled, figures.hunks_pending), (count(Standing::Reviewed), count(Standing::Scrolled), count(Standing::Pending)));
}

// ---- hide whitespace changes: excluded lines, file ticks ----

use rundr_explain::coverage::{
    Tick, all_read, carry_files, excluded_lines, file_digest, file_tick, hunk_standings, set_file_viewed, sync_file,
};
use rundr_explain::model::FileView;
use sha1::{Digest, Sha1};
use std::collections::BTreeSet;

fn excl(items: &[(&str, &[u32])]) -> Excluded {
    items.iter().map(|(id, idx)| (id.to_string(), idx.iter().copied().collect::<BTreeSet<u32>>())).collect()
}

fn view(digest: &str) -> FileView {
    FileView { viewed: true, digest: digest.to_string() }
}

fn seen(c: &mut CoverageFile, h: &Hunk, idx: &[u32]) {
    mark_seen(c, h, idx, SeenVia::Review);
}

#[test]
fn excluded_lines_are_in_no_total_and_restoring_the_set_restores_the_figures_from_the_same_coverage() {
    let mut c = empty();
    seen(&mut c, &h1(), &[2]);
    c.hunks.insert("h2".into(), HunkCoverage { seen: vec![], marked: true, via: Via::default() });
    let d = diff_of(vec![source()]);
    let ex = excl(&[("h1", &[1]), ("h2", &[0, 2])]);
    let before = c.clone();

    let s = summarize(&d, &c, &ex);
    assert_eq!(s.hunks["h1"].tally, tally(1, 1, 1, 1), "line 1 is excluded, line 2 seen: the hunk is read");
    assert!(s.hunks["h1"].read);
    assert_eq!(s.hunks["h2"].tally, tally(1, 1, 1, 1), "a marked hunk counts only its line 3");
    assert_eq!(s.files["src/app.ts"], tally(2, 2, 2, 2));
    assert_eq!(s.total, tally(2, 2, 2, 2));
    assert_eq!(s.excluded, 3);

    let plain = summarize(&d, &c, &Excluded::new());
    assert_eq!(plain.hunks["h1"].tally, tally(1, 2, 0, 1));
    assert_eq!(plain.total, tally(4, 5, 1, 2));
    assert_eq!(plain.excluded, 0);
    assert_eq!(c, before, "summarizing never changes coverage");
    assert_eq!(summarize(&d, &c, &ex), s, "and toggling back and forth gives the same figures");
}

#[test]
fn a_hunk_of_only_excluded_lines_adds_nothing_to_the_totals() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    c.hunks.insert("h1".into(), HunkCoverage { seen: vec![], marked: true, via: Via::default() });
    let s = summarize(&d, &c, &excl(&[("h1", &[1, 2])]));
    assert_eq!(s.hunks["h1"].tally.lines_total, 0);
    assert_eq!(s.files["src/app.ts"], tally(0, 3, 0, 1), "only h2 counts, and h1's mark adds no read hunk");
    assert_eq!(s.total.hunks_total, 1);
    assert_eq!(s.excluded, 2);
    let standings = hunk_standings(&d, &c, &excl(&[("h1", &[1, 2])]));
    assert_eq!(standings.iter().map(|(_, h, _)| *h).collect::<Vec<_>>(), vec![1], "the closing lists skip it too");
}

#[test]
fn excluded_entries_outside_countable_changed_lines_do_not_count() {
    let lock = DiffFile { is_lock: true, ..file("Cargo.lock", vec![hunk("lock", "++")]) };
    let d = diff_of(vec![source(), lock]);
    // Index 0 and 3 of h1 are context lines.
    let s = summarize(&d, &empty(), &excl(&[("h1", &[0, 3]), ("lock", &[0, 1])]));
    assert_eq!(s.excluded, 0);
    assert_eq!(s.total, tally(0, 5, 0, 2));
}

#[test]
fn step_covered_does_not_require_excluded_lines() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    seen(&mut c, &h2(), &[0, 3]);
    let step_h2 = step("h2", 0, 3);
    assert!(!step_covered(&step_h2, &d, &c, &Excluded::new()), "line 2 is unseen");
    assert!(step_covered(&step_h2, &d, &c, &excl(&[("h2", &[2])])));
    assert!(!step_covered(&step("h1", 0, 3), &d, &empty(), &excl(&[("h1", &[1, 2])])), "no countable line: only marking covers it");
    let mut marked = empty();
    marked.hunks.insert("h1".into(), HunkCoverage { seen: vec![], marked: true, via: Via::default() });
    assert!(step_covered(&step("h1", 0, 3), &d, &marked, &excl(&[("h1", &[1, 2])])));
}

#[test]
fn closing_summary_follows_the_excluded_lines() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    seen(&mut c, &h1(), &[2]);
    let ex = excl(&[("h1", &[1])]);
    let s = closing_summary(&d, &c, &notes(0), &ex);
    assert_eq!((s.lines_seen, s.lines_total, s.hunks_scrolled, s.hunks_pending), (1, 4, 1, 1));
    let s = closing_summary(&d, &c, &notes(0), &Excluded::new());
    assert_eq!((s.lines_seen, s.lines_total), (1, 5));
}

#[test]
fn excluded_lines_finds_the_whitespace_only_lines_of_countable_files_only() {
    let mut h = hunk("w", "-+-+ ");
    h.lines[0].text = "a()".into();
    h.lines[1].text = "  a()".into();
    h.lines[2].text = "b()".into();
    h.lines[3].text = "c()".into();
    let lock = DiffFile { is_lock: true, ..file("Cargo.lock", vec![{
        let mut l = hunk("lk", "-+");
        l.lines[0].text = "x".into();
        l.lines[1].text = " x".into();
        l
    }]) };
    let blank = {
        let mut b = hunk("bl", " +");
        b.lines[1].text = "  ".into();
        b
    };
    let d = diff_of(vec![file("a.rs", vec![h, blank]), lock]);
    assert_eq!(excluded_lines(&d), excl(&[("w", &[0, 1]), ("bl", &[1])]));
}

#[test]
fn file_digest_is_the_first_twelve_hex_of_sha1_over_the_ids_joined_by_newlines() {
    let f = source();
    let expect: String = Sha1::digest(b"h1\nh2").iter().take(6).map(|b| format!("{b:02x}")).collect();
    assert_eq!(file_digest(&f), expect);
    assert_eq!(file_digest(&f).len(), 12);
    assert_eq!(file_digest(&file("x", vec![])), "da39a3ee5e6b", "sha1 of the empty string");
    assert_eq!(file_digest(&file("x", vec![h1()])), {
        let s: String = Sha1::digest(b"h1").iter().take(6).map(|b| format!("{b:02x}")).collect();
        s
    });
    assert_ne!(file_digest(&file("x", vec![h2(), h1()])), file_digest(&f), "order matters");
}

#[test]
fn set_file_viewed_marks_every_hunk_with_countable_lines_and_ticks_the_file() {
    let f = file("src/a.ts", vec![h1(), hunk("ctx", "  "), hunk("e", "+-")]);
    let ex = excl(&[("e", &[0, 1])]);
    let mut c = empty();
    seen(&mut c, &h1(), &[1]);
    assert!(set_file_viewed(&mut c, &f, true, &ex));
    assert!(c.hunks["h1"].marked);
    assert_eq!(c.hunks["h1"].seen, vec![1], "seen is kept");
    assert!(!c.hunks.contains_key("ctx") && !c.hunks.contains_key("e"), "hunks with nothing countable are left alone");
    assert_eq!(c.files["src/a.ts"], view(&file_digest(&f)));
    assert_eq!(file_tick(&f, &c, &ex), Some(Tick::Viewed));
    assert!(!set_file_viewed(&mut c, &f, true, &ex), "already ticked: nothing changes");
}

#[test]
fn unticking_takes_back_marks_seen_lines_and_the_entry() {
    let f = source();
    let mut c = empty();
    seen(&mut c, &h1(), &[1]);
    set_file_viewed(&mut c, &f, true, &Excluded::new());
    assert!(set_file_viewed(&mut c, &f, false, &Excluded::new()));
    assert_eq!(c, empty(), "marks, seen lists, via flags and the entry are all gone");
    assert_eq!(file_tick(&f, &c, &Excluded::new()), None);
    assert!(!set_file_viewed(&mut c, &f, false, &Excluded::new()), "nothing left to clear");
}

#[test]
fn a_file_read_by_dwell_alone_can_be_unticked() {
    let f = source();
    let mut c = empty();
    seen(&mut c, &h1(), &[1, 2]);
    seen(&mut c, &h2(), &[0, 2, 3]);
    assert!(sync_file(&mut c, &f, &Excluded::new()));
    assert_eq!(file_tick(&f, &c, &Excluded::new()), Some(Tick::Viewed));
    assert!(set_file_viewed(&mut c, &f, false, &Excluded::new()));
    assert_eq!(file_tick(&f, &c, &Excluded::new()), None);
    assert!(c.hunks.is_empty() && c.files.is_empty());
}

#[test]
fn unticking_keeps_what_was_seen_on_excluded_lines_and_removes_a_stale_entry() {
    let f = source();
    let ex = excl(&[("h1", &[1])]);
    let mut c = empty();
    seen(&mut c, &h1(), &[1, 2]);
    seen(&mut c, &h2(), &[0]);
    c.hunks.get_mut("h2").unwrap().marked = true;
    c.files.insert("src/app.ts".into(), view("000000000000"));
    assert!(set_file_viewed(&mut c, &f, false, &ex));
    assert_eq!(c.hunks.len(), 1, "h2 had nothing hidden and is dropped");
    assert_eq!(c.hunks["h1"], HunkCoverage { seen: vec![1], marked: false, via: Via { review: true, ..Via::default() } });
    assert!(c.files.is_empty(), "the entry goes even when its digest is not the current one");
    assert_eq!(file_tick(&f, &c, &ex), None);
}

#[test]
fn not_countable_files_never_tick() {
    let lock = DiffFile { is_lock: true, ..file("Cargo.lock", vec![hunk("lock", "++")]) };
    let mut c = empty();
    assert!(!set_file_viewed(&mut c, &lock, true, &Excluded::new()));
    assert!(!sync_file(&mut c, &lock, &Excluded::new()));
    assert_eq!(c, empty());
    assert!(!all_read(&lock, &c, &Excluded::new()));
    let ctx_only = file("c.ts", vec![hunk("c", "  ")]);
    assert!(!all_read(&ctx_only, &c, &Excluded::new()), "no countable lines");
    assert_eq!(file_tick(&ctx_only, &c, &Excluded::new()), None);
    assert_eq!(file_tick(&file("e.ts", vec![]), &c, &Excluded::new()), None);
}

#[test]
fn sync_file_writes_the_entry_when_every_hunk_is_read_and_removes_it_when_one_is_not() {
    let f = source();
    let mut c = empty();
    seen(&mut c, &h1(), &[1, 2]);
    assert!(!sync_file(&mut c, &f, &Excluded::new()), "h2 is unread");
    seen(&mut c, &h2(), &[0, 2, 3]);
    assert!(sync_file(&mut c, &f, &Excluded::new()));
    assert_eq!(c.files["src/app.ts"], view(&file_digest(&f)));
    assert!(!sync_file(&mut c, &f, &Excluded::new()), "second call changes nothing");
    // One hunk is unmarked (its lines forgotten): the tick is taken off.
    c.hunks.remove("h2");
    assert!(sync_file(&mut c, &f, &Excluded::new()));
    assert!(c.files.is_empty());
}

#[test]
fn sync_file_never_touches_hunks_and_all_read_respects_the_excluded_lines() {
    let f = source();
    let mut c = empty();
    seen(&mut c, &h1(), &[2]);
    seen(&mut c, &h2(), &[3]);
    let before = c.hunks.clone();
    let ex = excl(&[("h1", &[1]), ("h2", &[0, 2])]);
    assert!(sync_file(&mut c, &f, &ex));
    assert_eq!(c.hunks, before);
    assert!(!all_read(&f, &c, &Excluded::new()), "without the exclusions lines are still unseen");
}

#[test]
fn an_edited_file_shows_changed_and_reading_the_new_hunks_clears_it() {
    let old = source();
    let mut c = empty();
    set_file_viewed(&mut c, &old, true, &Excluded::new());
    let edited = file("src/app.ts", vec![h1(), hunk("h3", "+ ++")]);
    seen(&mut c, &h1(), &[1, 2]);
    assert_eq!(file_tick(&edited, &c, &Excluded::new()), Some(Tick::Changed), "the old digest is not the file's now");
    let s = summarize(&diff_of(vec![edited.clone()]), &c, &Excluded::new());
    assert_eq!((s.files_total, s.files_viewed, s.files_changed), (1, 0, 1));
    assert_eq!(s.ticks["src/app.ts"], Tick::Changed);
    // Unread new hunk: the entry stays, still Changed.
    assert!(!sync_file(&mut c, &edited, &Excluded::new()));
    assert_eq!(file_tick(&edited, &c, &Excluded::new()), Some(Tick::Changed));
    // Reading the new hunk clears Changed.
    seen(&mut c, &hunk("h3", "+ ++"), &[0, 2, 3]);
    assert!(sync_file(&mut c, &edited, &Excluded::new()));
    assert_eq!(c.files["src/app.ts"], view(&file_digest(&edited)));
    assert_eq!(file_tick(&edited, &c, &Excluded::new()), Some(Tick::Viewed));
}

#[test]
fn file_figures_count_only_files_with_countable_lines() {
    let a = source();
    let b = file("b.ts", vec![hunk("b1", "+")]);
    let c_only_ws = file("w.ts", vec![hunk("w1", "-+")]);
    let ctx = file("ctx.ts", vec![hunk("c1", "  ")]);
    let lock = DiffFile { is_lock: true, ..file("Cargo.lock", vec![hunk("lock", "++")]) };
    let d = diff_of(vec![a.clone(), b.clone(), c_only_ws, ctx, lock]);
    let ex = excl(&[("w1", &[0, 1])]);
    let mut c = empty();
    set_file_viewed(&mut c, &a, true, &ex);
    c.files.insert("b.ts".into(), view("000000000000"));
    let s = summarize(&d, &c, &ex);
    assert_eq!((s.files_total, s.files_viewed, s.files_changed), (2, 1, 1));
    assert_eq!(s.ticks.len(), 2);
    assert_eq!(s.ticks["src/app.ts"], Tick::Viewed);
    assert_eq!(s.ticks["b.ts"], Tick::Changed);
    let s = summarize(&d, &c, &Excluded::new());
    assert_eq!(s.files_total, 3, "w.ts counts once its lines count");
}

#[test]
fn carry_files_keeps_viewed_changed_and_drops_what_is_gone() {
    let kept = source();
    let edited_old = file("edit.ts", vec![hunk("e1", "+"), hunk("e2", "+")]);
    let edited_new = file("edit.ts", vec![hunk("e1", "+"), hunk("e3", "+")]);
    let already = file("already.ts", vec![hunk("a1", "+")]);
    let gone = file("gone.ts", vec![hunk("g1", "+")]);
    let unviewed = file("unviewed.ts", vec![hunk("u1", "+")]);
    let old_index = diff_of(vec![kept.clone(), edited_old.clone(), already.clone(), gone.clone(), unviewed.clone()]);
    let new_index = diff_of(vec![
        kept.clone(),
        edited_new.clone(),
        already.clone(),
        unviewed.clone(),
        file("fresh.ts", vec![hunk("f1", "+")]),
    ]);
    let ex = Excluded::new();
    let mut old = empty();
    for f in [&kept, &edited_old, &gone] {
        set_file_viewed(&mut old, f, true, &ex);
    }
    old.files.insert("already.ts".into(), view("deadbeef0000"));
    let mut new = empty();
    // The hunks of the unchanged file are carried by the app: here the whole old coverage.
    new.hunks = old.hunks.clone();
    assert!(carry_files(&old_index, &old, &ex, &new_index, &mut new));
    assert_eq!(new.files["src/app.ts"], view(&file_digest(&kept)));
    assert_eq!(file_tick(&kept, &new, &ex), Some(Tick::Viewed));
    assert_eq!(new.files["edit.ts"], view(&file_digest(&edited_old)));
    assert_eq!(file_tick(&edited_new, &new, &ex), Some(Tick::Changed));
    assert_eq!(new.files["already.ts"], view("deadbeef0000"), "a Changed file stays Changed");
    assert_eq!(file_tick(&already, &new, &ex), Some(Tick::Changed));
    assert!(!new.files.contains_key("gone.ts"), "absent from the new range");
    assert!(!new.files.contains_key("fresh.ts"), "new in the range: no entry");
    assert!(!new.files.contains_key("unviewed.ts"));
    assert_eq!(new.hunks, old.hunks, "hunks are not touched");
    assert!(!carry_files(&old_index, &old, &ex, &new_index, &mut new), "second carry changes nothing");
}

#[test]
fn carry_files_carries_a_file_viewed_by_dwell_alone_and_never_overwrites_an_entry() {
    let f = source();
    let ex = Excluded::new();
    let mut old = empty();
    seen(&mut old, &h1(), &[1, 2]);
    seen(&mut old, &h2(), &[0, 2, 3]);
    assert!(old.files.is_empty());
    let index = diff_of(vec![f.clone()]);
    let mut new = empty();
    assert!(carry_files(&index, &old, &ex, &index, &mut new));
    assert_eq!(new.files["src/app.ts"], view(&file_digest(&f)));
    let mut existing = empty();
    existing.files.insert("src/app.ts".into(), view("111111111111"));
    assert!(!carry_files(&index, &old, &ex, &index, &mut existing));
    assert_eq!(existing.files["src/app.ts"], view("111111111111"));
    // Not countable in the new range: nothing carried.
    let lock = DiffFile { is_lock: true, ..f.clone() };
    let mut none = empty();
    assert!(!carry_files(&index, &old, &ex, &diff_of(vec![lock]), &mut none));
    assert!(none.files.is_empty());
}

// ---- look-closely steps ---------------------------------------------------------------------------------------------------

fn look_step(hunk_id: &str, from: u32, to: u32, reason: &str) -> Step {
    Step { look: Some(rundr_explain::model::Look::new(reason)), ..step(hunk_id, from, to) }
}

#[test]
fn a_look_step_is_read_by_a_manual_arrival_or_a_marked_hunk_and_not_by_scrolling_past_or_auto_play() {
    let d = diff_of(vec![source()]);
    let s = look_step("h2", 0, 2, "The retry count is a contract.");
    let ex = Excluded::new();
    let mut c = empty();
    assert!(!look_read(&s, &d, &c, &ex), "nothing seen");
    // Every line of the excerpt seen by scrolling past in Review: covered, but not read by a person.
    mark_seen(&mut c, &h2(), &[0, 2], SeenVia::Review);
    assert!(step_covered(&s, &d, &c, &ex) && !look_read(&s, &d, &c, &ex), "scrolling past is not reading");
    // A manual arrival adds `via.walkthrough` (auto-play never records anything, so it is never here).
    mark_seen(&mut c, &h2(), &[0, 2], SeenVia::Walkthrough);
    assert!(look_read(&s, &d, &c, &ex));
    // A manual arrival that saw only part of the excerpt does not read it.
    let mut part = empty();
    mark_seen(&mut part, &h2(), &[0], SeenVia::Walkthrough);
    assert!(!look_read(&s, &d, &part, &ex), "line 2 is unseen");
    // Marking the hunk reads it, and a step whose hunk is gone is not read.
    let mut marked = empty();
    toggle_marked(&mut marked, &["h2"]);
    assert!(look_read(&s, &d, &marked, &ex));
    assert!(!look_read(&look_step("gone", 0, 1, "Reason of a gone step."), &d, &marked, &ex));
}

#[test]
fn the_look_entries_are_the_steps_with_a_look_in_order_with_their_lines_and_whether_they_were_read() {
    let d = diff_of(vec![source()]);
    let steps = vec![
        step("h1", 0, 3),
        look_step("h2", 0, 2, "The retry count is a contract others rely on."),
        step("h1", 1, 2),
        look_step("h1", 2, 2, "A removed line only: the old number is quoted."),
        look_step("nope", 0, 1, "Its hunk is not in this diff."),
    ];
    let mut c = empty();
    mark_seen(&mut c, &h2(), &[0, 2], SeenVia::Walkthrough);
    let entries = look_entries(&steps, &d, &c, &Excluded::new());
    assert_eq!(entries.iter().map(|e| e.step).collect::<Vec<_>>(), [1, 3, 4], "walkthrough order, the steps without a look are left out");
    assert_eq!(entries[0].place, "src/app.ts:1-3", "the new-side numbers of the excerpt");
    assert_eq!(entries[0].title, "t");
    assert_eq!(entries[0].reason, "The retry count is a contract others rely on.");
    assert_eq!((entries[0].read, entries[1].read, entries[2].read), (true, false, false));
    assert_eq!(entries[1].place, "src/app.ts:3 (old)", "an excerpt of removed lines only is numbered on the old side");
    assert_eq!(entries[2].place, "src/app.ts", "no hunk, no lines");
    assert!(look_entries(&[step("h1", 0, 3)], &d, &c, &Excluded::new()).is_empty());
}

// ---- steps with several excerpts --------------------------------------------------------------------------------------------

fn excerpt(hunk_id: &str, from: u32, to: u32) -> rundr_explain::model::Excerpt {
    rundr_explain::model::Excerpt {
        hunk_id: hunk_id.into(),
        hunk_ref: hunk_id.into(),
        path: "src/app.ts".into(),
        line_start: from,
        line_end: to,
        excerpt: String::new(),
        caption: String::new(),
        notes: vec![],
        stale: false,
    }
}

fn step_over(list: Vec<rundr_explain::model::Excerpt>) -> Step {
    let mut s = step("x", 0, 0);
    s.set_excerpts(list);
    s
}

#[test]
fn a_step_with_two_excerpts_is_covered_only_when_every_changed_line_of_both_is_seen() {
    let d = diff_of(vec![source()]);
    let ex = Excluded::new();
    // h2 "+ ++": lines 0 and 2 changed in 0..=2. h1 " +- ": lines 1 and 2 changed in 1..=2.
    let s = step_over(vec![excerpt("h2", 0, 2), excerpt("h1", 1, 2)]);
    let mut c = empty();
    assert!(!step_covered(&s, &d, &c, &ex));
    mark_seen(&mut c, &h2(), &[0, 2], SeenVia::Walkthrough);
    assert!(!step_covered(&s, &d, &c, &ex), "one read is not covered: the other excerpt is untouched");
    mark_seen(&mut c, &h1(), &[1], SeenVia::Walkthrough);
    assert!(!step_covered(&s, &d, &c, &ex), "a line of the second is still unseen");
    mark_seen(&mut c, &h1(), &[2], SeenVia::Review);
    assert!(step_covered(&s, &d, &c, &ex));
    // The first excerpt alone is the step it always was.
    assert!(step_covered(&step("h2", 0, 2), &d, &c, &ex));
    assert_eq!(s.line_start, 0, "the flat fields are the first excerpt's");
}

#[test]
fn a_marked_hunk_covers_its_excerpt_and_a_context_only_excerpt_does_not_hold_the_step_back() {
    let d = diff_of(vec![source()]);
    let ex = Excluded::new();
    let s = step_over(vec![excerpt("h2", 0, 2), excerpt("h1", 1, 2)]);
    let mut c = empty();
    toggle_marked(&mut c, &["h1"]);
    assert!(!step_covered(&s, &d, &c, &ex), "h2's excerpt is unread");
    mark_seen(&mut c, &h2(), &[0, 2], SeenVia::Review);
    assert!(step_covered(&s, &d, &c, &ex), "h1 is marked, h2's lines are seen");
    // An excerpt of context lines has nothing to see: it neither covers nor blocks.
    let with_context = step_over(vec![excerpt("h2", 0, 2), excerpt("h1", 0, 0)]);
    let mut seen = empty();
    assert!(!step_covered(&with_context, &d, &seen, &ex));
    mark_seen(&mut seen, &h2(), &[0, 2], SeenVia::Review);
    assert!(step_covered(&with_context, &d, &seen, &ex));
    // A step whose excerpts are all context is covered only by marking a hunk, as with one excerpt.
    let only_context = step_over(vec![excerpt("h1", 0, 0), excerpt("h1", 3, 3)]);
    assert!(!step_covered(&only_context, &d, &seen, &ex));
    toggle_marked(&mut seen, &["h1"]);
    assert!(step_covered(&only_context, &d, &seen, &ex));
    // An excerpt whose hunk is not in the diff holds the step back.
    assert!(!step_covered(&step_over(vec![excerpt("h2", 0, 2), excerpt("gone", 0, 1)]), &d, &seen, &ex));
}

#[test]
fn a_look_step_with_two_excerpts_is_read_only_when_both_hunks_were_arrived_at_by_hand_or_marked() {
    let d = diff_of(vec![source()]);
    let ex = Excluded::new();
    let mut s = step_over(vec![excerpt("h2", 0, 2), excerpt("h1", 1, 2)]);
    s.look = Some(rundr_explain::model::Look::new("Two places to judge together."));
    let mut c = empty();
    mark_seen(&mut c, &h2(), &[0, 2], SeenVia::Walkthrough);
    mark_seen(&mut c, &h1(), &[1, 2], SeenVia::Review);
    assert!(step_covered(&s, &d, &c, &ex) && !look_read(&s, &d, &c, &ex), "h1 was only scrolled past");
    mark_seen(&mut c, &h1(), &[1, 2], SeenVia::Walkthrough);
    assert!(look_read(&s, &d, &c, &ex));
    let mut marked = empty();
    toggle_marked(&mut marked, &["h1", "h2"]);
    assert!(look_read(&s, &d, &marked, &ex));
}

#[test]
fn the_look_entry_of_a_step_with_two_excerpts_has_every_place_and_the_lettered_notes_with_their_lines() {
    use rundr_explain::model::ExcerptNote;
    let d = diff_of(vec![source()]);
    let note = |line: u32, title: &str, body: &str| ExcerptNote { line, title: title.into(), body: body.into() };
    let mut first = excerpt("h2", 0, 2);
    first.notes = vec![note(2, "The last one", "It is added.")];
    let mut second = excerpt("h1", 1, 2);
    second.notes = vec![note(0, "The plus", "New."), note(1, "The minus", "Old.")];
    let mut s = step_over(vec![first, second]);
    s.look = Some(rundr_explain::model::Look::new("Two places to judge together."));
    let entries = look_entries(&[s], &d, &empty(), &Excluded::new());
    assert_eq!(entries[0].place, "src/app.ts:1-3");
    assert_eq!(entries[0].places, ["src/app.ts:1-3", "src/app.ts:2"], "h1's lines 1..=2 are a new line 2 and a removed line, which has no new number");
    let lettered: Vec<(char, &str, &str)> = entries[0].notes.iter().map(|n| (n.letter, n.place.as_str(), n.title.as_str())).collect();
    assert_eq!(lettered, [('A', "src/app.ts:3", "The last one"), ('B', "src/app.ts:2", "The plus"), ('C', "src/app.ts:3 (old)", "The minus")]);
    assert_eq!(entries[0].notes[2].body, "Old.");
}
