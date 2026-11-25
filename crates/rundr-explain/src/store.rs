//! Session files on disk: `session.json`, `walkthrough.json`, `coverage.json`, `notes.json`. Writes are atomic (temp
//! file in the same directory, fsync, rename); two windows on one session race as last writer wins. A file that
//! cannot be used is renamed aside, never silently overwritten. Port of `tools/explain-mr/src/core/store.ts`.
//!
//! Functions take the session directory (see [`crate::paths::session_dir`]), so a test or another root needs no
//! environment variable.

use std::error::Error;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde::de::DeserializeOwned;
use sha1::{Digest, Sha1};

use crate::change::{ChangeError, is_sha};
use crate::git::GitError;
use crate::model::{CoverageFile, DiffIndex, NotesFile, ResolvedChange, Step, Walkthrough, WalkthroughKind};
use crate::paths::{self, KeyError, is_repo_key};

pub const SESSION_FILE: &str = "session.json";
pub const WALKTHROUGH_FILE: &str = "walkthrough.json";
pub const COVERAGE_FILE: &str = "coverage.json";
pub const NOTES_FILE: &str = "notes.json";

#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    Json(serde_json::Error),
    Key(KeyError),
    Change(ChangeError),
    Git(GitError),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Io(e) => write!(f, "{e}"),
            StoreError::Json(e) => write!(f, "{e}"),
            StoreError::Key(e) => write!(f, "{e}"),
            StoreError::Change(e) => write!(f, "{e}"),
            StoreError::Git(e) => write!(f, "{e}"),
        }
    }
}

impl Error for StoreError {}

impl From<io::Error> for StoreError {
    fn from(e: io::Error) -> Self {
        StoreError::Io(e)
    }
}
impl From<serde_json::Error> for StoreError {
    fn from(e: serde_json::Error) -> Self {
        StoreError::Json(e)
    }
}
impl From<KeyError> for StoreError {
    fn from(e: KeyError) -> Self {
        StoreError::Key(e)
    }
}
impl From<ChangeError> for StoreError {
    fn from(e: ChangeError) -> Self {
        StoreError::Change(e)
    }
}
impl From<GitError> for StoreError {
    fn from(e: GitError) -> Self {
        StoreError::Git(e)
    }
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ`, the format of `Date.toISOString()`; it sorts as text.
pub fn now_iso() -> String {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    iso_from_millis(i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ` for `ms` milliseconds after the epoch (what scenes and tests stamp a note with).
pub fn iso_from_millis(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        ms.rem_euclid(1000)
    )
}

/// Four hex digits that differ between calls of this process and between processes.
fn unique_hex() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let mut sha = Sha1::new();
    sha.update(nanos.to_le_bytes());
    sha.update(std::process::id().to_le_bytes());
    sha.update(COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    sha.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// An id for a new note: `n` and twelve hex digits that differ between calls and between processes.
pub fn new_note_id() -> String {
    format!("n{}", unique_hex())
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Writes `bytes` to `path` through a temp file in the same directory: write, fsync, rename. A reader sees the old
/// file or the new one, never part of one. On failure the temp file is removed and the target is untouched. Creates
/// the parent directory.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_through_temp(path, bytes, true)
}

/// [`write_atomic`] that never replaces: a file that is at `path` when the write is published (a dangling link or an
/// unreadable entry included) is left as it is and the error is [`io::ErrorKind::AlreadyExists`]. The check and the
/// publish are one step in the file system, so a file that appears while this runs is never overwritten.
pub fn write_atomic_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_through_temp(path, bytes, false)
}

fn write_through_temp(path: &Path, bytes: &[u8], replace: bool) -> io::Result<()> {
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.{}.{}.tmp", file_name(path), std::process::id(), unique_hex()));
    let write = || -> io::Result<()> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o644);
        let mut file = options.open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if replace { fs::rename(&tmp, path) } else { rename_new(&tmp, path) }
    };
    if let Err(err) = write() {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    // Make the rename itself durable. Not every platform lets a directory be opened; the data is safe either way.
    if let Ok(handle) = File::open(dir) {
        let _ = handle.sync_all();
    }
    Ok(())
}

