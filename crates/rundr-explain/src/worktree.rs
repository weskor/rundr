//! The uncommitted changes of a worktree: what is on disk against the commit HEAD is at, before anyone commits it. The one place this crate reads a
//! WORKING TREE (everything else reads the object database), so it is strictly read-only:
//!
//! - every git call here runs with `--no-optional-locks` (and the cleaned environment has `GIT_OPTIONAL_LOCKS=0`), so not even the opportunistic refresh of
//!   the index that `git status` and `git diff` do is written; nothing is staged (no `git add -N`), no ref moves, no file in the repository is created;
//! - the changes of tracked files, staged and unstaged together, are `git diff HEAD` with the flags [`crate::diff::load`] uses (submodules are listed from
//!   their commit ids only: `--ignore-submodules=dirty`, so no submodule's working tree is looked into);
//! - untracked files that are not ignored (`git ls-files --others --exclude-standard -z`) are made into added files from what is on disk, with the
//!   caps of the other readers: a file with a NUL byte near its start is binary and one over [`FILE_CAP`] is too large, and each is a row that says it is not
//!   shown ([`Notice`]); a nested repository is one such row and is never entered; a symlink is never followed, its target's text is the file's one line; at
//!   most [`FILES_MAX`] untracked files are read and [`TOTAL_MAX`] bytes, the rest are rows that say so.
//!
//! The result is a [`DiffIndex`] like any other (hunk ids are hashes of their content, so a hunk that did not change keeps its id across a reload) and
//! the patch text the kit's parser reads, so a view cannot tell it from a committed change. [`probe`] is the cheap question that is asked every
//! few seconds: what is the tree's fingerprint and how big is the change.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::io::{self, Read as _};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use crate::change::is_sha;
use crate::diff;
use crate::git::{GitError, MB, Output, RunOptions, run_git};
use crate::model::{DiffIndex, ResolvedChange, Sha};

/// The biggest file read from the disk: the cap of [`crate::search::read_at`].
pub const FILE_CAP: usize = 2 * MB;
/// The most untracked files read for one load, and the most bytes in all.
pub const FILES_MAX: usize = 2000;
pub const TOTAL_MAX: usize = 32 * MB;
/// What a probe reads of untracked files, in all, to count their lines (what it read before is remembered by name and [`Stamp`]).
const PROBE_READ_MAX: usize = 8 * MB;
/// How many files a probe takes a [`Stamp`] of.
const PRINT_FILES_MAX: usize = 20_000;
/// The biggest file whose bytes a probe hashes into the fingerprint, and the most bytes it hashes in all: a file past either is told by its size and times.
const CONTENT_FILE_MAX: usize = 256 * 1024;
const CONTENT_PROBE_MAX: usize = 16 * MB;

/// A file that is a row saying it is not shown, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub path: String,
    pub why: String,
}

/// What [`load`] brings back.
#[derive(Clone, Debug)]
pub struct Loaded {
    /// The patch text the kit's parser reads: `git diff HEAD`, then an added file for each untracked file.
    pub patch: String,
    pub index: DiffIndex,
    /// The files shown as a row that says they are not shown (binary, too large, a nested repository, not read, over the caps).
    pub notices: Vec<Notice>,
}

/// The change that is the worktree's uncommitted state, of the same repository and label as `range`, against `head` (the commit HEAD is at).
pub fn change_of(range: &ResolvedChange, head: &Sha) -> ResolvedChange {
    ResolvedChange {
        repo_root: range.repo_root.clone(),
        repo_key: range.repo_key.clone(),
        base: head.clone(),
        head: head.clone(),
        title: "Uncommitted changes".to_owned(),
        description: String::new(),
        commits: Vec::new(),
        pr: None,
        forge: None,
        label: range.label.clone(),
        against: None,
        branch: range.branch.clone(),
        worktree: true,
    }
}

/// The commit HEAD is at.
pub fn head_of(repo: &Path) -> Result<Sha, GitError> {
    let out = git(repo, &["rev-parse", "--verify", "--quiet", "--end-of-options", "HEAD^{commit}"], MB)?;
    let head = out.text().trim().to_owned();
    if is_sha(&head) { Ok(head) } else { Err(GitError::bad_input("HEAD is not a commit")) }
}

