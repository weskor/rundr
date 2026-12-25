//! Snapshots of a working tree, for the sources "Since the agent last stopped" and "Since my last look": the tree as it was at a moment, kept so that what
//! changed in it since can be read as a diff.
//!
//! **Nothing is written into the repository or its working tree, by construction.** A snapshot is rundr's own copy under
//! `<RUNDR_HOME>/snapshots/<repoKey>/<tree12>/` (`<tree12>` is the first twelve hexadecimal digits of the SHA-1 of the working tree's path, so two worktrees of one
//! repository have folders of their own):
//!
//! - `<kind>-<taken_at>-<id12>.json`, the manifest: the commit HEAD was at, and one entry for every file that differed from it (what `git status` lists:
//!   staged, unstaged and untracked files that are not ignored; a deleted file is an entry that says it is gone): path, size, modified time, whether it is
//!   executable, the file's git blob id (SHA-1 of `blob <len>\0` and the bytes, made here, **not** by `git hash-object`, so no process is asked to touch the
//!   object database) and whether a copy of its bytes was kept;
//! - `blobs/<blob id>`, the kept copies, named by that id, so a file that did not change between two snapshots is stored once.
//!
//! A file that did not differ from HEAD is not in the manifest: its text at the snapshot is the commit's (`git cat-file blob`). What git is asked is
//! only what reads: `status --porcelain=v2` with the optional locks off (so not even the opportunistic refresh of the index), `rev-parse`, `cat-file blob`
//! and `diff --name-only` between two commits. No object is written to the repository's object database (the alternative of writing a tree there with a
//! private index would leave unreachable objects in it), and no index, ref, lock or file is touched: `tests/snapshot.rs` compares every byte and time under
//! `.git` before and after.
//!
//! **Caps** (what is shown when one is hit is in the next paragraph): [`FILES_MAX`] files in a manifest; a file of up to [`KEEP_FILE_MAX`] bytes has its copy
//! kept while a snapshot's copies add up to [`KEEP_TOTAL_MAX`]; a file over [`FILE_CAP`] (2 MB) is not even hashed; [`KEPT`] snapshots of each kind are kept
//! for each working tree (the older ones and the copies only they used are deleted when a new one is written); [`KEPT_SEND`] of the kind a send to an agent takes ([`Kind::Send`]: the tree just
//! before a note or a question is sent, which "Since your note 14:02" reads against, and which is not taken again while the tree has not changed since the last). Writes are atomic (a file is written under
//! a temporary name and renamed).
//!
//! **What a cap costs the reading.** The diff "snapshot to now" ([`load`]) has a row for every file that differs between the two. A file whose copy was not
//! kept (over a cap) and that is not the same now (its hash says; over 2 MB its size and time) is a row that says so ("changed since; the snapshot kept no
//! copy of the old text") and shows no lines; a file that already differed from HEAD when the snapshot was taken and was past [`FILES_MAX`] is shown against
//! HEAD, as a whole change, and the manifest's `capped.files_over` says how many there are (the header says "capped"). A snapshot that is gone or cannot be read
//! is no source: [`latest`] says `None` and the picker's row says nothing was recorded.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::change::is_sha;
use crate::diff;
use crate::git::{GitError, GitErrorCode, MB, RunOptions, run_git};
use crate::linediff;
use crate::model::{DiffIndex, Sha};
use crate::paths::is_repo_key;
use crate::worktree::{FILE_CAP, FILES_MAX as READ_FILES_MAX, Notice, git, head_of, quoted, read_inside};

/// The most files a manifest records; the changed files past it are only counted ([`Capped::files_over`]).
pub const FILES_MAX: usize = 2000;
/// The biggest file whose bytes are copied, and the most bytes copied for one snapshot.
pub const KEEP_FILE_MAX: usize = 512 * 1024;
pub const KEEP_TOTAL_MAX: usize = 16 * MB;
/// How many snapshots of each kind are kept for a working tree.
pub const KEPT: usize = 5;
/// How many snapshots of the kind a send takes are kept for a working tree: more than the others, because each open send record points at one (a snapshot a record needs is dropped only when this many
/// newer ones were taken; the record then says its snapshot is gone). A send that finds the tree as the last send left it takes none: it points at that one.
pub const KEPT_SEND: usize = 12;
/// The most bytes of text diffed for one load.
const TEXT_MAX: usize = 32 * MB;

