//! The log file and the snapshot file: what a crash leaves, and what is on disk when a call returns. And the one secret: a claim's token is in no file.

use std::fs::{self, File};
use std::io;

use rundr_testkit::tmp::Tmp;

use crate::store::{self, Disk, Log};
use crate::{Actor, Board, Command, Event, Overlap, Place, Places, Reply, places_file, snapshot_file};

fn events() -> (Board, Vec<Event>) {
    let mut b = Board::new();
    let (_, mut log) = b.apply(Command::TaskCreate { channel: "work".into(), text: "one".into(), labels: Default::default(), needs: vec![], assign: None, client_id: None }, &Actor::person("julian"), 10).unwrap();
    let (_, more) = b.apply(Command::Claim { id: "1".into(), lease_ms: None, token: "the-secret-token".into() }, &Actor::agent("julian", "claude", None), 20).unwrap();
    log.extend(more);
    (b, log)
}

#[test]
fn an_append_is_on_disk_when_it_returns() {
    let dir = Tmp::new("board-append");
    let (_, log) = events();
    let mut f = Log::open(&dir).unwrap();
    f.append(&log).unwrap();
    // read through another path, with the writer still open
    let read = store::read(&dir).unwrap();
    assert_eq!(read.events, log);
    assert!(read.notes.is_empty());
    assert_eq!(fs::read_to_string(dir.join(store::FILE)).unwrap().lines().count(), log.len());
    assert_eq!(f.read().unwrap(), log);
}

#[test]
fn a_torn_last_line_is_dropped_with_a_note_and_the_log_goes_on() {
    let dir = Tmp::new("board-torn");
    let (board, log) = events();
    let mut f = Log::open(&dir).unwrap();
    f.append(&log).unwrap();
    drop(f);
    let path = dir.join(store::FILE);
    let mut bytes = fs::read(&path).unwrap();
    bytes.extend_from_slice(b"{\"type\":\"task.rele");
    fs::write(&path, &bytes).unwrap();
    // a reader sees the whole events and a note, and changes nothing
    let read = store::read(&dir).unwrap();
    assert_eq!((read.events.len(), read.notes.len()), (log.len(), 1));
    assert_eq!(fs::read(&path).unwrap(), bytes);
    // the writer cuts it off, so the next append starts on a line of its own
    let mut f = Log::open(&dir).unwrap();
    assert_eq!(f.notes().len(), 1);
    let mut board = board;
    let (_, more) = board.apply(Command::Reply { id: "1".into(), text: "after the crash".into(), client_id: None }, &Actor::person("julian"), 30).unwrap();
    f.append(&more).unwrap();
    let all = f.read().unwrap();
    assert_eq!(all.len(), log.len() + 1);
    assert!(store::read(&dir).unwrap().notes.is_empty());
    assert_eq!(Board::replay(all).thread("1").unwrap().replies.len(), 1);
}

#[test]
fn a_bad_line_in_the_middle_is_an_error_not_a_shift_of_every_id() {
    let dir = Tmp::new("board-bad");
    let (_, log) = events();
    let mut f = Log::open(&dir).unwrap();
    f.append(&log).unwrap();
    let path = dir.join(store::FILE);
    let text = fs::read_to_string(&path).unwrap();
    let mut lines: Vec<&str> = text.lines().collect();
    lines.insert(1, "not json");
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    assert!(store::read(&dir).is_err());
    assert!(Log::open(&dir).is_err());
}

#[test]
fn no_file_holds_a_claims_token() {
    let dir = Tmp::new("board-secret");
    let (board, log) = events();
    let mut f = Log::open(&dir).unwrap();
    f.append(&log).unwrap();
    snapshot_file::write(&dir, &board.snapshot(30)).unwrap();
    for entry in fs::read_dir(&*dir).unwrap() {
        let text = fs::read_to_string(entry.unwrap().path()).unwrap();
        assert!(!text.contains("the-secret-token"));
    }
    // the answer to the claim is the one place it is seen
    let mut b = Board::new();
    let a = Actor::person("julian");
    b.apply(Command::TaskCreate { channel: "work".into(), text: "one".into(), labels: Default::default(), needs: vec![], assign: None, client_id: None }, &a, 1).unwrap();
    let (reply, _) = b.apply(Command::Claim { id: "1".into(), lease_ms: None, token: "tok".into() }, &a, 2).unwrap();
    assert!(matches!(reply, Reply::Claim { claim, .. } if claim.token == "tok"));
}

