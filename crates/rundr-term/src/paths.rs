//! File paths in terminal text: which word is one (pure), whether the file exists (a worker's, never the window's thread), and what is remembered of it.
//!
//! A token is a path to be looked at when it has a `/` or a dot or names a place (`:42`), after the quotes, brackets and punctuation around it, a place
//! after it (`:42`, `:42:7`, `:42-50`, `(42,7)`) and a diff's `a/` and `b/` are taken off. It is a link only when the file exists, resolved against the
//! terminal's folder and, failing that, against the space's folder; a folder is a link only when the token ends in `/`.
//! The look at the disk is made by a job the window hands to a thread ([`Looks::ask`]): hovering finds nothing until the answer is in, and never waits for it. The pointer resting on a path starts its
//! look even without the link modifier (nothing is underlined then), so a right press on it, which asks the same question, finds the answer in.

use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Where in a file a path points: a line, the end of a range of lines, a column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    pub line: Option<u32>,
    pub end: Option<u32>,
    pub col: Option<u32>,
}

/// A word of the text that may be a path: where it is, the names to look for (a diff's `a/x` is `x` as well) and where in the file it points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub range: Range<usize>,
    pub names: Vec<String>,
    pub spot: Spot,
    /// It ends in `/`: a folder.
    pub dir: bool,
}

/// What breaks a word: spaces, quotes, backticks and the brackets that hold a path in prose.
fn breaks(c: char) -> bool {
    c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '`' | '<' | '>' | '[' | ']' | '{' | '}' | '|' | '\u{201c}' | '\u{201d}' | '\u{2018}' | '\u{2019}')
}

fn digits(s: &str) -> Option<u32> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

/// The longest word looked at: a longer run of non-space text is no path (and costs a pointer move nothing).
const LONGEST: usize = 4096;

/// `head` without the punctuation a sentence puts after a path (and a `)` that closes nothing in it): one pass, the brackets counted once.
fn trimmed(s: &str) -> &str {
    let (opens, mut closes) = s.bytes().fold((0usize, 0usize), |(o, c), b| (o + usize::from(b == b'('), c + usize::from(b == b')')));
    let mut end = s.len();
    loop {
        let head = s[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
        let mut next = head.len();
        if head.ends_with(')') && closes > opens {
            next -= 1;
            closes -= 1;
        }
        if next == end {
            return &s[..end];
        }
        end = next;
    }
}

/// The place a word ends in, and what is left of it: `a.rs:42:7`, `a.rs:42-50`, `a.rs(42,7)`, `a.rs(42)`.
fn place(word: &str) -> (&str, Spot) {
    if let Some(inner) = word.strip_suffix(')')
        && let Some((head, args)) = inner.rsplit_once('(')
    {
        let spot = match args.split_once(',') {
            Some((l, c)) => digits(l).zip(digits(c)).map(|(l, c)| Spot { line: Some(l), end: None, col: Some(c) }),
            None => digits(args).map(|l| Spot { line: Some(l), ..Spot::default() }),
        };
        if let Some(spot) = spot {
            return (head, spot);
        }
    }
    let Some((head, last)) = word.rsplit_once(':') else { return (word, Spot::default()) };
    if let Some((a, b)) = last.split_once('-')
        && let (Some(a), Some(b)) = (digits(a), digits(b))
    {
        return (head, Spot { line: Some(a), end: Some(b), col: None });
    }
    let Some(last) = digits(last) else { return (word, Spot::default()) };
    match head.rsplit_once(':') {
        Some((h, line)) if digits(line).is_some() => (h, Spot { line: digits(line), end: None, col: Some(last) }),
        _ => (head, Spot { line: Some(last), end: None, col: None }),
    }
}

/// The path word covering byte `at` of `text`, or none when it is not shaped like one. No disk: whether it exists is [`Looks`]'s.
pub fn token(text: &str, at: usize) -> Option<Token> {
    if !text.is_char_boundary(at) || text[at..].chars().next().is_none_or(breaks) {
        return None;
    }
    let start = text[..at].char_indices().rev().find(|(_, c)| breaks(*c)).map_or(0, |(i, c)| i + c.len_utf8());
    let end = text[at..].char_indices().find(|(_, c)| breaks(*c)).map_or(text.len(), |(i, _)| at + i);
    if end - start > LONGEST {
        return None;
    }
    let word = &text[start..end];
    let lead = word.len() - word.trim_start_matches('(').len();
    let word = &word[lead..];
    let start = start + lead;
    let (word, spot) = place(trimmed(word));
    let word = trimmed(word);
    if word.is_empty() || word.contains("://") || word.starts_with(['-', '#']) || !word.chars().any(char::is_alphabetic) {
        return None;
    }
    // A scheme (`mailto:x`, `file:x`) is an address, not a path.
    if word.split_once(':').is_some_and(|(s, _)| s.len() > 1 && s.bytes().all(|b| b.is_ascii_alphabetic())) {
        return None;
    }
    let shaped = word.contains('/') || word.contains('.') || spot.line.is_some();
    // The link covers the path and its place, not the punctuation after it.
    let covered = start + trimmed(&text[start..end]).len();
    if !shaped || at < start || at >= covered {
        return None;
    }
    let mut names = vec![word.to_owned()];
    if let Some(rest) = word.strip_prefix("a/").or_else(|| word.strip_prefix("b/"))
        && !rest.is_empty()
    {
        names.push(rest.to_owned());
    }
    Some(Token { range: start..covered, names, spot, dir: word.ends_with('/') })
}

/// What a look found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Where the file or folder really is (every link followed).
    pub real: PathBuf,
    /// Its path under the space's folder, `/`-separated, when it is inside it (empty for the folder itself): none for what is outside it (a `..` out of it, an absolute
    /// path elsewhere, a link that leaves it), judged by where it really is.
    pub rel: Option<String>,
}

