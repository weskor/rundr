//! Port of `tests/unit/review/notesExport.test.ts` (rule 8 of the must-pass list).
use rundr_explain::model::{DiffFile, DiffIndex, DiffLine, FileStatus, Hunk, Marker, Note, NoteScope, NotesFile, ResolvedChange};
use rundr_explain::credit::CommitNote;
use rundr_explain::notes::{anchor_text, note_anchor, note_quote, notes_to_markdown, notes_to_markdown_with_commits, order_notes};

fn sha_a() -> String {
    "a".repeat(40)
}
fn sha_b() -> String {
    "b".repeat(40)
}

/// A hunk whose lines are one per character of `markers`, numbered from `start`.
fn hunk(id: &str, markers: &str, start: u32) -> Hunk {
    let (mut old_no, mut new_no) = (start, start);
    let lines: Vec<DiffLine> = markers
        .chars()
        .enumerate()
        .map(|(i, c)| {
            let marker = match c {
                '+' => Marker::Add,
                '-' => Marker::Del,
                _ => Marker::Context,
            };
            let line = DiffLine {
                marker,
                text: format!("{id} line {i}"),
                old_no: (marker != Marker::Add).then_some(old_no),
                new_no: (marker != Marker::Del).then_some(new_no),
                no_eol: false,
            };
            if marker != Marker::Add {
                old_no += 1;
            }
            if marker != Marker::Del {
                new_no += 1;
            }
            line
        })
        .collect();
    let old_lines = lines.iter().filter(|l| l.marker != Marker::Add).count() as u32;
    let new_lines = lines.iter().filter(|l| l.marker != Marker::Del).count() as u32;
    Hunk {
        id: id.to_string(),
        ref_: id.to_uppercase(),
        header: format!("@@ -{start},{old_lines} +{start},{new_lines} @@"),
        old_start: start,
        old_lines,
        new_start: start,
        new_lines,
        section: String::new(),
        lines,
    }
}

fn file(path: &str, hunks: Vec<Hunk>, status: FileStatus) -> DiffFile {
    DiffFile { path: path.to_string(), old_path: None, status, binary: false, is_lock: false, typechange: false, additions: 0, deletions: 0, hunks }
}

fn note(id: &str, f: impl FnOnce(&mut Note)) -> Note {
    let mut n = Note {
        id: id.to_string(),
        hunk_id: "h1".to_string(),
        path: "src/app.ts".to_string(),
        scope: NoteScope::Line,
        line_idx: None,
        line_end: None,
        old_no: None,
        new_no: None,
        quote: None,
        body: String::new(),
        created_at: "2026-11-18T10:00:00.000Z".to_string(),
        updated_at: "2026-11-18T10:00:00.000Z".to_string(),
        posted: None,
        told: None,
    };
    f(&mut n);
    n
}

fn change() -> ResolvedChange {
    ResolvedChange {
        repo_root: "/repo".into(),
        repo_key: "nudge-12345678".into(),
        base: sha_a(),
        head: sha_b(),
        title: "Add retry to sender".into(),
        description: String::new(),
        commits: vec![],
        pr: Some(12),
        forge: Some(rundr_explain::model::Forge::Github),
        label: "nudge #12".into(),
        against: None,
        branch: None,
        worktree: false,
    }
}

fn line(marker: Marker, text: &str, old_no: Option<u32>, new_no: Option<u32>) -> DiffLine {
    DiffLine { marker, text: text.to_string(), old_no, new_no, no_eol: false }
}

fn send() -> Hunk {
    Hunk {
        id: "h1".into(),
        ref_: "H1".into(),
        header: "@@ -10,4 +10,5 @@ function send()".into(),
        old_start: 10,
        old_lines: 4,
        new_start: 10,
        new_lines: 5,
        section: "function send()".into(),
        lines: vec![
            line(Marker::Context, "const a = 1;", Some(10), Some(10)),
            line(Marker::Del, "send(a);", Some(11), None),
            line(Marker::Add, "send(a, retry);", None, Some(11)),
            line(Marker::Add, "log(a);", None, Some(12)),
            line(Marker::Context, "}", Some(12), Some(13)),
            line(Marker::Context, "", Some(13), Some(14)),
        ],
    }
}

fn helper() -> Hunk {
    Hunk {
        id: "h2".into(),
        ref_: "H2".into(),
        header: "@@ -0,0 +1,2 @@".into(),
        old_start: 0,
        old_lines: 0,
        new_start: 1,
        new_lines: 2,
        section: String::new(),
        lines: vec![
            line(Marker::Add, "export const retry = 3;", None, Some(1)),
            line(Marker::Add, "export const wait = 10;", None, Some(2)),
        ],
    }
}

