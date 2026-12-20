//! `rundr skill …` (and `rundr skills …`): the grammar and the lines, pure over an `Io` that carries the two output streams, the home folder and the disk. `main` makes the real one.
//! Exit codes: 0, 1 for an unknown skill, a write that failed or no home folder, 2 for usage.

use std::io::Write;
use std::path::PathBuf;

use crate::agents::{self, AGENTS, FOLDERS, Where};
use crate::install::{self, Fs, Job, RealFs, Verb as Did};
use crate::exe::{self, This};
use crate::launch::Mode;
use crate::{all, find, wire};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage {
    pub words: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verb {
    Help,
    List { json: bool },
    Show { name: String },
    Status,
    Install,
    Uninstall,
}

/// What `rundr skill`, `help`, `--help` and `-h` print (exit 0).
pub const HELP: &str = "\
rundr skill: the skills rundr carries (instructions for coding agents) and the skills folders agents read them from. `rundr skills` is the same.

  list [--json]   every skill: its name and what it is for
  show <name>     print a skill's SKILL.md, exactly (what an agent reads)
  status          each skills folder: who reads it, where each skill stands in it, and for each agent how rundr can teach it
  install         copy every skill into the skills folders as rundr-<name>/SKILL.md: ~/.agents/skills once (most agents read it) when one of those agents is on this machine, and an agent's own
                  folder only for an agent that does not read it (Claude Code, Hermes, Qoder, Antigravity)
  uninstall       remove what install wrote, in every folder that holds it, and only that

install never creates an agent's own folder, never overwrites a file you changed, a folder rundr did not make or a text that an equal or newer rundr wrote (while its binary still exists), and never writes through a link at rundr-<name>.
Some agents read two of these folders and then see the same skill twice, with the same text. The copy names the absolute path of the rundr that wrote it, so an agent that reads only the folder can run it; `show` prints the same line when `rundr` on PATH is not this binary.
An agent rundr cannot verify a way to teach is left alone: `status` says so. Exit codes: 0, 1 (an unknown skill, a failed write, no home folder), 2 (usage).
";

const USAGE: &str = "rundr skill help | list [--json] | show <name> | status | install | uninstall";

pub fn parse(args: &[String]) -> Result<Verb, Usage> {
    let usage = |why: &str| Usage { words: format!("rundr skill: {why} (usage: {USAGE})") };
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["help" | "--help" | "-h"] => Ok(Verb::Help),
        ["list"] => Ok(Verb::List { json: false }),
        ["list", "--json"] => Ok(Verb::List { json: true }),
        ["show", name] => Ok(Verb::Show { name: (*name).to_owned() }),
        ["status"] => Ok(Verb::Status),
        ["install"] => Ok(Verb::Install),
        ["uninstall"] => Ok(Verb::Uninstall),
        [verb @ ("install" | "uninstall" | "status"), other, ..] => Err(usage(&format!("{verb} takes no argument, not {other:?}"))),
        [verb, ..] => Err(usage(&format!("unknown command {verb:?}"))),
    }
}

pub struct Io<'a> {
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
    /// The person's home folder and the documented variables; none when the home is not known.
    pub at: Option<Where>,
    pub fs: &'a dyn Fs,
    /// Which binary this is and how it is called in what an agent reads (`exe::this`).
    pub this: Option<&'a This>,
    /// The lock file around every install and uninstall (`wire::lock_file`); none: no lock (a test with a fake disk).
    pub lock: Option<PathBuf>,
    /// The setting `agent_skills` as `settings.json` has it now; none when it could not be read.
    pub setting: Option<Mode>,
}

/// `rundr skill <args>` for the real process: stdout, stderr, `$HOME`, the disk, and the lock file for that home (`state` is rundr's own folder, where it is when `$XDG_RUNTIME_DIR` gives none). `setting`: what
/// `settings.json` says now (the caller reads it: the settings are above this crate).
pub fn main(args: &[String], state: &std::path::Path, setting: Option<Mode>) -> i32 {
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    let at = agents::env_path("HOME").map(Where::from_env);
    let lock = at.as_ref().map(|at| wire::lock_file(&at.home, state, wire::runtime_dir().as_deref()));
    run(args, &mut Io { out: &mut out, err: &mut err, at, fs: &RealFs, this: exe::this(), lock, setting })
}

pub fn run(args: &[String], io: &mut Io) -> i32 {
    let verb = match parse(args) {
        Ok(v) => v,
        Err(u) => {
            let _ = writeln!(io.err, "{}", u.words);
            return 2;
        }
    };
    match verb {
        Verb::Help => {
            let _ = io.out.write_all(HELP.as_bytes());
            0
        }
        Verb::List { json } => list(io, json),
        Verb::Show { name } => match find(&name) {
            Some(skill) => {
                let _ = io.out.write_all(install::shown_text(&skill, io.this).as_bytes());
                0
            }
            None => {
                let names: Vec<&str> = all().iter().map(|s| s.name).collect();
                let _ = writeln!(io.err, "rundr skill: no skill called {name:?}; the skills are: {}", names.join(", "));
                1
            }
        },
        Verb::Status | Verb::Install | Verb::Uninstall => match io.at.clone() {
            Some(at) => on_folders(io, &at, &verb),
            None => {
                let _ = writeln!(io.err, "rundr skill: HOME is not set, so there is no home folder to look in");
                1
            }
        },
    }
}

