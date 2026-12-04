//! What a window knows of its send records ([`crate::sendrec`]): the records of each space (read from the working tree's store, [`crate::sendstore`]), and how they follow the core's turns. No window, no
//! clock of its own, no core: the host gives it the core's record of a terminal and carries out what it asks.
//!
//! **Following a turn** needs no thread for each send and survives the window closing: the core's own record of the terminal (its status word, its `turn`, when the status last changed) is what the window already
//! keeps up to date from the core's events, so [`events`] reads that for every record the machine follows, each time the record changes, and when the window opens again (the first look at the core's
//! terminals): a record that was working when the window closed meets the core's record then, and resolves by what it says (the terminal is gone, or its turn has moved on) or, if it cannot, by
//! `Unknown`. Nothing here types anything.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::model::Ms;
use crate::sendrec::{Effect, Event, Record};
use crate::sendstore;

/// What the core's record of a terminal says, as far as a send record needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalFact {
    /// The program's status word (none: it never reported).
    pub status: Option<String>,
    /// The turn the terminal is on (none: the core's record does not carry one).
    pub turn: Option<u64>,
    /// When the status last changed.
    pub at: Ms,
}

/// The events the core's record of each terminal gives the records that follow a turn. `listed`: the core's terminals have been listed (before that, a terminal that is not there is not known to be gone).
/// `terminal`: the core's record of an address, `None` where there is none or the terminal has ended.
pub fn events(records: &[Record], listed: bool, terminal: &dyn Fn(&str) -> Option<TerminalFact>) -> Vec<(String, Event)> {
    if !listed {
        return Vec::new();
    }
    let mut out = Vec::new();
    for r in records.iter().filter(|r| sendstore::follows(r)) {
        let event = match terminal(&r.terminal) {
            None => Event::Ended,
            // A record with no turn (the core's does not say) is read as still on the turn the send was on: it can be `Unknown` after the grace, never `Answered`.
            Some(t) => Event::Terminal { status: t.status, turn: t.turn.or_else(|| r.core.as_ref().map(|c| c.turn)).unwrap_or(0), at: t.at },
        };
        // Only what changes a record is worth a write: a terminal still working on the same turn changes nothing.
        let mut probe = r.clone();
        probe.feed(event.clone());
        if probe.state != r.state {
            out.push((r.id.clone(), event));
        }
    }
    out
}

/// Where a space's records are kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dir {
    /// Not looked for yet.
    Unknown,
    /// A worker is finding it.
    Asked,
    /// The working tree's store.
    At(PathBuf),
    /// The space is not in a git repository (or on another machine): its records live in memory only.
    Nowhere,
}

#[derive(Debug)]
struct Slot {
    dir: Dir,
    records: Vec<Record>,
    sig: Option<(std::time::SystemTime, u64)>,
    /// The records whose snapshot is still kept.
    kept: std::collections::HashSet<String>,
}

