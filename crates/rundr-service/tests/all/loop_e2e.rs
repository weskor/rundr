//! The note → agent → change loop and the person's queue, end to end with no window: a fake herdr-core, the engine as a process, a real git working tree, and the test playing the window and the agent's program.
//! The window's half here is the library calls the window makes (`ledger`, `sendstore`, `snapshot`), in the order it makes them.
//!
//! * A note goes to an agent that is working "when it's idle": nothing is typed; when the turn ends the engine types it once; the agent's next turn edits a file and ends; the record follows the core's turn, says
//!   *answered* only then, and the snapshot taken just before the send against the tree now is exactly that edit.
//! * Two messages queued behind a working agent: the first goes at the first turn end, the second waits for the next.

use std::path::{Path, PathBuf};
use std::process::Command as Process;

use rundr_automations::engine::Command;
use rundr_automations::held::Origin;
use rundr_automations::ledger::{self, TerminalFact};
use rundr_automations::sendrec::{Event, Kind, Place, Record, Seed, Side, State};
use rundr_automations::sendstore;

use crate::common::*;

fn git(dir: &Path, args: &[&str]) {
    let ok = Process::new("git").args(args).current_dir(dir).env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@t").env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@t").status().expect("git runs").success();
    assert!(ok, "git {args:?}");
}

/// A working tree under the lab's own home with one committed file.
fn repo(lab: &Lab) -> PathBuf {
    let dir = PathBuf::from(lab.folder("rundr"));
    std::fs::create_dir_all(&dir).expect("a folder");
    git(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("a.txt"), "one\ntwo\nthree\n").expect("a file");
    git(&dir, &["add", "a.txt"]);
    git(&dir, &["commit", "-q", "-m", "first"]);
    dir
}

fn note_seed() -> Seed {
    Seed { kind: Kind::Notes, source: "all changes".into(), base: "b".repeat(40), head: "c".repeat(40), places: vec![Place { path: "a.txt".into(), side: Side::New, start: 2, end: 2, note: Some("n1".into()) }] }
}

/// The core's record of `t1` as the window keeps it (the status word, its turn and when it last changed).
fn fact(lab: &Lab, address: &str) -> Option<TerminalFact> {
    let r = lab.core.get(address).ok()?;
    Some(TerminalFact { status: r["status"]["state"].as_str().map(str::to_owned), turn: r["turn"].as_u64(), at: r["status_ms"].as_i64().unwrap_or(0) })
}

/// What the window does each time the core's record of a terminal moved: every record the machine follows meets it.
fn follow(lab: &Lab, dir: &Path) -> Vec<rundr_automations::sendrec::Effect> {
    let records = sendstore::load(dir).records;
    let events = ledger::events(&records, true, &|a: &str| fact(lab, a));
    let applied = ledger::apply(dir, lab.now(), events).expect("applied");
    applied.effects.into_iter().flat_map(|(_, e)| e).collect()
}

fn queue(lab: &Lab, text: &str, origin: Origin, record: Option<String>) {
    lab.window(Command::Queue { workspace: lab.key("rundr"), terminal: "t1".into(), text: text.into(), origin, record }).expect("queued");
}

fn working(lab: &Lab) {
    lab.fake.report("t1", "claude-code", "working");
}

fn idle(lab: &Lab) {
    lab.fake.report("t1", "claude-code", "idle");
}