fn diff() -> DiffIndex {
    DiffIndex {
        base: sha_a(),
        head: sha_b(),
        files: vec![
            file("src/app.ts", vec![send()], FileStatus::Modified),
            file("src/util/retry_helper.ts", vec![helper()], FileStatus::Added),
        ],
    }
}

/// Stored out of reading order on purpose.
fn notes() -> NotesFile {
    NotesFile {
        notes: vec![
            note("n4", |n| {
                n.hunk_id = "gone".into();
                n.path = "src/old.ts".into();
                n.line_idx = Some(3);
                n.new_no = Some(42);
                n.quote = Some("+removed later".into());
                n.body = "Stale.".into();
            }),
            note("n3", |n| {
                n.hunk_id = "h2".into();
                n.path = "src/util/retry_helper.ts".into();
                n.scope = NoteScope::Hunk;
                n.body = "Needs a test.".into();
            }),
            note("n1", |n| {
                n.line_idx = Some(2);
                n.new_no = Some(11);
                n.quote = Some("+send(a, retry);".into());
                n.body = "Why not a constant?".into();
            }),
            note("n2", |n| {
                n.line_idx = Some(1);
                n.old_no = Some(11);
                n.quote = Some("-send(a);".into());
                n.body = "This call had no retry.\nGood to see it go.".into();
            }),
            // A note on a selection of two lines: the new-side range, every line quoted.
            note("n5", |n| {
                n.line_idx = Some(3);
                n.line_end = Some(4);
                n.new_no = Some(12);
                n.quote = Some("+log(a);".into());
                n.body = "Both lines want the constant.".into();
            }),
        ],
        ..NotesFile::default()
    }
}

const GOLDEN: &str = "# Review notes: nudge #12: Add retry to sender

- Range: `aaaaaaa..bbbbbbb`
- Notes: 5

## `src/app.ts`

### `src/app.ts:11` (old)

```diff
-send(a);
```

This call had no retry.
Good to see it go.

### `src/app.ts:11`

```diff
+send(a, retry);
```

Why not a constant?

### `src/app.ts:12-13`

```diff
+log(a);
 }
```

Both lines want the constant.

## `src/util/retry_helper.ts`

### `src/util/retry_helper.ts:1-2`

```diff
@@ -0,0 +1,2 @@
```

Needs a test.

## Unanchored

### `src/old.ts:42`

```diff
+removed later
```

Stale.
";

fn only(n: &Note) -> NotesFile {
    NotesFile { notes: vec![n.clone()], ..NotesFile::default() }
}

#[test]
fn must_pass_8_notes_export_golden() {
    assert_eq!(notes_to_markdown(&change(), &diff(), &notes()), GOLDEN);
}

#[test]
fn must_pass_8_notes_export_added_line_is_anchored_at_its_new_side_line_number() {
    let md = notes_to_markdown(&change(), &diff(), &only(&notes().notes[2]));
    assert!(md.contains("### `src/app.ts:11`\n\n```diff\n+send(a, retry);\n```\n\nWhy not a constant?\n"), "{md}");
    assert!(!md.contains("(old)"));
}

#[test]
fn must_pass_8_notes_export_deleted_line_is_anchored_at_its_old_line_number_marked_old() {
    let md = notes_to_markdown(&change(), &diff(), &only(&notes().notes[3]));
    assert!(md.contains("### `src/app.ts:11` (old)\n\n```diff\n-send(a);\n```\n"), "{md}");
}

#[test]
fn must_pass_8_notes_export_hunk_note_is_anchored_at_the_new_side_range_and_quotes_the_header() {
    let on_send = note("n5", |n| {
        n.scope = NoteScope::Hunk;
        n.body = "Whole hunk.".into();
    });
    let md = notes_to_markdown(&change(), &diff(), &only(&on_send));
    assert!(md.contains("### `src/app.ts:10-14`\n\n```diff\n@@ -10,4 +10,5 @@ function send()\n```\n\nWhole hunk.\n"), "{md}");
}

#[test]
fn gives_the_same_text_whatever_order_the_notes_are_stored_in_and_ends_with_one_newline() {
    let mut reversed = notes();
    reversed.notes.reverse();
    assert_eq!(notes_to_markdown(&change(), &diff(), &reversed), GOLDEN);
    assert!(GOLDEN.ends_with("Stale.\n") && !GOLDEN.ends_with("\n\n"));
}

