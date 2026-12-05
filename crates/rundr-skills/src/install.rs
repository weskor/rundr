//! Installing a skill into the skills folders agents read: a plan over a small file-system trait (`Fs`) and an apply that looks again before it acts, behind one `install` and one `uninstall`.
//! A skill `<name>` is written as `<folder>/rundr-<name>/SKILL.md` (its front matter's `name` made to match, so it never meets a skill of the person's own called `<name>`), with `.rundr-skill`
//! beside it: the record. The record says which text rundr wrote, which it was replacing and which build wrote it, so rundr's file is told from anyone else's, an interrupted replace is finished by
//! the next run and never taken for a person's edit, and a text of a newer build is not replaced by an older one's. Which folders are written is `agents::FOLDERS`: each once, however many agents
//! read it, and only when an agent it is written for is on this machine. Uninstall visits every folder of the table that holds a `rundr-*` entry, whatever markers exist today.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::Skill;
use crate::agents::{Agent, FOLDERS, Folder, Where};

/// The record beside `SKILL.md`.
pub const RECORD: &str = ".rundr-skill";
const FILE: &str = "SKILL.md";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Absent,
    File,
    Dir,
    Link,
}

/// The disk, as far as installing needs it. `kind` never follows a link; `is_dir` does.
pub trait Fs {
    fn kind(&self, path: &Path) -> Kind;
    fn is_dir(&self, path: &Path) -> bool;
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    fn list(&self, dir: &Path) -> io::Result<Vec<String>>;
    /// The folder and its missing parents, 0755.
    fn create_dir_all(&self, dir: &Path) -> io::Result<()>;
    /// The whole file or none of it, 0644, through a temporary file whose name is only this write's.
    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    /// An empty folder only.
    fn remove_dir(&self, dir: &Path) -> io::Result<()>;
}

/// What is at `<folder>/rundr-<name>`, against the text rundr would write now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Nothing, or a folder with nothing in it (or only rundr's own temporary leftovers).
    Absent,
    Current,
    /// Rundr's own, untouched, but not the text this build would write (older, or a replace that stopped, or a record whose file is gone).
    Outdated,
    /// Rundr's own, untouched, written by a newer build with other text: left alone.
    Newer,
    ChangedByHand,
    /// A folder or file of that name that has no rundr record.
    NotRundrs,
    /// A symbolic link at that name: never followed.
    Link,
}

impl State {
    pub fn words(self) -> &'static str {
        match self {
            State::Absent => "absent",
            State::Current => "current",
            State::Outdated => "outdated",
            State::Newer => "written by a newer rundr",
            State::ChangedByHand => "changed by hand",
            State::NotRundrs => "not rundr's",
            State::Link => "a link, not followed",
        }
    }
}

pub fn folder_name(skill: &str) -> String {
    format!("rundr-{skill}")
}

/// A code span that holds `text` whatever it holds.
fn code(text: &str) -> String {
    if text.contains('`') { format!("`` {text} ``") } else { format!("`{text}`") }
}

/// The file rundr writes for `skill`: its text with the front matter's first unindented `name` made `rundr-<name>`, and, when `exe` (how to call this binary, `exe::this_binary`) is not plain `rundr`,
/// one line after the front matter that says how to call it here.
pub fn installed_text(skill: &Skill, exe: Option<&str>) -> String {
    let mut out = String::with_capacity(skill.text.len() + 120);
    let (mut seen, mut named) = (0, false);
    for line in skill.text.split_inclusive('\n') {
        let delimiter = line.trim_end() == "---";
        if delimiter {
            seen += 1;
        }
        if seen == 1 && !delimiter && !named && line.starts_with("name:") {
            named = true;
            out.push_str(&format!("name: {}\n", folder_name(skill.name)));
            continue;
        }
        out.push_str(line);
        if delimiter && seen == 2 && let Some(exe) = exe.filter(|e| *e != "rundr") {
            out.push_str(&format!("{} here is {}: run it wherever the commands below say {}.\n", code("rundr"), code(exe), code("rundr")));
        }
    }
    out
}

