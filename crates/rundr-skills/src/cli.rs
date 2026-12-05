//! `rundr skill …` (and `rundr skills …`): the grammar and the lines, pure over an `Io` that carries the two output streams, the home folder and the disk. `main` makes the real one.
//! Exit codes: 0, 1 for an unknown skill, a write that failed or no home folder, 2 for usage.

use std::io::Write;
use std::path::PathBuf;

use crate::agents::{self, AGENTS, FOLDERS, Where};
use crate::install::{self, Fs, Job, RealFs, Verb as Did};
use crate::{all, exe, find, wire};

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

install never creates an agent's own folder, never overwrites a file you changed, a folder rundr did not make or a text a newer rundr wrote, and never writes through a link at rundr-<name>.
Some agents read two of these folders and then see the same skill twice, with the same text. The copy says how to call rundr when `rundr` on PATH is not this binary.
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
    /// How this binary is called in what an agent reads (`exe::this_binary`).
    pub exe: Option<String>,
    /// Which build this is (`exe::this_build`).
    pub build: u64,
    /// Rundr's own folder, where the lock file is made; none: no lock (a test with a fake disk).
    pub state: Option<PathBuf>,
}

/// `rundr skill <args>` for the real process: stdout, stderr, `$HOME`, the disk, and the lock file in `state`, rundr's own folder.
pub fn main(args: &[String], state: &std::path::Path) -> i32 {
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    let at = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(Where::from_env);
    run(args, &mut Io { out: &mut out, err: &mut err, at, fs: &RealFs, exe: exe::this_binary(), build: exe::this_build(), state: Some(state.to_path_buf()) })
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
                let _ = io.out.write_all(skill.text.as_bytes());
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
    let exe = io.exe.clone();
    let job = Job { fs: io.fs, at, skills: all(), exe: exe.as_deref(), build: io.build };
    let uninstall = match verb {
        Verb::Install => false,
        Verb::Uninstall => true,
        _ => return status(io.out, &job),
    };
    let work = || if uninstall { install::uninstall(&job) } else { install::install(&job) };
    let lines = match &io.state {
        Some(state) => match install::locked(&state.join(wire::LOCK), wire::WAIT, work) {
            Ok(lines) => lines,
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
    code
}

fn status(out: &mut dyn Write, job: &Job) -> i32 {
    let shelves = install::shelves(job);
    let _ = writeln!(out, "Skills folders (each is written once, for the agents of it that are on this machine)");
    for folder in FOLDERS {
        let shelf = shelves.iter().find(|s| s.folder.path == folder.path);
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