#[test]
fn a_note_queued_behind_a_working_agent_is_typed_at_the_turn_end_answered_by_the_next_and_shows_exactly_the_edit() {
    let mut lab = lab();
    let repo = repo(&lab);
    working(&lab);
    lab.start();
    let home = lab.home.to_path_buf();
    let dir = ledger::resolve(&repo, &home).expect("the working tree's store");

    // The window: the record is written first (state queued), then the engine is asked to hold the message.
    let now = lab.now();
    let record = Record::of(note_seed(), &lab.key("rundr"), "[rundr] 1 review note on all changes", "t1", "Claude Code", now, None, State::Queued);
    let id = sendstore::add(&dir, now, record).expect("a record");
    queue(&lab, "[rundr] 1 review note on all changes", Origin::Note { place: "a.txt:2".into() }, Some(id.clone()));
    lab.quiet(600);
    assert!(lab.sends().is_empty(), "the agent works: nothing is typed: {:?}", lab.sends());
    assert_eq!(sendstore::load(&dir).records[0].state, State::Queued);

    // The turn ends (the first working → idle): the engine types the note once, `if: idle`, never forced.
    // The agent's program starts on what it is typed within the core's few seconds: the core's answer says it started.
    let program = lab.fake.clone();
    let starter = std::thread::spawn(move || {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(8);
        while program.sends().is_empty() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        program.report("t1", "claude-code", "working");
    });
    idle(&lab);
    assert!(lab.until(8.0, |l| l.sends().len() == 1), "the note was typed: {:?}", lab.said.lines());
    starter.join().expect("the program's thread");
    let call = lab.sends().remove(0);
    assert_eq!((call.terminal.as_str(), call.only_if.as_deref(), call.force), ("t1", Some("idle"), false), "{call:?}");
    assert!(lab.until(5.0, |_| matches!(sendstore::load(&dir).records[0].state, State::Working { .. } | State::Sent | State::NotStarted)), "the record learned what the core said");
    let after_send = sendstore::load(&dir).records.remove(0);
    let snapshot = after_send.snapshot.clone().expect("the tree was kept just before the send");
    let State::Working { turn: sent_turn, .. } = after_send.state else { panic!("the core says the agent started: {:?}", after_send.state) };

    // The record is not answered by anything but the core's turn ending: not by time, not by the status it already has.
    lab.advance(120_000);
    let effects = follow(&lab, &dir);
    assert!(!effects.contains(&rundr_automations::sendrec::Effect::Answered), "no answer before the turn ended: {effects:?}");
    assert!(matches!(sendstore::load(&dir).records[0].state, State::Working { .. }), "{:?}", sendstore::load(&dir).records[0].state);

    // The agent's program works on it: it edits a file, then the turn ends.
    working(&lab);
    follow(&lab, &dir);
    std::fs::write(repo.join("a.txt"), "one\ntwo, as asked\nthree\n").expect("the agent's edit");
    idle(&lab);
    let effects = follow(&lab, &dir);
    assert!(effects.contains(&rundr_automations::sendrec::Effect::Answered), "the turn ended by the core's own record: {effects:?}");
    let answered = sendstore::load(&dir).records.remove(0);
    assert!(matches!(answered.state, State::Answered { .. }), "{:?}", answered.state);
    assert!(fact(&lab, "t1").and_then(|f| f.turn).unwrap_or(0) > sent_turn, "the core's turn moved past the send's");

    // "N files changed since your note": the snapshot against the tree now.
    let counted = ledger::count(&dir, &repo, &home, &id, lab.now()).expect("counted");
    let counted = counted.records.iter().find(|r| r.id == id).expect("the record").clone();
    assert_eq!(counted.changed, Some(1), "one file changed since the note");

    // "Show changes": the Review source reads the snapshot against the working tree: exactly that edit and nothing else.
    let (root, key) = rundr_explain::change::work_tree_of(&repo).expect("a working tree");
    let snaps = rundr_explain::snapshot::dir_for(&home, &key, &root.to_string_lossy()).expect("the snapshot folder");
    let manifest = rundr_explain::snapshot::find(&snaps, &snapshot).expect("the snapshot is kept");
    let read = rundr_explain::snapshot::load(&root, &snaps, &manifest).expect("read against the tree now");
    let paths: Vec<&str> = read.index.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a.txt"], "only the edited file");
    assert!(read.patch.contains("-two\n") && read.patch.contains("+two, as asked\n"), "exactly the edit:\n{}", read.patch);
    assert!(!read.patch.contains("three\n+") && !read.patch.contains("-three") && !read.patch.contains("-one"), "and nothing else:\n{}", read.patch);
    // The repository itself was never written to by any of it: its only changes are the agent's.
    let status = Process::new("git").args(["status", "--porcelain"]).current_dir(&repo).output().expect("git status");
    assert_eq!(String::from_utf8_lossy(&status.stdout).trim(), "M a.txt");
    // The window closed meanwhile and opens again: the same events resolve the record and send nothing.
    let sent = lab.sends().len();
    follow(&lab, &dir);
    assert_eq!(lab.sends().len(), sent, "following a record types nothing");
    let _ = Event::Cannot;
}

#[test]
fn two_queued_messages_go_one_per_turn_end_in_order_and_the_second_waits_for_the_next() {
    let mut lab = lab();
    working(&lab);
    lab.start();
    queue(&lab, "first thing", Origin::Message, None);
    queue(&lab, "second thing", Origin::Message, None);
    lab.quiet(600);
    assert!(lab.sends().is_empty(), "working: nothing typed");
    // Turn one ends: the first goes alone.
    idle(&lab);
    assert!(lab.until(8.0, |l| l.sends().len() == 1), "{:?}", lab.said.lines());
    assert_eq!(lab.sends()[0].text, "first thing");
    lab.quiet(800);
    assert_eq!(lab.sends().len(), 1, "the second does not go on the same rest: {:?}", lab.sends());
    // It starts working on the first and ends: now the second goes.
    working(&lab);
    lab.quiet(400);
    assert_eq!(lab.sends().len(), 1, "working again: still one");
    idle(&lab);
    assert!(lab.until(8.0, |l| l.sends().len() == 2), "{:?}", lab.said.lines());
    assert_eq!(lab.sends()[1].text, "second thing");
    assert!(lab.sends().iter().all(|c| !c.force && c.only_if.as_deref() == Some("idle")), "{:?}", lab.sends());
}