fn hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    format!("sha256:{}", digest.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// What rundr keeps beside a skill: the hash of the text it wrote, of the one it was replacing (while the replace may not be done), and the build that wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub wrote: String,
    pub replacing: Option<String>,
    /// When the executable of the build that wrote it was made (`exe::this_build`); none for a record of the first format, which is older than any.
    pub build: Option<u64>,
}

impl Record {
    fn text(&self) -> String {
        let mut out = format!("rundr-skill 1\nwrote: {}\n", self.wrote);
        if let Some(r) = &self.replacing {
            out.push_str(&format!("replacing: {r}\n"));
        }
        if let Some(b) = self.build {
            out.push_str(&format!("build: {b}\n"));
        }
        out
    }

    fn parse(text: &str) -> Option<Record> {
        let text = text.trim();
        if text.starts_with("sha256:") && !text.contains('\n') {
            return Some(Record { wrote: text.to_owned(), replacing: None, build: None });
        }
        let mut lines = text.lines();
        (lines.next()? == "rundr-skill 1").then_some(())?;
        let (mut wrote, mut replacing, mut build) = (None, None, None);
        for line in lines {
            match line.split_once(": ") {
                Some(("wrote", h)) => wrote = Some(h.to_owned()),
                Some(("replacing", h)) => replacing = Some(h.to_owned()),
                Some(("build", b)) => build = b.parse().ok(),
                _ => {}
            }
        }
        Some(Record { wrote: wrote?, replacing, build })
    }
}

/// A name that is rundr's own temporary file of a write that did not finish.
fn leftover(name: &str) -> bool {
    name.starts_with('.') && name.contains(".rundr-tmp")
}

/// What `inspect` saw at `dir`: the state, and what it was made of (what `apply` compares before it acts).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    pub state: State,
    pub kind: Kind,
    /// The hash of `SKILL.md` as read.
    file: Option<String>,
    record: Option<Record>,
}

/// What stands at `dir` (`<folder>/rundr-<name>`), against `want`, the text this build (`build`) would write.
pub fn inspect(fs: &dyn Fs, dir: &Path, want: &str, build: u64) -> Look {
    let kind = fs.kind(dir);
    let mut out = Look { state: State::NotRundrs, kind, file: None, record: None };
    match kind {
        Kind::Absent => out.state = State::Absent,
        Kind::Link => out.state = State::Link,
        Kind::File => {}
        Kind::Dir => inspect_dir(fs, dir, want, build, &mut out),
    }
    out
}

fn inspect_dir(fs: &dyn Fs, dir: &Path, want: &str, build: u64, out: &mut Look) {
    let Ok(names) = fs.list(dir) else { return };
    if names.iter().all(|n| leftover(n)) {
        out.state = State::Absent;
        return;
    }
    let record = dir.join(RECORD);
    let Some(record) = (fs.kind(&record) == Kind::File).then(|| fs.read(&record).ok()).flatten().and_then(|b| Record::parse(&String::from_utf8_lossy(&b))) else { return };
    out.state = State::ChangedByHand;
    out.record = Some(record.clone());
    let file = dir.join(FILE);
    out.file = match fs.kind(&file) {
        Kind::Absent => None,
        Kind::File => match fs.read(&file) {
            Ok(bytes) => Some(hash(&bytes)),
            Err(_) => return,
        },
        _ => return,
    };
    let theirs = out.file.as_deref();
    // Rundr's own: what its record says it wrote, what it was replacing when it stopped, or nothing (the file was never written).
    if theirs.is_some_and(|h| h != record.wrote && record.replacing.as_deref() != Some(h)) {
        return;
    }
    let wants = hash(want.as_bytes());
    out.state = if theirs == Some(record.wrote.as_str()) && record.wrote == wants {
        State::Current
    } else if record.wrote != wants && record.build.is_some_and(|b| b > build) {
        State::Newer
    } else {
        State::Outdated
    };
}