#[test]
fn puts_a_hunk_note_before_the_notes_on_that_hunk_and_older_notes_first_on_the_same_line() {
    let list = vec![
        note("b", |n| {
            n.line_idx = Some(2);
            n.body = "second".into();
            n.created_at = "2026-11-18T11:00:00.000Z".into();
        }),
        note("a", |n| {
            n.line_idx = Some(2);
            n.body = "first".into();
        }),
        note("c", |n| {
            n.scope = NoteScope::Hunk;
            n.body = "hunk".into();
        }),
    ];
    let d = diff();
    let ordered = order_notes(&d, &list);
    let bodies: Vec<&str> = ordered.placed.iter().map(|p| p.note.body.as_str()).collect();
    assert_eq!(bodies, ["hunk", "first", "second"]);
}

#[test]
fn writes_the_count_line_and_says_so_when_there_are_no_notes() {
    assert_eq!(
        notes_to_markdown(&change(), &diff(), &NotesFile::default()),
        "# Review notes: nudge #12: Add retry to sender\n\n- Range: `aaaaaaa..bbbbbbb`\n- Notes: 0\n\nNo notes.\n"
    );
}

#[test]
fn leaves_the_title_out_of_the_first_line_when_the_change_has_none() {
    let untitled = ResolvedChange { title: "  ".into(), ..change() };
    let md = notes_to_markdown(&untitled, &diff(), &NotesFile::default());
    assert_eq!(md.lines().next(), Some("# Review notes: nudge #12"));
}

#[test]
fn anchors_a_hunk_note_in_a_deleted_file_at_the_old_range_and_a_one_line_hunk_at_one_number() {
    let gone = hunk("h9", "--", 7);
    let one = hunk("h8", "+", 3);
    let on = |path: &str| {
        note("x", |n| {
            n.path = path.into();
            n.scope = NoteScope::Hunk;
        })
    };
    assert_eq!(anchor_text(&note_anchor(&on("src/gone.ts"), Some(&gone))), "src/gone.ts:7-8 (old)");
    assert_eq!(anchor_text(&note_anchor(&on("src/one.ts"), Some(&one))), "src/one.ts:3");
}

#[test]
fn falls_back_to_what_the_note_stored_when_its_hunk_is_gone() {
    let stored_old = note("x", |n| {
        n.path = "src/old.ts".into();
        n.old_no = Some(7);
    });
    assert_eq!(anchor_text(&note_anchor(&stored_old, None)), "src/old.ts:7 (old)");
    let nothing = note("y", |n| n.path = "src/old.ts".into());
    assert_eq!(anchor_text(&note_anchor(&nothing, None)), "src/old.ts");
    assert_eq!(note_quote(&note("z", |n| n.quote = Some("+kept".into())), None), Some("+kept".to_string()));
    assert_eq!(note_quote(&note("w", |n| n.scope = NoteScope::Hunk), None), None);
}

#[test]
fn uses_a_longer_fence_when_the_quoted_line_holds_backticks_and_a_wider_code_span_for_such_a_path() {
    let ticks = Hunk {
        id: "h3".into(),
        lines: vec![line(Marker::Add, "const fence = \"```\";", None, Some(1))],
        ..helper()
    };
    let odd = DiffIndex { files: vec![file("docs/a`b.md", vec![ticks], FileStatus::Added)], ..diff() };
    let md = notes_to_markdown(
        &change(),
        &odd,
        &NotesFile {
            notes: vec![note("n", |n| {
                n.hunk_id = "h3".into();
                n.path = "docs/a`b.md".into();
                n.line_idx = Some(0);
                n.new_no = Some(1);
                n.body = "Careful.".into();
            })],
            ..NotesFile::default()
        },
    );
    assert!(md.contains("## `` docs/a`b.md ``\n"), "{md}");
    assert!(md.contains("### `` docs/a`b.md:1 ``\n"), "{md}");
    assert!(md.contains("````diff\n+const fence = \"```\";\n````\n"), "{md}");
}