impl Found {
    pub fn outside(&self) -> bool {
        self.rel.is_none()
    }
}

/// What a look is asked: the terminal's folder, the space's folder, the names, whether a folder is wanted.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub cwd: Option<PathBuf>,
    pub folder: Option<PathBuf>,
    pub names: Vec<String>,
    pub dir: bool,
}

fn expand(name: &str, base: &Path) -> Option<PathBuf> {
    let path = match name.strip_prefix("~/") {
        Some(rest) => std::env::home_dir()?.join(rest),
        None => PathBuf::from(name),
    };
    Some(if path.is_absolute() { path } else { base.join(path) })
}

/// Looks at the disk: the first name that is a file (a folder, when `dir`), under the terminal's folder and then the space's. **Blocks**: a worker's.
pub fn look(key: &Key) -> Option<Found> {
    let bases: Vec<&Path> = key.cwd.iter().chain(key.folder.iter().filter(|f| key.cwd.as_ref() != Some(*f))).map(PathBuf::as_path).collect();
    let real_folder = key.folder.as_ref().and_then(|f| f.canonicalize().ok());
    for base in bases {
        for name in &key.names {
            let Some(full) = expand(name, base) else { continue };
            let Ok(meta) = std::fs::metadata(&full) else { continue };
            if meta.is_dir() != key.dir || !(meta.is_dir() || meta.is_file()) {
                continue;
            }
            let Ok(real) = full.canonicalize() else { continue };
            let rel = real_folder.as_ref().and_then(|f| real.strip_prefix(f).ok()).map(|p| p.to_string_lossy().replace('\\', "/"));
            return Some(Found { rel, real });
        }
    }
    None
}

/// How long an answer is kept before the disk is looked at again (a file made since, or gone).
const KEPT: Duration = Duration::from_secs(10);
/// Most answers remembered.
const MOST: usize = 512;

enum Slot {
    /// A look is out (with the answer it replaces, if any).
    Asking(Option<Found>),
    Known(Option<Found>, Instant),
}

/// What is known of the paths looked at, per (folder, folder, names): a worker's answers, read by hovering. One per terminal; clones share it.
#[derive(Clone, Default)]
pub struct Looks {
    slots: Arc<Mutex<HashMap<Key, Slot>>>,
}

/// A job for a thread: what the window gives [`Looks::ask`] to run the look.
pub type Job = Box<dyn FnOnce() + Send>;

impl Looks {
    /// The file `key` names, if a look has found it. A key nobody looked at (or an old answer) is handed to `start` as a job and answers nothing until it has
    /// run: this call touches no disk and never waits.
    pub fn ask(&self, key: &Key, start: &dyn Fn(Job)) -> Option<Found> {
        let prior = {
            let mut slots = self.slots.lock().ok()?;
            let prior = match slots.get(key) {
                Some(Slot::Asking(prior)) => return prior.clone(),
                Some(Slot::Known(found, at)) if at.elapsed() < KEPT => return found.clone(),
                Some(Slot::Known(found, _)) => found.clone(),
                None => None,
            };
            if slots.len() >= MOST {
                slots.retain(|_, s| matches!(s, Slot::Asking(_)));
            }
            slots.insert(key.clone(), Slot::Asking(prior.clone()));
            prior
        };
        let mut pending = Pending { slots: self.slots.clone(), key: Some(key.clone()) };
        start(Box::new(move || {
            let Some(key) = pending.key.take() else { return };
            let found = look(&key);
            if let Ok(mut slots) = pending.slots.lock() {
                slots.insert(key, Slot::Known(found, Instant::now()));
            }
        }));
        prior
    }
}