/// `git --no-optional-locks <args>` in `repo`, its output cut at `max_bytes` with an error: nothing a read-only look at a working tree does may write
/// to it.
pub(crate) fn git(repo: &Path, args: &[&str], max_bytes: usize) -> Result<Output, GitError> {
    let mut all = vec!["--no-optional-locks"];
    all.extend_from_slice(args);
    run_git(&all, RunOptions::new(repo).max_bytes(max_bytes))
}

/// A private copy of the repository's index, which a `git diff` is given (`GIT_INDEX_FILE`): the porcelain `git diff` brings the index it reads up to date and
/// writes it back, and neither `--no-optional-locks` nor `GIT_OPTIONAL_LOCKS=0` stops it (measured with git 2.56: the index of a repository whose tracked file was
/// only touched has another hash after `git --no-optional-locks diff HEAD`). It is the copy that is written; it is removed when this goes.
///
/// The copy has the modified time of the index it was made from, not the time it was made at: git takes a file that is not older than the INDEX FILE for one
/// that may have changed since its entry was written, whatever its `stat` data say (the racily clean entry), and reads its bytes. An index that looks written
/// after the file was is one that vouches for the entry's `stat` data, and a file rewritten with the same length in the second the index was written in (git
/// compares seconds) is a file the diff leaves out while `git status` and `git diff-index`, which read the real index, list it.
struct IndexCopy(PathBuf);