/// Why a snapshot was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The space's agent stopped working (waiting, done or needing the person).
    Stopped,
    /// The person closed or hid the Changes panel.
    Look,
    /// Just before a note or a question was sent to an agent.
    Send,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Stopped, Kind::Look, Kind::Send];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Stopped => "stopped",
            Kind::Look => "look",
            Kind::Send => "send",
        }
    }

    /// How many snapshots of this kind a working tree keeps.
    pub fn kept(self) -> usize {
        match self {
            Kind::Send => KEPT_SEND,
            _ => KEPT,
        }
    }
}

/// What a file was at the snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    /// A regular file.
    File,
    /// A symbolic link: its target is the content.
    Link,
    /// Not on disk (deleted, or moved away).
    Gone,
}

/// One file that differed from HEAD when the snapshot was taken.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub path: String,
    pub form: Form,
    pub size: u64,
    /// Modified time, in milliseconds since the epoch.
    pub mtime: u64,
    pub exec: bool,
    /// The git blob id of the content; `None` for a file over 2 MB or one that was not there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blob: Option<String>,
    /// A copy of the bytes is in `blobs/`.
    pub kept: bool,
}

/// What the caps left out of a snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capped {
    /// Changed files past [`FILES_MAX`], not recorded.
    pub files_over: u32,
    /// Recorded files whose bytes were not copied (over [`KEEP_FILE_MAX`], or [`KEEP_TOTAL_MAX`] was used up).
    pub unkept: u32,
}

impl Capped {
    pub fn any(self) -> bool {
        self.files_over > 0 || self.unkept > 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    /// Forty hexadecimal digits: the session of what is read against it is named by its first twelve.
    pub id: String,
    pub kind: Kind,
    /// Milliseconds since the epoch.
    pub taken_at: u64,
    /// The commit HEAD was at.
    pub head: Sha,
    pub entries: Vec<Entry>,
    pub capped: Capped,
}

/// What the picker and the header need of a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brief {
    pub id: String,
    pub kind: Kind,
    pub taken_at: u64,
    /// Files that differed from HEAD.
    pub files: usize,
    pub capped: Capped,
}

impl Manifest {
    pub fn brief(&self) -> Brief {
        Brief { id: self.id.clone(), kind: self.kind, taken_at: self.taken_at, files: self.entries.len(), capped: self.capped }
    }

    fn entry(&self, path: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.path == path)
    }
}

// ---- where things are ------------------------------------------------------------------------------------------------------

/// `<home>/snapshots/<repoKey>/<tree12>`: the folder of a working tree's snapshots. `home` is rundr's own (`$RUNDR_HOME`).
pub fn dir_for(home: &Path, repo_key: &str, tree: &str) -> Result<PathBuf, GitError> {
    if !is_repo_key(repo_key) {
        return Err(GitError::bad_input("not a usable repository key"));
    }
    let digest: String = Sha1::digest(tree.as_bytes()).iter().take(6).map(|b| format!("{b:02x}")).collect();
    Ok(home.join("snapshots").join(repo_key).join(digest))
}

fn file_name(kind: Kind, taken_at: u64, id: &str) -> String {
    format!("{}-{taken_at:013}-{}.json", kind.id(), &id[..12])
}

/// The manifests in `dir` of `kind`, oldest first, by name.
fn names(dir: &Path, kind: Kind) -> Vec<String> {
    let prefix = format!("{}-", kind.id());
    let mut found: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with(&prefix) && n.ends_with(".json"))
        .collect();
    found.sort();
    found
}

fn read_manifest(path: &Path) -> Option<Manifest> {
    let m: Manifest = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    (m.version == 1 && m.id.len() == 40 && is_sha(&m.head)).then_some(m)
}

/// The newest snapshot of `kind`, `None` where there is none (or the newest cannot be read).
pub fn latest(dir: &Path, kind: Kind) -> Option<Manifest> {
    read_manifest(&dir.join(names(dir, kind).pop()?))
}