/// A look that is out: if its job is dropped without having run (a [`Queue`] that was full), the key is free to be asked again.
struct Pending {
    slots: Arc<Mutex<HashMap<Key, Slot>>>,
    key: Option<Key>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(key) = self.key.take()
            && let Ok(mut slots) = self.slots.lock()
        {
            slots.remove(&key);
        }
    }
}

/// The window's one [`Queue`] for the looks at the disk of every terminal: two threads, started on first use. Not a thread per word: a mount that does not answer holds one.
pub fn queue() -> &'static Queue {
    static QUEUE: std::sync::LazyLock<Queue> = std::sync::LazyLock::new(|| Queue::start("rundr-path-look", 2));
    &QUEUE
}

/// Most jobs waiting in a [`Queue`].
const WAITING: usize = 4;

/// The line the window's looks wait in for the few threads that run them: bounded, newest first. A look waits only while the pointer can still be on its word, so when the
/// line is full the oldest is dropped (its [`Looks`] slot is freed), and a look that hangs (a mount that does not answer) holds one thread, never one more per word.
#[derive(Clone, Default)]
pub struct Queue {
    shared: Arc<(Mutex<VecDeque<Job>>, Condvar)>,
}

impl Queue {
    /// Starts `threads` workers, named `name`, that run what is pushed.
    pub fn start(name: &str, threads: usize) -> Queue {
        let queue = Queue::default();
        for _ in 0..threads {
            let shared = queue.shared.clone();
            let _ = std::thread::Builder::new().name(name.to_owned()).spawn(move || {
                let (jobs, ready) = &*shared;
                loop {
                    let mut line = jobs.lock().unwrap_or_else(PoisonError::into_inner);
                    let job = loop {
                        match line.pop_back() {
                            Some(job) => break job,
                            None => line = ready.wait(line).unwrap_or_else(PoisonError::into_inner),
                        }
                    };
                    drop(line);
                    // A look that panics costs that look, never the worker: the thread goes on to the next.
                    drop(std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)));
                }
            });
        }
        queue
    }

    /// Puts `job` first in line; the oldest waiting one goes when there are [`WAITING`] already.
    pub fn push(&self, job: Job) {
        let (jobs, ready) = &*self.shared;
        let dropped = {
            let mut line = jobs.lock().unwrap_or_else(PoisonError::into_inner);
            let dropped = (line.len() >= WAITING).then(|| line.pop_front()).flatten();
            line.push_back(job);
            dropped
        };
        ready.notify_one();
        drop(dropped);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, at: &str) -> Option<(String, Vec<String>, Spot, bool)> {
        let i = text.find(at).unwrap();
        token(text, i).map(|t| (text[t.range.clone()].to_owned(), t.names, t.spot, t.dir))
    }

    fn at(line: u32) -> Spot {
        Spot { line: Some(line), ..Spot::default() }
    }

    #[test]
    fn a_path_is_found_with_its_place_and_without_what_surrounds_it() {
        let cases: &[(&str, &str, &str, &[&str], Spot)] = &[
            ("see src/review/parse.rs:42 now", "parse", "src/review/parse.rs:42", &["src/review/parse.rs"], at(42)),
            ("crates/x/src/lib.rs:10:5", "lib", "crates/x/src/lib.rs:10:5", &["crates/x/src/lib.rs"], Spot { line: Some(10), end: None, col: Some(5) }),
            ("run ./scripts/test.sh", "test", "./scripts/test.sh", &["./scripts/test.sh"], Spot::default()),
            ("in app/src/main.rs.", "main", "app/src/main.rs", &["app/src/main.rs"], Spot::default()),
            ("error: src/a.rs:7: bad", "a.rs", "src/a.rs:7", &["src/a.rs"], at(7)),
            ("(src/a.rs:7)", "a.rs", "src/a.rs:7", &["src/a.rs"], at(7)),
            ("`src/a.rs`", "a.rs", "src/a.rs", &["src/a.rs"], Spot::default()),
            ("\"src/a.rs\"", "a.rs", "src/a.rs", &["src/a.rs"], Spot::default()),
            ("[src/a.rs:3]", "a.rs", "src/a.rs:3", &["src/a.rs"], at(3)),
            ("src/a.rs(12,5)", "a.rs", "src/a.rs(12,5)", &["src/a.rs"], Spot { line: Some(12), end: None, col: Some(5) }),
            ("src/a.rs:10-20", "a.rs", "src/a.rs:10-20", &["src/a.rs"], Spot { line: Some(10), end: Some(20), col: None }),
            ("+++ b/src/a.rs", "a.rs", "b/src/a.rs", &["b/src/a.rs", "src/a.rs"], Spot::default()),
            ("--- a/src/a.rs", "a.rs", "a/src/a.rs", &["a/src/a.rs", "src/a.rs"], Spot::default()),
            ("~/notes/todo.md", "todo", "~/notes/todo.md", &["~/notes/todo.md"], Spot::default()),
            ("/etc/hosts", "hosts", "/etc/hosts", &["/etc/hosts"], Spot::default()),
            ("Cargo.toml:3", "Cargo", "Cargo.toml:3", &["Cargo.toml"], at(3)),
            ("Makefile:12:", "Make", "Makefile:12", &["Makefile"], at(12)),
            ("see docs/", "docs", "docs/", &["docs/"], Spot::default()),
            ("../up/x.rs", "up", "../up/x.rs", &["../up/x.rs"], Spot::default()),
        ];
        for (text, hover, shown, names, spot) in cases {
            let got = word(text, hover).unwrap_or_else(|| panic!("{text:?}: no path"));
            assert_eq!((got.0.as_str(), got.1, got.2), (*shown, names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>(), *spot), "{text:?}");
        }
        assert!(word("see docs/", "docs").unwrap().3);
    }

    #[test]
    fn words_that_are_not_shaped_like_a_path_are_none() {
        for (text, hover) in [("plain words here", "words"), ("a:b", "a:b"), ("https://example.com/a/b.rs", "a/b"), ("mailto:me@x.org", "me"), ("--flag", "flag"), ("...", "."), ("//", "/"), ("12:30", "12")] {
            assert_eq!(word(text, hover), None, "{text:?}");
        }
        // The pointer on the punctuation after a path, or on a space.
        assert_eq!(word("src/a.rs, then", ","), None);
        assert_eq!(token("src/a.rs x", 8), None);
    }

    #[test]
    fn a_word_that_names_no_file_is_no_link_and_a_folder_is_one_only_with_a_slash() {
        let tmp = tempfile::Builder::new().prefix("rundr-paths-").tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        let key = |names: &[&str], dir_wanted| Key { cwd: Some(dir.clone()), folder: None, names: names.iter().map(|n| (*n).to_owned()).collect(), dir: dir_wanted };
        assert!(look(&key(&["src/main.rs"], false)).is_some());
        assert_eq!(look(&key(&["src/gone.rs"], false)), None, "no such file");
        assert_eq!(look(&key(&["and/or"], false)), None);
        assert_eq!(look(&key(&["src"], false)), None, "a folder without its slash");
        assert_eq!(look(&key(&["src/"], true)).map(|f| f.real), Some(dir.join("src").canonicalize().unwrap()));
        assert_eq!(look(&key(&["src/main.rs"], true)), None, "a file where a folder is asked");
        assert_eq!(look(&key(&["b/src/main.rs", "src/main.rs"], false)).map(|f| f.real), Some(dir.join("src/main.rs").canonicalize().unwrap()), "a diff's b/ prefix");
    }

    #[test]
    fn what_leaves_the_space_folder_is_outside_by_where_it_really_is() {
        let tmp = tempfile::Builder::new().prefix("rundr-paths-").tempdir().unwrap();
        let top = tmp.path().to_path_buf();
        let (space, other) = (top.join("space"), top.join("other"));
        std::fs::create_dir_all(space.join("src")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(space.join("src/in.rs"), "x").unwrap();
        std::fs::write(other.join("secret.txt"), "x").unwrap();
        std::os::unix::fs::symlink(other.join("secret.txt"), space.join("src/link.txt")).unwrap();
        let key = |name: &str| Key { cwd: Some(space.join("src")), folder: Some(space.clone()), names: vec![name.to_owned()], dir: false };
        assert_eq!(look(&key("in.rs")).map(|f| f.outside()), Some(false));
        assert_eq!(look(&key("../../other/secret.txt")).map(|f| f.outside()), Some(true), "../ out of the folder");
        assert_eq!(look(&key(other.join("secret.txt").to_str().unwrap())).map(|f| f.outside()), Some(true), "an absolute path elsewhere");
        assert_eq!(look(&key("link.txt")).map(|f| (f.outside(), f.real)), Some((true, other.join("secret.txt").canonicalize().unwrap())), "a link is judged by where it goes");
        // Nothing to hold it against: nothing is inside.
        let none = Key { folder: None, ..key("in.rs") };
        assert_eq!(look(&none).map(|f| f.outside()), Some(true));
    }

    #[test]
    fn asking_never_looks_at_the_disk_itself_and_answers_once_the_job_has_run() {
        use std::cell::RefCell;
        let tmp = tempfile::Builder::new().prefix("rundr-paths-").tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let key = Key { cwd: Some(dir.clone()), folder: None, names: vec!["made-later.rs".to_owned()], dir: false };
        let looks = Looks::default();
        let jobs: RefCell<Vec<Job>> = RefCell::default();
        let start = |job: Job| jobs.borrow_mut().push(job);
        // The file is there before the first ask, and still the ask returns before any stat: the job is only handed over.
        std::fs::write(dir.join("made-later.rs"), "x").unwrap();
        assert_eq!(looks.ask(&key, &start), None);
        assert_eq!(jobs.borrow().len(), 1);
        assert_eq!(looks.ask(&key, &start), None, "one look at a time: a second ask starts none");
        assert_eq!(jobs.borrow().len(), 1);
        jobs.borrow_mut().pop().unwrap()();
        assert!(looks.ask(&key, &start).is_some());
        assert_eq!(jobs.borrow().len(), 0, "an answer is kept");
    }

    #[test]
    fn a_huge_word_costs_nothing_and_is_no_path() {
        let start = Instant::now();
        for word in [")".repeat(100_000), "(".repeat(100_000), format!("src/{}", "a)".repeat(50_000)), "a/b.rs".repeat(20_000)] {
            assert_eq!(token(&word, word.len() / 2), None, "{} chars", word.len());
            // The punctuation trim itself is one pass over any length.
            let _ = trimmed(&word);
        }
        assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
        // The trim keeps what the sentence does not own: a closing bracket that closes one, and every other one it strips.
        assert_eq!(trimmed("f(a)."), "f(a)");
        assert_eq!(trimmed("f(a))).,"), "f(a)");
        assert_eq!(trimmed("a.rs):"), "a.rs");
        assert_eq!(trimmed("a.rs)),)"), "a.rs");
    }

    #[test]
    fn a_full_line_drops_its_oldest_look_and_frees_its_key_and_a_look_that_hangs_holds_one_thread() {
        use std::sync::mpsc;
        let looks = Looks::default();
        let key = |n: usize| Key { cwd: None, folder: None, names: vec![format!("n{n}")], dir: false };
        // No worker yet: the line only holds.
        let queue = Queue::default();
        for n in 0..=WAITING {
            looks.ask(&key(n), &|job| queue.push(job));
        }
        assert_eq!(queue.shared.0.lock().unwrap().len(), WAITING, "bounded");
        // The oldest (n0) was dropped unrun: its key is asked again, not stuck as being looked at.
        let again = std::cell::Cell::new(0);
        looks.ask(&key(0), &|job| {
            again.set(again.get() + 1);
            drop(job);
        });
        assert_eq!(again.get(), 1);
        // One worker stuck in a look: what is pushed after it never starts a thread, and never more than WAITING wait.
        let (stuck, hold) = mpsc::channel::<()>();
        let (started, running) = mpsc::channel::<()>();
        let queue = Queue::start("rundr-test-look", 1);
        queue.push(Box::new(move || {
            started.send(()).unwrap();
            let _ = hold.recv();
        }));
        running.recv_timeout(Duration::from_secs(10)).unwrap();
        for n in 0..50 {
            looks.ask(&key(100 + n), &|job| queue.push(job));
        }
        assert_eq!(queue.shared.0.lock().unwrap().len(), WAITING);
        drop(stuck);
    }

    #[test]
    fn a_look_that_panics_does_not_stop_the_looks_after_it() {
        use std::sync::mpsc;
        let queue = Queue::start("rundr-test-look", 1);
        let (done, ran) = mpsc::channel::<usize>();
        for n in 0..4 {
            let done = done.clone();
            queue.push(Box::new(move || {
                if n % 2 == 0 {
                    panic!("a look that fails");
                }
                done.send(n).unwrap();
            }));
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut got = vec![ran.recv_timeout(Duration::from_secs(10)).unwrap(), ran.recv_timeout(Duration::from_secs(10)).unwrap()];
        got.sort();
        assert_eq!(got, [1, 3]);
    }
}
