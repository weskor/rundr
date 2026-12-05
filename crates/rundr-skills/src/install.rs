//! Installing a skill into an agent's own skills folder: a pure plan over a small file-system trait (`Fs`), then an apply. A skill `<name>` is written as `<skills>/rundr-<name>/SKILL.md` (its front
//! matter's `name` made to match, so it never meets a skill of the person's own called `<name>`), with `.rundr-skill` beside it holding the hash of what rundr wrote. That record is what tells rundr's
//! file from anyone else's: the same text is left, rundr's older text untouched is replaced, a file the person changed or a folder of that name rundr did not make is left alone and said, and
//! uninstall removes exactly what rundr wrote. The agent's own folder (`Folder::present`) is never created; the folder at `rundr-<name>` is never reached through a link.

use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::Skill;
use crate::agents::{self, Agent};

/// The record beside `SKILL.md`: `sha256:<hex>` of the text rundr wrote.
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
    /// The whole file or none of it, 0644.
    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    /// An empty folder only.
    fn remove_dir(&self, dir: &Path) -> io::Result<()>;
}

/// What is at `<skills>/rundr-<name>`, against the text rundr would write now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Absent,
    Current,
    /// Rundr's own, untouched, but older text (or a record whose file is gone: an install that stopped half way).
    Outdated,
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
            State::ChangedByHand => "changed by hand",
            State::NotRundrs => "not rundr's",
            State::Link => "a link, not followed",
        }
    }
}

pub fn folder_name(skill: &str) -> String {
    format!("rundr-{skill}")
}

/// The file rundr writes for `skill`: its text with the front matter's `name` made `rundr-<name>`.
pub fn installed_text(skill: &Skill) -> String {
    let mut out = String::with_capacity(skill.text.len() + 8);
    let (mut seen, mut inside) = (0, false);
    for line in skill.text.split_inclusive('\n') {
        let bare = line.trim_end();
        if bare == "---" {
            seen += 1;
            inside = seen == 1;
        }
        if inside && line.split_once(':').is_some_and(|(k, _)| k.trim() == "name") {
            out.push_str(&format!("name: {}\n", folder_name(skill.name)));
        } else {
            out.push_str(line);
        }
    }
    out
}

fn hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    format!("sha256:{}", digest.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// What stands at `dir` (`<skills>/rundr-<name>`), against `want`, the text rundr would write.
pub fn inspect(fs: &dyn Fs, dir: &Path, want: &str) -> State {
    match fs.kind(dir) {
        Kind::Absent => return State::Absent,
        Kind::Link => return State::Link,
        Kind::File => return State::NotRundrs,
        Kind::Dir => {}
    }
    let record = dir.join(RECORD);
    let Some(recorded) = (fs.kind(&record) == Kind::File).then(|| fs.read(&record).ok()).flatten().map(|b| String::from_utf8_lossy(&b).trim().to_owned()) else {
        return State::NotRundrs;
    };
    let file = dir.join(FILE);
    match fs.kind(&file) {
        Kind::Absent => return State::Outdated,
        Kind::File => {}
        _ => return State::ChangedByHand,
    }
    match fs.read(&file) {
        Ok(bytes) if hash(&bytes) == recorded => {
            if recorded == hash(want.as_bytes()) { State::Current } else { State::Outdated }
        }
        _ => State::ChangedByHand,
    }
}

/// What to do at one target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Write { text: String, replacing: bool },
    Remove,
    Leave,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub agent: &'static str,
    pub target: PathBuf,
    pub op: Op,
    pub why: String,
}

fn leave(agent: &Agent, target: PathBuf, why: String) -> Step {
    Step { agent: agent.key, target, op: Op::Leave, why }
}

