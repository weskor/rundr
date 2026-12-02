//! The notes of a change: what `notes.json` holds, the rules for adding, editing and deleting one, and the saving of it.
//! A note sits on a line of a hunk, on a selection of its lines or on the whole hunk. Writing a note where one already
//! is edits that one, and saving a note empty deletes it. Like coverage the file is written through `rundr_explain::store`
//! (atomic), a moment after the last change, and at once when the view closes, the space is left or the app quits. Notes
//! stay in the session's folder on this computer. The one way they leave it is "Send review" (`super::send`, GitLab only, off unless
//! the setting allows it, after a preview and its confirm button), which stamps each note it sent with `posted` ([`Notes::mark_posted`]).
//!
//! [`Notes`] is a handle shared by every view of one session in this process (see [`super::shared`] and [`super::cover`], which has
//! the same rules for a failed write: it stays unsaved, is tried again, and is reported once for a run of failures).

use super::shared::Registry;
use rundr_explain::credit::CommitNote;
use rundr_explain::model::{DiffFile, Hunk, Note, NoteScope, NotesFile, PostMark, Sha};
use rundr_explain::store::{self, StoreError};
use std::cell::{Ref, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

/// How long after the last change the notes are written, in seconds.
pub const SAVE_AFTER: f64 = 0.15;

/// What a note is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Lines `start` to `end` (indices into the hunk's lines; one line when they are equal).
    Lines { start: u32, end: u32 },
    /// The whole hunk.
    Hunk,
}

/// What saving did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Created(usize),
    Updated(usize),
    Deleted,
    /// An empty body for a note that was not there.
    Nothing,
}

#[derive(Debug, Default)]
struct State {
    /// The session's folder; without one (a view with no session) nothing is written.
    dir: Option<PathBuf>,
    /// The notes written in this session: the file as it is written.
    file: NotesFile,
    /// Notes written in commit views, shown here (see `commits`): in memory only, read-only here, never written to this session's file.
    foreign: Vec<CommitNote>,
    /// `file`'s notes, then the foreign ones: what the rows, the list and the counts read. A note's number is its place in this list,
    /// so a saved one keeps its number whatever the foreign ones are.
    all: Vec<Note>,
    /// The clock reading of the last change that is not written yet.
    changed: Option<f64>,
    /// The last write failed and it has been reported: a failure in a run of them says nothing more.
    failing: bool,
    /// Counts the changes made to `file`: what the foreign notes are made again on.
    generation: u64,
}

impl State {
    fn rebuild(&mut self) {
        self.all = self.file.notes.iter().cloned().chain(self.foreign.iter().map(|c| c.note.clone())).collect();
    }

    fn touched(&mut self, now: f64) {
        self.changed = Some(now);
        self.generation += 1;
        self.rebuild();
    }
}

thread_local! {
    static LIVE: Registry<State> = Registry::default();
}

#[derive(Clone, Debug, Default)]
pub struct Notes {
    shared: Rc<RefCell<State>>,
}

impl Notes {
    /// The notes of the session in `dir`: the ones another view of it holds, when there are some (what was read from the disk is
    /// older than that), else new ones starting from `file`. Without a folder they are the view's own.
    pub fn open(file: NotesFile, dir: Option<PathBuf>) -> Notes {
        let make = || {
            let mut state = State { dir: dir.clone(), file, foreign: Vec::new(), all: Vec::new(), changed: None, failing: false, generation: 0 };
            state.rebuild();
            state
        };
        match &dir {
            Some(dir) => Notes { shared: LIVE.with(|live| live.get_or(dir, make)) },
            None => Notes { shared: Rc::new(RefCell::new(make())) },
        }
    }

    /// Whether this handle and `other` are the one set of notes.
    pub fn is_same(&self, other: &Notes) -> bool {
        Rc::ptr_eq(&self.shared, &other.shared)
    }

