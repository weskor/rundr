//! What the page is told when the engine's board files are missing, too big, newer than this window or do not read: a file that is not there is no board, one that does not read never turns a
//! board the page has into an empty one, and one row this window cannot read never takes the other rows with it.

use super::*;
use rundr_board::{Places, Snapshot};

const ALL: [bool; 2] = [true, true];

fn written(engine: &Path, snapshot: &Snapshot, places: Option<&Places>) {
    let dir = dir(engine);
    std::fs::create_dir_all(&dir).expect("the board's folder");
    snapshot_file::write(&dir, snapshot).expect("the snapshot is written");
    if let Some(places) = places {
        places_file::write(&dir, places).expect("the places are written");
    }
}

fn put(engine: &Path, file: &str, text: &str) {
    std::fs::create_dir_all(dir(engine)).expect("the board's folder");
    std::fs::write(dir(engine).join(file), text).expect("a file");
}

#[test]
fn files_that_are_not_there_are_no_board_and_no_error() {
    let engine = tempfile::tempdir().expect("a folder");
    assert_eq!(read(engine.path(), &BoardFiles::default(), ALL), BoardFiles::default());
    assert_eq!(sigs(engine.path()), [None, None]);
}

#[test]
fn a_snapshot_that_does_not_read_keeps_the_board_the_page_has_and_says_why() {
    let engine = tempfile::tempdir().expect("a folder");
    let snapshot = Snapshot { cursor: "3".to_owned(), at: 7, tasks: Vec::new(), omitted: 0 };
    let places = Places { at: 7, places: Vec::new() };
    written(engine.path(), &snapshot, Some(&places));
    let first = read(engine.path(), &BoardFiles::default(), ALL);
    assert_eq!((first.snapshot.as_deref(), first.places.as_deref(), first.error()), (Some(&snapshot), Some(&places), None));
    assert_ne!(sigs(engine.path()), [None, None]);
    put(engine.path(), snapshot_file::FILE, "{ not json");
    let after = read(engine.path(), &first, ALL);
    assert_eq!(after.snapshot.as_deref(), Some(&snapshot), "what was read stays");
    assert_eq!(after.places.as_deref(), Some(&places));
    assert!(after.error().is_some_and(|e| e.contains(snapshot_file::FILE)), "the error names the file: {:?}", after.error());
}

#[test]
fn a_file_the_engine_removed_is_gone_from_the_page() {
    let engine = tempfile::tempdir().expect("a folder");
    written(engine.path(), &Snapshot { cursor: String::new(), at: 1, tasks: Vec::new(), omitted: 0 }, Some(&Places::default()));
    let first = read(engine.path(), &BoardFiles::default(), ALL);
    std::fs::remove_file(dir(engine.path()).join(places_file::FILE)).expect("removed");
    let after = read(engine.path(), &first, ALL);
    assert!(after.snapshot.is_some() && after.places.is_none() && after.error().is_none());
}

const NEWER: &str = r#"{"cursor":"3","at":5,"tasks":[
  {"id":"1","title":"first","state":"ready","owner":{"id":"local:user:wes","name":"wes","kind":"person"}},
  {"id":"2","title":"a state a newer rundr wrote","state":"review","owner":{"id":"local:user:wes","name":"wes","kind":"person"}},
  {"id":"3","title":"no owner","state":"ready"},
  {"id":"4","title":"last","state":"claimed","owner":{"id":"local:user:wes","name":"wes","kind":"person"}}
]}"#;

#[test]
fn a_row_a_newer_engine_wrote_is_counted_and_the_other_rows_are_shown() {
    let engine = tempfile::tempdir().expect("a folder");
    put(engine.path(), snapshot_file::FILE, NEWER);
    let files = read(engine.path(), &BoardFiles::default(), ALL);
    let ids: Vec<&str> = files.snapshot.as_ref().expect("a snapshot").tasks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["1", "4"], "the rows that read, in order");
    let (count, why) = files.unread_tasks().expect("two rows did not read");
    assert_eq!(count, 2);
    assert!(why.contains("review"), "the first reason names the state: {why:?}");
    assert_eq!(files.error(), None, "the file read; some of its rows did not");
}

#[test]
fn a_place_that_does_not_read_is_left_out() {
    let engine = tempfile::tempdir().expect("a folder");
    put(engine.path(), places_file::FILE, r#"{"at":1,"places":[{"task":"1","folder":"/a","files":2},{"task":"2","files":"many"},{"task":"3","folder":"/c"}]}"#);
    let files = read(engine.path(), &BoardFiles::default(), ALL);
    let tasks: Vec<&str> = files.places.as_ref().expect("places").places.iter().map(|p| p.task.as_str()).collect();
    assert_eq!(tasks, ["1", "3"]);
    assert_eq!(files.places_trouble.unread, 1);
}

#[test]
fn a_file_over_the_limit_is_not_read_and_says_so_plainly() {
    let engine = tempfile::tempdir().expect("a folder");
    let snapshot = Snapshot { cursor: "1".to_owned(), at: 1, tasks: Vec::new(), omitted: 0 };
    written(engine.path(), &snapshot, None);
    let first = read(engine.path(), &BoardFiles::default(), ALL);
    let big = format!("{{\"tasks\":[],\"pad\":\"{}\"}}", "x".repeat(MAX_BYTES as usize));
    put(engine.path(), snapshot_file::FILE, &big);
    let after = read(engine.path(), &first, ALL);
    assert_eq!(after.snapshot.as_deref(), Some(&snapshot), "what was read stays");
    assert!(after.error().is_some_and(|e| e.contains("8 MiB")), "{:?}", after.error());
}

#[test]
fn only_the_file_that_moved_is_read() {
    let engine = tempfile::tempdir().expect("a folder");
    let snapshot = Snapshot { cursor: "1".to_owned(), at: 1, tasks: Vec::new(), omitted: 0 };
    written(engine.path(), &snapshot, Some(&Places { at: 1, places: Vec::new() }));
    let first = read(engine.path(), &BoardFiles::default(), ALL);
    let seen = sigs(engine.path());
    put(engine.path(), places_file::FILE, "{ torn");
    let now = sigs(engine.path());
    assert_eq!(moved(&seen, &now), [false, true]);
    let after = read(engine.path(), &first, [false, false]);
    assert_eq!(after, first, "nothing moved, nothing was read");
    let after = read(engine.path(), &first, [false, true]);
    assert!(Arc::ptr_eq(after.snapshot.as_ref().expect("kept"), first.snapshot.as_ref().expect("read")), "the snapshot is shared, not read again or copied");
    assert!(after.error().is_some_and(|e| e.contains(places_file::FILE)));
}
