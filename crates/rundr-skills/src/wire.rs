//! Keeping the skills folders as the setting says (`launch::Mode`): what the window asks the installer for when the setting is there at its start or changes, as one explicit state machine (the rule in
//! `docs/architecture.md`), what a job does on a disk (`run`), and what is true on this machine now (`Shelf`s), in the words of the Settings row.
//!
//! **Idle** (nothing runs; `seen` is the setting the disk was last brought to) or **Working** (one job runs on a worker; `then` is the newest setting that arrived meanwhile, which is looked at when the
//! job is done, so two jobs never touch the disk together, and a lock file keeps two processes from it). [`ask`] is the table of what a change asks for: into `installed` it installs, out of it it
//! uninstalls, and the first look at a window's start only reads, writes when a folder it found is not current (`Keep`), or removes what an earlier `installed` left (`Release`, decided by a file in
//! rundr's own folder that says this machine was brought to `installed`, so a setting changed while rundr was closed, or dropped by an older rundr rewriting `settings.json`, still uninstalls).
//! [`step`] is pure and does no I/O.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::agents::{self, Where};
use crate::all;
use crate::exe;
use crate::install::{self, Job, Kind, Line, RealFs, Shelf, State as Folder, Verb};
use sha2::{Digest, Sha256};
use crate::launch::{Facts, Mode};

/// What the installer is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The start of a window with `installed`: look at the folders, and write only when one that is found is not current.
    Keep,
    /// The start of a window with another setting: look at the folders, and uninstall when rundr's own folder says this machine was brought to `installed`.
    Release,
    /// Write every skill into the folders of the agents found on this machine.
    Install,
    /// Remove what install wrote (and nothing else).
    Uninstall,
}

impl Ask {
    pub fn words(self) -> &'static str {
        match self {
            Ask::Keep => "keep",
            Ask::Release => "release",
            Ask::Install => "install",
            Ask::Uninstall => "uninstall",
        }
    }
}