/// What to do at one target.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Op {
    Write { text: String },
    Remove,
    Leave,
}

#[derive(Clone, Debug)]
struct Step {
    target: PathBuf,
    skill: Skill,
    seen: Look,
    op: Op,
    why: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Wrote,
    Removed,
    Left,
    Failed,
}

impl Verb {
    pub fn words(self) -> &'static str {
        match self {
            Verb::Wrote => "wrote",
            Verb::Removed => "removed",
            Verb::Left => "left alone",
            Verb::Failed => "failed",
        }
    }
}

/// One line of what was done: a file written, left alone or removed, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub verb: Verb,
    pub path: PathBuf,
    pub why: String,
}

fn line(verb: Verb, path: &Path, why: impl Into<String>) -> Line {
    Line { verb, path: path.to_path_buf(), why: why.into() }
}

/// What the installer works with: the disk, where the home folder and the documented variables are, the skills, how this binary is called (`exe::this_binary`) and which build this is.
#[derive(Clone, Copy)]
pub struct Job<'a> {
    pub fs: &'a dyn Fs,
    pub at: &'a Where,
    pub skills: &'a [Skill],
    pub exe: Option<&'a str>,
    pub build: u64,
}

/// A folder of the table on this machine: where it is, which of the agents it is written for are here, and whether anything of rundr's is in it.
struct Place {
    folder: &'static Folder,
    root: PathBuf,
    here: Vec<&'static Agent>,
    holds: bool,
}

fn places(job: &Job) -> Vec<Place> {
    FOLDERS
        .iter()
        .filter_map(|folder| {
            let root = folder.root(job.at);
            let present = |a: &&Agent| {
                let marker = a.marker_path(job.at);
                job.fs.is_dir(&marker) || job.fs.kind(&marker) == Kind::File
            };
            let here: Vec<&'static Agent> = folder.written_for().filter(present).collect();
            let holds = job.fs.list(&root).is_ok_and(|names| names.iter().any(|n| n.starts_with("rundr-")));
            (!here.is_empty() || holds).then_some(Place { folder, root, here, holds })
        })
        .collect()
}

fn plan(job: &Job, uninstall: bool) -> Vec<Step> {
    let mut steps = Vec::new();
    for place in places(job).into_iter().filter(|p| if uninstall { p.holds } else { !p.here.is_empty() }) {
        let skills = job.skills.iter().copied();
        if place.root_unusable(job) {
            steps.extend(skills.map(|skill| Step { target: place.root.clone(), skill, seen: Look { state: State::NotRundrs, kind: job.fs.kind(&place.root), file: None, record: None }, op: Op::Leave, why: "not a folder (or a link that leads nowhere)" }));
            continue;
        }
        steps.extend(skills.map(|skill| {
            let target = place.root.join(folder_name(skill.name));
            let text = installed_text(&skill, job.exe);
            let seen = inspect(job.fs, &target, &text, job.build);
            let (op, why) = match (seen.state, uninstall) {
                (State::Absent, false) => (Op::Write { text }, "new"),
                (State::Outdated, false) => (Op::Write { text }, "rundr's older text, untouched"),
                (State::Current, false) => (Op::Leave, "already current"),
                (State::Absent, true) if seen.kind == Kind::Dir => (Op::Remove, "an empty folder"),
                (State::Absent, true) => (Op::Leave, "not installed"),
                (State::Current | State::Outdated | State::Newer, true) => (Op::Remove, "as rundr wrote it"),
                (State::Newer, false) => (Op::Leave, "written by a newer rundr"),
                (State::ChangedByHand, _) => (Op::Leave, "changed by hand"),
                (State::NotRundrs, _) => (Op::Leave, "a folder rundr did not make"),
                (State::Link, _) => (Op::Leave, "a symbolic link"),
            };
            Step { target, skill, seen, op, why }
        }));
    }
    steps
}

impl Place {
    fn root_unusable(&self, job: &Job) -> bool {
        job.fs.kind(&self.root) != Kind::Absent && !job.fs.is_dir(&self.root)
    }
}

