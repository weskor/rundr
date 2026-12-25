//! Where every added line of a range came from: `git blame` of the head version of each file, limited to the range, says which
//! commit introduced each line, at which line number of that commit's own version of the file and under which path there.
//! That is the line's origin ([`Origin`]); [`rundr_explain::credit`] uses it to count a line read in one commit as read in the whole range
//! and the reverse. The origin depends only on the line's history, never on its text, so the same text added twice is two
//! different lines.
//!
//! [`parse_porcelain`] and [`OriginTable`] are pure. [`blame_file`] and [`origin_table`] run git, through [`crate::git`] with a byte
//! cap and a timeout, and keep what they read in a bounded process-wide cache (commits never change, so an entry never goes stale).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::change::{EMPTY_TREE, is_sha};
use crate::diff::is_countable;
use crate::git::{GitError, MB, RunOptions, run_git};
use crate::model::{DiffIndex, Marker, Sha};

/// Time `git blame` of one file may take.
const BLAME_TIMEOUT: Duration = Duration::from_secs(30);
/// Time [`origin_table`] spends on all files together; files it did not reach have no origins.
const TABLE_DEADLINE: Duration = Duration::from_secs(120);
/// `--line-porcelain` repeats about 300 bytes of header for every line.
const BLAME_MAX_BYTES: usize = 64 * MB;
/// Files blamed at the same time.
const WORKERS: usize = 4;
/// What the cache keeps: this many files, and this many lines in all.
const CACHE_FILES: usize = 256;
const CACHE_LINES: usize = 300_000;

/// The line a line of the range was written as: line `line` of `path`, as that file was in `commit`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub commit: Sha,
    pub path: String,
    pub line: u32,
}

/// One line of the blamed file, as `git blame --line-porcelain` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlameLine {
    pub commit: Sha,
    /// The line's number in `commit`'s version of the file.
    pub orig_line: u32,
    /// The file's path in `commit` (`filename`): not the head's path when the file was renamed since.
    pub path: String,
    /// The line is from before the start of the range (blame's `boundary`).
    pub boundary: bool,
}