/// What a setting asks for, given the one the disk was last brought to (none: this is the start of the window).
pub fn ask(seen: Option<Mode>, now: Mode) -> Option<Ask> {
    match (seen, now) {
        (None, Mode::Installed) => Some(Ask::Keep),
        (None, _) => Some(Ask::Release),
        (Some(was), now) if was == now => None,
        (Some(_), Mode::Installed) => Some(Ask::Install),
        (Some(Mode::Installed), _) => Some(Ask::Uninstall),
        (Some(_), _) => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle { seen: Option<Mode> },
    Working { ask: Ask, seen: Mode, then: Option<Mode> },
}

impl Default for State {
    fn default() -> Self {
        State::Idle { seen: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The setting as it is now: at the window's start, after a change on the page, after the file was edited.
    Setting(Mode),
    /// The job that was asked for is over.
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Run this on a worker, then say `Done`.
    Run(Ask),
}

fn start(state: &mut State, seen: Option<Mode>, now: Mode) -> Vec<Effect> {
    match ask(seen, now) {
        Some(a) => {
            *state = State::Working { ask: a, seen: now, then: None };
            vec![Effect::Run(a)]
        }
        None => {
            *state = State::Idle { seen: Some(now) };
            Vec::new()
        }
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    match (*state, event) {
        (State::Idle { seen }, Event::Setting(now)) => start(state, seen, now),
        (State::Working { ask, seen, .. }, Event::Setting(now)) => {
            *state = State::Working { ask, seen, then: Some(now) };
            Vec::new()
        }
        (State::Working { seen, then: None, .. }, Event::Done) => {
            *state = State::Idle { seen: Some(seen) };
            Vec::new()
        }
        (State::Working { seen, then: Some(now), .. }, Event::Done) => start(state, Some(seen), now),
        (State::Idle { .. }, Event::Done) => Vec::new(),
    }
}

/// The state of a folder in a word or two for the Settings row.
fn standing_words(shelf: &Shelf) -> String {
    if let Some(var) = shelf.unread {
        return format!("not read while {var} is set");
    }
    match shelf.worst() {
        Folder::Current => "current",
        Folder::Absent => "not written",
        Folder::Outdated => "outdated",
        Folder::Newer => "a newer rundr's, left alone",
        _ => "yours, left alone",
    }
    .to_owned()
}

/// `~/.agents/skills (Codex, Pi: current)`.
fn shelf_words(shelf: &Shelf) -> String {
    let who = if shelf.here.is_empty() { "no agent of the table is here".to_owned() } else { shelf.here.iter().map(|a| a.name).collect::<Vec<_>>().join(", ") };
    format!("{} ({who}: {})", shelf.label, standing_words(shelf))
}

/// The lines of the Settings row: what each agent is told and how, which skills folders rundr writes and who reads them, what is still on disk, and what rundr cannot teach.
pub fn words(standing: Option<&[Shelf]>, mode: Mode) -> Vec<String> {
    let told = agents::AGENTS.iter().filter(|a| a.launch.is_some()).map(|a| a.name).collect::<Vec<_>>().join(", ");
    let mut out = Vec::new();
    // Nothing is said of the folders until a job has looked at them: no look is not "none was found".
    let Some(standing) = standing else {
        out.push(if mode == Mode::Off { "Off: no agent is told.".to_owned() } else { format!("Told when rundr starts them: {told}. If an agent started from rundr stops at once with \"unknown option\", choose Off here.") });
        out.push("Not looked at the skills folders yet.".to_owned());
        out.push(cannot_teach());
        return out;
    };
    let on_disk = || standing.iter().filter(|s| s.holds()).map(shelf_words).collect::<Vec<_>>();
    match mode {
        Mode::Off => {
            out.push("Off: no agent is told.".to_owned());
            if !on_disk().is_empty() {
                out.push(format!("Still on disk: {}.", on_disk().join(", ")));
            }
        }
        Mode::Started | Mode::Installed => {
            out.push(format!("Told when rundr starts them: {told}. If an agent started from rundr stops at once with \"unknown option\", choose Off here."));
            let written: Vec<String> = standing.iter().filter(|s| !s.here.is_empty() || s.holds()).map(shelf_words).collect();
            match (mode, written.is_empty()) {
                (Mode::Installed, true) => out.push("No agent that rundr writes a skills folder for was found on this machine.".to_owned()),
                (Mode::Installed, false) => out.push(format!("Skills folders: {}. Most agents read ~/.agents/skills, which is written once.", written.join(", "))),
                (_, false) if !on_disk().is_empty() => out.push(format!("Still on disk: {}.", on_disk().join(", "))),
                _ => {}
            }
        }
    }
    out.push(cannot_teach());
    out
}

fn cannot_teach() -> String {
    let unknown: Vec<&str> = agents::UNVERIFIED.iter().map(|(_, name)| *name).collect();
    format!("rundr cannot teach {} (no documented way).", unknown.join(", "))
}

/// Where the folders stand on a machine that a scene draws: `~/.agents/skills` written once for the two agents here that read it, and Claude Code's own folder not yet written.
pub fn example() -> Vec<Shelf> {
    let shelf = |folder: usize, label: &str, agents: &[&str], state| Shelf {
        folder: &agents::FOLDERS[folder],
        root: label.into(),
        label: label.to_owned(),
        here: agents.iter().filter_map(|k| agents::find(k)).collect(),
        states: vec![("board", state)],
        unread: None,
    };
    vec![shelf(0, "~/.agents/skills", &["codex", "pi"], Folder::Current), shelf(1, "~/.claude/skills", &["claude"], Folder::Absent)]
}

/// What a job did.
pub struct Outcome {
    pub ask: Ask,
    pub lines: Vec<Line>,
    /// Where the folders stand after it; none when nothing was looked at (a scene, a test).
    pub standing: Option<Vec<Shelf>>,
    /// How this binary is called (read by `work`); none when it could not be told.
    pub exe: Option<String>,
    /// Why nothing could be done at all, or what could not be recorded.
    pub problem: Option<String>,
}

impl Outcome {
    /// Nothing done: what a window with no disk of the person's (a scene, a test) hears back.
    pub fn nothing(ask: Ask) -> Outcome {
        Outcome { ask, lines: Vec::new(), standing: None, exe: None, problem: None }
    }

    /// The one line for the log; none for a look that wrote nothing.
    pub fn log(&self) -> Option<String> {
        if self.lines.is_empty() && self.problem.is_none() {
            return None;
        }
        let count = |v: Verb| self.lines.iter().filter(|l| l.verb == v).count();
        Some(format!(
            "agent skills, {}: wrote {}, removed {}, left alone {}, failed {}{}",
            self.ask.words(),
            count(Verb::Wrote),
            count(Verb::Removed),
            count(Verb::Left),
            count(Verb::Failed),
            self.problem.as_ref().map(|p| format!(" ({p})")).unwrap_or_default()
        ))
    }

    /// What went wrong, one line each: for the Settings row.
    pub fn failures(&self) -> Vec<String> {
        let failed = self.lines.iter().filter(|l| l.verb == Verb::Failed).map(|l| format!("{}: {}", l.path.display(), l.why));
        self.problem.iter().cloned().chain(failed).collect()
    }
}

/// The file in rundr's own folder that says this machine was brought to `installed`.
pub const MARKER: &str = "skills-installed";
/// The lock file in rundr's own folder around every install or uninstall, where `$XDG_RUNTIME_DIR` gives no folder for one that belongs to the home folder being written.
pub const LOCK: &str = "skills.lock";
/// How long a job waits for another process's.
pub const WAIT: Duration = Duration::from_secs(10);

/// Does `ask` on `job`'s disk; `marker` is the file that says this machine was brought to `installed`. The caller holds the lock.
pub fn run(ask: Ask, job: &Job, marker: &Path) -> Outcome {
    let fs = job.fs;
    let mut problem = None;
    let brought = fs.kind(marker) == Kind::File;
    let bring = |problem: &mut Option<String>| {
        if let Some(dir) = marker.parent() {
            let _ = fs.create_dir_all(dir);
        }
        if let Err(e) = fs.write_atomic(marker, b"installed\n") {
            *problem = Some(format!("could not record that the skills were installed ({}: {e})", marker.display()));
        }
    };
    let release = |lines: &[Line], problem: &mut Option<String>| {
        if !lines.iter().any(|l| l.verb == Verb::Failed)
            && let Err(e) = fs.remove_file(marker)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            *problem = Some(format!("could not forget that the skills were installed ({}: {e})", marker.display()));
        }
    };
    let lines = match ask {
        Ask::Install | Ask::Keep if job.this.is_none() => {
            problem = Some("rundr cannot tell where this binary is, so it cannot write a copy that says how to run it: nothing was written".to_owned());
            Vec::new()
        }
        Ask::Install => {
            bring(&mut problem);
            install::install(job)
        }
        Ask::Keep => {
            bring(&mut problem);
            if install::shelves(job).iter().any(Shelf::wants_writing) { install::install(job) } else { Vec::new() }
        }
        Ask::Uninstall => {
            let lines = install::uninstall(job);
            release(&lines, &mut problem);
            lines
        }
        Ask::Release if brought => {
            let lines = install::uninstall(job);
            release(&lines, &mut problem);
            lines
        }
        Ask::Release => Vec::new(),
    };
    Outcome { ask, lines, standing: Some(install::shelves(job)), exe: job.this.map(|t| t.call.clone()), problem }
}

/// The folder for runtime files that is set for this user (`$XDG_RUNTIME_DIR`), when it is an absolute path and exists.
pub fn runtime_dir() -> Option<PathBuf> {
    agents::env_path("XDG_RUNTIME_DIR").filter(|d| d.is_dir())
}

/// The lock file for the skills folders of `home`: in `runtime` (`$XDG_RUNTIME_DIR`), named by a hash of the home folder being written, so two processes with different `RUNDR_HOME` that write the same home
/// take the same lock; without one, in rundr's own folder `state`.
pub fn lock_file(home: &Path, state: &Path, runtime: Option<&Path>) -> PathBuf {
    let Some(runtime) = runtime else { return state.join(LOCK) };
    let digest = Sha256::digest(home.as_os_str().as_encoded_bytes());
    runtime.join(format!("rundr-skills-{}.lock", digest.iter().take(8).map(|b| format!("{b:02x}")).collect::<String>()))
}

/// Does `ask` on this machine: the disk under `$HOME` and the documented variables, and which binary this is (read when the process started), under the lock for that home (`lock_file`; `state` is rundr's
/// own folder, where the marker is); what it did is one line in the log. Blocking: a worker calls it.
pub fn work(ask: Ask, state: &Path) -> Outcome {
    let this = exe::this();
    let exe = this.map(|t| t.call.clone());
    let Some(home) = agents::env_path("HOME") else {
        return Outcome { exe, problem: Some("HOME is not set, so there is no home folder to look in".to_owned()), ..Outcome::nothing(ask) };
    };
    let at = Where::from_env(home);
    let job = Job { fs: &RealFs, at: &at, skills: all(), this };
    let lock = lock_file(&at.home, state, runtime_dir().as_deref());
    let out = match install::locked(&lock, WAIT, || run(ask, &job, &state.join(MARKER))) {
        Ok((out, held)) => {
            if !held {
                static SAID: std::sync::Once = std::sync::Once::new();
                SAID.call_once(|| tracing::warn!("agent skills: the file system of {} cannot lock a file, so rundr goes on without a lock", lock.display()));
            }
            out
        }
        Err(e) => Outcome { exe, problem: Some(e.to_string()), ..Outcome::nothing(ask) },
    };
    if let Some(line) = out.log() {
        tracing::info!("{line}");
    }
    out
}

/// What the window keeps of it: the machine, how this binary is called, and what is true on this machine.
#[derive(Default)]
pub struct Wire {
    pub state: State,
    pub exe: Option<String>,
    /// Where the folders stand; none until a job has looked (a look that did not happen is not "nothing found").
    pub standing: Option<Vec<Shelf>>,
    /// What the last job could not do.
    pub problems: Vec<String>,
}

impl Wire {
    /// The setting is `mode` now: what to run, if anything.
    pub fn setting(&mut self, mode: Mode) -> Option<Ask> {
        step(&mut self.state, Event::Setting(mode)).into_iter().map(|Effect::Run(a)| a).next()
    }

    /// A job is over: keeps what it found, and says what to run next, if the setting changed meanwhile.
    pub fn done(&mut self, out: Outcome) -> Option<Ask> {
        self.problems = out.failures();
        if out.exe.is_some() || self.exe.is_none() {
            self.exe = out.exe;
        }
        if let Some(standing) = out.standing {
            self.standing = Some(standing);
        }
        step(&mut self.state, Event::Done).into_iter().map(|Effect::Run(a)| a).next()
    }

    /// What a job that is running does, in a word for the Settings row.
    pub fn busy(&self) -> Option<&'static str> {
        match self.state {
            State::Working { ask: Ask::Install, .. } => Some("Writing…"),
            State::Working { ask: Ask::Uninstall, .. } => Some("Removing…"),
            State::Working { .. } => Some("Looking at the skills folders…"),
            State::Idle { .. } => None,
        }
    }

    /// The lines of the Settings row for `mode`: what a job that is running does, then `words`.
    pub fn lines(&self, mode: Mode) -> String {
        self.busy().map(str::to_owned).into_iter().chain(words(self.standing.as_deref(), mode)).collect::<Vec<_>>().join("\n")
    }

    /// What the decision at launch needs (`launch::argv`).
    pub fn facts(&self, mode: Mode, local: bool) -> Facts<'_> {
        Facts { mode, local, exe: self.exe.as_deref() }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod table_tests;