#[test]
fn a_selection_is_anchored_at_the_new_side_range_or_the_old_one_when_it_holds_only_removed_lines() {
    let on = |start: u32, end: Option<u32>| {
        note("x", |n| {
            n.line_idx = Some(start);
            n.line_end = end;
        })
    };
    let h = send();
    // Removed then added: the new side's numbers are the range (a lone one is not written as a range).
    assert_eq!(anchor_text(&note_anchor(&on(1, Some(2)), Some(&h))), "src/app.ts:11");
    // Context, removed, added, added: the new side runs 10 to 12.
    assert_eq!(anchor_text(&note_anchor(&on(0, Some(3)), Some(&h))), "src/app.ts:10-12");
    // A hunk of removed lines only has no new numbers: the old side, marked.
    let gone = hunk("h9", "---", 7);
    assert_eq!(anchor_text(&note_anchor(&on(0, Some(2)), Some(&gone))), "src/app.ts:7-9 (old)");
    // An end past the hunk is held to its last line; an end that is not after the start is no selection.
    assert_eq!(anchor_text(&note_anchor(&on(4, Some(99)), Some(&h))), "src/app.ts:13-14");
    assert_eq!(anchor_text(&note_anchor(&on(3, Some(3)), Some(&h))), "src/app.ts:12");
    // Its hunk gone, only what the note stored is left, and the quote with it.
    let stored = note("y", |n| {
        n.line_idx = Some(3);
        n.line_end = Some(4);
        n.new_no = Some(12);
        n.quote = Some("+log(a);".into());
    });
    assert_eq!(anchor_text(&note_anchor(&stored, None)), "src/app.ts:12");
    assert_eq!(note_quote(&stored, None), Some("+log(a);".to_string()));
    assert_eq!(note_quote(&on(2, Some(4)), Some(&h)), Some("+send(a, retry);\n+log(a);\n }".to_string()));
}

// ---- look-closely steps --------------------------------------------------------------------------------------------------

fn looks() -> Vec<rundr_explain::coverage::LookEntry> {
    let entry = |step: usize, title: &str, place: &str, reason: &str, done: bool| rundr_explain::coverage::LookEntry {
        step,
        title: title.into(),
        place: place.into(),
        places: vec![place.into()],
        notes: vec![],
        reason: reason.into(),
        done,
    };
    vec![
        entry(0, "Retry the send", "src/app.ts:11-12", "The retry count is a contract others rely on.", true),
        entry(2, "Wait\nbetween  tries", "src/util/retry_helper.ts:1-2", "Ten seconds is hard-coded.\nNothing says why.", false),
    ]
}

#[test]
fn the_export_lists_the_look_closely_steps_under_the_header_with_their_lines_reason_and_whether_they_are_done() {
    let md = rundr_explain::notes::notes_to_markdown_with_looks(&change(), &diff(), &NotesFile::default(), &looks());
    assert_eq!(
        md,
        "# Review notes: nudge #12: Add retry to sender\n\n- Range: `aaaaaaa..bbbbbbb`\n- Notes: 0\n\n## Look closely\n\n1 of 2 done.\n\n\
         - [x] **Retry the send** (`src/app.ts:11-12`, done): The retry count is a contract others rely on.\n\
         - [ ] **Wait between tries** (`src/util/retry_helper.ts:1-2`, not done): Ten seconds is hard-coded. Nothing says why.\n\nNo notes.\n"
    );
}

#[test]
fn the_look_closely_list_comes_before_the_notes_and_leaves_them_as_they_are() {
    let with = rundr_explain::notes::notes_to_markdown_with_looks(&change(), &diff(), &notes(), &looks());
    let (head, rest) = with.split_once("\n\n## `").expect("the first file's section");
    assert!(head.contains("## Look closely") && head.find("- Notes: ").unwrap() < head.find("## Look closely").unwrap());
    assert_eq!(format!("{}\n\n## `{rest}", head.split_once("\n\n## Look closely").unwrap().0), notes_to_markdown(&change(), &diff(), &notes()), "everything but the list is the plain export");
    assert_eq!(notes_to_markdown(&change(), &diff(), &notes()), rundr_explain::notes::notes_to_markdown_with_looks(&change(), &diff(), &notes(), &[]), "no looks, no section");
}

