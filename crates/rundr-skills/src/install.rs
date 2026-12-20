//! Installing a skill into the skills folders agents read: a plan over a small file-system trait (`Fs`) and an apply that looks again before it acts, behind one `install` and one `uninstall`.
//! A skill `<name>` is written as `<folder>/rundr-<name>/SKILL.md` (its front matter's `name` made to match, so it never meets a skill of the person's own called `<name>`), with `.rundr-skill`
//! beside it: the record. The record says which text rundr wrote, which it was replacing, the path of the rundr that wrote it and that build (version, executable time), so rundr's file is told from anyone else's,
//! an interrupted replace is finished by the next run and never taken for a person's edit, and a text of an equal or newer build whose rundr still exists is not replaced (`replaceable`). Which folders are
//! written is `agents::FOLDERS`: each once, however many agents read it, and only when an agent it is written for is on this machine. Uninstall visits every folder of the table that holds a `rundr-*` entry
//! (where a variable moves it, both places), whatever markers exist today, and every `rundr-*` child that has a record, whether or not this build still carries its skill.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::Skill;
use crate::agents::{Agent, FOLDERS, Folder, Where};
use crate::exe::{Build, This, code};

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
            State::Newer => "written by another rundr (newer, or the same build), left alone",
            State::ChangedByHand => "changed by hand",
            State::NotRundrs => "not rundr's",
            State::Link => "a link, not followed",
        }
    }
}

pub fn folder_name(skill: &str) -> String {
    format!("rundr-{skill}")
}

/// The text of `skill` with `rundr` named once: after the front matter, one line that says to run `exe` wherever the commands below say `rundr` (what an agent that reads only this file needs). With no
/// `exe`, the text exactly. What `rundr skill show` prints, and (renamed) what install writes.
fn with_exe_line(skill: &Skill, name: Option<&str>, exe: Option<&str>) -> String {
    let mut out = String::with_capacity(skill.text.len() + 120);
    let (mut seen, mut named) = (0, false);
    for line in skill.text.split_inclusive('\n') {
        let delimiter = line.trim_end() == "---";
        if delimiter {
            seen += 1;
        }
        if seen == 1 && !delimiter && !named && line.starts_with("name:") && let Some(name) = name {
            named = true;
            out.push_str(&format!("name: {name}\n"));
            continue;
        }
        out.push_str(line);
        if delimiter && seen == 2 && let Some(exe) = exe {
            out.push_str(&format!("{} here is {}: run it wherever the commands below say {}.\n", code("rundr"), code(exe), code("rundr")));
        }
    }
    out
}

/// What `rundr skill show` prints: the skill exactly, and when `rundr` on `PATH` is not this binary (`call`, from `exe::This::call`, is not `rundr`) also the line an installed copy has, after the front matter.
pub fn shown_text(skill: &Skill, this: Option<&This>) -> String {
    with_exe_line(skill, None, this.filter(|t| t.call != "rundr").map(|t| t.quoted.as_str()))
}

/// The file rundr writes for `skill`: its text with the front matter's first unindented `name` made `rundr-<name>`, and one line after the front matter that names the absolute path of the rundr that
/// wrote it (`quoted`, `exe::This::quoted`), whether or not `rundr` is on `PATH`: an agent that reads only this folder can run the commands, and one binary writes one text however it was started.
pub fn installed_text(skill: &Skill, quoted: &str) -> String {
    with_exe_line(skill, Some(&folder_name(skill.name)), Some(quoted))
}

fn hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    format!("sha256:{}", digest.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// What rundr keeps beside a skill: the hash of the text it wrote, of the one it was replacing (while the replace may not be done), the path of the rundr that wrote it and that rundr's build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub wrote: String,
    pub replacing: Option<String>,
    /// The absolute path of the rundr that wrote it (a copy whose rundr is gone from there is dead).
    pub exe: Option<String>,
    /// That rundr's build (version, when its executable was written); none for a record that does not say, which any build replaces.
    pub build: Option<Build>,
}

impl Record {
    fn text(&self) -> String {
        let mut out = format!("rundr-skill 1\nwrote: {}\n", self.wrote);
        if let Some(r) = &self.replacing {
            out.push_str(&format!("replacing: {r}\n"));
        }
        if let Some(e) = &self.exe {
            // A JSON string: a path may hold anything but a NUL, a newline included.
            out.push_str(&format!("rundr: {}\n", serde_json::Value::String(e.clone())));
        }
        if let Some(b) = &self.build {
            out.push_str(&format!("build: {}\n", b.text()));
        }
        out
    }