/// `a b c` with the escapes git's quoting uses: `\\ \" \a \b \f \n \r \t \v` and `\ooo` octal bytes. A name that is not quoted is
/// returned as it is.
fn unquote(name: &[u8]) -> String {
    let Some(inner) = name.strip_prefix(b"\"").and_then(|n| n.strip_suffix(b"\"")) else {
        return String::from_utf8_lossy(name).into_owned();
    };
    let mut out = Vec::with_capacity(inner.len());
    let mut i = 0;
    while i < inner.len() {
        let b = inner[i];
        i += 1;
        if b != b'\\' || i >= inner.len() {
            out.push(b);
            continue;
        }
        let e = inner[i];
        i += 1;
        match e {
            b'a' => out.push(7),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'v' => out.push(11),
            b'0'..=b'7' => {
                let mut value = u32::from(e - b'0');
                let mut digits = 1;
                while digits < 3 && i < inner.len() && matches!(inner[i], b'0'..=b'7') {
                    value = value * 8 + u32::from(inner[i] - b'0');
                    i += 1;
                    digits += 1;
                }
                out.push((value & 0xff) as u8);
            }
            other => out.push(other),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `<40 hex> <orig> <final>[ <group size>]`: the first line of a record.
fn parse_header(line: &[u8]) -> Option<(Sha, u32)> {
    let text = std::str::from_utf8(line).ok()?;
    let mut parts = text.split(' ');
    let sha = parts.next().filter(|s| is_sha(s))?;
    let orig: u32 = parts.next()?.parse().ok()?;
    let _final_line: u32 = parts.next()?.parse().ok()?;
    match (parts.next(), parts.next()) {
        (None, _) => {}
        (Some(group), None) if group.parse::<u32>().is_ok() => {}
        _ => return None,
    }
    Some((sha.to_string(), orig))
}

/// The lines of `git blame --line-porcelain` output, in file order (index + 1 is the line's number in the blamed version).
/// Every record is a header line, the commit's key lines (`author`, `summary`, `boundary`, `previous <sha> <path>`,
/// `filename <path>`, ...) and the file's line, which starts with a tab and ends the record. That line is the only one that
/// does, and it holds anything but a newline (a carriage return of a CRLF file among it), so it is never read for keys. Text
/// that is not part of a record is skipped.
pub fn parse_porcelain(bytes: &[u8]) -> Vec<BlameLine> {
    let mut lines = Vec::new();
    let mut current: Option<BlameLine> = None;
    for raw in bytes.split(|b| *b == b'\n') {
        if raw.first() == Some(&b'\t') {
            lines.extend(current.take());
            continue;
        }
        match current.as_mut() {
            None => {
                if let Some((commit, orig_line)) = parse_header(raw) {
                    current = Some(BlameLine { commit, orig_line, path: String::new(), boundary: false });
                }
            }
            Some(line) => {
                if raw == b"boundary" {
                    line.boundary = true;
                } else if let Some(name) = raw.strip_prefix(b"filename ") {
                    line.path = unquote(name);
                }
            }
        }
    }
    lines
}

/// The origins of the lines of each file of a range, by the range's own (head) path. The line of a file with no entry, and a line
/// from before the range (`None`), have no origin.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OriginTable {
    files: BTreeMap<String, Arc<Vec<Option<Origin>>>>,
}

/// How [`OriginTable::counts`] sorts the added lines of a range. The three add up to the number of added lines in the countable files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OriginCounts {
    /// Lines a commit introduced.
    pub by_commit: BTreeMap<Sha, u32>,
    /// Lines blame says are from before the range.
    pub boundary: u32,
    /// Lines of a file that was not blamed, or that blame has no line for.
    pub unmapped: u32,
}

impl OriginTable {
    /// `files`: for each path, the origin of line `n` at index `n - 1`, `None` for a line from before the range.
    pub fn from_files(files: BTreeMap<String, Vec<Option<Origin>>>) -> OriginTable {
        OriginTable { files: files.into_iter().map(|(path, lines)| (path, Arc::new(lines))).collect() }
    }

    fn from_shared(files: BTreeMap<String, Arc<Vec<Option<Origin>>>>) -> OriginTable {
        OriginTable { files }
    }

    /// The origin of line `new_line` (1-based, as the head's file numbers it) of `path`.
    pub fn origin(&self, path: &str, new_line: u32) -> Option<&Origin> {
        let index = usize::try_from(new_line).ok()?.checked_sub(1)?;
        self.files.get(path)?.get(index)?.as_ref()
    }

    /// Whether blame data was read for `path`.
    pub fn has_file(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    /// The added lines of the countable files of `range`, sorted by who introduced them. Every added line lands in exactly one of
    /// the three counts, so they add up to the lines coverage counts as added.
    pub fn counts(&self, range: &DiffIndex) -> OriginCounts {
        let mut counts = OriginCounts::default();
        for file in range.files.iter().filter(|f| is_countable(f)) {
            let known = self.files.get(&file.path);
            for line in file.hunks.iter().flat_map(|h| &h.lines).filter(|l| l.marker == Marker::Add) {
                let entry = line.new_no.and_then(|n| usize::try_from(n).ok()?.checked_sub(1)).and_then(|i| known?.get(i));
                match entry {
                    Some(Some(origin)) => *counts.by_commit.entry(origin.commit.clone()).or_default() += 1,
                    Some(None) => counts.boundary += 1,
                    None => counts.unmapped += 1,
                }
            }
        }
        counts
    }
}

/// `git blame` of `path` as it is at `head`, for the commits after `base` (all of them when `base` is the empty tree).
/// Lines from `base` or before are the origin `None`.
fn blame(repo: &Path, base: &Sha, head: &Sha, path: &str, timeout: Duration) -> Result<Vec<Option<Origin>>, GitError> {
    if !is_sha(base) || !is_sha(head) {
        return Err(GitError::bad_input("blame needs two full commit ids"));
    }
    let range = if base == EMPTY_TREE { head.clone() } else { format!("{base}..{head}") };
    // An empty `blame.ignoreRevsFile` clears the user's list: an ignored commit would take its lines' origin from another one.
    // `--root`: git treats a root commit as a boundary unless told not to, and the lines of a commit with no parent are its own.
    let args = ["-c", "blame.ignoreRevsFile=", "blame", "--root", "--line-porcelain", range.as_str(), "--", path];
    let out = run_git(&args, RunOptions::new(repo).max_bytes(BLAME_MAX_BYTES).timeout(timeout))?;
    Ok(parse_porcelain(&out.stdout)
        .into_iter()
        .map(|l| (!l.boundary).then_some(Origin { commit: l.commit, path: l.path, line: l.orig_line }))
        .collect())
}

type Key = (PathBuf, Sha, Sha, String);
type Lines = Arc<Vec<Option<Origin>>>;

/// Oldest entry out first, until it is within [`CACHE_FILES`] files and [`CACHE_LINES`] lines.
#[derive(Default)]
struct Cache {
    map: HashMap<Key, Lines>,
    order: VecDeque<Key>,
    lines: usize,
}

impl Cache {
    fn insert(&mut self, key: Key, value: Lines) {
        if value.len() > CACHE_LINES || self.map.contains_key(&key) {
            return;
        }
        while self.map.len() >= CACHE_FILES || self.lines + value.len() > CACHE_LINES {
            let Some(oldest) = self.order.pop_front() else { break };
            if let Some(gone) = self.map.remove(&oldest) {
                self.lines -= gone.len();
            }
        }
        self.lines += value.len();
        self.order.push_back(key.clone());
        self.map.insert(key, value);
    }
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::default()));

fn blame_cached(repo: &Path, base: &Sha, head: &Sha, path: &str, timeout: Duration) -> Result<Lines, GitError> {
    let key: Key = (repo.to_path_buf(), base.clone(), head.clone(), path.to_string());
    if let Some(hit) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).map.get(&key) {
        return Ok(Arc::clone(hit));
    }
    let lines = Arc::new(blame(repo, base, head, path, timeout)?);
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).insert(key, Arc::clone(&lines));
    Ok(lines)
}