fn list(io: &mut Io, json: bool) -> i32 {
    if json {
        let rows: Vec<_> = all().iter().map(|s| serde_json::json!({ "name": s.name, "description": s.description })).collect();
        let _ = writeln!(io.out, "{}", serde_json::Value::Array(rows));
    } else {
        for s in all() {
            let _ = writeln!(io.out, "{:<10}{}", s.name, s.description);
        }
    }
    0
}

fn on_folders(io: &mut Io, at: &Where, verb: &Verb) -> i32 {
    let job = Job { fs: io.fs, at, skills: all(), this: io.this };
    let uninstall = match verb {
        Verb::Install => false,
        Verb::Uninstall => true,
        _ => return status(io.out, &job),
    };
    if !uninstall && io.this.is_none() {
        let _ = writeln!(io.err, "rundr skill: rundr cannot tell where this binary is, so it cannot write a copy that says how to run it: nothing written");
        return 1;
    }
    let work = || if uninstall { install::uninstall(&job) } else { install::install(&job) };
    let lines = match &io.lock {
        Some(lock) => match install::locked(lock, wire::WAIT, work) {
            Ok((lines, held)) => {
                if !held {
                    let _ = writeln!(io.err, "rundr skill: the file system of {} cannot lock a file, so this went on without a lock: do not run two of these at once", lock.display());
                }
                lines
            }
            Err(e) => {
                let _ = writeln!(io.err, "rundr skill: {e}");
                return 1;
            }
        },
        None => work(),
    };
    if lines.is_empty() {
        let _ = writeln!(io.out, "{}", if uninstall { "nothing of rundr's was found in any skills folder" } else { "no agent that rundr writes a skills folder for was found on this machine: nothing written" });
    }
    let mut code = 0;
    for l in lines {
        let _ = writeln!(io.out, "{} {} ({})", l.verb.words(), at.shown(&l.path), l.why);
        if l.verb == Did::Failed {
            code = 1;
        }
    }
    if uninstall && io.setting == Some(Mode::Installed) {
        let _ = writeln!(io.err, "rundr skill: the setting agent_skills is \"installed\", so the rundr window writes these skills again at its next start; to stop that, choose another setting in Settings › Terminal › Agents (or set agent_skills to \"started\" or \"off\" in settings.json)");
    }
    code
}

fn status(out: &mut dyn Write, job: &Job) -> i32 {
    let shelves = install::shelves(job);
    let _ = writeln!(out, "Skills folders (each is written once, for the agents of it that are on this machine)");
    for folder in FOLDERS {
        let shelf = shelves.iter().find(|s| s.root == folder.root(job.at));
        if folder.former() && shelf.is_none() {
            continue;
        }
        let _ = writeln!(out, "{}", job.at.shown(&folder.root(job.at)));
        for r in folder.readers {
            let name = agents::find(r.agent).map_or(r.agent, |a| a.name);
            let _ = writeln!(out, "  read by  {name}{}  ({})", if r.writes { "" } else { " (not written for it)" }, r.source);
        }
        if !folder.note.is_empty() {
            let _ = writeln!(out, "  note  {}", folder.note);
        }
        match shelf {
            Some(shelf) if !shelf.here.is_empty() => {
                let _ = writeln!(out, "  written for  {} (found on this machine)", shelf.here.iter().map(|a| a.name).collect::<Vec<_>>().join(", "));
            }
            _ if folder.former() => {
                let _ = writeln!(out, "  written for  nobody now; only uninstall looks here");
            }
            _ => {
                let _ = writeln!(out, "  written for  none of its agents is on this machine: nothing written");
            }
        }
        if let Some(var) = shelf.and_then(|s| s.unread) {
            let _ = writeln!(out, "  not read while {var} is set");
        }
        for (name, state) in shelf.map(|s| s.states.as_slice()).unwrap_or_default() {
            let _ = writeln!(out, "    {}  {}", install::folder_name(name), state.words());
        }
        if let Some(retired) = shelf.map(|s| s.retired).filter(|n| *n > 0) {
            let _ = writeln!(out, "    {retired} of an earlier rundr that this one no longer carries: install removes it");
        }
        // Where this folder is when no variable moves it: an earlier run may have written there; only uninstall looks.
        for also in shelves.iter().filter(|s| s.folder.path == folder.path && s.root != folder.root(job.at)) {
            let _ = writeln!(out, "  also  {}  (where it is when no variable moves it; only uninstall looks here)", also.label);
            for (name, state) in &also.states {
                let _ = writeln!(out, "    {}  {}", install::folder_name(name), state.words());
            }
        }
    }
    let _ = writeln!(out, "\nAgents");
    for agent in AGENTS {
        let found = agent.marker_path(job.at);
        let here = job.fs.is_dir(&found) || job.fs.kind(&found) == install::Kind::File;
        let judged = if agent.marker.judged { ", rundr's judgement: the documentation names no marker" } else { "" };
        let _ = writeln!(out, "{}  {}  ({} {}{judged})", agent.key, agent.name, if here { "found:" } else { "not found:" }, job.at.shown(&found));
        match agent.launch {
            Some(l) => {
                let _ = writeln!(out, "  launch  {} <text>  ({})", l.flag, l.source);
            }
            None => {
                let _ = writeln!(out, "  launch  none verified");
            }
        }
    }
    for (key, name) in agents::UNVERIFIED {
        let _ = writeln!(out, "{key}  {name}\n  {}; its Agents Window reads ~/.agents/skills, `cursor-agent` is not documented to", agents::cannot_teach(key));
    }
    0
}

#[cfg(test)]
mod tests;