impl IndexCopy {
    fn of(repo: &Path) -> Result<IndexCopy, GitError> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let out = git(repo, &["rev-parse", "--path-format=absolute", "--git-path", "index"], MB)?;
        let index = out.text();
        let copy = IndexCopy(std::env::temp_dir().join(format!("rundr-index-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed))));
        // From here the file is the copy's to remove, whatever fails.
        copy.fill(Path::new(index.trim())).map_err(|e| GitError::bad_input(format!("could not copy the index to read the changes: {e}")))?;
        Ok(copy)
    }

    /// Makes the file of the copy from `index`: its bytes and its modified time, both of the one file that was opened (an index replaced meanwhile is another
    /// file, not this one's time on that one's bytes). The file is new (`O_EXCL`), so a name that is taken, a link included, is an error.
    fn fill(&self, index: &Path) -> io::Result<()> {
        let mut from = File::open(index)?;
        let modified = from.metadata()?.modified()?;
        let mut to = fs::OpenOptions::new().write(true).create_new(true).open(&self.0)?;
        io::copy(&mut from, &mut to)?;
        to.set_modified(modified)
    }
}

impl Drop for IndexCopy {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
        let mut lock = self.0.clone().into_os_string();
        lock.push(".lock");
        let _ = fs::remove_file(lock);
    }
}

/// [`git`] for a `git diff`, on a private copy of the index (see [`IndexCopy`]).
fn diff_git(repo: &Path, args: &[&str], max_bytes: usize) -> Result<Output, GitError> {
    let copy = IndexCopy::of(repo)?;
    let mut all = vec!["--no-optional-locks"];
    all.extend_from_slice(args);
    run_git(&all, RunOptions::new(repo).max_bytes(max_bytes).env("GIT_INDEX_FILE", copy.0.as_os_str()))
}

/// The arguments both `git diff` calls share, as [`crate::diff::load`]'s, so the two parsers read the same kind of text.
const DIFF_COMMON: [&str; 6] = ["--no-color", "--no-ext-diff", "--no-textconv", "-M", "--ignore-submodules=dirty", "--no-relative"];

/// The untracked files that are not ignored, in path order. A nested repository is listed as `name/`.
fn untracked(repo: &Path) -> Result<Vec<String>, GitError> {
    let out = git(repo, &["ls-files", "--others", "--exclude-standard", "-z"], 32 * MB)?;
    Ok(out.stdout.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect())
}

/// Reads `rel`, a path inside `root`, as a regular file and never through a symlink: not as the last part (`O_NOFOLLOW`) and not as a folder above it
/// (the folder's real path must stay inside the repository's). At most `cap + 1` bytes are read, so a file that grew since it was measured is still caught.
pub fn read_inside(root: &Path, rel: &str, cap: usize) -> io::Result<Vec<u8>> {
    let refuse = |why: &str| Err(io::Error::new(io::ErrorKind::InvalidInput, why.to_owned()));
    let rel = Path::new(rel);
    if rel.as_os_str().is_empty() || rel.is_absolute() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return refuse("not a path inside the repository");
    }
    let full = root.join(rel);
    let meta = fs::symlink_metadata(&full)?;
    if meta.file_type().is_symlink() {
        return refuse("a symbolic link is not followed");
    }
    if !meta.is_file() {
        return refuse("not a regular file");
    }
    let (real_root, real_parent) = (root.canonicalize()?, full.parent().unwrap_or(root).canonicalize()?);
    if !real_parent.starts_with(&real_root) {
        return refuse("a folder that leads out of the repository");
    }
    let mut file = open_nofollow(&full)?;
    let mut bytes = Vec::new();
    (&mut file).take(cap as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn open_nofollow(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW);
    options.open(path)
}

/// `path` as git writes it in a `diff --git` line: quoted when it has a quote, a backslash or a control character.
pub(crate) fn quoted(path: &str) -> String {
    if !path.chars().any(|c| c == '"' || c == '\\' || c.is_control()) {
        return path.to_owned();
    }
    let mut out = String::from('"');
    for c in path.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\{:03o}", c as u32 & 0xff)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

const ZEROS: &str = "0000000000000000000000000000000000000000";

/// What an added file is made of in the patch.
enum Body<'a> {
    /// A text: its lines, as `git diff` of a new file prints them.
    Text(&'a str),
    /// Not shown: the patch says "Binary files differ" and the row says why.
    Hidden,
}

/// One added file's section of the patch and its entry of the raw listing.
fn added(path: &str, mode: &str, body: &Body<'_>, patch: &mut String, raw: &mut Vec<u8>) {
    let (old, new) = (quoted(&format!("a/{path}")), quoted(&format!("b/{path}")));
    let tab = if path.contains(' ') { "\t" } else { "" };
    patch.push_str(&format!("diff --git {old} {new}\nnew file mode {mode}\nindex 0000000..0000000\n"));
    raw.extend_from_slice(format!(":000000 {mode} {ZEROS} {ZEROS} A").as_bytes());
    raw.push(0);
    raw.extend_from_slice(path.as_bytes());
    raw.push(0);
    match body {
        Body::Hidden => patch.push_str(&format!("Binary files /dev/null and {new} differ\n")),
        Body::Text("") => {}
        Body::Text(text) => {
            let lines: Vec<&str> = text.strip_suffix('\n').unwrap_or(text).split('\n').collect();
            patch.push_str(&format!("--- /dev/null\n+++ {new}{tab}\n"));
            patch.push_str(&if lines.len() == 1 { "@@ -0,0 +1 @@\n".to_owned() } else { format!("@@ -0,0 +1,{} @@\n", lines.len()) });
            for line in &lines {
                patch.push('+');
                patch.push_str(line);
                patch.push('\n');
            }
            if !text.ends_with('\n') {
                patch.push_str("\\ No newline at end of file\n");
            }
        }
    }
}

/// An untracked file as the patch shows it: its text, or the reason it is not shown.
enum Read {
    Text { mode: &'static str, text: String },
    Hidden { mode: &'static str, why: String },
}

fn read_untracked(root: &Path, name: &str, budget: &mut usize) -> Read {
    if name.ends_with('/') {
        return Read::Hidden { mode: "160000", why: "A nested repository: listed, not entered".to_owned() };
    }
    let meta = match fs::symlink_metadata(root.join(name)) {
        Ok(meta) => meta,
        Err(_) => return Read::Hidden { mode: "100644", why: "Gone from the disk before it was read".to_owned() },
    };
    // A symbolic link is a file whose one line is where it points, as git has it: never what is behind it.
    if meta.file_type().is_symlink() {
        return match fs::read_link(root.join(name)) {
            Ok(target) => Read::Text { mode: "120000", text: target.to_string_lossy().into_owned() },
            Err(_) => Read::Hidden { mode: "120000", why: "A symbolic link that could not be read".to_owned() },
        };
    }
    let mode = if is_executable(&meta) { "100755" } else { "100644" };
    if !meta.is_file() {
        return Read::Hidden { mode, why: "Not a regular file".to_owned() };
    }
    if meta.len() as usize > FILE_CAP {
        return Read::Hidden { mode, why: "Too large to show (over 2 MB)".to_owned() };
    }
    if meta.len() as usize > *budget {
        return Read::Hidden { mode, why: "Not read: this change has more untracked files than are read at once".to_owned() };
    }
    match read_inside(root, name, FILE_CAP) {
        Ok(bytes) if bytes.len() > FILE_CAP => Read::Hidden { mode, why: "Too large to show (over 2 MB)".to_owned() },
        Ok(bytes) => {
            *budget = budget.saturating_sub(bytes.len());
            if bytes.iter().take(8000).any(|b| *b == 0) {
                Read::Hidden { mode, why: "Binary file not shown".to_owned() }
            } else {
                Read::Text { mode, text: String::from_utf8_lossy(&bytes).into_owned() }
            }
        }
        Err(err) => Read::Hidden { mode, why: format!("Could not be read: {err}") },
    }
}

#[cfg(unix)]
fn is_executable(meta: &fs::Metadata) -> bool {
    std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &fs::Metadata) -> bool {
    false
}

/// Reads the uncommitted changes of the worktree at `repo` against `head` (see the module). Runs git and reads files; changes nothing.
pub fn load(repo: &Path, head: &Sha) -> Result<Loaded, GitError> {
    if !is_sha(head) {
        return Err(GitError::bad_input("load needs a full commit id"));
    }
    let mut patch_args: Vec<&str> = vec!["diff"];
    patch_args.extend(DIFF_COMMON);
    patch_args.extend(["--unified=3", "--inter-hunk-context=0", "--full-index", "--src-prefix=a/", "--dst-prefix=b/", head, "--"]);
    let mut raw_args: Vec<&str> = vec!["diff", "--raw", "-z"];
    raw_args.extend(DIFF_COMMON);
    raw_args.extend([head.as_str(), "--"]);
    let (patch, raw) = std::thread::scope(|scope| {
        let patch = scope.spawn(|| diff_git(repo, &patch_args, 64 * MB));
        let raw = diff_git(repo, &raw_args, 32 * MB);
        (patch.join().unwrap_or_else(|_| Err(GitError::bad_input("the git diff thread panicked"))), raw)
    });
    let mut patch = String::from_utf8_lossy(&patch?.stdout).into_owned();
    let mut raw = raw?.stdout;
    let (mut notices, mut budget) = (Vec::new(), TOTAL_MAX);
    for (n, name) in untracked(repo)?.iter().enumerate() {
        let path = name.strip_suffix('/').unwrap_or(name);
        let read = if n >= FILES_MAX { Read::Hidden { mode: "100644", why: "Not read: this change has more untracked files than are read at once".to_owned() } } else { read_untracked(repo, name, &mut budget) };
        match read {
            Read::Text { mode, text } => added(path, mode, &Body::Text(&text), &mut patch, &mut raw),
            Read::Hidden { mode, why } => {
                added(path, mode, &Body::Hidden, &mut patch, &mut raw);
                notices.push(Notice { path: path.to_owned(), why });
            }
        }
    }
    let index = diff::parse(&patch, &raw, head, head);
    Ok(Loaded { patch, index, notices })
}

/// What a probe says of the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Probe {
    /// Changes if anything that [`load`] would read changed: the status (its records, and HEAD) and each file in it as [`Stamp`] takes it (size, modified and
    /// change time to the nanosecond, and the bytes of a small file or the target of a link), so a rewrite that kept the length and had its modified time put
    /// back is another print.
    pub print: u64,
    /// The files that are changed, staged, unstaged or untracked; 0 for a clean tree.
    pub files: u32,
    pub additions: u32,
    pub deletions: u32,
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Kind {
    File,
    Link,
    Other,
}

/// What a probe takes of one changed file. A `stat` alone is not enough: a tool that restores the modified time (`cp -p`, `touch -r`, a build step) or an
/// edit in the tick of the clock the file was last written in leaves the length and the modified time as they were, and the change time is read from a clock
/// that ticks (coarsely). So a regular file of at most [`CONTENT_FILE_MAX`] bytes also brings a hash of its bytes (while the look's [`CONTENT_PROBE_MAX`]
/// lasts: past it a file is told by its numbers alone) and a symbolic link a hash of its target, the link's content.
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct Stamp {
    kind: Kind,
    len: u64,
    modified: u128,
    changed: i128,
    content: Option<u64>,
}

impl Stamp {
    fn of(meta: &fs::Metadata, content: Option<u64>) -> Stamp {
        let kind = if meta.is_file() {
            Kind::File
        } else if meta.file_type().is_symlink() {
            Kind::Link
        } else {
            Kind::Other
        };
        Stamp { kind, len: meta.len(), modified: modified(meta), changed: changed(meta), content }
    }
}

/// Lines of an untracked file by (name, [`Stamp`]): read once, so a look every two seconds does not read them again.
type Counted = HashMap<(PathBuf, Stamp), u32>;
static COUNTED: Mutex<Option<Counted>> = Mutex::new(None);

fn modified(meta: &fs::Metadata) -> u128 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos())
}

/// When the file's inode last changed, in nanoseconds: its content, its mode, its name. A call cannot set it back (the modified time can be).
#[cfg(unix)]
fn changed(meta: &fs::Metadata) -> i128 {
    use std::os::unix::fs::MetadataExt;
    i128::from(meta.ctime()) * 1_000_000_000 + i128::from(meta.ctime_nsec())
}

/// Where there is no change time, the creation time is the nearest thing to it that there is (0 where there is none either).
#[cfg(not(unix))]
fn changed(meta: &fs::Metadata) -> i128 {
    meta.created().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| i128::try_from(d.as_nanos()).unwrap_or(i128::MAX))
}

fn digest(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(bytes);
    hasher.finish()
}

/// The bytes of a regular file of at most [`CONTENT_FILE_MAX`], while `budget` has them: read inside the repository, never through a link.
fn small_file(repo: &Path, path: &str, meta: &fs::Metadata, budget: &mut usize) -> Option<Vec<u8>> {
    let len = usize::try_from(meta.len()).ok()?;
    if !meta.is_file() || len > CONTENT_FILE_MAX || len > *budget {
        return None;
    }
    let bytes = read_inside(repo, path, CONTENT_FILE_MAX).ok().filter(|b| b.len() <= CONTENT_FILE_MAX)?;
    *budget = budget.saturating_sub(bytes.len());
    Some(bytes)
}

/// The path of each record of a `git status --porcelain=v2 -z` listing that is a changed file: ordinary and renamed changes, unmerged entries and
/// untracked files. The original path that follows a rename is skipped.
fn status_paths(out: &[u8]) -> Vec<String> {
    let mut paths = Vec::new();
    let mut parts = out.split(|b| *b == 0).filter(|p| !p.is_empty());
    while let Some(record) = parts.next() {
        let text = String::from_utf8_lossy(record);
        let path = match text.as_bytes().first() {
            Some(b'1') => text.splitn(9, ' ').nth(8),
            Some(b'2') => {
                parts.next();
                text.splitn(10, ' ').nth(9)
            }
            Some(b'u') => text.splitn(11, ' ').nth(10),
            Some(b'?') => text.strip_prefix("? "),
            _ => None,
        };
        if let Some(path) = path {
            paths.push(path.to_owned());
        }
    }
    paths
}

/// How `git status` marks a path, in the one letter a file tree ends its row with. The same listing [`probe`] fingerprints (`git status --porcelain=v2 -z`,
/// read-only like it), seen path by path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Letter {
    Modified,
    Added,
    Deleted,
    Renamed,
    /// Not tracked, not ignored: a file, or a folder of such files (git lists a whole untracked folder as one entry).
    Untracked,
    /// An unmerged path.
    Conflict,
}

