//! The tracker: what it asks for, what it drops, when it writes, what it says in the log. Over a git that is a table.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rundr_board::{Actor, TaskRow, TaskState, places_file};
use rundr_core::git::RanBytes;
use rundr_testkit::tmp::Tmp;

use super::tests::{Fake, stat, tree, Tree};
use super::*;

#[derive(Default)]
struct Lines(Mutex<Vec<String>>);

impl crate::log::Log for Lines {
    fn line(&self, kind: &str, text: &str) {
        self.0.lock().unwrap().push(format!("{kind}: {text}"));
    }
}

impl Lines {
    fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

fn row(id: &str, state: TaskState, folder: Option<&str>) -> TaskRow {
    let mut labels = BTreeMap::new();
    if let Some(f) = folder {
        labels.insert("rundr.folder".to_owned(), f.to_owned());
        labels.insert("rundr.branch".to_owned(), "work".to_owned());
    }
    TaskRow {
        id: id.into(),
        channel: String::new(),
        title: String::new(),
        state,
        owner: Actor::person("wes"),
        assigned: None,
        holder: None,
        until: None,
        needs: vec![],
        waiting_on: vec![],
        hold: None,
        outcome: None,
        labels,
        created_at: 0,
        changed_at: 0,
        claimed_at: None,
        last_post_at: 0,
        replies: 0,
        epoch: 0,
        proposed: false,
        text_by: None,
    }
}

fn claimed(id: &str, folder: &str) -> TaskRow {
    row(id, TaskState::Claimed, Some(folder))
}

/// A tracker over `probe`, its board folder, the log, and the channel the workers answer on.
struct Rig {
    dir: Tmp,
    tracker: Tracker,
    log: Lines,
    tx: Sender<Landed>,
    rx: Receiver<Landed>,
}

impl Rig {
    fn new(probe: Arc<dyn Probe>) -> Rig {
        let dir = Tmp::new("places-tracker");
        let tracker = Tracker::with(dir.to_path_buf(), probe, Pool::new(2));
        let (tx, rx) = channel();
        Rig { dir, tracker, log: Lines::default(), tx, rx }
    }

    /// A look at `now`: the answer of the worker, if the machine started one.
    fn look(&mut self, now: Ms, tasks: &[TaskRow]) -> Option<Landed> {
        let tx = self.tx.clone();
        self.tracker.look(now, tasks, &self.log, move |l| tx.send(l).unwrap());
        self.rx.recv_timeout(Duration::from_millis(if self.tracker.wake().is_none() { 20_000 } else { 300 })).ok()
    }

    /// A look and the landing of its answer.
    fn read(&mut self, now: Ms, tasks: &[TaskRow]) {
        let landed = self.look(now, tasks).expect("the worker answers");
        self.tracker.landed(now, landed, &self.log);
    }

    fn file(&self) -> Option<rundr_board::Places> {
        places_file::read(&self.dir).unwrap().map(|l| l.value)
    }