    fn parse(text: &str) -> Option<Record> {
        let text = text.trim();
        if text.starts_with("sha256:") && !text.contains('\n') {
            return Some(Record { wrote: text.to_owned(), replacing: None, exe: None, build: None });
        }
        let mut lines = text.lines();
        (lines.next()? == "rundr-skill 1").then_some(())?;
        let (mut wrote, mut replacing, mut exe, mut build) = (None, None, None, None);
        for line in lines {
            match line.split_once(": ") {
                Some(("wrote", h)) => wrote = Some(h.to_owned()),
                Some(("replacing", h)) => replacing = Some(h.to_owned()),
                Some(("rundr", e)) => exe = serde_json::from_str::<String>(e).ok(),
                Some(("build", b)) => build = Build::parse(b),
                _ => {}
            }
        }
        Some(Record { wrote: wrote?, replacing, exe, build })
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

/// What a build's text is compared with: the text it would write now, and which binary it is.
#[derive(Clone, Copy)]
pub struct Want<'a> {
    pub text: &'a str,
    pub this: &'a This,
}

/// What stands at `dir` (`<folder>/rundr-<name>`), against `want`. With none (uninstall, which does not care what this build would write), what is rundr's and untouched is `Outdated`.
pub fn inspect(fs: &dyn Fs, dir: &Path, want: Option<Want>) -> Look {
    let kind = fs.kind(dir);
    let mut out = Look { state: State::NotRundrs, kind, file: None, record: None };
    match kind {
        Kind::Absent => out.state = State::Absent,
        Kind::Link => out.state = State::Link,
        Kind::File => {}
        Kind::Dir => inspect_dir(fs, dir, want, &mut out),
    }
    out
}

/// Whether this build may replace a text that `record` says another rundr wrote: when this build is strictly newer by (version, executable time), when the rundr that wrote it is gone from its path (a
/// copy that names a binary that does not exist is dead whatever its build), when it is this very binary, or when the record does not say (the first format). A text of an equal or newer build whose rundr
/// is still there is another rundr's to keep: two builds on a machine do not overwrite each other for ever.
fn replaceable(fs: &dyn Fs, record: &Record, this: &This) -> bool {
    let (Some(_), Some(build)) = (&record.exe, &record.build) else { return true };
    writer_gone(fs, record, this) || this.build.newer_than(build)
}

/// Whether nobody would write `record`'s text again: the rundr that wrote it is this very binary, is gone from its path, or the record does not say which it was.
fn writer_gone(fs: &dyn Fs, record: &Record, this: &This) -> bool {
    record.exe.as_deref().is_none_or(|exe| Path::new(exe) == this.path || fs.kind(Path::new(exe)) == Kind::Absent)
}

fn inspect_dir(fs: &dyn Fs, dir: &Path, want: Option<Want>, out: &mut Look) {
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
    let Some(want) = want else {
        out.state = State::Outdated;
        return;
    };
    let wants = hash(want.text.as_bytes());
    out.state = if theirs == Some(record.wrote.as_str()) && record.wrote == wants {
        State::Current
    } else if record.wrote != wants && !replaceable(fs, &record, want.this) {
        State::Newer
    } else {
        State::Outdated
    };
}

/// What to do at one target.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Op {
    Write,
    Remove,
    Leave,
}

#[derive(Clone, Debug)]
struct Step {
    target: PathBuf,
    /// The text this step compares with and writes (none: uninstall, or a folder that is not touched).
    want: Option<String>,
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

/// What the installer works with: the disk, where the home folder and the documented variables are, the skills, and which binary this is (`exe::this`; none when it cannot be told: nothing is then written,
/// and what is left alone is judged without a text to compare with).
#[derive(Clone, Copy)]
pub struct Job<'a> {
    pub fs: &'a dyn Fs,
    pub at: &'a Where,
    pub skills: &'a [Skill],
    pub this: Option<&'a This>,
}

/// The text this build would write for `skill`; none when it is not known which binary this is.
fn wanted(job: &Job, skill: &Skill) -> Option<String> {
    job.this.map(|this| installed_text(skill, &this.quoted))
}

/// A folder of the table on this machine: where it is, which of the agents it is written for are here, and whether anything of rundr's is in it.
struct Place {
    folder: &'static Folder,
    root: PathBuf,
    here: Vec<&'static Agent>,
    holds: bool,
}