impl Letter {
    /// `M`, `A`, `D`, `R`, `?` and `!`.
    pub fn glyph(self) -> &'static str {
        match self {
            Letter::Modified => "M",
            Letter::Added => "A",
            Letter::Deleted => "D",
            Letter::Renamed => "R",
            Letter::Untracked => "?",
            Letter::Conflict => "!",
        }
    }

    /// What it says in words, for a tooltip.
    pub fn word(self) -> &'static str {
        match self {
            Letter::Modified => "Modified",
            Letter::Added => "Added",
            Letter::Deleted => "Deleted",
            Letter::Renamed => "Renamed",
            Letter::Untracked => "Not tracked",
            Letter::Conflict => "Merge conflict",
        }
    }
}

/// One path `git status` lists, as the working tree has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    /// Relative to the folder asked about, `/`-separated; a folder of untracked files ends in `/`.
    pub path: String,
    pub letter: Letter,
}

/// The letter of an `XY` pair of a status record: the index's column and the working tree's.
fn letter_of(xy: &str) -> Letter {
    let mut cols = xy.chars();
    let (x, y) = (cols.next().unwrap_or('.'), cols.next().unwrap_or('.'));
    if x == 'A' || y == 'A' {
        Letter::Added
    } else if x == 'D' || y == 'D' {
        Letter::Deleted
    } else if x == 'R' || y == 'R' || x == 'C' || y == 'C' {
        Letter::Renamed
    } else {
        Letter::Modified
    }
}

