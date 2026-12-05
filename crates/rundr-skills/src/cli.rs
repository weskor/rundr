//! `rundr skill …` (and `rundr skills …`): the grammar and the lines, pure over an `Io` that carries the two output streams, the home folder and the disk. `main` makes the real one.
//! Exit codes: 0, 1 for an unknown skill or a write that failed, 2 for usage.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::agents::{self, AGENTS};
use crate::install::{self, Fs, RealFs, Verb as Did};
use crate::{Skill, all, find};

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
    Install { agents: Vec<String> },
    Uninstall { agents: Vec<String> },
}

/// What `rundr skill`, `help`, `--help` and `-h` print (exit 0).
pub const HELP: &str = "\
rundr skill: the skills rundr carries (instructions for coding agents) and the agents it can teach them to. `rundr skills` is the same.

  list [--json]                 every skill: its name and what it is for
  show <name>                   print a skill's SKILL.md, exactly (what an agent reads)
  status                        for each agent: how rundr can teach it, and where each skill stands in its skills folder
  install [--agent <key>]…      copy every skill into the agents' own skills folders as rundr-<name>/SKILL.md (every agent found on this machine when none is named)
  uninstall [--agent <key>]…    remove what install wrote, and only that

install never creates an agent's own folder, never overwrites a file you changed or a folder rundr did not make, and never writes through a link at rundr-<name>.
An agent rundr cannot verify a way to teach is left alone: `status` says so. Exit codes: 0, 1 (an unknown skill, a failed write), 2 (usage).
";

const USAGE: &str = "rundr skill help | list [--json] | show <name> | status | install [--agent <key>]… | uninstall [--agent <key>]…";

pub fn parse(args: &[String]) -> Result<Verb, Usage> {
    let usage = |why: &str| Usage { words: format!("rundr skill: {why} (usage: {USAGE})") };
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["help" | "--help" | "-h"] => Ok(Verb::Help),
        ["list"] => Ok(Verb::List { json: false }),
        ["list", "--json"] => Ok(Verb::List { json: true }),
        ["show", name] => Ok(Verb::Show { name: (*name).to_owned() }),
        ["status"] => Ok(Verb::Status),
        [verb @ ("install" | "uninstall"), rest @ ..] => {
            let mut agents = Vec::new();
            let mut it = rest.iter();
            while let Some(word) = it.next() {
                match (*word, it.next()) {
                    ("--agent", Some(key)) if !key.starts_with('-') => agents.push((*key).to_owned()),
                    ("--agent", _) => return Err(usage("--agent needs an agent's key")),
                    (other, _) => return Err(usage(&format!("unknown argument {other:?}"))),
                }
            }
            Ok(if *verb == "install" { Verb::Install { agents } } else { Verb::Uninstall { agents } })
        }
        [verb, ..] => Err(usage(&format!("unknown command {verb:?}"))),
    }
}

pub struct Io<'a> {
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
    /// The person's home folder; none when it is not known.
    pub home: Option<PathBuf>,
    pub fs: &'a dyn Fs,
}

/// `rundr skill <args>` for the real process: stdout, stderr, `$HOME`, the disk.
pub fn main(args: &[String]) -> i32 {
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    run(args, &mut Io { out: &mut out, err: &mut err, home: std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from), fs: &RealFs })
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
        Verb::Status | Verb::Install { .. } | Verb::Uninstall { .. } => match io.home.clone() {
            Some(home) => on_agents(io, &home, &verb),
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

/// The path with the home folder as `~`.
fn shown(home: &Path, path: &Path) -> String {
    path.strip_prefix(home).map_or_else(|_| path.display().to_string(), |rest| format!("~/{}", rest.display()))
}

fn on_agents(io: &mut Io, home: &Path, verb: &Verb) -> i32 {
    let skills: &[Skill] = all();
    let (named, uninstall) = match verb {
        Verb::Install { agents } => (agents.as_slice(), false),
        Verb::Uninstall { agents } => (agents.as_slice(), true),
        _ => return status(io, home, skills),
    };
    let mut chosen = Vec::new();
    for key in named {
        match agents::find(key) {
            Some(a) => chosen.push(a),
            None if agents::unverified(key).is_some() => {
                let _ = writeln!(io.out, "{key}: {}", agents::cannot_teach(key));
            }
            None => {
                let keys: Vec<&str> = AGENTS.iter().map(|a| a.key).collect();
                let _ = writeln!(io.err, "rundr skill: unknown agent {key:?}; rundr can teach: {}", keys.join(", "));
                return 2;
            }
        }
    }
    if named.is_empty() {
        chosen = AGENTS.iter().filter(|a| a.folder.is_some_and(|f| io.fs.is_dir(&home.join(f.present)))).collect();
        if chosen.is_empty() {
            let _ = writeln!(io.out, "no agent that rundr can teach was found on this machine: nothing written");
        }
    }
    let mut code = 0;
    for agent in chosen {
        let steps = install::plan(io.fs, home, agent, skills, uninstall);
        for l in install::apply(io.fs, &steps) {
            let _ = writeln!(io.out, "{}: {} {} ({})", agent.key, l.verb.words(), shown(home, &l.path), l.why);
            if l.verb == Did::Failed {
                code = 1;
            }
        }
    }
    code
}

fn status(io: &mut Io, home: &Path, skills: &[Skill]) -> i32 {
    for agent in AGENTS {
        let _ = writeln!(io.out, "{}  {}", agent.key, agent.name);
        match agent.launch {
            Some(l) => {
                let _ = writeln!(io.out, "  launch  {} <text>  ({})", l.flag, l.source);
            }
            None => {
                let _ = writeln!(io.out, "  launch  none verified");
            }
        }
        match (agent.folder, install::status(io.fs, home, agent, skills)) {
            (Some(f), Some(states)) => {
                let _ = writeln!(io.out, "  folder  ~/{}  ({})", f.skills, f.source);
                for (name, state) in states {
                    let _ = writeln!(io.out, "    {}  {}", install::folder_name(name), state.words());
                }
            }
            (Some(f), None) => {
                let _ = writeln!(io.out, "  folder  ~/{}  not on this machine (~/{} is not there)  ({})", f.skills, f.present, f.source);
            }
            (None, _) => {
                let _ = writeln!(io.out, "  folder  none verified");
            }
        }
    }
    for (key, name) in agents::UNVERIFIED {
        let _ = writeln!(io.out, "{key}  {name}\n  {}", agents::cannot_teach(key));
    }
    0
}

#[cfg(test)]
mod tests;
