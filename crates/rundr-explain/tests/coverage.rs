//! Port of `tests/unit/shared/coverage.test.ts`, plus `step_covered` and `closing_summary`.
use rundr_explain::coverage::{
    ClosingSummary, SeenVia, Tally, closing_summary, is_countable, mark_seen, step_covered, summarize, toggle_marked,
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
    assert_eq!(c.hunks["h1"], HunkCoverage { seen: vec![1, 2], marked: false, via: Via { review: true, walkthrough: false } });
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
    assert_eq!(c.hunks["h1"], HunkCoverage { seen: vec![1, 2], marked: false, via: Via { review: true, walkthrough: true } });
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
    assert_eq!(c.hunks["h1"].via, Via { review: true, walkthrough: true });
    assert_eq!(c.hunks["h1"].seen, vec![1]);
}

#[test]
fn mark_seen_keeps_the_marked_flag() {
    let mut c = empty();
    toggle_marked(&mut c, &["h1"]);
    mark_seen(&mut c, &h1(), &[1], SeenVia::Review);
    assert_eq!(c.hunks["h1"], HunkCoverage { seen: vec![1], marked: true, via: Via { review: true, walkthrough: false } });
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
    assert_eq!(c.hunks["h1"], HunkCoverage { seen: vec![1], marked: false, via: Via { review: true, walkthrough: false } });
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
    let s = summarize(&diff_of(vec![source()]), &c);
    assert_eq!(s.hunks["h1"].tally, tally(2, 2, 1, 1));
    assert!(s.hunks["h1"].read && s.hunks["h1"].countable);
    assert_eq!(s.hunks["h2"].tally, tally(1, 3, 0, 1));
    assert!(!s.hunks["h2"].read);
    assert_eq!(s.files["src/app.ts"], tally(3, 5, 1, 2));
    assert_eq!(s.total, tally(3, 5, 1, 2));
}

#[test]
fn summarize_starts_at_zero_with_empty_coverage() {
    let s = summarize(&diff_of(vec![source()]), &empty());
    assert_eq!(s.total, tally(0, 5, 0, 2));
    assert!(!s.hunks["h1"].read);
}

#[test]
fn summarize_counts_every_changed_line_of_a_marked_hunk_as_seen() {
    let mut c = empty();
    toggle_marked(&mut c, &["h2"]);
    let s = summarize(&diff_of(vec![source()]), &c);
    assert_eq!(s.hunks["h2"].tally, tally(3, 3, 1, 1));
    assert!(s.hunks["h2"].read);
    assert_eq!(s.total, tally(3, 5, 1, 2));
}

#[test]
fn summarize_ignores_context_line_and_stale_indices_found_in_a_stored_file() {
    let mut c = empty();
    c.hunks.insert("h1".into(), HunkCoverage { seen: vec![0, 1, 1, 3, 42], marked: false, via: Via { review: true, walkthrough: false } });
    let s = summarize(&diff_of(vec![source()]), &c);
    assert_eq!(s.hunks["h1"].tally, tally(1, 2, 0, 1));
    assert!(!s.hunks["h1"].read);
    assert_eq!(s.total.lines_seen, 1);
}

#[test]
fn summarize_ignores_coverage_for_hunks_that_are_not_in_the_diff() {
    let mut c = empty();
    c.hunks.insert("gone".into(), HunkCoverage { seen: vec![0, 1], marked: true, via: Via::default() });
    let s = summarize(&diff_of(vec![source()]), &c);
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
    let s = summarize(&diff_of(vec![source(), lock, deleted, binary]), &c);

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
    let s = summarize(&diff_of(vec![source(), mode_only, rename_only]), &empty());
    assert_eq!(s.files["bin/run.sh"], tally(0, 0, 0, 0));
    assert_eq!(s.files["src/new-name.ts"], tally(0, 0, 0, 0));
    assert_eq!(s.total, tally(0, 5, 0, 2));
}

#[test]
fn summarize_gives_an_empty_diff_an_empty_summary() {
    let s = summarize(&diff_of(vec![]), &empty());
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
    }
}