#[test]
fn a_snapshot_is_written_whole_and_read_back() {
    let dir = Tmp::new("board-snapshot");
    assert!(snapshot_file::read(&dir).unwrap().is_none());
    let (board, _) = events();
    let snap = board.snapshot(99);
    snapshot_file::write(&dir, &snap).unwrap();
    snapshot_file::write(&dir, &snap).unwrap();
    assert_eq!(snapshot_file::read(&dir).unwrap(), Some(snap));
    let names: Vec<_> = fs::read_dir(&*dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(names, [snapshot_file::FILE], "no temporary file is left");
    fs::write(dir.join(snapshot_file::FILE), b"{\"cursor\": ").unwrap();
    let err = snapshot_file::read(&dir).unwrap_err();
    assert!(err.to_string().contains(snapshot_file::FILE), "a snapshot that does not read says so, and which: {err}");
}

/// A disk that takes `budget` bytes and then fails, as a full disk does mid-write.
struct Filling {
    file: File,
    budget: usize,
}

impl Disk for Filling {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let n = bytes.len().min(self.budget);
        Disk::write_all(&mut self.file, &bytes[..n])?;
        if n < bytes.len() { Err(io::Error::other("no space left on device")) } else { Ok(()) }
    }

    fn sync(&mut self) -> io::Result<()> {
        self.file.sync_data()
    }

    fn truncate(&mut self, len: u64) -> io::Result<()> {
        self.file.set_len(len)
    }
}

#[test]
fn a_failed_append_leaves_no_half_line_and_the_log_goes_on() {
    let dir = Tmp::new("board-full");
    let (mut board, log) = events();
    let mut f = Log::open(&dir).unwrap();
    f.append(&log[..1]).unwrap();
    drop(f);
    // the disk fills after the first line of the next append and half of its second
    let mut f = Log::open_with(&dir, |file| Box::new(Filling { file, budget: 150 })).unwrap();
    let err = f.append(&log[1..]).unwrap_err();
    assert!(err.to_string().contains("no space"), "{err}");
    assert_eq!(store::read(&dir).unwrap().events, &log[..1], "the file is what it was before the call, with no half line");
    assert!(store::read(&dir).unwrap().notes.is_empty());
    drop(f);
    // and the next append lands on a line of its own
    let mut f = Log::open_with(&dir, |file| Box::new(Filling { file, budget: usize::MAX })).unwrap();
    f.append(&log[1..]).unwrap();
    assert_eq!(f.read().unwrap(), log);
    let (_, more) = board.apply(Command::Reply { id: "1".into(), text: "later".into(), client_id: None }, &Actor::person("julian"), 40).unwrap();
    f.append(&more).unwrap();
    assert_eq!(Board::replay(f.read().unwrap()), board);
}

#[test]
fn one_process_writes_and_others_read() {
    let dir = Tmp::new("board-lock");
    let (_, log) = events();
    let mut first = Log::open(&dir).unwrap();
    first.append(&log).unwrap();
    let err = Log::open(&dir).err().expect("a second writer is refused");
    assert!(err.to_string().contains("another rundr engine"), "{err}");
    // reading takes no lock
    assert_eq!(store::read(&dir).unwrap().events, log);
    drop(first);
    Log::open(&dir).unwrap();
}

#[test]
fn a_feed_reads_what_comes_after_its_cursor() {
    let dir = Tmp::new("board-since");
    let (board, log) = events();
    let mut f = Log::open(&dir).unwrap();
    assert!(f.since("0").unwrap().is_empty());
    f.append(&log[..1]).unwrap();
    let cursor = Board::replay(f.read().unwrap()).cursor();
    f.append(&log[1..]).unwrap();
    let after = f.since(&cursor).unwrap();
    assert_eq!(after.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["2", "3"]);
    assert_eq!(after.into_iter().map(|(_, e)| e).collect::<Vec<_>>(), &log[1..]);
    assert_eq!(f.since(&board.cursor()).unwrap(), vec![]);
    assert!(f.since("soon").is_err());
}