/// Carry out `steps`. Each target is looked at again just before it is touched, and left alone when it is not what the plan saw (a person edited it, another process wrote it).
fn apply(job: &Job, steps: &[Step]) -> Vec<Line> {
    let mut lines = Vec::new();
    for step in steps {
        let dir = &step.target;
        if step.op == Op::Leave {
            lines.push(line(Verb::Left, dir, step.why));
            continue;
        }
        let want = installed_text(&step.skill, job.exe);
        if inspect(job.fs, dir, &want, job.build) != step.seen {
            lines.push(line(Verb::Left, dir, "it changed since rundr looked at it, so it was not touched"));
            continue;
        }
        match &step.op {
            Op::Leave => {}
            Op::Write { text } => write(job, step, dir, text, &mut lines),
            Op::Remove => remove(job.fs, dir, &mut lines),
        }
    }
    lines
}

/// The record says what is being written and what it replaces before the file is, so a stop between the two is finished by the next run; once the file is there the record forgets what it replaced.
fn write(job: &Job, step: &Step, dir: &Path, text: &str, lines: &mut Vec<Line>) {
    let fs = job.fs;
    let replacing = step.seen.file.clone();
    let record = Record { wrote: hash(text.as_bytes()), replacing: replacing.clone(), build: Some(job.build) };
    for name in fs.list(dir).unwrap_or_default().iter().filter(|n| leftover(n)) {
        let _ = fs.remove_file(&dir.join(name));
    }
    let written = fs.create_dir_all(dir).and_then(|()| fs.write_atomic(&dir.join(RECORD), record.text().as_bytes())).and_then(|()| fs.write_atomic(&dir.join(FILE), text.as_bytes()));
    match written {
        Ok(()) => {
            if replacing.is_some() {
                // Harmless when it fails: the record then still names what was replaced, and the file is the one it wrote.
                let _ = fs.write_atomic(&dir.join(RECORD), Record { replacing: None, ..record }.text().as_bytes());
            }
            lines.push(line(Verb::Wrote, &dir.join(RECORD), "what rundr wrote, and the build"));
            lines.push(line(Verb::Wrote, &dir.join(FILE), if replacing.is_some() { "replaced rundr's older text" } else { "new" }));
        }
        Err(e) => lines.push(line(Verb::Failed, dir, e.to_string())),
    }
}

