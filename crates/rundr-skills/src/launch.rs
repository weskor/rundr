//! What an agent rundr starts is told, and when: one pure decision over the argv that was asked for. `argv` adds the agent's `launch` arguments (one short pointer text appended to its system prompt)
//! right after the program, so a first message the person or an automation adds stays last. It adds nothing when the setting is `off`, when the terminal is on another machine (`rundr` may not be
//! there), on Windows (not supported there yet), when it is not known how to call this binary, when the program is not exactly the key of an agent that has a launch way (`claude`, not `claude-code`,
//! `node claude.js` or `env claude`), when the second word is a subcommand or a message and not an option (`claude mcp …`, `pi install …`), or when the person's argv already sets the system prompt
//! (the agent's own options, `agents::Launch::own`: theirs wins). Under `installed` an agent is told at launch exactly as under `started`: told twice costs fifty words, told nothing is the harm.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::agents::{self, Agent};

/// What rundr does about its skills (`settings.json`'s `agent_skills`, Settings › Terminal › Agents).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Mode {
    /// rundr tells agents nothing.
    #[serde(rename = "off")]
    Off,
    /// An agent rundr starts is told, in a short note added to its instructions, that `rundr skill` exists. Nothing is written outside rundr.
    #[default]
    #[serde(rename = "started")]
    Started,
    /// Also writes the skills into the skills folders of the agents found on this machine, so agents the person starts by hand know them.
    #[serde(rename = "installed")]
    Installed,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Off, Mode::Started, Mode::Installed];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Off => "Off",
            Mode::Started => "Agents rundr starts",
            Mode::Installed => "Install for my agents",
        }
    }

    /// What the mode does, in the words of its Settings row (the row's first sentence says what a skill is).
    pub fn about(self) -> &'static str {
        match self {
            Mode::Off => "Skills are short instructions that teach an agent a tool; rundr's teach it the board. Off: agents are told nothing, and rundr writes nothing and removes what it wrote.",
            Mode::Started => "Skills are short instructions that teach an agent a tool; rundr's teach it the board. An agent you start from rundr is told, in a short note added to its instructions, that `rundr skill` exists. Nothing is written outside rundr.",
            Mode::Installed => "Skills are short instructions that teach an agent a tool; rundr's teach it the board. An agent you start from rundr is told, in a short note added to its instructions, that `rundr skill` exists, and the skills are also written into the skills folders the agents on this machine read, so agents you start yourself know them. rundr only touches the files it wrote.",
        }
    }
}

/// What the decision needs to know besides the argv.
pub struct Facts<'a> {
    pub mode: Mode,
    /// Whether the terminal is on this machine.
    pub local: bool,
    /// How to call this binary in text an agent reads (`exe::this_binary`); none until known.
    pub exe: Option<&'a str>,
}

/// Whether `asked` already carries `flag`, as `--flag value` or `--flag=value`.
fn carries(asked: &[String], flag: &str) -> bool {
    asked.iter().any(|a| a == flag || a.strip_prefix(flag).is_some_and(|rest| rest.starts_with('=')))
}

/// The agent that `program` is, when it is exactly the key of an agent with a launch way (a path to it counts).
fn agent_of(program: &str) -> Option<&'static Agent> {
    let name = Path::new(program).file_name()?.to_str()?;
    agents::AGENTS.iter().find(|a| a.key == name && a.launch.is_some())
}

/// The final argv for `asked` (the program and its own arguments, no first message yet).
pub fn argv(mut asked: Vec<String>, facts: &Facts) -> Vec<String> {
    let Some(exe) = facts.exe else { return asked };
    if cfg!(windows) || facts.mode == Mode::Off || !facts.local {
        return asked;
    }
    let Some(agent) = asked.first().and_then(|p| agent_of(p)) else { return asked };
    let Some(launch) = agent.launch else { return asked };
    if asked.get(1).is_some_and(|word| !word.starts_with('-')) || launch.own.iter().any(|own| carries(&asked, own)) {
        return asked;
    }
    asked.splice(1..1, [launch.flag.to_owned(), agents::launch_text(exe)]);
    asked
}

#[cfg(test)]
mod tests;