/// Every folder to look at: the ones an agent of this machine reads, and every one that holds a `rundr-*` entry. A folder that a variable moves is also looked at where it is when the variable is not set
/// (an earlier run, started without it, may have written there); nothing is written at that second place.
fn places(job: &Job) -> Vec<Place> {
    let holds = |root: &Path| job.fs.list(root).is_ok_and(|names| names.iter().any(|n| n.starts_with("rundr-")));
    let mut out = Vec::new();
    for folder in FOLDERS {
        let root = folder.root(job.at);
        let present = |a: &&Agent| {
            let marker = a.marker_path(job.at);
            job.fs.is_dir(&marker) || job.fs.kind(&marker) == Kind::File
        };
        let here: Vec<&'static Agent> = folder.written_for().filter(present).collect();
        let held = holds(&root);
        let default = folder.default_root(job.at);
        if default != root && holds(&default) {
            out.push(Place { folder, root: default, here: Vec::new(), holds: true });
        }
        if !here.is_empty() || held {
            out.push(Place { folder, root, here, holds: held });
        }
    }
    out
}

fn plan(job: &Job, uninstall: bool) -> Vec<Step> {
    let mut steps = Vec::new();
    if !uninstall && job.this.is_none() {
        return steps;
    }
    for place in places(job).into_iter().filter(|p| if uninstall { p.holds } else { !p.here.is_empty() }) {
        let skills = job.skills.iter();
        if place.root_unusable(job) {
            steps.extend(skills.map(|_| Step { target: place.root.clone(), want: None, seen: Look { state: State::NotRundrs, kind: job.fs.kind(&place.root), file: None, record: None }, op: Op::Leave, why: "not a folder (or a link that leads nowhere)" }));
            continue;
        }
        steps.extend(skills.map(|skill| {
            let target = place.root.join(folder_name(skill.name));
            let text = if uninstall { None } else { wanted(job, skill) };
            let seen = inspect(job.fs, &target, text.as_deref().zip(job.this).map(|(text, this)| Want { text, this }));
            let (op, why) = match (seen.state, uninstall) {
                (State::Absent, false) => (Op::Write, "new"),
                (State::Outdated, false) => (Op::Write, "rundr's older text, untouched"),
                (State::Current, false) => (Op::Leave, "already current"),
                (State::Absent, true) if seen.kind == Kind::Dir => (Op::Remove, "an empty folder"),
                (State::Absent, true) => (Op::Leave, "not installed"),
                (State::Current | State::Outdated | State::Newer, true) => (Op::Remove, "as rundr wrote it"),
                (State::Newer, false) => (Op::Leave, "written by another rundr, newer or the same build"),
                (State::ChangedByHand, _) => (Op::Leave, "changed by hand"),
                (State::NotRundrs, _) => (Op::Leave, "a folder rundr did not make"),
                (State::Link, _) => (Op::Leave, "a symbolic link"),
            };
            Step { target, want: text, seen, op, why }
        }));
        steps.extend(orphans(job, &place, uninstall));
    }
    steps
}

/// The `rundr-*` children of a folder that have rundr's record and are no skill of this build (an earlier build wrote them: a skill renamed or dropped since). Uninstall removes one that is still as rundr
/// wrote it, whatever this build embeds; install removes one this build no longer carries when the rundr that wrote it is this binary or is gone from its path, and leaves the one of a rundr that is still
/// there, older or newer: that rundr carries the skill and would write it again at its next start, and the two would write and remove it in turn for ever. What has no record is not rundr's and is not
/// mentioned; what a person changed is left alone and said.
fn orphans(job: &Job, place: &Place, uninstall: bool) -> Vec<Step> {
    let mut names = job.fs.list(&place.root).unwrap_or_default();
    names.sort();
    let mut steps = Vec::new();
    for name in names.into_iter().filter(|n| n.starts_with("rundr-") && !job.skills.iter().any(|s| folder_name(s.name) == *n)) {
        let target = place.root.join(&name);
        let want = if uninstall { None } else { Some(String::new()) };
        let seen = inspect(job.fs, &target, want.as_deref().zip(job.this).map(|(text, this)| Want { text, this }));
        let (op, why) = match seen.state {
            State::Outdated if uninstall => (Op::Remove, "as rundr wrote it"),
            State::Outdated if seen.record.as_ref().zip(job.this).is_none_or(|(record, this)| writer_gone(job.fs, record, this)) => (Op::Remove, "a skill this rundr no longer carries, as an older rundr wrote it"),
            State::Outdated => (Op::Leave, "written by another rundr that is still on this machine"),
            State::Newer => (Op::Leave, "written by another rundr, newer or the same build"),
            State::ChangedByHand if seen.record.is_some() => (Op::Leave, "changed by hand"),
            _ => continue,
        };
        steps.push(Step { target, want, seen, op, why });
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
        let want = step.want.as_deref().zip(job.this).map(|(text, this)| Want { text, this });
        if inspect(job.fs, dir, want) != step.seen {
            lines.push(line(Verb::Left, dir, "it changed since rundr looked at it, so it was not touched"));
            continue;
        }
        match &step.op {
            Op::Leave => {}
            Op::Write => match (step.want.as_deref(), job.this) {
                (Some(text), Some(this)) => write(job, step, this, dir, text, &mut lines),
                _ => lines.push(line(Verb::Left, dir, "rundr cannot tell which binary it is, so it wrote nothing")),
            },
            Op::Remove => remove(job.fs, dir, &mut lines),
        }
    }
    lines
}