/// The file, then the record (a file that cannot be removed keeps its record), then rundr's leftovers and the folder when that leaves it empty.
fn remove(fs: &dyn Fs, dir: &Path, lines: &mut Vec<Line>) {
    for name in [FILE, RECORD] {
        let path = dir.join(name);
        match fs.remove_file(&path) {
            Ok(()) => lines.push(line(Verb::Removed, &path, "as rundr wrote it")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return lines.push(line(Verb::Failed, &path, e.to_string())),
        }
    }
    for name in fs.list(dir).unwrap_or_default().iter().filter(|n| leftover(n)) {
        let _ = fs.remove_file(&dir.join(name));
    }
    match fs.list(dir) {
        Ok(rest) if rest.is_empty() => match fs.remove_dir(dir) {
            Ok(()) => lines.push(line(Verb::Removed, dir, "the empty folder")),
            Err(e) => lines.push(line(Verb::Failed, dir, e.to_string())),
        },
        Ok(_) => lines.push(line(Verb::Left, dir, "the folder holds other files")),
        Err(e) => lines.push(line(Verb::Failed, dir, e.to_string())),
    }
}

/// Writes every skill into each folder that an agent found on this machine reads (each folder once), leaving what the person changed, what is not rundr's and what a newer rundr wrote.
pub fn install(job: &Job) -> Vec<Line> {
    apply(job, &plan(job, false))
}

/// Removes what rundr wrote, in every folder of the table that holds a `rundr-*` entry, and only that.
pub fn uninstall(job: &Job) -> Vec<Line> {
    apply(job, &plan(job, true))
}

/// A folder of the table that matters on this machine, and where each skill stands in it.
#[derive(Clone, Debug)]
pub struct Shelf {
    pub folder: &'static Folder,
    pub root: PathBuf,
    /// `root` with the home folder as `~`.
    pub label: String,
    /// The agents rundr writes this folder for that are on this machine.
    pub here: Vec<&'static Agent>,
    pub states: Vec<(&'static str, State)>,
    /// The variable that is set and probably moves the folder away from where agents look (`Folder::unread_when`).
    pub unread: Option<&'static str>,
}

impl Shelf {
    /// The worst state of its skills: what is left alone, then outdated, then absent, then current.
    pub fn worst(&self) -> State {
        let rank = |s: State| match s {
            State::ChangedByHand | State::NotRundrs | State::Link | State::Newer => 3,
            State::Outdated => 2,
            State::Absent => 1,
            State::Current => 0,
        };
        self.states.iter().map(|(_, s)| *s).reduce(|a, b| if rank(b) > rank(a) { b } else { a }).unwrap_or(State::Absent)
    }

    /// Whether anything of rundr's, or anything in the way of it, is in the folder.
    pub fn holds(&self) -> bool {
        self.states.iter().any(|(_, s)| *s != State::Absent)
    }

    /// Whether a start that keeps the skills installed has something to write here.
    pub fn wants_writing(&self) -> bool {
        !self.here.is_empty() && self.states.iter().any(|(_, s)| matches!(s, State::Absent | State::Outdated))
    }
}

/// Every folder that has one of its agents on this machine or holds something of rundr's, with where each skill stands. Writes nothing.
pub fn shelves(job: &Job) -> Vec<Shelf> {
    places(job)
        .into_iter()
        .map(|p| {
            let states = job.skills.iter().map(|s| (s.name, inspect(job.fs, &p.root.join(folder_name(s.name)), &installed_text(s, job.exe), job.build).state)).collect();
            Shelf { folder: p.folder, label: job.at.shown(&p.root), root: p.root, here: p.here, states, unread: p.folder.unread_when.filter(|v| job.at.var(v).is_some()) }
        })
        .collect()
}

/// The disk.
pub struct RealFs;

static TEMPORARY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Fs for RealFs {
    fn kind(&self, path: &Path) -> Kind {
        match std::fs::symlink_metadata(path) {
            Err(_) => Kind::Absent,
            Ok(m) if m.file_type().is_symlink() => Kind::Link,
            Ok(m) if m.is_dir() => Kind::Dir,
            Ok(_) => Kind::File,
        }
    }
    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<String>> {
        std::fs::read_dir(dir)?.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned())).collect()
    }
    fn create_dir_all(&self, dir: &Path) -> io::Result<()> {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o755);
        builder.create(dir)
    }
    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let tmp = path.with_file_name(format!(".{name}.rundr-tmp-{}-{}", std::process::id(), TEMPORARY.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let mut open = std::fs::OpenOptions::new();
        // `create_new` does not follow a link at the temporary's name.
        open.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o644);
        let result = open.open(&tmp).and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all())).and_then(|()| std::fs::rename(&tmp, path));
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }
    fn remove_dir(&self, dir: &Path) -> io::Result<()> {
        std::fs::remove_dir(dir)
    }
}

/// Runs `f` while holding the exclusive lock file `lock` (made when missing, with its folder): two rundr processes never install or uninstall together, and one that had to wait finds the work done.
/// Waits up to `wait` for the other; an error says so when it is not over by then.
pub fn locked<T>(lock: &Path, wait: Duration, f: impl FnOnce() -> T) -> io::Result<T> {
    if let Some(dir) = lock.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(lock)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) if start.elapsed() < wait => std::thread::sleep(Duration::from_millis(20)),
            Err(std::fs::TryLockError::WouldBlock) => return Err(io::Error::new(io::ErrorKind::WouldBlock, "another rundr is writing skills right now")),
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
    }
    let out = f();
    let _ = file.unlock();
    Ok(out)
}

#[cfg(test)]
mod tests;