#[test]
fn the_export_shows_every_excerpt_of_a_look_step_and_its_lettered_notes_under_it() {
    use rundr_explain::coverage::{LookEntry, LookNote};
    let note = |letter: char, place: &str, title: &str, body: &str| LookNote { letter, place: place.into(), title: title.into(), body: body.into() };
    let two = LookEntry {
        step: 1,
        title: "The cap\nand its caller".into(),
        place: "src/app.ts:11-12".into(),
        places: vec!["src/app.ts:11-12".into(), "src/util/retry_helper.ts:1-2".into()],
        notes: vec![
            note('A', "src/app.ts:12", "Off by one?", "It allows five tries,\nnot four."),
            note('B', "src/util/retry_helper.ts:2 (old)", "The old wait", "Ten seconds, fixed."),
            note('C', "src/util/retry_helper.ts:1", "Name", "Says nothing."),
        ],
        reason: "Callers relied on endless retries.".into(),
        done: false,
    };
    let one = LookEntry { step: 2, title: "After".into(), place: "src/app.ts:14".into(), places: vec!["src/app.ts:14".into()], notes: vec![], reason: "Plain.".into(), done: true };
    let md = rundr_explain::notes::notes_to_markdown_with_looks(&change(), &diff(), &NotesFile::default(), &[two, one]);
    assert_eq!(
        md,
        "# Review notes: nudge #12: Add retry to sender\n\n- Range: `aaaaaaa..bbbbbbb`\n- Notes: 0\n\n## Look closely\n\n1 of 2 done.\n\n\
         - [ ] **The cap and its caller** (`src/app.ts:11-12`, `src/util/retry_helper.ts:1-2`, not done): Callers relied on endless retries.\n\
         \x20 - **A** `src/app.ts:12`: Off by one?: It allows five tries, not four.\n\
         \x20 - **B** `src/util/retry_helper.ts:2 (old)`: The old wait: Ten seconds, fixed.\n\
         \x20 - **C** `src/util/retry_helper.ts:1`: Name: Says nothing.\n\
         - [x] **After** (`src/app.ts:14`, done): Plain.\n\nNo notes.\n"
    );
}

// ---- notes written while reading one commit -------------------------------------------------------------------------------

fn commit_note(sha_digit: char, mapped: bool, note: Note) -> CommitNote {
    CommitNote { commit: sha_digit.to_string().repeat(40), mapped, note }
}

/// A note of a commit's view: one that moved to the range's diff (`mapped`), and three that stay as stored on the commit's own diff.
fn commit_notes() -> Vec<CommitNote> {
    vec![
        commit_note('d', false, note("u1", |n| {
            n.hunk_id = "commit-hunk".into();
            n.path = "src/util/retry_helper.ts".into();
            n.line_idx = Some(1);
            n.new_no = Some(7);
            n.quote = Some("+export const wait = 7;".into());
            n.body = "Only seen in the commit.".into();
        })),
        // Moved to the range's diff: `src/app.ts` hunk h1, line index 2, written an hour after n1 which is on the same line.
        commit_note('c', true, note("m1", |n| {
            n.line_idx = Some(2);
            n.new_no = Some(11);
            n.quote = Some("+send(a, retry);".into());
            n.body = "From the commit view.".into();
            n.created_at = "2026-11-18T11:00:00.000Z".into();
        })),
        commit_note('c', false, note("u2", |n| {
            n.hunk_id = "other-hunk".into();
            n.path = "src/zeta.ts".into();
            n.scope = NoteScope::Hunk;
            n.quote = Some("@@ -3,0 +3,2 @@".into());
            n.body = "The hunk is gone from the range.".into();
        })),
        commit_note('d', false, note("u3", |n| {
            n.hunk_id = "commit-hunk-2".into();
            n.path = "src/app.ts".into();
            n.line_idx = Some(4);
            n.new_no = Some(20);
            n.quote = Some("+let x = 1;".into());
            n.body = "Older than the rest.".into();
        })),
    ]
}

const GOLDEN_COMMITS: &str = "# Review notes: nudge #12: Add retry to sender

- Range: `aaaaaaa..bbbbbbb`
- Notes: 9

## `src/app.ts`

### `src/app.ts:11` (old)

```diff
-send(a);
```

This call had no retry.
Good to see it go.

### `src/app.ts:11`

```diff
+send(a, retry);
```

Why not a constant?

### `src/app.ts:11` (commit ccccccc)

```diff
+send(a, retry);
```

From the commit view.

### `src/app.ts:12-13`

```diff
+log(a);
 }
```

Both lines want the constant.

## `src/util/retry_helper.ts`

### `src/util/retry_helper.ts:1-2`

```diff
@@ -0,0 +1,2 @@
```

Needs a test.

## By commit

### `src/app.ts:20` (commit ddddddd)

```diff
+let x = 1;
```

Older than the rest.

### `src/util/retry_helper.ts:7` (commit ddddddd)

```diff
+export const wait = 7;
```

Only seen in the commit.

### `src/zeta.ts` (commit ccccccc)