    /// Every note the view shows: the saved ones (in the order of the file, so their numbers are the file's), then the ones written in commit
    /// views (see [`Notes::set_foreign`]).
    pub fn all(&self) -> Ref<'_, [Note]> {
        Ref::map(self.shared.borrow(), |s| s.all.as_slice())
    }

    /// The file as stored, for the export.
    pub fn file(&self) -> Ref<'_, NotesFile> {
        Ref::map(self.shared.borrow(), |s| &s.file)
    }

    /// The session's folder, where `notes.json` is written and the export goes; none for a view with no session.
    pub fn dir(&self) -> Option<PathBuf> {
        self.shared.borrow().dir.clone()
    }

    pub fn get(&self, n: usize) -> Option<Ref<'_, Note>> {
        Ref::filter_map(self.shared.borrow(), |s| s.all.get(n)).ok()
    }

    /// How many notes the view shows, those written in commit views included.
    pub fn count(&self) -> usize {
        self.shared.borrow().all.len()
    }

    /// The commit note `n` was written in, and whether it is on a line of this diff, when it is one of the foreign notes (those after the saved
    /// ones). Those are read-only here: they are edited in the commit's own view.
    pub fn foreign_of(&self, n: usize) -> Option<(Sha, bool)> {
        let s = self.shared.borrow();
        s.foreign.get(n.checked_sub(s.file.notes.len())?).map(|c| (c.commit.clone(), c.mapped))
    }

    /// The notes written in commit views that this session shows, for the export.
    pub fn foreign(&self) -> Ref<'_, [CommitNote]> {
        Ref::map(self.shared.borrow(), |s| s.foreign.as_slice())
    }

    /// Puts the notes written in commit views in force (see `rundr_explain::credit::map_notes`). Nothing is written. True when they were others
    /// than before.
    pub fn set_foreign(&self, foreign: Vec<CommitNote>) -> bool {
        let mut s = self.shared.borrow_mut();
        if s.foreign == foreign {
            return false;
        }
        s.foreign = foreign;
        s.rebuild();
        true
    }

    /// How many times a note of this session was written, edited or deleted (what the foreign notes in other sessions are made again on).
    pub fn generation(&self) -> u64 {
        self.shared.borrow().generation
    }

    /// How many notes are on a file: the saved ones and the foreign ones that are on its lines. A foreign note that has no line here (listed
    /// under its commit) is on no file.
    pub fn count_in_file(&self, path: &str) -> usize {
        let s = self.shared.borrow();
        let own = s.file.notes.iter().filter(|n| n.path == path).count();
        own + s.foreign.iter().filter(|c| c.mapped && c.note.path == path).count()
    }

    /// How many notes are on lines `first` to `last` of hunk `hunk_id`: those whose lines overlap them, and a note on the whole hunk,
    /// which is on every line of it. What a step of the walkthrough shows of its own excerpt.
    pub fn count_in_lines(&self, hunk_id: &str, first: u32, last: u32) -> usize {
        let s = self.shared.borrow();
        let placed = s.file.notes.iter().chain(s.foreign.iter().filter(|c| c.mapped).map(|c| &c.note));
        placed
            .filter(|n| n.hunk_id == hunk_id)
            .filter(|n| match (n.scope, n.line_idx) {
                (NoteScope::Line, Some(from)) => from <= last && n.line_end.unwrap_or(from).max(from) >= first,
                _ => true,
            })
            .count()
    }

    /// Whether a note written in a commit view is on line `i` of hunk `hunk_id` (the line shows the note's mark; the note itself cannot be
    /// edited here).
    pub fn foreign_covers(&self, hunk_id: &str, i: u32) -> bool {
        let s = self.shared.borrow();
        s.foreign.iter().filter(|c| c.mapped && c.note.hunk_id == hunk_id).any(|c| c.note.line_idx.is_some_and(|from| (from..=c.note.line_end.unwrap_or(from).max(from)).contains(&i)))
    }

    /// The note that writing on `scope` of `hunk` edits, if there is one. On a hunk: the hunk's own note. On one line: the
    /// note that covers it (one that starts there before one that runs over it). On several lines: the note on those very
    /// lines (a different range is a new note).
    pub fn find(&self, hunk: &Hunk, scope: Scope) -> Option<usize> {
        let s = self.shared.borrow();
        let mut of_hunk = s.file.notes.iter().enumerate().filter(|(_, n)| n.hunk_id == hunk.id);
        match scope {
            Scope::Hunk => of_hunk.find(|(_, n)| n.scope == NoteScope::Hunk).map(|(i, _)| i),
            Scope::Lines { start, end } => {
                let mut on_lines = of_hunk.filter(|(_, n)| n.scope == NoteScope::Line).filter_map(|(i, n)| n.line_idx.map(|from| (i, from, n.line_end.unwrap_or(from).max(from))));
                if start != end {
                    return on_lines.find(|&(_, from, to)| (from, to) == (start, end)).map(|(i, ..)| i);
                }
                let covering: Vec<(usize, u32, u32)> = on_lines.filter(|&(_, from, to)| (from..=to).contains(&start)).collect();
                covering.iter().find(|(_, from, _)| *from == start).or_else(|| covering.first()).map(|(i, ..)| *i)
            }
        }
    }

    /// Saves `body` as the note `existing` (an index from [`Notes::find`]) or as a new one on `scope` of `hunk`. The body is
    /// trimmed; an empty one deletes the note that was there and adds nothing otherwise.
    pub fn commit(&self, file: &DiffFile, hunk: &Hunk, scope: Scope, existing: Option<usize>, body: &str, now: f64) -> Outcome {
        let body = body.replace("\r\n", "\n").trim().to_owned();
        let mut guard = self.shared.borrow_mut();
        let s = &mut *guard;
        let existing = existing.filter(|n| *n < s.file.notes.len());
        if body.is_empty() {
            return match existing {
                Some(n) => {
                    s.file.notes.remove(n);
                    s.touched(now);
                    Outcome::Deleted
                }
                None => Outcome::Nothing,
            };
        }
        if let Some(n) = existing {
            let note = &mut s.file.notes[n];
            if note.body != body {
                note.body = body;
                note.updated_at = store::now_iso();
                s.touched(now);
            }
            return Outcome::Updated(n);
        }
        let Some(note) = draft(file, hunk, scope, body) else { return Outcome::Nothing };
        s.file.notes.push(note);
        s.touched(now);
        Outcome::Created(s.file.notes.len() - 1)
    }

    /// Deletes note `n`, which is returned.
    pub fn delete(&self, n: usize, now: f64) -> Option<Note> {
        let mut s = self.shared.borrow_mut();
        if n >= s.file.notes.len() {
            return None;
        }
        let removed = s.file.notes.remove(n);
        s.touched(now);
        Some(removed)
    }

    /// Stamps the notes with these ids as sent in a review (their text and `updated_at` are untouched, so a later edit shows as one). The notes are written
    /// at once: a note that was sent must never be sent again because a write was late. How many were stamped.
    pub fn mark_posted(&self, ids: &[String], mark: &PostMark, now: f64) -> usize {
        let stamped = {
            let mut s = self.shared.borrow_mut();
            let mut n = 0;
            for note in s.file.notes.iter_mut().filter(|note| ids.contains(&note.id)) {
                note.posted = Some(mark.clone());
                n += 1;
            }
            if n > 0 {
                s.touched(now);
            }
            n
        };
        if stamped > 0 {
            // A write that fails stays unsaved and is tried again by the debounce, as every write of the notes is.
            let _ = self.flush();
        }
        stamped
    }

    /// Stamps the notes with these ids as typed into an agent's terminal (see `tellnotes`): their text and `updated_at` are untouched, so a later edit shows as
    /// one, and a note sent again is stamped anew. Written at once, like [`Notes::mark_posted`]. How many were stamped.
    pub fn mark_told(&self, ids: &[String], mark: &rundr_explain::model::TellMark, now: f64) -> usize {
        let stamped = {
            let mut s = self.shared.borrow_mut();
            let mut n = 0;
            for note in s.file.notes.iter_mut().filter(|note| ids.contains(&note.id)) {
                note.told = Some(mark.clone());
                n += 1;
            }
            if n > 0 {
                s.touched(now);
            }
            n
        };
        if stamped > 0 {
            let _ = self.flush();
        }
        stamped
    }

    /// Adds to these notes every note of `other` (the notes of the range a view has left) that they do not have yet, by id; the ones they
    /// have are left as they are. What was written in `other` while the new range loaded is kept this way. True when notes were added
    /// (they are then due to be written, from `now`).
    pub fn absorb(&self, other: &Notes, now: f64) -> bool {
        if self.is_same(other) {
            return false;
        }
        let theirs = other.shared.borrow().file.notes.clone();
        let mut s = self.shared.borrow_mut();
        let before = s.file.notes.len();
        for note in theirs {
            if !s.file.notes.iter().any(|n| n.id == note.id) {
                s.file.notes.push(note);
            }
        }
        let added = s.file.notes.len() != before;
        if added {
            s.touched(now);
        }
        added
    }

    /// When the notes are due to be written, on the clock the changes were stamped with.
    pub fn save_at(&self) -> Option<f64> {
        self.shared.borrow().changed.map(|at| at + SAVE_AFTER)
    }

    /// Whether a change is waiting to be written.
    pub fn unsaved(&self) -> bool {
        self.shared.borrow().changed.is_some()
    }

    /// Writes the notes when the debounce is over. True when it did. A write that fails leaves the change unsaved and starts the
    /// debounce again from `now`, so it is tried again a moment later.
    pub fn save_if_due(&self, now: f64) -> Result<bool, StoreError> {
        match self.save_at() {
            Some(at) if now >= at => {
                let done = self.flush();
                if let Some(changed) = self.shared.borrow_mut().changed.as_mut() {
                    *changed = now;
                }
                done.map(|()| !self.unsaved())
            }
            _ => Ok(false),
        }
    }

    /// Writes what is unsaved now. A change stays unsaved until a write succeeds. The error is the first of a run of failures: while the
    /// writes keep failing the others are `Ok`, so a toast is made once, not on every try.
    pub fn flush(&self) -> Result<(), StoreError> {
        let mut s = self.shared.borrow_mut();
        if s.changed.is_none() {
            return Ok(());
        }
        let Some(dir) = s.dir.clone() else {
            s.changed = None;
            return Ok(());
        };
        match store::save_notes(&dir, &s.file) {
            Ok(()) => {
                s.changed = None;
                s.failing = false;
                Ok(())
            }
            Err(_) if s.failing => Ok(()),
            Err(e) => {
                s.failing = true;
                Err(e)
            }
        }
    }
}