/// The record says what is being written and what it replaces before the file is, so a stop between the two is finished by the next run; once the file is there the record forgets what it replaced.
fn write(job: &Job, step: &Step, this: &This, dir: &Path, text: &str, lines: &mut Vec<Line>) {
    let fs = job.fs;
    let replacing = step.seen.file.clone();
    let record = Record { wrote: hash(text.as_bytes()), replacing: replacing.clone(), exe: Some(this.path.to_string_lossy().into_owned()), build: Some(this.build.clone()) };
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
            lines.push(line(Verb::Wrote, &dir.join(RECORD), "what rundr wrote, which rundr wrote it, and its build"));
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
    /// How many `rundr-*` copies here are skills this build no longer carries and that install would remove (rundr's own, as it wrote them: [`orphans`]).
    pub retired: usize,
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
        self.retired > 0 || self.states.iter().any(|(_, s)| *s != State::Absent)
    }

    /// Whether a start that keeps the skills installed has something to write here.
    pub fn wants_writing(&self) -> bool {
        !self.here.is_empty() && (self.retired > 0 || self.states.iter().any(|(_, s)| matches!(s, State::Absent | State::Outdated)))
    }
}

/// Every folder that has one of its agents on this machine or holds something of rundr's, with where each skill stands. Writes nothing.
pub fn shelves(job: &Job) -> Vec<Shelf> {
    places(job)
        .into_iter()
        .map(|p| {
            let states = job.skills.iter().map(|s| (s.name, inspect(job.fs, &p.root.join(folder_name(s.name)), wanted(job, s).as_deref().zip(job.this).map(|(text, this)| Want { text, this })).state)).collect();
            let retired = orphans(job, &p, false).iter().filter(|s| s.op == Op::Remove).count();
            Shelf { folder: p.folder, label: job.at.shown(&p.root), root: p.root, here: p.here, states, retired, unread: p.folder.unread_when.filter(|v| job.at.var(v).is_some()) }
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
/// Waits up to `wait` for the other; an error says so when it is not over by then. Where the file system cannot lock at all (no lock manager: `ENOLCK` and its kin), `f` runs without the lock and the
/// answer says so (`false`): the work goes on, one process at a time being only what the lock added.
pub fn locked<T>(lock: &Path, wait: Duration, f: impl FnOnce() -> T) -> io::Result<(T, bool)> {
    if let Some(dir) = lock.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(lock)?;
    locked_by(&file, wait, f, std::fs::File::try_lock)
}

/// [`locked`] over `try_lock` (injected, so a test can make a file system that cannot lock).
fn locked_by<T>(file: &std::fs::File, wait: Duration, f: impl FnOnce() -> T, try_lock: impl Fn(&std::fs::File) -> Result<(), std::fs::TryLockError>) -> io::Result<(T, bool)> {
    let start = Instant::now();
    loop {
        match try_lock(file) {
            Ok(()) => {
                let out = f();
                let _ = file.unlock();
                return Ok((out, true));
            }
            Err(std::fs::TryLockError::WouldBlock) if start.elapsed() < wait => std::thread::sleep(Duration::from_millis(20)),
            Err(std::fs::TryLockError::WouldBlock) => return Err(io::Error::new(io::ErrorKind::WouldBlock, "another rundr is writing skills right now")),
            Err(std::fs::TryLockError::Error(e)) if cannot_lock(&e) => return Ok((f(), false)),
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
    }
}

/// Whether `e` says the file system has no locks to give (a mount without a lock manager, a file system that does not implement them), not that something is wrong with this file.
pub(crate) fn cannot_lock(e: &io::Error) -> bool {
    #[cfg(target_os = "linux")]
    const NO_LOCKS: [i32; 3] = [37, 38, 95]; // ENOLCK, ENOSYS, EOPNOTSUPP
    #[cfg(target_os = "macos")]
    const NO_LOCKS: [i32; 4] = [77, 78, 45, 102]; // ENOLCK, ENOSYS, ENOTSUP, EOPNOTSUPP
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    const NO_LOCKS: [i32; 0] = [];
    e.kind() == io::ErrorKind::Unsupported || e.raw_os_error().is_some_and(|n| NO_LOCKS.contains(&n))
}

#[cfg(test)]
mod tests;