/// The origin of each line of `path` at `head` (index `n - 1` for line `n`), `None` for a line from `base` or before. Needs two full
/// commit ids. Cached per repository, `base`, `head` and path. Fails on a file blame cannot read (no such file at `head`), on more
/// than 64 MB of output and after 30 s.
pub fn blame_file(repo: &Path, base: &Sha, head: &Sha, path: &str) -> Result<Arc<Vec<Option<Origin>>>, GitError> {
    blame_cached(repo, base, head, path, BLAME_TIMEOUT)
}

/// The origins of every added line of the countable files of `range`: one blame per file with added lines, a few at a time. Blame
/// that fails (or that was not reached in about two minutes) leaves its file out of the table, so the lines of that file count as
/// unmapped ([`OriginTable::counts`]) and credit nothing.
pub fn origin_table(repo: &Path, range: &DiffIndex) -> OriginTable {
    let paths: Vec<&str> = range
        .files
        .iter()
        .filter(|f| is_countable(f))
        .filter(|f| f.hunks.iter().flat_map(|h| &h.lines).any(|l| l.marker == Marker::Add))
        .map(|f| f.path.as_str())
        .collect();
    let deadline = Instant::now() + TABLE_DEADLINE;
    let next = AtomicUsize::new(0);
    let done: Mutex<BTreeMap<String, Lines>> = Mutex::new(BTreeMap::new());
    thread::scope(|scope| {
        for _ in 0..WORKERS.min(paths.len()) {
            scope.spawn(|| {
                loop {
                    let Some(left) = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) else { return };
                    let Some(path) = paths.get(next.fetch_add(1, Ordering::Relaxed)) else { return };
                    if let Ok(lines) = blame_cached(repo, &range.base, &range.head, path, left.min(BLAME_TIMEOUT)) {
                        done.lock().unwrap_or_else(|e| e.into_inner()).insert((*path).to_string(), lines);
                    }
                }
            });
        }
    });
    OriginTable::from_shared(done.into_inner().unwrap_or_else(|e| e.into_inner()))
}