    fn forget_file(&self) {
        std::fs::remove_file(self.dir.join(places_file::FILE)).unwrap();
    }
}

fn a_tree() -> Tree {
    Tree { committed: stat(&[("1", "0", "a.rs")]), ..tree("/r/.git") }
}

#[test]
fn only_claimed_or_blocked_tasks_with_a_folder_are_wanted() {
    let tasks = [
        row("1", TaskState::Claimed, Some("/w/a")),
        row("2", TaskState::Blocked, Some("/w/b")),
        row("3", TaskState::Ready, Some("/w/c")),
        row("4", TaskState::Completed, Some("/w/d")),
        row("5", TaskState::Claimed, None),
    ];
    assert_eq!(wants(&tasks), [Want { task: "1".into(), folder: "/w/a".into(), branch: Some("work".into()) }, Want { task: "2".into(), folder: "/w/b".into(), branch: Some("work".into()) }]);
}

#[test]
fn the_tracker_writes_places_json_only_when_the_places_changed_and_says_a_missing_folder_once() {
    let mut rig = Rig::new(Arc::new(Fake::default().tree("/w/a", "/w/a", a_tree())));
    let tasks = [claimed("1", "/w/a"), claimed("2", "/w/gone")];
    rig.read(1_000, &tasks);
    let first = rig.file().unwrap();
    assert_eq!((first.at, first.places.len(), first.places[0].task.as_str(), first.places[0].at), (1_000, 1, "1", 1_000));
    rig.forget_file();
    rig.read(40_000, &tasks);
    assert!(rig.file().is_none(), "the same places, read again, are not written again");
    assert_eq!(rig.log.all().len(), 1, "{:?}", rig.log.all());
    assert!(rig.log.all()[0].contains("/w/gone") && rig.log.all()[0].contains("No such file"));
    rig.read(80_000, &[]);
    let empty = rig.file().unwrap();
    assert_eq!((empty.at, empty.places.len()), (80_000, 0), "no task works anywhere: the file says so");
    assert_eq!(rig.tracker.wake(), None);
    rig.read(120_000, &tasks);
    assert_eq!(rig.log.all().len(), 2, "a folder that went and came back is said again");
    rig.forget_file();
    rig.read(150_000, &tasks);
    assert!(rig.file().is_none());
    rig.read(121_000 + FRESH, &tasks);
    assert_eq!(rig.file().unwrap().places[0].at, 121_000 + FRESH, "a place that did not change is written again after a while, so its time says the read is not old");
}

#[test]
fn the_answer_of_a_read_that_was_given_up_is_dropped_and_the_next_one_is_taken() {
    let mut rig = Rig::new(Arc::new(Fake::default().tree("/w/a", "/w/a", a_tree())));
    let tasks = [claimed("1", "/w/a")];
    let lost = rig.look(0, &tasks).unwrap();
    assert!(rig.look(1_000, &tasks).is_none() && rig.tracker.wake() == Some(when::LIMIT), "one read at a time; a look is asked for at the limit");
    assert!(rig.look(when::LIMIT, &tasks).is_none() && rig.log.all().iter().any(|l| l.contains("given up")));
    let next = rig.look(when::LIMIT + when::EVERY, &tasks).unwrap();
    rig.tracker.landed(when::LIMIT + when::EVERY, lost, &rig.log);
    assert!(rig.file().is_none(), "a late answer of an abandoned read writes nothing");
    rig.tracker.landed(when::LIMIT + when::EVERY, next, &rig.log);
    assert_eq!(rig.file().unwrap().places.len(), 1);
}

#[test]
fn the_answer_for_a_set_that_is_no_longer_the_current_one_is_not_written() {
    let mut rig = Rig::new(Arc::new(Fake::default().tree("/w/a", "/w/a", a_tree()).tree("/w/b", "/w/b", a_tree())));
    let old = rig.look(1_000, &[claimed("1", "/w/a"), claimed("2", "/w/b")]).unwrap();
    assert!(rig.look(2_000, &[claimed("1", "/w/a")]).is_none(), "task 2 was released while the read ran");
    rig.tracker.landed(2_000, old, &rig.log);
    assert!(rig.file().is_none(), "the released task is not written");
    rig.read(3_000, &[claimed("1", "/w/a")]);
    assert_eq!(rig.file().unwrap().places.iter().map(|p| p.task.as_str()).collect::<Vec<_>>(), ["1"]);
}

#[test]
fn a_worker_that_is_lost_still_answers() {
    let (tx, rx) = channel();
    let answer = Answer { done: Some(move |l: Landed| tx.send(l).unwrap()), nth: 4, at: 9, keys: vec![("1".into(), "/w/a".into())] };
    drop(answer);
    let landed = rx.try_recv().expect("a dropped answer is sent");
    assert_eq!((landed.nth, landed.at, landed.read.is_none()), (4, 9, true));
}

/// A git that panics: a bug in a read must not stop the engine or leave the machine running.
struct Boom;

impl Probe for Boom {
    fn git(&self, _: &Path, _: &[&str], _: Duration) -> Option<RanBytes> {
        panic!("a read that fails");
    }
}

#[test]
fn a_read_that_panics_leaves_the_file_as_it_was_and_is_said_once() {
    let mut rig = Rig::new(Arc::new(Boom));
    let tasks = [claimed("1", "/w/a")];
    rig.read(1_000, &tasks);
    rig.read(40_000, &tasks);
    assert!(rig.file().is_none());
    assert_eq!(rig.log.all().len(), 1, "said once: {:?}", rig.log.all());
}

#[test]
fn a_folder_whose_git_did_not_answer_is_asked_again_only_after_a_growing_wait() {
    let mut fake = Fake::default().tree("/w/a", "/w/a", a_tree()).tree("/w/hang", "/w/hang", tree("/r/.git"));
    fake.silent.push("/w/hang".into());
    let fake = Arc::new(fake);
    let mut rig = Rig::new(fake.clone());
    let tasks = [claimed("1", "/w/a"), claimed("2", "/w/hang")];
    let asked = |fake: &Fake| fake.calls().iter().filter(|(cwd, _)| cwd == "/w/hang").count();
    rig.read(1_000, &tasks);
    assert_eq!(asked(&fake), 1);
    rig.read(40_000, &tasks);
    assert_eq!(asked(&fake), 1, "a minute's wait after the first");
    rig.read(70_000, &tasks);
    assert_eq!(asked(&fake), 2);
    rig.read(110_000, &tasks);
    assert_eq!(asked(&fake), 2, "two minutes after the second");
    rig.read(200_000, &tasks);
    assert_eq!(asked(&fake), 3);
    assert_eq!(rig.file().unwrap().places.iter().map(|p| p.task.as_str()).collect::<Vec<_>>(), ["1"]);
    assert_eq!(rig.log.all().len(), 1, "said once: {:?}", rig.log.all());
}