```diff
@@ -3,0 +3,2 @@
```

The hunk is gone from the range.

## Unanchored

### `src/old.ts:42`

```diff
+removed later
```

Stale.
";

#[test]
fn the_export_places_a_mapped_commit_note_among_the_others_and_lists_the_rest_by_commit_before_unanchored() {
    let md = notes_to_markdown_with_commits(&change(), &diff(), &notes(), &[], &commit_notes());
    assert_eq!(md, GOLDEN_COMMITS);
}

#[test]
fn with_no_commit_notes_the_export_is_the_old_one_byte_for_byte() {
    assert_eq!(notes_to_markdown_with_commits(&change(), &diff(), &notes(), &[], &[]), GOLDEN);
    assert_eq!(notes_to_markdown_with_commits(&change(), &diff(), &notes(), &looks(), &[]), rundr_explain::notes::notes_to_markdown_with_looks(&change(), &diff(), &notes(), &looks()));
}

#[test]
fn commit_notes_alone_are_counted_and_do_not_say_no_notes() {
    let md = notes_to_markdown_with_commits(&change(), &diff(), &NotesFile::default(), &[], &commit_notes()[2..3]);
    assert!(md.contains("- Notes: 1\n"), "{md}");
    assert!(!md.contains("No notes."), "{md}");
    assert!(md.contains("## By commit\n\n### `src/zeta.ts` (commit ccccccc)\n"), "{md}");
    assert!(!md.contains("\n## `"), "no file section for a note that is not on the range's diff");
}

#[test]
fn an_old_anchor_puts_the_commit_after_the_old_marker() {
    let on_removed = commit_note('c', true, note("m2", |n| {
        n.line_idx = Some(1);
        n.old_no = Some(11);
        n.quote = Some("-send(a);".into());
        n.body = "Removed in the commit.".into();
    }));
    let md = notes_to_markdown_with_commits(&change(), &diff(), &NotesFile::default(), &[], &[on_removed]);
    assert!(md.contains("### `src/app.ts:11` (old) (commit ccccccc)\n\n```diff\n-send(a);\n```\n\nRemoved in the commit.\n"), "{md}");
}

#[test]
fn the_notes_of_one_commit_are_listed_by_path_then_line_then_age_whatever_order_they_come_in() {
    let make = |id: &str, path: &str, line: u32, at: &str| {
        commit_note('e', false, note(id, |n| {
            n.hunk_id = "x".into();
            n.path = path.into();
            n.line_idx = Some(0);
            n.new_no = Some(line);
            n.quote = Some(format!("+{id}"));
            n.created_at = at.into();
        }))
    };
    let forward = vec![make("a", "b.ts", 3, "2026-11-18T10:00:00.000Z"), make("b", "a.ts", 9, "2026-11-18T10:00:00.000Z"), make("c", "a.ts", 2, "2026-11-18T12:00:00.000Z"), make("d", "a.ts", 2, "2026-11-18T09:00:00.000Z")];
    let mut backward = forward.clone();
    backward.reverse();
    let md = notes_to_markdown_with_commits(&change(), &diff(), &NotesFile::default(), &[], &forward);
    let order: Vec<&str> = md.lines().filter_map(|l| l.strip_prefix("### `")).collect();
    assert_eq!(order, vec!["a.ts:2` (commit eeeeeee)", "a.ts:2` (commit eeeeeee)", "a.ts:9` (commit eeeeeee)", "b.ts:3` (commit eeeeeee)"]);
    let quotes: Vec<&str> = md.lines().filter_map(|l| l.strip_prefix('+')).collect();
    assert_eq!(quotes, vec!["d", "c", "b", "a"], "the older of the two on a.ts:2 first");
    assert_eq!(md, notes_to_markdown_with_commits(&change(), &diff(), &NotesFile::default(), &[], &backward), "the same text whatever the order");
}

#[test]
fn two_commits_keep_the_order_they_were_given_in() {
    let one = |digit: char, id: &str| commit_note(digit, false, note(id, |n| n.path = format!("{id}.ts")));
    let md = notes_to_markdown_with_commits(&change(), &diff(), &NotesFile::default(), &[], &[one('f', "z"), one('a', "a"), one('f', "b")]);
    let order: Vec<&str> = md.lines().filter_map(|l| l.strip_prefix("### `")).collect();
    assert_eq!(order, vec!["b.ts` (commit fffffff)", "z.ts` (commit fffffff)", "a.ts` (commit aaaaaaa)"]);
}
