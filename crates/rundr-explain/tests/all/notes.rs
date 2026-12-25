//! Where a note sits in the diff: its anchor and the reading order of a list of notes.
use rundr_git::model::{DiffFile, DiffIndex, DiffLine, FileStatus, Hunk, Marker};
use rundr_explain::model::{Note, NoteScope};
use rundr_explain::notes::{anchor_text, note_anchor, order_notes};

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
        told: None,
    };
    f(&mut n);
    n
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
}

// ---- look-closely steps --------------------------------------------------------------------------------------------------