/// Moves `from` to `to` unless something is at `to`, in one step: `renameat2(RENAME_NOREPLACE)` on Linux and
/// `renamex_np(RENAME_EXCL)` on macOS. Where the file system or the platform has neither, `link` (which also refuses an
/// existing name) and then `unlink` of `from`.
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a path with a NUL byte"));
        let (from_c, to_c) = (c(from)?, c(to)?);
        // SAFETY: both are NUL-terminated strings that live through the call.
        #[cfg(target_os = "linux")]
        let done = unsafe { libc::renameat2(libc::AT_FDCWD, from_c.as_ptr(), libc::AT_FDCWD, to_c.as_ptr(), libc::RENAME_NOREPLACE) };
        #[cfg(target_os = "macos")]
        let done = unsafe { libc::renamex_np(from_c.as_ptr(), to_c.as_ptr(), libc::RENAME_EXCL) };
        if done == 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        if !matches!(err.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS | libc::ENOTSUP)) {
            return Err(err);
        }
    }
    fs::hard_link(from, to)?;
    fs::remove_file(from)
}

/// [`write_atomic`] of the pretty-printed value (two-space indent, one trailing newline). A value that cannot be
/// serialised fails before anything is written.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    write_atomic(path, &bytes)?;
    Ok(())
}

/// [`write_atomic_new`] of the pretty-printed value; [`StoreError::Io`] with [`io::ErrorKind::AlreadyExists`] when a file is there.
pub fn write_json_new<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    write_atomic_new(path, &bytes)?;
    Ok(())
}

fn move_aside(path: &Path) -> io::Result<()> {
    let stamp = now_iso().replace([':', '.'], "-");
    let mut aside = path.as_os_str().to_os_string();
    aside.push(format!(".corrupt-{stamp}-{}", unique_hex()));
    fs::rename(path, PathBuf::from(aside))
}

/// True for anything at `path`: a file, a directory, a summary, a dangling link, an entry that cannot be read. What "a file
/// is there" means to everyone that must not replace one (the generator) and to whoever reads it back ([`read_json`]).
pub fn present(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(_) => true,
        Err(err) => err.kind() != io::ErrorKind::NotFound,
    }
}

/// Reads a JSON file as `T`. Nothing there is `None`. A file that is not JSON, or does not have the shape of `T`, is
/// renamed to `<name>.corrupt-<timestamp>-<hex>` and `None` is returned, so the next write starts clean and the old
/// bytes are still there to look at. Something there that cannot be read (a directory, a file without permission, a link
/// to nothing: all of them [`present`]) is an error and is left as it is.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound && !present(path) => return Ok(None),
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(io::Error::new(io::ErrorKind::NotFound, "a link to a file that is not there")),
        Err(err) => return Err(err),
    };
    match serde_json::from_slice(&bytes) {
        Ok(value) => Ok(Some(value)),
        Err(_) => {
            move_aside(path)?;
            Ok(None)
        }
    }
}

/// The stored walkthrough, held to `index` (the diff of the change it explains): a file may have been copied in by
/// `rundr explain import` or edited by hand, so nothing in it is trusted. See [`fit_walkthrough`].
pub fn read_walkthrough(dir: &Path, index: &DiffIndex) -> io::Result<Option<Walkthrough>> {
    Ok(read_json(&dir.join(WALKTHROUGH_FILE))?.map(|w| fit_walkthrough(w, index)))
}

