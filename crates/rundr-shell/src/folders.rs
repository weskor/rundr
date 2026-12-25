//! Asking git about the folders terminals are in, and noticing that a repository changed, without the UI thread
//! ever touching a file or waiting on a process.
//!
//! The UI thread only says which (machine, folder) pairs to look at (`Folders::ask`) and which are still in use
//! (`Folders::retain`); both take a lock for a moment. A small fixed pool of workers runs git (here for this
//! computer's folders, through the core's `machine.exec` for another machine's) and posts the answer back. One more
//! thread watches the repositories of the answers (`git::repo_stamp`) and asks again when a commit, a checkout or a fetch
//! moved a file, as herdr-app's spaces list does (`defaults/mods/spaces/main.js`: the stamp is taken when a look starts, a
//! look is never started while one of the same folder is out, and what is asked meanwhile is looked at once more).

use rundr_core::git;
use rundr_core::hc::Core;
use rundr_core::model::FolderInfo;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// How many looks run at once.
const WORKERS: usize = 3;

/// How often the watched repositories' files are looked at.
const WATCH_EVERY: Duration = Duration::from_secs(1);

/// A folder to look at: the machine it is on (`None`: this one) and its path.
pub type Key = (Option<String>, String);

/// What a look needs besides its key.
#[derive(Clone)]
pub struct Job {
    pub core: Option<Arc<Core>>,
    pub home: String,
}

/// The looks wanted, the looks running, and the order between them.
#[derive(Default)]
pub struct Queue {
    pending: VecDeque<Key>,
    running: HashSet<Key>,
    /// Asked while running: looked at once more when it ends (what it saw may be older than the ask).
    again: HashSet<Key>,
}

impl Queue {
    /// Wants a look at `key`. Never a second one of the same key at once: one already waiting covers it, one running
    /// runs again after. Whether a look was added to the waiting ones.
    pub fn ask(&mut self, key: Key) -> bool {
        if self.running.contains(&key) {
            self.again.insert(key);
            false
        } else if self.pending.contains(&key) {
            false
        } else {
            self.pending.push_back(key);
            true
        }
    }

    /// The next look to run, now counted as running. A remote machine has one look at a time (its calls can take
    /// seconds), so a slow machine cannot take every worker.
    pub fn take(&mut self) -> Option<Key> {
        let at = self.pending.iter().position(|(on, _)| on.as_ref().is_none_or(|m| !self.running.iter().any(|(r, _)| r.as_ref() == Some(m))))?;
        let key = self.pending.remove(at)?;
        self.running.insert(key.clone());
        Some(key)
    }

    /// A look ended; whether it must run again.
    pub fn done(&mut self, key: &Key) -> bool {
        self.running.remove(key);
        let again = self.again.remove(key);
        if again {
            self.pending.push_back(key.clone());
        }
        again
    }

    /// Drops the looks (waiting, or wanted again) at folders no terminal is in any more.
    pub fn retain(&mut self, keep: &HashSet<Key>) {
        self.pending.retain(|k| keep.contains(k));
        self.again.retain(|k| keep.contains(k));
    }
}

/// One watched repository: its facts, the stamp of its files when last looked at, and the folders that are in it.
struct Watch {
    info: FolderInfo,
    stamp: u128,
    keys: HashSet<Key>,
}

/// A repository is the pair (common git directory, the checkout's own git directory).
type Repo = (String, String);

#[derive(Default)]
struct Watches(HashMap<Repo, Watch>);

impl Watches {
    /// `key` is in the repository `info` names (`None`: in none): watched from `stamp`, which counts only for a new watch
    /// (an old one keeps the stamp it has, so a change in between is still seen).
    fn put(&mut self, key: &Key, info: Option<(FolderInfo, u128)>) {
        let repo = info.as_ref().map(|(i, _)| (i.repo.clone(), i.git_dir.clone()));
        for (r, w) in &mut self.0 {
            if Some(r) != repo.as_ref() {
                w.keys.remove(key);
            }
        }
        if let (Some(repo), Some((info, stamp))) = (repo, info) {
            let w = self.0.entry(repo).or_insert(Watch { info: info.clone(), stamp, keys: HashSet::new() });
            w.info = info;
            w.keys.insert(key.clone());
        }
        self.0.retain(|_, w| !w.keys.is_empty());
    }

    fn retain(&mut self, keep: &HashSet<Key>) {
        for w in self.0.values_mut() {
            w.keys.retain(|k| keep.contains(k));
        }
        self.0.retain(|_, w| !w.keys.is_empty());
    }