/// The records of a `git status --porcelain=v2 -z` listing: ordinary and renamed changes, unmerged entries and untracked paths, each with its letter.
fn status_records(out: &[u8]) -> Vec<Changed> {
    let mut found = Vec::new();
    let mut parts = out.split(|b| *b == 0).filter(|p| !p.is_empty());
    while let Some(record) = parts.next() {
        let text = String::from_utf8_lossy(record);
        let (path, letter) = match text.as_bytes().first() {
            Some(b'1') => (text.splitn(9, ' ').nth(8), text.split(' ').nth(1).map(letter_of)),
            Some(b'2') => {
                parts.next();
                (text.splitn(10, ' ').nth(9), Some(Letter::Renamed))
            }
            Some(b'u') => (text.splitn(11, ' ').nth(10), Some(Letter::Conflict)),
            Some(b'?') => (text.strip_prefix("? "), Some(Letter::Untracked)),
            _ => (None, None),
        };
        if let (Some(path), Some(letter)) = (path, letter) {
            found.push(Changed { path: path.to_owned(), letter });
        }
    }
    found
}

/// What `git status` says of the working tree `repo` is in (a folder of a repository: the paths are relative to it, and what is outside it is left out):
/// the status the Files pane's rows end with. One `git status` with the optional locks off (nothing is written to the repository), a folder of untracked
/// files listed as one entry rather than file by file, and the output capped.
pub fn status(repo: &Path) -> Result<Vec<Changed>, GitError> {
    let prefix = git(repo, &["rev-parse", "--show-prefix"], MB)?.text().trim().to_owned();
    let out = git(repo, &["status", "--porcelain=v2", "-z", "--untracked-files=normal", "--ignore-submodules=dirty"], 32 * MB)?;
    Ok(status_records(&out.stdout)
        .into_iter()
        .filter_map(|c| {
            let path = c.path.strip_prefix(prefix.as_str())?.to_owned();
            (!path.is_empty()).then_some(Changed { path, letter: c.letter })
        })
        .collect())
}