/// The steps that install (or, with `uninstall`, remove) `skills` for `agent` under `home`. Nothing is written for an agent with no verified folder, or whose own folder is not there.
pub fn plan(fs: &dyn Fs, home: &Path, agent: &Agent, skills: &[Skill], uninstall: bool) -> Vec<Step> {
    let Some(folder) = agent.folder else {
        return vec![leave(agent, home.to_path_buf(), agents::cannot_teach(agent.key))];
    };
    let present = home.join(folder.present);
    if !fs.is_dir(&present) {
        return vec![leave(agent, present, format!("{} is not on this machine (that folder is not there); nothing written", agent.name))];
    }
    let root = home.join(folder.skills);
    if fs.kind(&root) != Kind::Absent && !fs.is_dir(&root) {
        return vec![leave(agent, root, "not a folder (or a link that leads nowhere)".to_owned())];
    }
    skills
        .iter()
        .map(|skill| {
            let target = root.join(folder_name(skill.name));
            let text = installed_text(skill);
            let state = inspect(fs, &target, &text);
            let (op, why) = match (state, uninstall) {
                (State::Absent, false) => (Op::Write { text, replacing: false }, "new"),
                (State::Outdated, false) => (Op::Write { text, replacing: true }, "rundr's older text, untouched"),
                (State::Current, false) => (Op::Leave, "already current"),
                (State::Absent, true) => (Op::Leave, "not installed"),
                (State::Current | State::Outdated, true) => (Op::Remove, "as rundr wrote it"),
                (State::ChangedByHand, _) => (Op::Leave, "changed by hand"),
                (State::NotRundrs, _) => (Op::Leave, "a folder rundr did not make"),
                (State::Link, _) => (Op::Leave, "a symbolic link"),
            };
            Step { agent: agent.key, target, op, why: why.to_owned() }
        })
        .collect()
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

/// One line of what an apply did: a file written, left alone or removed, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub verb: Verb,
    pub path: PathBuf,
    pub why: String,
}

fn line(verb: Verb, path: &Path, why: impl Into<String>) -> Line {
    Line { verb, path: path.to_path_buf(), why: why.into() }
}

/// Carry out `steps`: one `Line` per file written, removed or left alone. The record is written before the file, so a stop between them leaves a folder that the next install finishes, never one that is
/// taken for a person's.
pub fn apply(fs: &dyn Fs, steps: &[Step]) -> Vec<Line> {
    let mut lines = Vec::new();
    for step in steps {
        let dir = &step.target;
        match &step.op {
            Op::Leave => lines.push(line(Verb::Left, dir, step.why.clone())),
            Op::Write { text, replacing } => {
                let written = fs.create_dir_all(dir).and_then(|()| fs.write_atomic(&dir.join(RECORD), format!("{}\n", hash(text.as_bytes())).as_bytes())).and_then(|()| fs.write_atomic(&dir.join(FILE), text.as_bytes()));
                match written {
                    Ok(()) => {
                        lines.push(line(Verb::Wrote, &dir.join(RECORD), "the hash of what rundr wrote"));
                        lines.push(line(Verb::Wrote, &dir.join(FILE), if *replacing { "replaced rundr's older text" } else { "new" }));
                    }
                    Err(e) => lines.push(line(Verb::Failed, dir, e.to_string())),
                }
            }
            Op::Remove => {
                for name in [FILE, RECORD] {
                    let path = dir.join(name);
                    match fs.remove_file(&path) {
                        Ok(()) => lines.push(line(Verb::Removed, &path, "as rundr wrote it")),
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                        Err(e) => lines.push(line(Verb::Failed, &path, e.to_string())),
                    }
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
        }
    }
    lines
}

/// Where each skill stands for `agent`: none when its own folder is not there or it has no verified folder.
pub fn status(fs: &dyn Fs, home: &Path, agent: &Agent, skills: &[Skill]) -> Option<Vec<(&'static str, State)>> {
    let folder = agent.folder?;
    if !fs.is_dir(&home.join(folder.present)) {
        return None;
    }
    let root = home.join(folder.skills);
    Some(skills.iter().map(|s| (s.name, inspect(fs, &root.join(folder_name(s.name)), &installed_text(s)))).collect())
}

/// The disk.
pub struct RealFs;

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
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o755).create(dir)
    }
    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let tmp = path.with_file_name(format!(".{name}.rundr-tmp"));
        // `create_new` does not follow a link at the temporary's name; a leftover of a stopped write is removed first.
        let _ = std::fs::remove_file(&tmp);
        let result = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o644).open(&tmp).and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all())).and_then(|()| std::fs::rename(&tmp, path));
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

#[cfg(test)]
mod tests;
