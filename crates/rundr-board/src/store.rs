//! The log on disk: `board.jsonl` in the board's folder, one event per line. An event's id is its line's number, so a line is never dropped from the middle: a bad line there is an error.
//! A torn last line (the process died while writing it) is dropped, with a note, and `open` cuts it off the file so the next append starts on a line of its own. One process writes: `Log::open`
//! holds the file's lock as long as the `Log` lives. Reading (`read`, `Read::since`) takes none.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

use crate::event::{Event, Id};
use crate::fsutil;

pub const FILE: &str = "board.jsonl";

/// What a read found.
pub struct Read {
    pub events: Vec<Event>,
    /// Where the good lines end, in bytes.
    pub good_len: usize,
    /// What was dropped, in words (empty when the file is whole).
    pub notes: Vec<String>,
}

pub fn parse(bytes: &[u8]) -> io::Result<Read> {
    let mut events = Vec::new();
    let mut notes = Vec::new();
    let mut good_len = 0;
    let mut offset = 0;
    let mut lines = bytes.split_inclusive(|b| *b == b'\n').peekable();
    let mut number = 0;
    while let Some(line) = lines.next() {
        number += 1;
        let terminated = line.ends_with(b"\n");
        let body = if terminated { &line[..line.len() - 1] } else { line };
        match serde_json::from_slice::<Event>(body) {
            Ok(e) if terminated => {
                events.push(e);
                good_len = offset + line.len();
            }
            Ok(_) | Err(_) if lines.peek().is_none() => {
                notes.push(format!("{FILE}: line {number} is torn (the last write did not finish); it was dropped"));
            }
            Ok(_) => unreachable!("an unterminated line is the last"),
            Err(e) => return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{FILE}: line {number} is not an event ({e}); the ids after it would shift, so the log is not read"))),
        }
        offset += line.len();
    }
    Ok(Read { events, good_len, notes })
}

impl Read {
    /// The events after `cursor` (a `Board::cursor`: how many events have been folded), each with its id, its position. A cursor past the end gives none.
    pub fn since(&self, cursor: &str) -> io::Result<Vec<(Id, Event)>> {
        let done: usize = cursor.parse().map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, format!("{cursor:?} is not a cursor of the board's log: take one from `Board::cursor` or a snapshot.")))?;
        Ok(self.events.iter().enumerate().skip(done).map(|(i, e)| ((i + 1).to_string(), e.clone())).collect())
    }
}

/// Reads a board's log without touching it (a window's or a test's read): a torn last line is dropped with a note.
pub fn read(dir: &Path) -> io::Result<Read> {
    match fs::read(dir.join(FILE)) {
        Ok(bytes) => parse(&bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Read { events: vec![], good_len: 0, notes: vec![] }),
        Err(e) => Err(e),
    }
}

/// Where a log's bytes go: the file, or in a test a file that fails.
pub(crate) trait Disk: Send {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()>;
    fn sync(&mut self) -> io::Result<()>;
    fn truncate(&mut self, len: u64) -> io::Result<()>;
}

impl Disk for File {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        io::Write::write_all(self, bytes)?;
        io::Write::flush(self)
    }

    fn sync(&mut self) -> io::Result<()> {
        self.sync_data()
    }

    fn truncate(&mut self, len: u64) -> io::Result<()> {
        self.set_len(len)?;
        self.sync_all()
    }
}

/// The engine's open log: the one writer, for as long as it lives.
pub struct Log {
    disk: Box<dyn Disk>,
    path: PathBuf,
    notes: Vec<String>,
    /// Bytes of whole lines on disk: where a failed append cuts the file back to.
    len: u64,
}

impl Log {
    /// Opens (and makes) the folder's log, takes its lock, and cuts a torn last line off it; `read` then gives the events. Fails when another process has the log open.
    pub fn open(dir: &Path) -> io::Result<Log> {
        Log::open_with(dir, |file| Box::new(file))
    }

    pub(crate) fn open_with(dir: &Path, disk: impl FnOnce(File) -> Box<dyn Disk>) -> io::Result<Log> {
        let existed = dir.join(FILE).exists();
        fs::create_dir_all(dir)?;
        let path = dir.join(FILE);
        let file = fsutil::private().create(true).read(true).append(true).open(&path)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(io::Error::new(io::ErrorKind::WouldBlock, format!("another rundr engine has the board in {} open: stop it first, or use that one.", dir.display())));
            }
            Err(TryLockError::Error(e)) => return Err(e),
        }
        let bytes = fs::read(&path)?;
        let found = parse(&bytes)?;
        let mut disk = disk(file);
        if !found.notes.is_empty() {
            disk.truncate(found.good_len as u64)?;
        }
        if !existed {
            fsutil::sync_dir(dir)?;
        }
        Ok(Log { disk, path, notes: found.notes, len: found.good_len as u64 })
    }

    /// What `open` dropped.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Every event, in order.
    pub fn read(&self) -> io::Result<Vec<Event>> {
        Ok(parse(&fs::read(&self.path)?)?.events)
    }

    /// The events after `cursor` with their ids: what a feed that follows the log reads next.
    pub fn since(&self, cursor: &str) -> io::Result<Vec<(Id, Event)>> {
        parse(&fs::read(&self.path)?)?.since(cursor)
    }

    /// One line each, written in one call and on disk when it returns. On any failure the file is cut back to what it was before the call (and synced), so no half line stays and the board is
    /// not ahead of its log: the caller has folded nothing yet.
    pub fn append(&mut self, events: &[Event]) -> io::Result<()> {
        if events.is_empty() {
            return Ok(());
        }
        let mut buf = Vec::new();
        for e in events {
            serde_json::to_writer(&mut buf, e).map_err(io::Error::other)?;
            buf.push(b'\n');
        }
        let written = self.disk.write_all(&buf).and_then(|()| self.disk.sync());
        match written {
            Ok(()) => {
                self.len += buf.len() as u64;
                Ok(())
            }
            Err(e) => {
                self.disk.truncate(self.len).map_err(|cut| io::Error::new(cut.kind(), format!("{e}; and the log could not be cut back to its last whole line ({cut}): restart the engine, which cuts a torn line on open")))?;
                Err(e)
            }
        }
    }
}