#[test]
fn an_event_this_build_does_not_know_keeps_its_position() {
    let dir = Tmp::new("board-unknown");
    let (board, log) = events();
    let mut f = Log::open(&dir).unwrap();
    f.append(&log[..1]).unwrap();
    drop(f);
    // a newer build wrote an event of a type this one lacks, between the task's two facts
    let path = dir.join(store::FILE);
    let mut text = fs::read_to_string(&path).unwrap();
    text += "{\"type\":\"task.teleported\",\"at\":5,\"id\":\"1\"}\n";
    fs::write(&path, text).unwrap();
    let mut f = Log::open(&dir).unwrap();
    f.append(&log[1..]).unwrap();
    let read = f.read().unwrap();
    assert_eq!(read.len(), log.len() + 1);
    let replayed = Board::replay(read);
    assert_eq!(replayed.cursor(), "4", "the unknown event is a position");
    // the later facts still apply: the claim of the task is there
    assert_eq!(replayed.snapshot(30).tasks[0].holder, board.snapshot(30).tasks[0].holder);
}

#[test]
fn a_snapshot_from_another_version_reads_with_what_it_lacks_defaulted() {
    let dir = Tmp::new("board-compat");
    let older = r#"{"cursor":"3","tasks":[{"id":"1","state":"ready","owner":{"id":"local:user:julian","name":"julian","kind":"person"},"added_later":[1]}]}"#;
    fs::write(dir.join(snapshot_file::FILE), older).unwrap();
    let snap = snapshot_file::read(&dir).unwrap().expect("a snapshot");
    assert_eq!((snap.cursor.as_str(), snap.tasks.len(), snap.tasks[0].needs.len(), snap.tasks[0].replies), ("3", 1, 0, 0));
}

#[test]
fn files_are_private_and_two_writers_in_one_process_do_not_share_a_temporary_name() {
    let dir = Tmp::new("board-private");
    let (board, log) = events();
    let mut f = Log::open(&dir).unwrap();
    f.append(&log).unwrap();
    let snap = board.snapshot(99);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                for _ in 0..20 {
                    snapshot_file::write(&dir, &snap).unwrap();
                }
            });
        }
    });
    assert_eq!(snapshot_file::read(&dir).unwrap(), Some(snap));
    places_file::write(&dir, &Places::default()).unwrap();
    let mut names: Vec<_> = fs::read_dir(&*dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names, [store::FILE, places_file::FILE, snapshot_file::FILE], "no temporary file is left");
    #[cfg(unix)]
    for name in names {
        let mode = std::os::unix::fs::PermissionsExt::mode(&fs::metadata(dir.join(&name)).unwrap().permissions());
        assert_eq!(mode & 0o077, 0, "{name} is readable by others: {mode:o}");
    }
}

#[test]
fn the_places_file_is_written_whole_and_read_back() {
    let dir = Tmp::new("board-places");
    assert!(places_file::read(&dir).unwrap().is_none());
    let places = Places {
        at: 7,
        places: vec![Place {
            task: "1".into(),
            folder: "/work/web".into(),
            branch: Some("fix".into()),
            base: "main".into(),
            files: 3,
            insertions: 10,
            deletions: 2,
            uncommitted: 1,
            more_untracked: true,
            at: 5,
            overlaps: vec![Overlap { task: "2".into(), files: vec!["a.rs".into()], more: 0 }],
        }],
    };
    places_file::write(&dir, &places).unwrap();
    assert_eq!(places_file::read(&dir).unwrap(), Some(places));
    fs::write(dir.join(places_file::FILE), r#"{"places":[{"task":"9"}]}"#).unwrap();
    let read = places_file::read(&dir).unwrap().unwrap();
    assert_eq!((read.at, read.places[0].task.as_str(), read.places[0].branch.clone(), read.places[0].overlaps.len()), (0, "9", None, 0));
}