    /// What to stamp (no file is read here: the lock is held).
    fn snapshot(&self) -> Vec<(Repo, FolderInfo, u128)> {
        self.0.iter().map(|(r, w)| (r.clone(), w.info.clone(), w.stamp)).collect()
    }

    /// The stamps found: the folders of each repository whose stamp moved, and the new stamps kept.
    fn moved(&mut self, now: Vec<(Repo, u128)>) -> Vec<Key> {
        let mut keys = Vec::new();
        for (repo, stamp) in now {
            if let Some(w) = self.0.get_mut(&repo).filter(|w| w.stamp != stamp) {
                w.stamp = stamp;
                keys.extend(w.keys.iter().cloned());
            }
        }
        keys
    }
}

#[derive(Default)]
struct State {
    queue: Queue,
    jobs: HashMap<Key, Job>,
    watches: Watches,
    closed: bool,
}

struct Shared {
    state: Mutex<State>,
    work: Condvar,
    tick: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What git said of a folder: the machine and path asked about, what it found, and whether it is a repository.
pub struct Answered {
    pub on: Option<String>,
    pub cwd: String,
    pub info: FolderInfo,
    pub repo: bool,
}

/// What a worker does after it left an answer: the window posts an update that takes the answers ([`Folders::take_answers`]).
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// The workers and the watcher; they start with the first look and end with this.
pub struct Folders {
    shared: Arc<Shared>,
    wake: Wake,
    answers: (Sender<Answered>, Receiver<Answered>),
    started: bool,
}

impl Folders {
    pub fn new(wake: Wake) -> Self {
        Folders { shared: Arc::new(Shared { state: Mutex::new(State::default()), work: Condvar::new(), tick: Condvar::new() }), wake, answers: channel(), started: false }
    }

    /// The answers the workers left, in the order they came.
    pub fn take_answers(&self) -> Vec<Answered> {
        self.answers.1.try_iter().collect()
    }

    /// Wants a look at `key`.
    pub fn ask(&mut self, key: Key, job: Job) {
        if !self.started {
            self.started = true;
            for _ in 0..WORKERS {
                let (shared, wake, answers) = (self.shared.clone(), self.wake.clone(), self.answers.0.clone());
                let _ = std::thread::Builder::new().name("rundr-git".into()).spawn(move || work(&shared, &wake, &answers));
            }
            let shared = self.shared.clone();
            let _ = std::thread::Builder::new().name("rundr-git-watch".into()).spawn(move || watch(&shared));
        }
        let mut state = self.shared.lock();
        state.jobs.insert(key.clone(), job);
        if state.queue.ask(key) {
            self.shared.work.notify_one();
        }
    }

    /// Only these folders have terminals in them: the rest is forgotten.
    pub fn retain(&mut self, keep: &HashSet<Key>) {
        let mut state = self.shared.lock();
        state.queue.retain(keep);
        state.jobs.retain(|k, _| keep.contains(k));
        state.watches.retain(keep);
    }
}

impl Drop for Folders {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.work.notify_all();
        self.shared.tick.notify_all();
    }
}

/// What git says about `key`, and whether it is a repository (or could not be told: asked again later). `None` when
/// the machine is not reachable at all.
fn look(key: &Key, job: &Job) -> Option<(FolderInfo, bool)> {
    let (on, cwd) = key;
    match (on, &job.core) {
        (None, _) if *cwd == job.home => Some((FolderInfo { top: cwd.clone(), ..Default::default() }, false)),
        (None, _) => Some(git::local(cwd)),
        (Some(machine), Some(core)) => Some(git::remote(core, machine, cwd)),
        (Some(_), None) => None,
    }
}

fn work(shared: &Shared, wake: &Wake, answers: &Sender<Answered>) {
    loop {
        let (key, job) = {
            let mut state = shared.lock();
            loop {
                if state.closed {
                    return;
                }
                match state.queue.take() {
                    Some(key) => match state.jobs.get(&key).cloned() {
                        Some(job) => break (key, job),
                        None => {
                            state.queue.done(&key);
                        }
                    },
                    None => state = shared.work.wait(state).unwrap_or_else(|e| e.into_inner()),
                }
            }
        };
        let answer = look(&key, &job);
        // Of this computer's repositories, the files to watch; read here, not under the lock.
        let watched = answer.as_ref().filter(|(info, repo)| key.0.is_none() && *repo && !info.repo.is_empty() && !info.git_dir.is_empty()).map(|(info, _)| (info.clone(), git::repo_stamp(info)));
        {
            let mut state = shared.lock();
            if answer.is_some() {
                state.watches.put(&key, watched);
            }
            if state.queue.done(&key) {
                shared.work.notify_one();
            }
        }
        if let Some((info, repo)) = answer {
            let (on, cwd) = key;
            if answers.send(Answered { on, cwd, info, repo }).is_ok() {
                wake();
            }
        }
    }
}