/// The snapshot with this id (or its first twelve digits).
pub fn find(dir: &Path, id: &str) -> Option<Manifest> {
    let short = id.get(..12)?;
    Kind::ALL.into_iter().flat_map(|k| names(dir, k)).find(|n| n.ends_with(&format!("-{short}.json"))).and_then(|n| read_manifest(&dir.join(n)))
}

/// What the newest snapshot of each kind is, for the picker.
pub fn briefs(dir: &Path) -> (Option<Brief>, Option<Brief>) {
    (latest(dir, Kind::Stopped).map(|m| m.brief()), latest(dir, Kind::Look).map(|m| m.brief()))
}

fn blob_path(dir: &Path, blob: &str) -> PathBuf {
    dir.join("blobs").join(blob)
}

// ---- hashing ---------------------------------------------------------------------------------------------------------------

/// The id git gives a blob of these bytes (what `git hash-object` prints), made without git.
pub fn blob_id(bytes: &[u8]) -> String {
    let mut sha = Sha1::new();
    sha.update(format!("blob {}\0", bytes.len()).as_bytes());
    sha.update(bytes);
    hex(&sha.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn millis(meta: &fs::Metadata) -> u64 {
    meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64)
}

#[cfg(unix)]
fn executable(meta: &fs::Metadata) -> bool {
    std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o111 != 0
}

#[cfg(not(unix))]
fn executable(_: &fs::Metadata) -> bool {
    false
}

// ---- what git says is changed ----------------------------------------------------------------------------------------------

/// The files of `git status --porcelain=v2 -z --untracked-files=all` (the optional locks off): every changed path, and the old name of a rename, which is
/// gone. A nested repository (listed as a folder) is left out.
fn changed_paths(repo: &Path) -> Result<BTreeSet<String>, GitError> {
    let out = git(repo, &["status", "--porcelain=v2", "-z", "--untracked-files=all", "--ignore-submodules=dirty"], 32 * MB)?;
    let mut found = BTreeSet::new();
    let mut parts = out.stdout.split(|b| *b == 0).filter(|p| !p.is_empty());
    while let Some(record) = parts.next() {
        let text = String::from_utf8_lossy(record).into_owned();
        let path = match text.as_bytes().first() {
            Some(b'1') => text.splitn(9, ' ').nth(8).map(str::to_owned),
            Some(b'2') => {
                if let Some(old) = parts.next() {
                    found.insert(String::from_utf8_lossy(old).into_owned());
                }
                text.splitn(10, ' ').nth(9).map(str::to_owned)
            }
            Some(b'u') => text.splitn(11, ' ').nth(10).map(str::to_owned),
            Some(b'?') => text.strip_prefix("? ").map(str::to_owned),
            _ => None,
        };
        if let Some(path) = path.filter(|p| !p.ends_with('/')) {
            found.insert(path);
        }
    }
    Ok(found)
}

// ---- taking -----------------------------------------------------------------------------------------------------------------

static WRITING: Mutex<()> = Mutex::new(());
static TEMPS: AtomicU64 = AtomicU64::new(0);

/// Writes `bytes` to `path` whole or not at all: a file made under another name in the same folder, then renamed.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!("tmp-{}-{}", std::process::id(), TEMPS.fetch_add(1, Ordering::Relaxed)));
    let mut file = fs::File::create(&tmp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    match written.and_then(|()| fs::rename(&tmp, path)) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// The entry for `path` as the disk has it, and its copy written to `dir` when it is to be kept (`budget` is what is left of [`KEEP_TOTAL_MAX`]).
fn entry_of(repo: &Path, dir: &Path, path: &str, budget: &mut usize, capped: &mut Capped) -> Option<Entry> {
    let gone = Entry { path: path.to_owned(), form: Form::Gone, size: 0, mtime: 0, exec: false, blob: None, kept: false };
    let Ok(meta) = fs::symlink_metadata(repo.join(path)) else { return Some(gone) };
    let bytes = if meta.file_type().is_symlink() {
        fs::read_link(repo.join(path)).ok()?.as_os_str().as_encoded_bytes().to_vec()
    } else if meta.is_file() {
        if meta.len() as usize > FILE_CAP {
            capped.unkept += 1;
            return Some(Entry { path: path.to_owned(), form: Form::File, size: meta.len(), mtime: millis(&meta), exec: executable(&meta), blob: None, kept: false });
        }
        read_inside(repo, path, FILE_CAP).ok().filter(|b| b.len() <= FILE_CAP)?
    } else {
        return None;
    };
    let blob = blob_id(&bytes);
    let kept = bytes.len() <= KEEP_FILE_MAX && bytes.len() <= *budget && put_blob(dir, &blob, &bytes).is_ok();
    if kept {
        *budget -= bytes.len();
    } else {
        capped.unkept += 1;
    }
    let form = if meta.file_type().is_symlink() { Form::Link } else { Form::File };
    Some(Entry { path: path.to_owned(), form, size: bytes.len() as u64, mtime: millis(&meta), exec: executable(&meta), blob: Some(blob), kept })
}

fn put_blob(dir: &Path, blob: &str, bytes: &[u8]) -> io::Result<()> {
    let path = blob_path(dir, blob);
    if path.is_file() {
        return Ok(());
    }
    fs::create_dir_all(dir.join("blobs"))?;
    write_atomic(&path, bytes)
}

/// Takes a snapshot of the working tree at `repo` (the folder of the working tree) into `dir` ([`dir_for`]) at `taken_at`, and drops the snapshots of its
/// kind past [`KEPT`]. Reads the repository (see the module for what is asked of git) and writes under `dir` only.
pub fn take(repo: &Path, dir: &Path, kind: Kind, taken_at: u64) -> Result<Manifest, GitError> {
    take_as(repo, dir, kind, taken_at, false)
}

/// [`take`] for a send ([`Kind::Send`]): when the tree is what the newest send's snapshot recorded (the same commit, the same files with the same contents, the same caps) nothing is written and
/// that snapshot is the answer, so a run of sends with no edit between them has one snapshot, and what "since" reads for each is the same tree.
pub fn take_for_send(repo: &Path, dir: &Path, taken_at: u64) -> Result<Manifest, GitError> {
    take_as(repo, dir, Kind::Send, taken_at, true)
}

fn same_tree(a: &Manifest, b: &Manifest) -> bool {
    a.head == b.head && a.capped == b.capped && a.entries.len() == b.entries.len() && a.entries.iter().zip(&b.entries).all(|(x, y)| (&x.path, x.form, x.size, &x.blob, x.exec) == (&y.path, y.form, y.size, &y.blob, y.exec))
}

fn take_as(repo: &Path, dir: &Path, kind: Kind, taken_at: u64, reuse: bool) -> Result<Manifest, GitError> {
    let head = head_of(repo)?;
    let paths = changed_paths(repo)?;
    let _guard = WRITING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    fs::create_dir_all(dir).map_err(|e| GitError::bad_input(format!("could not make {}: {e}", dir.display())))?;
    let (mut budget, mut capped) = (KEEP_TOTAL_MAX, Capped::default());
    let mut entries = Vec::new();
    for (n, path) in paths.iter().enumerate() {
        if n >= FILES_MAX {
            capped.files_over += 1;
            continue;
        }
        entries.extend(entry_of(repo, dir, path, &mut budget, &mut capped));
    }
    let mut sha = Sha1::new();
    sha.update(format!("{}\n{taken_at}\n{head}\n", kind.id()).as_bytes());
    for e in &entries {
        sha.update(format!("{}\0{:?}\0{}\0{}\n", e.path, e.form, e.size, e.blob.as_deref().unwrap_or("")).as_bytes());
    }
    let manifest = Manifest { version: 1, id: hex(&sha.finalize()), kind, taken_at, head, entries, capped };
    if reuse && let Some(last) = latest(dir, kind).filter(|last| same_tree(last, &manifest)) {
        return Ok(last);
    }
    let json = serde_json::to_vec(&manifest).map_err(|e| GitError::bad_input(e.to_string()))?;
    write_atomic(&dir.join(file_name(kind, taken_at, &manifest.id)), &json).map_err(|e| GitError::bad_input(format!("could not write the snapshot: {e}")))?;
    prune(dir, kind);
    Ok(manifest)
}

/// Deletes the snapshots of `kind` past [`KEPT`], then every copy no snapshot names.
fn prune(dir: &Path, kind: Kind) {
    let all = names(dir, kind);
    for old in all.iter().take(all.len().saturating_sub(kind.kept())) {
        let _ = fs::remove_file(dir.join(old));
    }
    let mut used = BTreeSet::new();
    for k in Kind::ALL {
        for name in names(dir, k) {
            if let Some(m) = read_manifest(&dir.join(name)) {
                used.extend(m.entries.into_iter().filter_map(|e| e.blob.filter(|_| e.kept)));
            }
        }
    }
    for entry in fs::read_dir(dir.join("blobs")).into_iter().flatten().flatten() {
        if entry.file_name().to_str().is_none_or(|n| !used.contains(n)) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

// ---- reading a snapshot against the tree now --------------------------------------------------------------------------------

/// One side of a file in the comparison.
#[derive(Debug, PartialEq, Eq)]
pub enum Side {
    Absent,
    Text(Vec<u8>),
    /// Not known, and why (the copy was not kept, or the commit is gone).
    Unknown(String),
}

/// What [`load`] brings back: the patch, its index and the rows that say a file's lines are not shown.
#[derive(Clone, Debug)]
pub struct Since {
    pub patch: String,
    pub index: DiffIndex,
    pub notices: Vec<Notice>,
    /// The commit HEAD is at now.
    pub head: Sha,
}

/// The text of `path` at the snapshot `m`: the copy kept, or the commit's; `Unknown` for a file whose copy was not kept.
pub fn old_side(repo: &Path, dir: &Path, m: &Manifest, path: &str, commit_here: bool) -> Side {
    match m.entry(path) {
        Some(e) if e.form == Form::Gone => Side::Absent,
        Some(e) if e.kept => match e.blob.as_deref().map(|b| fs::read(blob_path(dir, b))) {
            Some(Ok(bytes)) => Side::Text(bytes),
            _ => Side::Unknown("The snapshot's copy of this file is gone".to_owned()),
        },
        Some(e) if e.blob.is_none() => Side::Unknown("Over 2 MB when the snapshot was taken: no copy was kept".to_owned()),
        Some(_) => Side::Unknown("Over 512 KB (or past the snapshot's 16 MB) when it was taken: no copy was kept".to_owned()),
        None if !commit_here => Side::Unknown("The commit the snapshot was taken at is no longer in the repository".to_owned()),
        None => match run_git(&["cat-file", "blob", &format!("{}:{path}", m.head)], RunOptions::new(repo).max_bytes(FILE_CAP + 1)) {
            Ok(out) => Side::Text(out.stdout),
            Err(e) if e.code == GitErrorCode::MaxBytes => Side::Unknown("Too large to compare (over 2 MB at the commit)".to_owned()),
            Err(_) => Side::Absent,
        },
    }
}

/// The text of `path` on the disk now (a link as its target); `Unknown` for what cannot be shown.
fn new_side(repo: &Path, path: &str) -> (Side, bool, u64, u64) {
    let Ok(meta) = fs::symlink_metadata(repo.join(path)) else { return (Side::Absent, false, 0, 0) };
    if meta.file_type().is_symlink() {
        return match fs::read_link(repo.join(path)) {
            Ok(target) => (Side::Text(target.as_os_str().as_encoded_bytes().to_vec()), false, meta.len(), millis(&meta)),
            Err(_) => (Side::Unknown("A symbolic link that could not be read".to_owned()), false, meta.len(), millis(&meta)),
        };
    }
    if !meta.is_file() {
        return (Side::Absent, false, 0, 0);
    }
    if meta.len() as usize > FILE_CAP {
        return (Side::Unknown("Too large to show (over 2 MB)".to_owned()), executable(&meta), meta.len(), millis(&meta));
    }
    match read_inside(repo, path, FILE_CAP) {
        Ok(bytes) if bytes.len() <= FILE_CAP => (Side::Text(bytes), executable(&meta), meta.len(), millis(&meta)),
        Ok(_) => (Side::Unknown("Too large to show (over 2 MB)".to_owned()), executable(&meta), meta.len(), millis(&meta)),
        Err(e) => (Side::Unknown(format!("Could not be read: {e}")), executable(&meta), meta.len(), millis(&meta)),
    }
}

fn binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|b| *b == 0)
}

const ZEROS: &str = "0000000000000000000000000000000000000000";

/// How a file's section of the patch starts.
enum Change {
    Added,
    Deleted,
    Modified,
}

fn head_of_section(path: &str, change: &Change, exec: bool, patch: &mut String, raw: &mut Vec<u8>) {
    let (old, new) = (quoted(&format!("a/{path}")), quoted(&format!("b/{path}")));
    let mode = if exec { "100755" } else { "100644" };
    patch.push_str(&format!("diff --git {old} {new}\n"));
    let letter = match change {
        Change::Added => {
            patch.push_str(&format!("new file mode {mode}\nindex 0000000..0000000\n"));
            'A'
        }
        Change::Deleted => {
            patch.push_str(&format!("deleted file mode {mode}\nindex 0000000..0000000\n"));
            'D'
        }
        Change::Modified => {
            patch.push_str("index 0000000..0000000 100644\n");
            'M'
        }
    };
    let (from, to) = match change {
        Change::Added => ("000000", mode),
        Change::Deleted => (mode, "000000"),
        Change::Modified => (mode, mode),
    };
    raw.extend_from_slice(format!(":{from} {to} {ZEROS} {ZEROS} {letter}").as_bytes());
    raw.push(0);
    raw.extend_from_slice(path.as_bytes());
    raw.push(0);
}

/// The diff of the snapshot `m` (kept in `dir`) to the working tree at `repo` now, read as a change: a row for every file that is not the same on the two
/// sides. Runs the reads listed in the module and reads files; writes nothing.
pub fn load(repo: &Path, dir: &Path, m: &Manifest) -> Result<Since, GitError> {
    let head = head_of(repo)?;
    let commit_here = run_git(&["cat-file", "-e", &format!("{}^{{commit}}", m.head)], RunOptions::new(repo)).is_ok();
    let mut paths = changed_paths(repo)?;
    paths.extend(m.entries.iter().map(|e| e.path.clone()));
    if commit_here && head != m.head {
        let out = git(repo, &["diff", "--name-only", "-z", "--no-renames", "--ignore-submodules=all", &m.head, &head, "--"], 32 * MB)?;
        paths.extend(out.stdout.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()));
    }
    let (mut patch, mut raw, mut notices) = (String::new(), Vec::new(), Vec::new());
    let (mut budget, mut read) = (TEXT_MAX, 0usize);
    for path in &paths {
        if read >= READ_FILES_MAX {
            notices.push(Notice { path: path.clone(), why: "Not compared: more files changed than are read at once".to_owned() });
            head_of_section(path, &Change::Modified, false, &mut patch, &mut raw);
            patch.push_str(&format!("Binary files {} and {} differ\n", quoted(&format!("a/{path}")), quoted(&format!("b/{path}"))));
            continue;
        }
        let entry = m.entry(path);
        let (new, exec, size, mtime) = new_side(repo, path);
        let old = old_side(repo, dir, m, path, commit_here);
        let (a, b) = (quoted(&format!("a/{path}")), quoted(&format!("b/{path}")));
        match (old, new) {
            (Side::Absent, Side::Absent) => {}
            (Side::Text(o), Side::Text(n)) if o == n => {}
            (Side::Text(o), Side::Text(n)) => {
                read += 1;
                if binary(&o) || binary(&n) {
                    head_of_section(path, &Change::Modified, exec, &mut patch, &mut raw);
                    patch.push_str(&format!("Binary files {a} and {b} differ\n"));
                    notices.push(Notice { path: path.clone(), why: "Binary file not shown".to_owned() });
                } else if o.len() + n.len() > budget {
                    head_of_section(path, &Change::Modified, exec, &mut patch, &mut raw);
                    patch.push_str(&format!("Binary files {a} and {b} differ\n"));
                    notices.push(Notice { path: path.clone(), why: "Not read: this change has more text than is read at once".to_owned() });
                } else {
                    budget -= o.len() + n.len();
                    let (old_text, new_text) = (String::from_utf8_lossy(&o), String::from_utf8_lossy(&n));
                    if let Some(hunks) = linediff::hunks(&old_text, &new_text) {
                        head_of_section(path, &Change::Modified, exec, &mut patch, &mut raw);
                        patch.push_str(&format!("--- {a}\n+++ {b}\n{hunks}"));
                    }
                }
            }
            (Side::Absent, Side::Text(n)) => {
                read += 1;
                head_of_section(path, &Change::Added, exec, &mut patch, &mut raw);
                if binary(&n) {
                    patch.push_str(&format!("Binary files /dev/null and {b} differ\n"));
                    notices.push(Notice { path: path.clone(), why: "Binary file not shown".to_owned() });
                } else if let Some(hunks) = linediff::hunks("", &String::from_utf8_lossy(&n)) {
                    patch.push_str(&format!("--- /dev/null\n+++ {b}\n{hunks}"));
                }
            }
            (Side::Text(o), Side::Absent) => {
                read += 1;
                head_of_section(path, &Change::Deleted, exec, &mut patch, &mut raw);
                if binary(&o) {
                    patch.push_str(&format!("Binary files {a} and /dev/null differ\n"));
                    notices.push(Notice { path: path.clone(), why: "Binary file not shown".to_owned() });
                } else if let Some(hunks) = linediff::hunks(&String::from_utf8_lossy(&o), "") {
                    patch.push_str(&format!("--- {a}\n+++ /dev/null\n{hunks}"));
                }
            }
            // The old text is not known: the same file now is the snapshot's (its hash, or its size and time over 2 MB), anything else is a row that says so.
            (Side::Unknown(why), now) => {
                let same = match (&now, entry.and_then(|e| e.blob.as_deref())) {
                    (Side::Text(n), Some(blob)) => blob_id(n) == blob,
                    (Side::Unknown(_), None) => entry.is_some_and(|e| e.size == size && e.mtime == mtime),
                    _ => false,
                };
                if !same {
                    let change = match now {
                        Side::Absent => Change::Deleted,
                        _ => Change::Modified,
                    };
                    head_of_section(path, &change, exec, &mut patch, &mut raw);
                    let to = if matches!(change, Change::Deleted) { "/dev/null".to_owned() } else { b.clone() };
                    patch.push_str(&format!("Binary files {a} and {to} differ\n"));
                    notices.push(Notice { path: path.clone(), why: format!("Changed since the snapshot. {why}") });
                }
            }
            (Side::Text(_) | Side::Absent, Side::Unknown(why)) => {
                head_of_section(path, &Change::Modified, exec, &mut patch, &mut raw);
                patch.push_str(&format!("Binary files {a} and {b} differ\n"));
                notices.push(Notice { path: path.clone(), why });
            }
        }
    }
    let index = diff::parse(&patch, &raw, &m.id, &head);
    Ok(Since { patch, index, notices, head })
}

// ---- the time as a person reads it -----------------------------------------------------------------------------------------

/// `14:02` for a time today, `Mon 14:02` for one in the last six days, `12 Nov, 14:02` before. In the computer's time zone, or in UTC (`utc`: a scene's, which
/// reads the same everywhere). `now` is the same clock as `at`.
pub fn clock_text(at: u64, now: u64, utc: bool) -> String {
    let local = |ms: u64| -> libc::tm {
        let secs = (ms / 1000) as libc::time_t;
        // SAFETY: `tm` is plain data, zero is a valid value of every field, and both calls fill it from `secs`.
        unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            if utc {
                libc::gmtime_r(&secs, &mut tm);
            } else {
                libc::localtime_r(&secs, &mut tm);
            }
            tm
        }
    };
    let (t, today) = (local(at), local(now));
    let hm = format!("{:02}:{:02}", t.tm_hour, t.tm_min);
    // Days since 1970-01-01 of a calendar date (Hinnant's civil-to-days), so a year's end is no special case.
    let day = |tm: &libc::tm| {
        let (y, m, d) = (i64::from(tm.tm_year) + 1900, i64::from(tm.tm_mon) + 1, i64::from(tm.tm_mday));
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy
    };
    let ago = day(&today) - day(&t);
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    match ago {
        i64::MIN..=0 => hm,
        1..=6 => format!("{} {hm}", DAYS[t.tm_wday as usize % 7]),
        _ => format!("{} {}, {hm}", t.tm_mday, MONTHS[t.tm_mon as usize % 12]),
    }
}