/// Holds a walkthrough's steps to the diff: a step with an excerpt whose hunk is not in it, whose file is not the hunk's, whose line
/// range (`line_start..=line_end`, inclusive indices) is not inside the hunk's lines, that has a note outside its excerpt or that overlaps
/// another excerpt of the step in one hunk is dropped, with a reason (an excerpt after the first is named in it). The flat fields of a step
/// that stores its excerpts are made to mirror the first one, and an `also` file that is not in the diff is dropped. `rest` is held
/// to the diff too: a file that is not in it is dropped from its group, and a group left with no files is dropped; `look` is
/// kept as it is. When no step is left the file is a `summary` (no steps, no diagram, no rest groups) carrying the reasons in
/// `meta.fallbackReasons`, which is where a summary says why it has no steps. A summary is returned as it is.
pub fn fit_walkthrough(mut w: Walkthrough, index: &DiffIndex) -> Walkthrough {
    if w.kind != WalkthroughKind::Walkthrough {
        return w;
    }
    let mut reasons = Vec::new();
    for mut step in std::mem::take(&mut w.steps) {
        step.mirror_first();
        match step_reason(&step, index) {
            Some(why) => reasons.push(format!("step {}: {why}", step.id)),
            None => {
                step.also.retain(|a| index.files.iter().any(|f| f.path == a.path));
                w.steps.push(step);
            }
        }
    }
    for group in &mut w.rest {
        group.files.retain(|path| index.files.iter().any(|f| f.path == *path));
    }
    w.rest.retain(|group| !group.files.is_empty());
    if w.steps.is_empty() {
        w.kind = WalkthroughKind::Summary;
        w.nodes.clear();
        w.edges.clear();
        w.rest.clear();
        let mut all = w.meta.fallback_reasons.take().unwrap_or_default();
        if reasons.is_empty() {
            reasons.push("the file has no steps".to_owned());
        }
        all.extend(reasons);
        w.meta.fallback_reasons = Some(all);
    }
    w
}

/// Why `step` cannot stand in `index`, when it cannot: for each of its excerpts the hunk is in the diff, in the file the excerpt names, with
/// its lines and its notes' lines inside it, and no two of them share a line of one hunk. A stale excerpt (see [`crate::lineage`]) is held to none of
/// that but its notes being inside it: it quotes lines the change no longer has.
fn step_reason(step: &Step, index: &DiffIndex) -> Option<String> {
    let mut taken: Vec<(&str, u32, u32)> = Vec::new();
    for (i, e) in step.excerpts().enumerate() {
        if e.stale {
            let why = e.notes.iter().find(|n| n.line as usize >= e.line_count()).map(|n| format!("a note is on line {} of an excerpt of {} lines", n.line, e.line_count()));
            if let Some(why) = why {
                return Some(if i == 0 { why } else { format!("excerpt {}: {why}", i + 1) });
            }
            continue;
        }
        let found = index.files.iter().find_map(|f| f.hunks.iter().find(|h| h.id == e.hunk_id).map(|h| (f, h)));
        let why = match found {
            None => Some("its hunk is not in this diff".to_owned()),
            Some((file, _)) if file.path != e.path => Some(format!("its hunk is in {}, not {}", file.path, e.path)),
            Some((_, hunk)) if e.line_start > e.line_end || e.line_end as usize >= hunk.lines.len() => {
                Some(format!("lines {} to {} are not inside its hunk of {} lines", e.line_start, e.line_end, hunk.lines.len()))
            }
            Some(_) => e.notes.iter().find(|n| n.line as usize >= e.line_count()).map(|n| format!("a note is on line {} of an excerpt of {} lines", n.line, e.line_count())),
        }
        .or_else(|| {
            taken
                .iter()
                .any(|(id, from, to)| *id == e.hunk_id && *from <= e.line_end && e.line_start <= *to)
                .then(|| format!("it shares lines of {} with an earlier excerpt", e.hunk_ref))
        });
        if let Some(why) = why {
            return Some(if i == 0 { why } else { format!("excerpt {}: {why}", i + 1) });
        }
        taken.push((e.hunk_id, e.line_start, e.line_end));
    }
    None
}

pub fn save_walkthrough(dir: &Path, walkthrough: &Walkthrough) -> Result<(), StoreError> {
    write_json_atomic(&dir.join(WALKTHROUGH_FILE), walkthrough)
}

/// The stored coverage, or an empty one when there is none (or it was set aside).
pub fn load_coverage(dir: &Path) -> io::Result<CoverageFile> {
    Ok(read_json(&dir.join(COVERAGE_FILE))?.unwrap_or_default())
}

pub fn save_coverage(dir: &Path, coverage: &CoverageFile) -> Result<(), StoreError> {
    write_json_atomic(&dir.join(COVERAGE_FILE), coverage)
}