/// A new note with `body` on `scope` of `hunk` (a file of the index): `None` when the lines are not in the hunk.
fn draft(file: &DiffFile, hunk: &Hunk, scope: Scope, body: String) -> Option<Note> {
    let now = store::now_iso();
    let note = |scope, line_idx, line_end, old_no, new_no, quote| Note {
        id: store::new_note_id(),
        hunk_id: hunk.id.clone(),
        path: file.path.clone(),
        scope,
        line_idx,
        line_end,
        old_no,
        new_no,
        quote,
        body,
        created_at: now.clone(),
        updated_at: now.clone(),
        posted: None,
        told: None,
    };
    Some(match scope {
        Scope::Hunk => note(NoteScope::Hunk, None, None, None, None, None),
        Scope::Lines { start, end } => {
            let line = hunk.lines.get(start as usize)?;
            let end = end.min(hunk.lines.len() as u32 - 1);
            note(NoteScope::Line, Some(start), (end > start).then_some(end), line.old_no, line.new_no, Some(format!("{}{}", line.marker.as_char(), line.text)))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::fixture;

    /// The first hunk of `parse.rs` and its file: twelve lines, the changed ones at 3, 4, 7 and 8.
    fn first() -> (DiffFile, Hunk) {
        let index = fixture::index();
        let file = index.files.into_iter().find(|f| f.path == fixture::PARSE).unwrap();
        let hunk = file.hunks[0].clone();
        (file, hunk)
    }

    fn lines(start: u32, end: u32) -> Scope {
        Scope::Lines { start, end }
    }

    #[test]
    fn a_note_on_a_line_remembers_where_it_is_and_what_the_line_said() {
        let (file, hunk) = first();
        let notes = Notes::default();
        let out = notes.commit(&file, &hunk, lines(4, 4), None, "  Why a clone?\r\n", 1.0);
        assert_eq!(out, Outcome::Created(0));
        let n = notes.get(0).unwrap();
        assert_eq!((n.scope, n.line_idx, n.line_end, n.hunk_id.as_str(), n.path.as_str()), (NoteScope::Line, Some(4), None, hunk.id.as_str(), fixture::PARSE));
        assert_eq!((n.old_no, n.new_no), (None, Some(10)), "the added line's number on the new side");
        assert_eq!(n.quote.as_deref(), Some("+    let (new, section) = rest.split_once(\" @@\")?;"));
        assert_eq!(n.body, "Why a clone?", "trimmed, and a Windows line break is not kept");
        assert!(n.id.starts_with('n') && n.created_at == n.updated_at && !n.created_at.is_empty());
    }

    #[test]
    fn a_note_on_a_selection_keeps_its_last_line_and_a_one_line_selection_is_a_note_on_the_line() {
        let (file, hunk) = first();
        let notes = Notes::default();
        notes.commit(&file, &hunk, lines(3, 6), None, "These four.", 1.0);
        notes.commit(&file, &hunk, lines(8, 8), None, "One.", 1.0);
        notes.commit(&file, &hunk, lines(9, 99), None, "Past the end.", 1.0);
        let ends: Vec<(Option<u32>, Option<u32>)> = notes.all().iter().map(|n| (n.line_idx, n.line_end)).collect();
        assert_eq!(ends, [(Some(3), Some(6)), (Some(8), None), (Some(9), Some(11))], "an end past the hunk is held to its last line, and one equal to the start is no range");
        assert_eq!(notes.commit(&file, &hunk, lines(99, 99), None, "Nowhere.", 1.0), Outcome::Nothing, "lines the hunk has not got");
        assert_eq!(notes.count(), 3);
    }

    #[test]
    fn a_hunk_note_has_no_line_and_a_hunk_has_one_of_them() {
        let (file, hunk) = first();
        let notes = Notes::default();
        notes.commit(&file, &hunk, Scope::Hunk, None, "Whole hunk.", 1.0);
        let n = notes.get(0).unwrap();
        assert_eq!((n.scope, n.line_idx, n.line_end, n.new_no, n.quote.as_deref()), (NoteScope::Hunk, None, None, None, None));
        assert_eq!(notes.find(&hunk, Scope::Hunk), Some(0));
        assert_eq!(notes.find(&hunk, lines(3, 3)), None, "a note on the hunk is not on its lines");
    }

    #[test]
    fn writing_where_a_note_is_edits_it_and_a_selection_edits_only_a_note_on_those_lines() {
        let (file, hunk) = first();
        let notes = Notes::default();
        notes.commit(&file, &hunk, lines(3, 6), None, "Range.", 1.0);
        notes.commit(&file, &hunk, lines(8, 8), None, "Single.", 1.0);
        // One line: the note that covers it, a range included; the one that starts there before one that runs over.
        assert_eq!(notes.find(&hunk, lines(5, 5)), Some(0));
        assert_eq!(notes.find(&hunk, lines(8, 8)), Some(1));
        assert_eq!(notes.find(&hunk, lines(7, 7)), None);
        notes.commit(&file, &hunk, lines(5, 5), None, "Also here.", 1.0);
        assert_eq!(notes.find(&hunk, lines(5, 5)), Some(2), "a note that starts on the line is found before the range over it");
        // Several lines: exactly those.
        assert_eq!(notes.find(&hunk, lines(3, 6)), Some(0));
        assert_eq!(notes.find(&hunk, lines(3, 7)), None);
        assert_eq!(notes.find(&hunk, lines(4, 6)), None);
        // Edit the range's note: its body changes, its place and its age do not.
        let before = notes.get(0).unwrap().clone();
        assert_eq!(notes.commit(&file, &hunk, lines(3, 6), Some(0), "Range, again.", 2.0), Outcome::Updated(0));
        let after = notes.get(0).unwrap();
        assert_eq!((after.body.as_str(), after.line_idx, after.line_end, &after.id, &after.created_at), ("Range, again.", before.line_idx, before.line_end, &before.id, &before.created_at));
        assert_eq!(notes.count(), 3);
    }

    #[test]
    fn saving_a_note_empty_deletes_it_and_saving_nothing_adds_nothing() {
        let (file, hunk) = first();
        let notes = Notes::default();
        notes.commit(&file, &hunk, lines(3, 3), None, "Keep?", 1.0);
        assert_eq!(notes.commit(&file, &hunk, lines(3, 3), Some(0), " \n ", 2.0), Outcome::Deleted);
        assert_eq!(notes.count(), 0);
        assert_eq!(notes.commit(&file, &hunk, lines(3, 3), None, "", 3.0), Outcome::Nothing);
        assert_eq!(notes.commit(&file, &hunk, lines(3, 3), None, "\n", 3.0), Outcome::Nothing);
        assert_eq!(notes.count(), 0);
        notes.commit(&file, &hunk, lines(3, 3), None, "Again.", 4.0);
        assert_eq!(notes.delete(0, 5.0).map(|n| n.body), Some("Again.".to_owned()));
        assert!(notes.delete(0, 6.0).is_none());
    }

    #[test]
    fn counts_are_per_file_and_per_range_of_a_hunk() {
        let index = fixture::index();
        let parse = index.files.iter().find(|f| f.path == fixture::PARSE).unwrap();
        let fold = index.files.iter().find(|f| f.path == fixture::FOLD).unwrap();
        let notes = Notes::default();
        notes.commit(parse, &parse.hunks[0], lines(3, 3), None, "a", 1.0);
        notes.commit(parse, &parse.hunks[1], Scope::Hunk, None, "b", 1.0);
        notes.commit(fold, &fold.hunks[0], lines(3, 4), None, "c", 1.0);
        assert_eq!((notes.count_in_file(fixture::PARSE), notes.count_in_file(fixture::FOLD), notes.count_in_file("x")), (2, 1, 0));
        let (first, second) = (&parse.hunks[0].id, &parse.hunks[1].id);
        assert_eq!((notes.count_in_lines(first, 0, 2), notes.count_in_lines(first, 3, 4), notes.count_in_lines(first, 4, 8)), (0, 1, 0), "a note counts on the lines it is on");
        assert_eq!((notes.count_in_lines(second, 0, 0), notes.count_in_lines(second, 7, 8)), (1, 1), "a note on the whole hunk is on every line of it");
        notes.commit(parse, &parse.hunks[0], lines(5, 8), None, "d", 1.0);
        assert_eq!((notes.count_in_lines(first, 3, 4), notes.count_in_lines(first, 4, 5), notes.count_in_lines(first, 8, 9)), (1, 1, 1), "a range counts on each step it touches");
    }

    #[test]
    fn notes_are_written_a_moment_after_the_last_change_and_once() {
        let tmp = crate::tmp::Tmp::new("notes");
        let dir = tmp.join("session");
        let (file, hunk) = first();
        let notes = Notes::open(NotesFile::default(), Some(dir.clone()));
        assert!(notes.save_at().is_none());
        notes.commit(&file, &hunk, lines(3, 4), None, "On two lines.", 10.0);
        assert_eq!(notes.save_at(), Some(10.0 + SAVE_AFTER));
        assert!(!notes.save_if_due(10.1).unwrap() && !dir.join("notes.json").exists(), "not before the debounce");
        notes.commit(&file, &hunk, lines(8, 8), None, "Then another.", 10.1);
        assert!(!notes.save_if_due(10.2).unwrap(), "the debounce starts again at each change");
        assert!(notes.save_if_due(10.1 + SAVE_AFTER).unwrap());
        let stored = store::load_notes(&dir).unwrap();
        assert_eq!(stored.notes.len(), 2);
        assert_eq!((stored.notes[0].line_idx, stored.notes[0].line_end, stored.notes[1].line_end), (Some(3), Some(4), None));
        assert!(!notes.save_if_due(99.0).unwrap(), "and nothing is written again until something changes");
        notes.delete(1, 20.0);
        notes.flush().unwrap();
        assert_eq!(store::load_notes(&dir).unwrap().notes.len(), 1, "a flush writes at once");
    }

    #[test]
    fn review_2_a_note_whose_save_failed_is_kept_tried_again_and_reported_once() {
        let base = crate::tmp::Tmp::new("notes-blocked");
        let dir = base.join("session");
        std::fs::write(&dir, "in the way").unwrap();
        let (file, hunk) = first();
        let notes = Notes::open(NotesFile::default(), Some(dir.clone()));
        notes.commit(&file, &hunk, lines(3, 3), None, "Do not lose me.", 1.0);
        assert!(notes.save_if_due(1.15).is_err(), "the first failure is reported");
        assert!(notes.unsaved(), "and the note is still waiting");
        assert!(matches!(notes.save_if_due(1.31), Ok(false)), "the next try fails quietly");
        assert!(notes.flush().is_ok() && notes.unsaved(), "so does the write when the view closes");
        std::fs::remove_file(&dir).unwrap();
        notes.flush().unwrap();
        assert!(!notes.unsaved());
        assert_eq!(store::load_notes(&dir).unwrap().notes.len(), 1);
    }

    #[test]
    fn review_4_views_of_one_session_hold_the_same_notes_so_neither_deletes_what_the_other_added() {
        let tmp = crate::tmp::Tmp::new("notes-shared");
        let dir = tmp.join("session");
        let (file, hunk) = first();
        let a = Notes::open(NotesFile::default(), Some(dir.clone()));
        let b = Notes::open(NotesFile::default(), Some(dir.clone()));
        assert!(a.is_same(&b));
        a.commit(&file, &hunk, lines(3, 3), None, "n1 from a", 1.0);
        assert_eq!(b.count(), 1, "the other view has it at once");
        b.commit(&file, &hunk, lines(8, 8), None, "n2 from b", 1.1);
        a.flush().unwrap();
        let mut bodies: Vec<String> = store::load_notes(&dir).unwrap().notes.into_iter().map(|n| n.body).collect();
        bodies.sort();
        assert_eq!(bodies, ["n1 from a", "n2 from b"], "one write holds both");
    }

    #[test]
    fn review_3_notes_of_the_range_a_view_left_are_added_to_the_new_ones_by_id_and_once() {
        let (file, hunk) = first();
        let old = Notes::default();
        old.commit(&file, &hunk, lines(3, 3), None, "typed during the refresh", 1.0);
        let shared = old.get(0).unwrap().id.clone();
        let tmp = crate::tmp::Tmp::new("notes-new");
        let dir = tmp.join("session");
        let new = Notes::open(NotesFile { notes: vec![old.get(0).unwrap().clone()], ..NotesFile::default() }, Some(dir.clone()));
        old.commit(&file, &hunk, lines(8, 8), None, "and another", 2.0);
        assert!(new.absorb(&old, 3.0));
        assert_eq!(new.count(), 2, "the one it has is not added twice");
        assert!(new.all().iter().any(|n| n.id == shared) && new.all().iter().any(|n| n.body == "and another"));
        assert!(new.unsaved());
        assert!(!new.absorb(&old, 4.0), "the same again adds nothing");
    }

    #[test]
    fn notes_written_in_commits_are_after_the_saved_ones_counted_and_listed_but_never_written_or_edited() {
        use rundr_explain::credit::CommitNote;
        let tmp = crate::tmp::Tmp::new("notes-foreign");
        let dir = tmp.join("session");
        let (file, hunk) = first();
        let notes = Notes::open(NotesFile::default(), Some(dir.clone()));
        notes.commit(&file, &hunk, lines(3, 3), None, "mine", 1.0);
        let mut theirs = notes.get(0).unwrap().clone();
        theirs.id = "from-b2".into();
        theirs.body = "written in a commit".into();
        let mapped = CommitNote { commit: "b2".repeat(20), mapped: true, note: theirs.clone() };
        let mut loose = theirs.clone();
        loose.id = "from-c3".into();
        loose.hunk_id = "000000000000".into();
        let unmapped = CommitNote { commit: "c3".repeat(20), mapped: false, note: loose };
        assert!(notes.set_foreign(vec![mapped.clone(), unmapped.clone()]));
        assert!(!notes.set_foreign(vec![mapped.clone(), unmapped]), "the same again changes nothing");
        assert_eq!((notes.count(), notes.file().notes.len()), (3, 1), "the view shows three, the session has one");
        assert_eq!(notes.get(0).unwrap().body, "mine");
        assert_eq!(notes.get(1).unwrap().body, "written in a commit");
        assert_eq!((notes.foreign_of(0), notes.foreign_of(1).map(|(_, m)| m), notes.foreign_of(2).map(|(_, m)| m)), (None, Some(true), Some(false)));
        // The mapped one is on lines of this diff, the other is on none.
        assert_eq!(notes.count_in_file(&file.path), 2);
        assert!(notes.foreign_covers(&hunk.id, 3) && !notes.foreign_covers(&hunk.id, 4) && !notes.foreign_covers("000000000000", 3));
        assert_eq!(notes.count_in_lines(&hunk.id, 3, 3), 2);
        // Editing and deleting reach the saved ones only: a number past them is not a note of this session.
        assert_eq!(notes.find(&hunk, lines(3, 3)), Some(0), "writing on the line edits the saved note, never the foreign one");
        assert!(notes.delete(1, 2.0).is_none() && notes.delete(2, 2.0).is_none());
        assert_eq!(notes.commit(&file, &hunk, lines(3, 3), Some(1), "edited", 3.0), Outcome::Created(1), "a foreign number is no note to edit: a new one is written");
        assert_eq!(notes.file().notes.len(), 2);
        // Deleting a saved note renumbers the foreign ones after the rest.
        assert!(notes.delete(0, 4.0).is_some());
        assert_eq!(notes.get(1).unwrap().body, "written in a commit");
        // What is written is the session's own notes.
        notes.flush().unwrap();
        let written: Vec<String> = store::load_notes(&dir).unwrap().notes.into_iter().map(|n| n.body).collect();
        assert_eq!(written, ["edited"]);
    }
}