/// A look at the stores that is out ([`Ledger::begin_check`]).
#[derive(Debug)]
pub struct Check(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Drop for Check {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// The records of every space.
#[derive(Debug, Default)]
pub struct Ledger {
    spaces: HashMap<String, Slot>,
    /// Goes up with every change to any record: a view copies the records when it moved.
    pub rev: u64,
    /// A worker is looking at the stores for a change ([`Ledger::begin_check`]).
    checking: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Ledger {
    fn slot(&mut self, space: &str) -> &mut Slot {
        self.spaces.entry(space.to_owned()).or_insert(Slot { dir: Dir::Unknown, records: Vec::new(), sig: None, kept: Default::default() })
    }

    /// The records of `space`, oldest first.
    pub fn records(&self, space: &str) -> &[Record] {
        self.spaces.get(space).map_or(&[], |s| &s.records)
    }

    /// The newest record that carries note `id` (a send of it, whatever came of it).
    pub fn latest_for_note(&self, space: &str, id: &str) -> Option<&Record> {
        self.records(space).iter().rev().find(|r| r.places.iter().any(|p| p.note.as_deref() == Some(id)))
    }

    /// The records a person is waiting on or has not looked at yet: going (queued, sent, working, needing them) or answered and unseen. Newest first.
    pub fn open(&self, space: &str) -> Vec<&Record> {
        self.records(space).iter().rev().filter(|r| r.state.is_open() || r.unseen_answer()).collect()
    }

    /// Whether any record of any space is answered and not yet seen: what the side strip's Changes tab shows a dot for.
    pub fn any_unseen(&self) -> bool {
        self.all().any(|(_, r)| r.unseen_answer())
    }

    /// Every record of every space.
    pub fn all(&self) -> impl Iterator<Item = (&str, &Record)> {
        self.spaces.iter().flat_map(|(space, s)| s.records.iter().map(move |r| (space.as_str(), r)))
    }

    pub fn dir(&self, space: &str) -> Option<&Path> {
        match &self.spaces.get(space)?.dir {
            Dir::At(p) => Some(p),
            _ => None,
        }
    }

    /// True once per space until [`Ledger::set_dir`]: the caller finds the space's store off the UI thread.
    pub fn needs_dir(&mut self, space: &str) -> bool {
        let slot = self.slot(space);
        if slot.dir == Dir::Unknown {
            slot.dir = Dir::Asked;
            return true;
        }
        false
    }

    /// The store a worker found for `space` (none: it is not in a repository), and the records in it.
    pub fn set_dir(&mut self, space: &str, dir: Option<PathBuf>) {
        let slot = self.slot(space);
        slot.dir = dir.map_or(Dir::Nowhere, Dir::At);
        slot.sig = None;
    }

    /// Where each space's store is and what its file looked like when it was read: what a worker looks at again to find a store that changed on disk (a write of another process, the engine or a second
    /// window, or this one's). The window's thread never stats it.
    pub fn watched(&self) -> Vec<(String, PathBuf, crate::store::FileSig)> {
        self.spaces.iter().filter_map(|(space, s)| match &s.dir {
            Dir::At(d) => Some((space.clone(), d.clone(), s.sig)),
            _ => None,
        }).collect()
    }

    /// One look at the stores at a time: the guard the worker that makes it holds (dropping it, however the worker ends, lets the next begin), or none while one is out.
    pub fn begin_check(&self) -> Option<Check> {
        (!self.checking.swap(true, std::sync::atomic::Ordering::SeqCst)).then(|| Check(self.checking.clone()))
    }

    /// What a read of the store gave.
    pub fn loaded(&mut self, space: &str, applied: &Applied) {
        let slot = self.slot(space);
        if matches!(slot.dir, Dir::At(_)) {
            slot.records = applied.records.clone();
            slot.sig = applied.sig;
            slot.kept = applied.kept.iter().cloned().collect();
            self.rev += 1;
        }
    }

    /// Whether the snapshot of record `id` is still kept (a record that has none says no).
    pub fn kept(&self, space: &str, id: &str) -> bool {
        self.spaces.get(space).is_some_and(|s| s.kept.contains(id))
    }

    /// The person looked at the answer of record `id`: it is not news any more. In memory; [`see`] writes it.
    pub fn seen(&mut self, space: &str, id: &str) {
        if let Some(r) = self.spaces.get_mut(space).and_then(|s| s.records.iter_mut().find(|r| r.id == id)) {
            r.seen = true;
            self.rev += 1;
        }
    }

    /// A record made where there is no store: kept in memory (a scene's, a folder that is not a repository).
    pub fn keep(&mut self, space: &str, record: Record) {
        let slot = self.slot(space);
        if !matches!(slot.dir, Dir::At(_)) {
            slot.dir = Dir::Nowhere;
            slot.records.retain(|r| r.id != record.id);
            if record.snapshot.is_some() {
                slot.kept.insert(record.id.clone());
            }
            slot.records.push(record);
            self.rev += 1;
        }
    }

    /// Whether `space`'s records are in memory only.
    pub fn is_memory(&self, space: &str) -> bool {
        self.spaces.get(space).is_some_and(|s| s.dir == Dir::Nowhere)
    }

    /// Gives a record of a space that has no store an event (the effects).
    pub fn feed_memory(&mut self, space: &str, id: &str, event: Event) -> Vec<Effect> {
        self.rev += 1;
        self.spaces.get_mut(space).and_then(|s| s.records.iter_mut().find(|r| r.id == id)).map(|r| r.feed(event)).unwrap_or_default()
    }

    /// Records that follow a turn, of the spaces whose records are in memory, for the same reading of the core ([`events`]).
    pub fn memory_events(&self, listed: bool, terminal: &dyn Fn(&str) -> Option<TerminalFact>) -> Vec<(String, String, Event)> {
        self.spaces.iter().filter(|(_, s)| s.dir == Dir::Nowhere).flat_map(|(space, s)| events(&s.records, listed, terminal).into_iter().map(move |(id, e)| (space.clone(), id, e))).collect()
    }
}

/// The store of the working tree `folder` is in under `home`: `None` where it is not in a git repository. Runs git.
pub fn resolve(folder: &Path, home: &Path) -> Option<PathBuf> {
    let (root, key) = rundr_explain::change::work_tree_of(folder)?;
    rundr_explain::snapshot::dir_for(home, &key, &root.to_string_lossy()).ok()
}

/// The tree of the working tree `folder` is in, just before a send: a snapshot ([`rundr_explain::snapshot::take_for_send`]), or the one the last send took when nothing changed since. Its id; `None` where there is no
/// repository or no commit yet (nothing was promised). Reads the repository and writes under `home` only.
pub fn snapshot_before_send(folder: &Path, home: &Path, now: Ms) -> Option<String> {
    let (root, key) = rundr_explain::change::work_tree_of(folder)?;
    let dir = rundr_explain::snapshot::dir_for(home, &key, &root.to_string_lossy()).ok()?;
    rundr_explain::snapshot::take_for_send(&root, &dir, now.max(0) as u64).ok().map(|m| m.id)
}

/// The engine delivered queued messages: each record that waited is given the core's answer and the snapshot taken just before (`d.uncertain`: the call did not come back, the text may have gone in: rundr cannot tell).
/// A record that is not there any more (the person removed it) is nothing to do.
pub fn delivered(folder: &Path, home: &Path, now: Ms, ids: &[String], snapshot: Option<String>, d: &crate::model::Delivered) -> std::io::Result<()> {
    let Some(dir) = resolve(folder, home) else { return Ok(()) };
    sendstore::update(&dir, now, |file| {
        for record in file.records.iter_mut().filter(|r| ids.contains(&r.id)) {
            record.snapshot = snapshot.clone();
            let event = if d.uncertain { Event::Cannot } else { Event::Delivered { status: d.status.clone(), started: d.started, turn: d.turn, at: now } };
            record.feed(event);
        }
    })
}

/// Takes record `id` out of the store at `dir` (a queued message the engine could not take).
pub fn drop_in(dir: &Path, now: Ms, id: &str) -> std::io::Result<()> {
    sendstore::update(dir, now, |file| file.records.retain(|r| r.id != id))
}

/// A queued message was removed or expired: its record goes (nothing was sent).
pub fn drop_queued(folder: &Path, home: &Path, now: Ms, id: &str) -> std::io::Result<()> {
    let Some(dir) = resolve(folder, home) else { return Ok(()) };
    sendstore::update(&dir, now, |file| file.records.retain(|r| !(r.id == id && matches!(r.state, crate::sendrec::State::Queued))))
}

/// How many files differ between the snapshot `id` and the working tree of `folder` now: what changed since a send, counted when its turn ended. `None` where the snapshot is gone or the tree is not readable.
pub fn changed_since(folder: &Path, home: &Path, id: &str, places: &[crate::sendrec::Place]) -> Option<(u32, Vec<u32>)> {
    let (root, key) = rundr_explain::change::work_tree_of(folder)?;
    let dir = rundr_explain::snapshot::dir_for(home, &key, &root.to_string_lossy()).ok()?;
    let manifest = rundr_explain::snapshot::find(&dir, id)?;
    let read = rundr_explain::snapshot::load(&root, &dir, &manifest).ok()?;
    Some((read.index.files.len() as u32, touched(places, &read.index)))
}

/// Which places were on lines the diff since the snapshot changed: a place on the new side is numbered as the file was when the send went (the snapshot's own), which is the old side of this diff. A place on
/// removed lines (the old side) has no such lines to compare and is never touched; neither is a pure insertion beside it.
pub fn touched(places: &[crate::sendrec::Place], since: &rundr_explain::model::DiffIndex) -> Vec<u32> {
    places
        .iter()
        .enumerate()
        .filter(|(_, p)| p.start > 0 && p.side == crate::sendrec::Side::New)
        .filter(|(_, p)| since.files.iter().filter(|f| f.path == p.path).flat_map(|f| f.hunks.iter()).any(|h| h.old_lines > 0 && p.start < h.old_start + h.old_lines && p.end.max(p.start) >= h.old_start))
        .map(|(i, _)| i as u32)
        .collect()
}

/// Writes how many files changed since the send of record `id` ([`Record::changed`]) and reads the store again.
pub fn count(dir: &Path, folder: &Path, home: &Path, id: &str, now: Ms) -> std::io::Result<Applied> {
    let record = sendstore::load(dir).records.into_iter().find(|r| r.id == id);
    if let Some((n, touched)) = record.and_then(|r| changed_since(folder, home, r.snapshot.as_deref()?, &r.places)) {
        sendstore::update(dir, now, |file| {
            if let Some(r) = file.records.iter_mut().find(|r| r.id == id) {
                r.changed = Some(n);
                r.touched = touched;
            }
        })?;
    }
    apply(dir, now, Vec::new())
}

/// What a worker does for a space's store: gives the events to the records, reads them all again, and says what the machine asked ([`Effect`]) for each.
pub struct Applied {
    pub records: Vec<Record>,
    pub sig: Option<(std::time::SystemTime, u64)>,
    pub effects: Vec<(String, Vec<Effect>)>,
    /// The ids of the records whose snapshot is still kept.
    pub kept: Vec<String>,
}

/// Marks record `id` seen in the store and reads it again.
pub fn see(dir: &Path, id: &str, now: Ms) -> std::io::Result<Applied> {
    sendstore::update(dir, now, |file| {
        if let Some(r) = file.records.iter_mut().find(|r| r.id == id) {
            r.seen = true;
        }
    })?;
    apply(dir, now, Vec::new())
}

pub fn apply(dir: &Path, now: Ms, events: Vec<(String, Event)>) -> std::io::Result<Applied> {
    let effects = if events.is_empty() {
        Vec::new()
    } else {
        sendstore::update(dir, now, |file| {
            let mut out = Vec::new();
            for (id, event) in events {
                if let Some(r) = file.records.iter_mut().find(|r| r.id == id) {
                    let effects = r.feed(event);
                    if !effects.is_empty() {
                        out.push((id, effects));
                    }
                }
            }
            out
        })?
    };
    let file = sendstore::load(dir);
    let kept = file.records.iter().filter(|r| sendstore::snapshot_kept(dir, r)).map(|r| r.id.clone()).collect();
    Ok(Applied { records: file.records, sig: sendstore::signature(dir), effects, kept })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sendrec::{Kind, Place, Seed, Side, State};

    fn record(terminal: &str, state: State) -> Record {
        let seed = Seed { kind: Kind::Ask, source: "all changes".into(), base: "b".repeat(40), head: "c".repeat(40), places: vec![Place { path: "a.rs".into(), side: Side::New, start: 1, end: 1, note: None }] };
        Record::of(seed, "w", "[rundr] a.rs:1 (new side, all changes): why?", terminal, "Claude Code", 1_000, None, state)
    }

    fn fact(status: &str, turn: u64) -> Option<TerminalFact> {
        Some(TerminalFact { status: Some(status.into()), turn: Some(turn), at: 50_000 })
    }

    /// The harm: a window that has not listed the core's terminals yet (or whose core is down) must not decide a send's terminal is gone, or that anything answered.
    #[test]
    fn before_the_core_is_listed_nothing_is_decided() {
        let working = record("t1", State::Working { turn: 3, since: 1_000 });
        assert!(events(std::slice::from_ref(&working), false, &|_| None).is_empty());
        assert_eq!(events(std::slice::from_ref(&working), true, &|_| None), [(working.id.clone(), Event::Ended)], "listed, and not there: gone");
    }

    #[test]
    fn only_the_records_the_machine_follows_meet_the_core_and_a_missing_turn_is_the_sends_own() {
        let mut working = record("t1", State::Working { turn: 3, since: 1_000 });
        working.core = Some(crate::sendrec::Core { status: Some("idle".into()), started: Some(true), turn: 3 });
        let answered = record("t1", State::Answered { end: crate::sendrec::End::Idle, at: 2_000 });
        let queued = record("t1", State::Queued);
        let list = [working.clone(), answered, queued];
        let got = events(&list, true, &|_| Some(TerminalFact { status: Some("idle".into()), turn: None, at: 50_000 }));
        assert_eq!(got, [(working.id.clone(), Event::Terminal { status: Some("idle".into()), turn: 3, at: 50_000 })]);
        let mut again = working.clone();
        for (_, e) in got {
            again.feed(e);
        }
        assert_eq!(again.state, State::Unknown, "at rest on its own turn for longer than the core's window: rundr cannot tell, it does not say answered");
    }

    /// A window that was closed while an agent worked: when it opens and lists the core, the record resolves by what the core says, nothing is sent, and a record that is still going stays going.
    #[test]
    fn a_record_that_was_working_when_the_window_closed_resolves_by_the_cores_record_when_it_opens_again() {
        let dir = tempfile::tempdir_in(std::env::var_os("TMPDIR").unwrap_or_else(|| "/var/tmp".into())).unwrap();
        let moved = record("t1", State::Working { turn: 3, since: 1_000 });
        let still = record("t2", State::Working { turn: 7, since: 1_000 });
        let closed = record("t3", State::Working { turn: 1, since: 1_000 });
        for r in [&moved, &still, &closed] {
            sendstore::add(dir.path(), 1_000, r.clone()).unwrap();
        }
        let records = sendstore::load(dir.path()).records;
        let core = |a: &str| match a {
            "t1" => fact("idle", 4),
            "t2" => fact("working", 7),
            _ => None,
        };
        let applied = apply(dir.path(), 60_000, events(&records, true, &core)).unwrap();
        let state = |id: &str| applied.records.iter().find(|r| r.id == id).unwrap().state.clone();
        assert!(matches!(state(&moved.id), State::Answered { end: crate::sendrec::End::Idle, .. }), "the core's turn moved on, at rest");
        assert!(matches!(state(&still.id), State::Working { turn: 7, .. }), "the same turn, still working: still working");
        assert_eq!(state(&closed.id), State::Gone, "the terminal ended");
        assert!(applied.effects.iter().any(|(id, e)| *id == moved.id && e.contains(&Effect::Answered)));
    }

    #[test]
    fn a_space_with_no_store_keeps_its_records_in_memory_and_follows_them_the_same_way() {
        let mut ledger = Ledger::default();
        assert!(ledger.needs_dir("sp1"));
        assert!(!ledger.needs_dir("sp1"), "one look for the store");
        ledger.set_dir("sp1", None);
        let r = record("t1", State::Working { turn: 2, since: 1_000 });
        ledger.keep("sp1", r.clone());
        let todo = ledger.memory_events(true, &|_| fact("done", 3));
        assert_eq!(todo.len(), 1);
        let effects = ledger.feed_memory("sp1", &r.id, todo[0].2.clone());
        assert!(effects.contains(&Effect::Answered));
        assert!(matches!(ledger.records("sp1")[0].state, State::Answered { end: crate::sendrec::End::Done, .. }));
    }
}