/// The stored notes, or an empty file when there are none (or they were set aside).
pub fn load_notes(dir: &Path) -> io::Result<NotesFile> {
    Ok(read_json(&dir.join(NOTES_FILE))?.unwrap_or_default())
}

pub fn save_notes(dir: &Path, notes: &NotesFile) -> Result<(), StoreError> {
    write_json_atomic(&dir.join(NOTES_FILE), notes)
}

/// Checks a [`ResolvedChange`] that came from a file: an absolute `repo_root`, a safe `repo_key`, full commit ids, a
/// positive `pr`.
pub fn validate_change(change: &ResolvedChange) -> Result<(), String> {
    if !Path::new(&change.repo_root).is_absolute() {
        return Err("repoRoot must be an absolute path".to_string());
    }
    if !is_repo_key(&change.repo_key) {
        return Err("repoKey is missing or unsafe".to_string());
    }
    if !is_sha(&change.base) {
        return Err("base must be a full 40-hex commit id".to_string());
    }
    if !is_sha(&change.head) {
        return Err("head must be a full 40-hex commit id".to_string());
    }
    if change.commits.iter().any(|c| !is_sha(&c.sha)) {
        return Err("every commit needs a full sha, a subject and a body".to_string());
    }
    if change.pr == Some(0) {
        return Err("pr must be null or a positive number".to_string());
    }
    Ok(())
}

fn parse_change(bytes: &[u8], source: &Path) -> Result<ResolvedChange, ChangeError> {
    let bad = |what: &str| ChangeError::new(format!("{} is not a change file: {what}.", source.display()));
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| bad("it is not JSON"))?;
    let change: ResolvedChange = serde_json::from_value(value).map_err(|err| bad(&err.to_string()))?;
    validate_change(&change).map_err(|what| bad(&what))?;
    Ok(change)
}

/// Reads a serialised [`ResolvedChange`] (a session's `session.json`). Fails with a [`ChangeError`] when the file is
/// missing, is not JSON or has the wrong shape. The file is left as it is.
pub fn read_change_file(path: &Path) -> Result<ResolvedChange, ChangeError> {
    let bytes = fs::read(path).map_err(|_| ChangeError::new(format!("Cannot read the change file {}.", path.display())))?;
    parse_change(&bytes, path)
}

/// Records the change in `<dir>/session.json` with the time it was opened.
pub fn write_session_file(dir: &Path, change: &ResolvedChange) -> Result<(), StoreError> {
    let mut value = serde_json::to_value(change)?;
    if let Some(object) = value.as_object_mut() {
        object.insert("openedAt".to_string(), now_iso().into());
    }
    write_json_atomic(&dir.join(SESSION_FILE), &value)
}

/// What a session holds on disk for a view of its change: the folder, what has been read, the notes and the walkthrough, if
/// there is one.
#[derive(Clone, Debug)]
pub struct Session {
    pub dir: PathBuf,
    pub coverage: CoverageFile,
    pub notes: NotesFile,
    pub walkthrough: Option<Walkthrough>,
    /// Why `walkthrough.json` could not be read, when something is there that cannot be (a link to nothing, a folder, a file without
    /// permission), naming it. The session is opened all the same, with no walkthrough: coverage and notes do not depend on it.
    pub walkthrough_problem: Option<String>,
}

/// Opens (making it if it is new) the session of `change` under `root`: records it in `session.json` with the time it was
/// opened and reads `coverage.json`, `notes.json` and `walkthrough.json`. The walkthrough is held to `index`, the diff of the
/// change (see [`read_walkthrough`]).
pub fn open_session(root: &Path, change: &ResolvedChange, index: &DiffIndex) -> Result<Session, StoreError> {
    let dir = paths::session_dir_in(root, change)?;
    write_session_file(&dir, change)?;
    let (walkthrough, walkthrough_problem) = match read_walkthrough(&dir, index) {
        Ok(found) => (found, None),
        Err(err) => (None, Some(format!("{}: {err}", dir.join(WALKTHROUGH_FILE).display()))),
    };
    Ok(Session { coverage: load_coverage(&dir)?, notes: load_notes(&dir)?, walkthrough, walkthrough_problem, dir })
}