fn watch(shared: &Shared) {
    loop {
        let snapshot = {
            let mut state = shared.lock();
            if state.closed {
                return;
            }
            state = shared.tick.wait_timeout(state, WATCH_EVERY).unwrap_or_else(|e| e.into_inner()).0;
            if state.closed {
                return;
            }
            state.watches.snapshot()
        };
        let now: Vec<(Repo, u128)> = snapshot.into_iter().map(|(repo, info, _)| (repo, git::repo_stamp(&info))).collect();
        let mut state = shared.lock();
        let mut woke = false;
        for key in state.watches.moved(now) {
            woke |= state.queue.ask(key);
        }
        if woke {
            shared.work.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(on: Option<&str>, cwd: &str) -> Key {
        (on.map(str::to_owned), cwd.to_owned())
    }

    fn info(repo: &str) -> FolderInfo {
        FolderInfo { repo: repo.into(), git_dir: repo.into(), ..Default::default() }
    }

    #[test]
    fn a_folder_is_looked_at_once_at_a_time_and_once_more_if_asked_meanwhile() {
        let mut q = Queue::default();
        let src = key(None, "/src");
        assert!(q.ask(src.clone()));
        assert!(!q.ask(src.clone()), "one is already waiting");
        assert_eq!(q.take(), Some(src.clone()));
        assert!(q.take().is_none());
        assert!(!q.ask(src.clone()), "one is running: no second one starts");
        assert!(q.take().is_none());
        assert!(q.done(&src), "what was asked meanwhile is looked at once more");
        assert_eq!(q.take(), Some(src.clone()));
        assert!(!q.done(&src));
        assert!(q.take().is_none());
    }

    #[test]
    fn another_machine_has_one_look_at_a_time_and_does_not_hold_up_this_one() {
        let mut q = Queue::default();
        let (a, b, here) = (key(Some("vps"), "/a"), key(Some("vps"), "/b"), key(None, "/c"));
        for k in [&a, &b, &here] {
            q.ask(k.clone());
        }
        assert_eq!(q.take(), Some(a.clone()));
        assert_eq!(q.take(), Some(here), "the second look at vps waits, this computer's does not");
        assert!(q.take().is_none());
        q.done(&a);
        assert_eq!(q.take(), Some(b));
    }

    #[test]
    fn folders_no_terminal_is_in_are_forgotten() {
        let mut q = Queue::default();
        let (a, b) = (key(None, "/a"), key(None, "/b"));
        q.ask(a.clone());
        q.ask(b.clone());
        q.retain(&[b.clone()].into());
        assert_eq!(q.take(), Some(b));
        assert!(q.take().is_none());
    }

    #[test]
    fn a_repository_changing_asks_for_each_folder_in_it_once_per_change() {
        let mut w = Watches::default();
        let (a, b, other) = (key(None, "/repo/a"), key(None, "/repo/b"), key(None, "/elsewhere"));
        w.put(&a, Some((info("/repo/.git"), 10)));
        w.put(&b, Some((info("/repo/.git"), 99)));
        w.put(&other, Some((info("/other/.git"), 5)));
        let repo = ("/repo/.git".to_owned(), "/repo/.git".to_owned());
        let stamps = |n| vec![(repo.clone(), n), (("/other/.git".to_owned(), "/other/.git".to_owned()), 5)];
        assert!(w.moved(stamps(10)).is_empty(), "a folder joining a watch does not change the watch's stamp");
        let mut moved = w.moved(stamps(11));
        moved.sort();
        assert_eq!(moved, vec![a, b], "both folders in the repository, not the other repository's");
        assert!(w.moved(stamps(11)).is_empty(), "the new stamp is kept: no second ask for one change");
    }

    #[test]
    fn a_folder_that_is_no_repository_is_not_watched() {
        let mut w = Watches::default();
        let a = key(None, "/repo/a");
        w.put(&a, Some((info("/repo/.git"), 1)));
        w.put(&a, None);
        assert!(w.snapshot().is_empty(), "no folder is in it any more, so nothing is stat'ed for it");
        w.put(&a, Some((info("/repo/.git"), 1)));
        w.retain(&HashSet::new());
        assert!(w.snapshot().is_empty());
    }
}