#[test]
fn a_step_is_covered_when_every_changed_line_of_its_excerpt_is_seen() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    // h2 is "+ ++": changed lines 0, 2, 3. The excerpt 0..=2 holds changed lines 0 and 2.
    let s = step("h2", 0, 2);
    assert!(!step_covered(&s, &d, &c));
    mark_seen(&mut c, &h2(), &[0], SeenVia::Walkthrough);
    assert!(!step_covered(&s, &d, &c), "line 2 is still unseen");
    mark_seen(&mut c, &h2(), &[2], SeenVia::Review);
    assert!(step_covered(&s, &d, &c), "lines seen from any source count");
    assert!(!step_covered(&step("h2", 0, 3), &d, &c), "an excerpt that reaches line 3 needs it too");
}

#[test]
fn a_context_line_in_the_excerpt_needs_no_seeing() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    mark_seen(&mut c, &h1(), &[1, 2], SeenVia::Walkthrough);
    // h1 is " +- ": the excerpt 0..=3 has context at both ends.
    assert!(step_covered(&step("h1", 0, 3), &d, &c));
}

#[test]
fn a_marked_hunk_covers_its_steps() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    toggle_marked(&mut c, &["h2"]);
    assert!(step_covered(&step("h2", 0, 3), &d, &c));
    assert!(!step_covered(&step("h1", 0, 3), &d, &c));
}

#[test]
fn a_step_with_no_changed_line_or_an_unknown_hunk_is_not_covered_by_seeing() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    mark_seen(&mut c, &h1(), &[1, 2], SeenVia::Review);
    assert!(!step_covered(&step("h1", 0, 0), &d, &c), "an excerpt of one context line has nothing to see");
    assert!(!step_covered(&step("nope", 0, 3), &d, &c));
}

#[test]
fn a_stale_line_range_is_clamped_to_the_hunk() {
    let d = diff_of(vec![source()]);
    let mut c = empty();
    mark_seen(&mut c, &h1(), &[1, 2], SeenVia::Review);
    assert!(step_covered(&step("h1", 1, 99), &d, &c));
    assert!(!step_covered(&step("h1", 50, 99), &d, &c));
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
    let c = closing_summary(&four_hunk_diff(), &empty(), &notes(0));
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

    let summary = closing_summary(&d, &c, &notes(2));
    assert_eq!(
        summary,
        ClosingSummary { hunks_reviewed: 2, hunks_scrolled: 2, hunks_pending: 0, lines_seen: 2 + 2 + 2 + 1, lines_total: 9, notes: 2 }
    );
    let total = summarize(&d, &c).total;
    assert_eq!(summary.hunks_reviewed + summary.hunks_scrolled + summary.hunks_pending, total.hunks_total);
}

#[test]
fn closing_summary_puts_a_partly_walked_hunk_with_the_scrolled_ones_so_the_figures_add_up() {
    let d = four_hunk_diff();
    let b1 = d.files[1].hunks[0].clone();
    let mut c = empty();
    mark_seen(&mut c, &b1, &[0], SeenVia::Walkthrough);
    let s = closing_summary(&d, &c, &notes(0));
    assert_eq!((s.hunks_reviewed, s.hunks_scrolled, s.hunks_pending), (0, 1, 3));
}

#[test]
fn closing_summary_counts_a_hunk_seen_fully_in_review_and_walkthrough_as_reviewed() {
    let d = four_hunk_diff();
    let a2 = d.files[0].hunks[1].clone();
    let mut c = empty();
    mark_seen(&mut c, &a2, &[0], SeenVia::Review);
    mark_seen(&mut c, &a2, &[1], SeenVia::Walkthrough);
    let s = closing_summary(&d, &c, &notes(0));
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
    let standings = hunk_standings(&d, &c);
    // The lockfile, the deleted file and the hunk with no changed line (`ctx`) are not there; the rest are in diff order.
    assert_eq!(
        standings,
        vec![(0, 0, Standing::Scrolled), (0, 1, Standing::Reviewed), (0, 2, Standing::Pending), (1, 0, Standing::Pending)]
    );
    let figures = closing_summary(&d, &c, &notes(0));
    let count = |s: Standing| standings.iter().filter(|(_, _, standing)| *standing == s).count() as u32;
    assert_eq!((figures.hunks_reviewed, figures.hunks_scrolled, figures.hunks_pending), (count(Standing::Reviewed), count(Standing::Scrolled), count(Standing::Pending)));
}