/// `+N` and `-M` of the tracked changes (`git diff-index --numstat -z HEAD`, the plumbing: it never refreshes the index, so it needs no copy of it, and it
/// leaves out a file whose time changed but not its content, as `git diff` does): a binary file counts none.
fn numstat(repo: &Path, head: &str) -> Result<(u32, u32), GitError> {
    let mut args = vec!["diff-index", "--numstat", "-z"];
    args.extend(DIFF_COMMON);
    args.extend([head, "--"]);
    let out = git(repo, &args, 32 * MB)?;
    let (mut adds, mut dels) = (0u32, 0u32);
    let mut parts = out.stdout.split(|b| *b == 0).filter(|p| !p.is_empty());
    while let Some(record) = parts.next() {
        let text = String::from_utf8_lossy(record);
        let mut cols = text.splitn(3, '\t');
        let (Some(a), Some(d), Some(path)) = (cols.next(), cols.next(), cols.next()) else { continue };
        if path.is_empty() {
            // A rename carries both names as the two records that follow.
            parts.next();
            parts.next();
        }
        adds = adds.saturating_add(a.parse().unwrap_or(0));
        dels = dels.saturating_add(d.parse().unwrap_or(0));
    }
    Ok((adds, dels))
}

fn count_lines(bytes: &[u8]) -> u32 {
    if bytes.is_empty() {
        return 0;
    }
    let n = bytes.iter().filter(|b| **b == b'\n').count() + usize::from(!bytes.ends_with(b"\n"));
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The cheap look at a worktree: its fingerprint and how big the uncommitted change is. One `git status` and one `git diff --numstat`, then a [`Stamp`] of each
/// changed file (a `stat`, and the bytes of a file of up to [`CONTENT_FILE_MAX`], up to [`CONTENT_PROBE_MAX`] a look); untracked files' lines are counted from
/// the disk once (up to [`PROBE_READ_MAX`] bytes a look) and remembered. Read-only like [`load`].
pub fn probe(repo: &Path) -> Result<Probe, GitError> {
    let head = head_of(repo)?;
    let status = git(repo, &["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=all"], 32 * MB)?;
    let paths = status_paths(&status.stdout);
    let mut hasher = DefaultHasher::new();
    status.stdout.hash(&mut hasher);
    let (mut adds, dels) = numstat(repo, &head)?;
    let new_files: std::collections::HashSet<String> = untracked(repo)?.into_iter().collect();
    let mut budget = PROBE_READ_MAX;
    let mut content_budget = CONTENT_PROBE_MAX;
    let mut guard = COUNTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let counted = guard.get_or_insert_with(HashMap::new);
    if counted.len() > 50_000 {
        counted.clear();
    }
    for (n, path) in paths.iter().enumerate() {
        let full = repo.join(path.trim_end_matches('/'));
        let meta = fs::symlink_metadata(&full).ok();
        // The bytes of a small file, read once for the fingerprint and kept for the lines of an untracked one; the target of a link.
        let (mut bytes, mut content) = (None, None);
        if n < PRINT_FILES_MAX && let Some(m) = &meta {
            if let Some(read) = small_file(repo, path, m, &mut content_budget) {
                content = Some(digest(&read));
                bytes = Some(read);
            } else if m.file_type().is_symlink() && let Ok(target) = fs::read_link(&full) {
                content = Some(digest(target.as_os_str().as_encoded_bytes()));
            }
        }
        let stamp = meta.as_ref().map(|m| Stamp::of(m, content));
        if n < PRINT_FILES_MAX {
            stamp.hash(&mut hasher);
        }
        // Lines of an untracked file are added lines (tracked ones are in the numstat).
        let Some(stamp) = stamp.filter(|s| s.kind == Kind::File && new_files.contains(path.as_str())) else { continue };
        let key = (full, stamp);
        if let Some(lines) = counted.get(&key) {
            adds = adds.saturating_add(*lines);
            continue;
        }
        let size = usize::try_from(stamp.len).unwrap_or(usize::MAX);
        let read = match bytes {
            Some(read) => Some(read),
            None if size <= FILE_CAP && size <= budget => {
                let read = read_inside(repo, path, FILE_CAP).ok();
                budget = budget.saturating_sub(read.as_ref().map_or(0, Vec::len));
                read
            }
            None => None,
        };
        if let Some(read) = read {
            let lines = if read.iter().take(8000).any(|b| *b == 0) { 0 } else { count_lines(&read) };
            counted.insert(key, lines);
            adds = adds.saturating_add(lines);
        }
    }
    Ok(Probe { print: hasher.finish(), files: u32::try_from(paths.len()).unwrap_or(u32::MAX), additions: adds, deletions: dels })
}

/// Every file of the worktree that is tracked or untracked and not ignored, in path order: what the file jump lists for the uncommitted changes. Not cached.
pub fn list_files(repo: &Path) -> Result<Arc<Vec<String>>, GitError> {
    let out = git(repo, &["ls-files", "-z", "--cached", "--others", "--exclude-standard"], 32 * MB)?;
    let mut files: Vec<String> = out.stdout.split(|b| *b == 0).filter(|p| !p.is_empty() && !p.ends_with(b"/")).map(|p| String::from_utf8_lossy(p).into_owned()).collect();
    files.sort();
    files.dedup();
    Ok(Arc::new(files))
}
