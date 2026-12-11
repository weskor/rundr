//! The agents rundr can teach, and the skills FOLDERS they read, as data. An entry exists only with the source of each of its ways written beside it (the official documentation's URL, or `<cli> --help`
//! and its version): an agent that cannot be verified gets nothing, and `status` says "rundr does not know how to teach <agent>". Keys are the program keys of `crates/rundr-core/assets/programs.json`.
//!
//! Two tables. `AGENTS`: per agent, how to tell it at launch and what shows it is on this machine (its marker). `FOLDERS`: per skills folder, which agents read it and where that is documented; a
//! reader marked `writes` is one rundr writes the folder for. Most agents read `~/.agents/skills`, so rundr writes that once, and an agent's own folder only for an agent that does not read it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::exe::code;

/// A path that an environment variable moves: when `0` is set, the path is that variable's value joined with `1` (empty: the value itself).
pub type Moved = (&'static str, &'static str);

/// The variables rundr reads to find where an agent keeps its files.
pub const VARS: &[&str] = &["CLAUDE_CONFIG_DIR", "PI_CODING_AGENT_DIR", "KIMI_CODE_HOME", "XDG_CONFIG_HOME", "CODEX_HOME"];

/// The home folder and the documented variables: everything a path of this module depends on besides the disk.
#[derive(Clone, Debug, Default)]
pub struct Where {
    pub home: PathBuf,
    vars: BTreeMap<&'static str, PathBuf>,
}

/// The value of the environment variable `name` when it is an absolute path: an empty or relative one is ignored.
pub fn env_path(name: &str) -> Option<PathBuf> {
    absolute(std::env::var_os(name))
}

/// `value` as a path when it is absolute.
pub(crate) fn absolute(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|p| p.is_absolute())
}

impl Where {
    pub fn new(home: impl Into<PathBuf>) -> Where {
        Where { home: home.into(), vars: BTreeMap::new() }
    }

    /// `home` and the variables of `VARS` as this process has them (an empty or relative one is not set: the XDG rule, and a path relative to wherever a command runs is no folder to write in).
    pub fn from_env(home: impl Into<PathBuf>) -> Where {
        let mut at = Where::new(home);
        for name in VARS {
            if let Some(v) = env_path(name) {
                at.vars.insert(name, v);
            }
        }
        at
    }

    /// The same with `name` set to `value` (a test).
    pub fn with(mut self, name: &'static str, value: impl Into<PathBuf>) -> Where {
        self.vars.insert(name, value.into());
        self
    }

    pub fn var(&self, name: &str) -> Option<&Path> {
        self.vars.get(name).map(PathBuf::as_path)
    }

    /// `rel` under the home folder, or under the variable's value when `moved` names one that is set.
    fn path(&self, rel: &str, moved: Option<Moved>) -> PathBuf {
        match moved.and_then(|(name, below)| self.var(name).map(|v| v.join(below))) {
            Some(p) => p,
            None => self.home.join(rel),
        }
    }

    /// The path with the home folder as `~`.
    pub fn shown(&self, path: &Path) -> String {
        path.strip_prefix(&self.home).map_or_else(|_| path.display().to_string(), |rest| format!("~/{}", rest.display()))
    }
}

/// How to teach an agent when rundr starts it: arguments that append a short text to its system prompt.
#[derive(Clone, Copy, Debug)]
pub struct Launch {
    /// The flag that takes the text as the next argument.
    pub flag: &'static str,
    /// The agent's own options that set its system prompt: when the person's argv has one, theirs wins and rundr adds nothing.
    pub own: &'static [&'static str],
    pub source: &'static str,
}

/// What shows that an agent is on this machine: a folder or file under the home folder (never created by rundr).
#[derive(Clone, Copy, Debug)]
pub struct Marker {
    pub path: &'static str,
    pub moved: Option<Moved>,
    /// The documentation does not name this marker: it is rundr's judgement.
    pub judged: bool,
}

const fn marker(path: &'static str, moved: Option<Moved>, judged: bool) -> Marker {
    Marker { path, moved, judged }
}

#[derive(Clone, Copy, Debug)]
pub struct Agent {
    pub key: &'static str,
    pub name: &'static str,
    pub launch: Option<Launch>,
    pub marker: Marker,
}

/// An agent that reads a folder.
#[derive(Clone, Copy, Debug)]
pub struct Reader {
    pub agent: &'static str,
    /// rundr writes the folder for this agent (the agent reads no folder that comes before it in the table).
    pub writes: bool,
    pub source: &'static str,
}

const fn reader(agent: &'static str, writes: bool, source: &'static str) -> Reader {
    Reader { agent, writes, source }
}

#[derive(Clone, Copy, Debug)]
pub struct Folder {
    /// Relative to the home folder: where `<skill>/SKILL.md` goes.
    pub path: &'static str,
    pub moved: Option<Moved>,
    /// A variable that probably moves this folder, which the documentation does not say: `status` says it is not read while that is set.
    pub unread_when: Option<&'static str>,
    pub readers: &'static [Reader],
    /// What else reads it, and what is not settled.
    pub note: &'static str,
}

impl Folder {
    /// A folder no agent is written for: an earlier rundr wrote it. It is looked at so that uninstall finds what was written.
    pub fn former(&self) -> bool {
        !self.readers.iter().any(|r| r.writes)
    }

    pub fn root(&self, at: &Where) -> PathBuf {
        at.path(self.path, self.moved)
    }

    /// Where the folder is when no variable moves it: an earlier run, started with the variable unset, may have written there.
    pub fn default_root(&self, at: &Where) -> PathBuf {
        at.home.join(self.path)
    }

    pub fn written_for(&self) -> impl Iterator<Item = &'static Agent> + '_ {
        self.readers.iter().filter(|r| r.writes).filter_map(|r| find(r.agent))
    }
}

const fn folder(path: &'static str, moved: Option<Moved>, unread_when: Option<&'static str>, readers: &'static [Reader], note: &'static str) -> Folder {
    Folder { path, moved, unread_when, readers, note }
}

const SYSTEM_PROMPT_CLAUDE: &[&str] = &["--append-system-prompt", "--append-system-prompt-file", "--system-prompt", "--system-prompt-file"];
const SYSTEM_PROMPT_PI: &[&str] = &["--append-system-prompt", "--system-prompt"];

/// Every verified agent. Sources were read on 2026-12-05; a skill folder's `name` is the folder's name (agentskills.io/specification: 1 to 64 lowercase letters, digits and single hyphens), which is what
/// `install` writes.
pub const AGENTS: &[Agent] = &[
    Agent {
        key: "claude",
        name: "Claude Code",
        launch: Some(Launch { flag: "--append-system-prompt", own: SYSTEM_PROMPT_CLAUDE, source: "`claude --help`, version 2.1.336; https://code.claude.com/docs/en/cli-reference (`--append-system-prompt`: append custom text to the end of the default system prompt)" }),
        marker: marker(".claude", None, false),
    },
    Agent {
        key: "pi",
        name: "Pi",
        launch: Some(Launch {
            flag: "--append-system-prompt",
            own: SYSTEM_PROMPT_PI,
            source: "`pi --help` (\"--append-system-prompt <text>  Append text or file contents to the system prompt (can be used multiple times)\", run by the owner) and https://pi.dev/docs/latest/cli (Prompts and process)",
        }),
        marker: marker(".pi", Some(("PI_CODING_AGENT_DIR", "")), false),
    },
    Agent { key: "codex", name: "Codex", launch: None, marker: marker(".codex", Some(("CODEX_HOME", "")), false) },
    Agent { key: "opencode", name: "OpenCode", launch: None, marker: marker(".config/opencode", None, false) },
    Agent { key: "gemini", name: "Gemini", launch: None, marker: marker(".gemini/settings.json", None, true) },
    Agent { key: "copilot", name: "Copilot", launch: None, marker: marker(".copilot", None, false) },
    Agent { key: "amp", name: "Amp", launch: None, marker: marker(".config/amp", None, true) },
    Agent { key: "grok", name: "Grok", launch: None, marker: marker(".grok", None, false) },
    Agent { key: "antigravity", name: "Antigravity", launch: None, marker: marker(".gemini/config", None, true) },
    Agent { key: "kimi", name: "Kimi", launch: None, marker: marker(".kimi-code", Some(("KIMI_CODE_HOME", "")), false) },
    Agent { key: "kiro", name: "Kiro", launch: None, marker: marker(".kiro", None, false) },
    Agent { key: "hermes", name: "Hermes", launch: None, marker: marker(".hermes", None, false) },
    Agent { key: "qoder", name: "Qoder", launch: None, marker: marker(".qoder", None, false) },
    Agent { key: "crush", name: "Crush", launch: None, marker: marker(".config/crush", Some(("XDG_CONFIG_HOME", "crush")), false) },
];

/// The folders, shared one first. Each reader's source was read on 2026-12-05.
pub const FOLDERS: &[Folder] = &[
    folder(
        ".agents/skills",
        None,
        None,
        &[
            reader("codex", true, "https://developers.openai.com/codex/skills (USER: $HOME/.agents/skills)"),
            reader("pi", true, "https://pi.dev/docs/latest/skills (Pi also supports the Agent Skills locations ~/.agents/skills/)"),
            reader("opencode", true, "https://opencode.ai/docs/skills/ (Global compatibility: ~/.agents/skills)"),
            reader("gemini", true, "https://geminicli.com/docs/cli/skills/ (User skills: ~/.gemini/skills/ or the ~/.agents/skills/ alias, which takes precedence)"),
            reader("copilot", true, "https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-skills (personal skills: ~/.copilot/skills or ~/.agents/skills)"),
            reader("amp", true, "https://ampcode.com/docs/customize/skills (~/.agents/skills/)"),
            reader("grok", true, "https://docs.grok.com (Grok Build, terminal UI: ~/.grok/skills/ and ~/.agents/skills/)"),
            reader("kimi", true, "https://www.kimi.com/code/docs/en/kimi-code-cli/customization/skills (~/.agents/skills/)"),
            reader("kiro", true, "https://kiro.dev/docs/skills (Kiro also loads skills from ~/.agents/skills/)"),
            reader("crush", true, "https://next-docs.charm.land/crush/integrations/skills (~/.agents/skills/)"),
        ],
        "Cursor's Agents Window reads it too (https://cursor.com/docs/skills); whether `cursor-agent` does is not documented",
    ),
    folder(
        ".claude/skills",
        None,
        Some("CLAUDE_CONFIG_DIR"),
        &[
            reader("claude", true, "https://code.claude.com/docs/en/skills (Personal: ~/.claude/skills/<skill-name>/SKILL.md)"),
            reader("opencode", false, "https://opencode.ai/docs/skills/ (Global compatibility: ~/.claude/skills)"),
            reader("amp", false, "https://ampcode.com/docs/customize/skills (~/.claude/skills/)"),
            reader("crush", false, "https://next-docs.charm.land/crush/integrations/skills (~/.claude/skills/)"),
            reader("grok", false, "https://docs.grok.com (Grok Build also loads ~/.claude/skills/)"),
        ],
        "CLAUDE_CONFIG_DIR moves Claude Code's settings; that it moves this folder too is likely, not documented",
    ),
    folder(".hermes/skills", None, None, &[reader("hermes", true, "https://hermes-agent.nousresearch.com/docs/user-guide/features/skills (~/.hermes/skills/)")], "Hermes may edit its copy: rundr then leaves it alone"),
    folder(".qoder/skills", None, None, &[reader("qoder", true, "https://docs.qoder.com/en/cli/Skills (user level: ~/.qoder/skills/)")], ""),
    folder(
        ".gemini/config/skills",
        None,
        None,
        &[reader("antigravity", true, "https://antigravity.google/docs/customization-discovery (a personal skill for the App and the CLI: ~/.gemini/config/skills/)")],
        "the Antigravity CLI also reads ~/.gemini/antigravity-cli/skills/ and ~/.gemini/skills/",
    ),
    // Folders an earlier rundr wrote for one agent each. Nothing is written there now; uninstall visits each one that holds a `rundr-*` record.
    folder(".pi/agent/skills", Some(("PI_CODING_AGENT_DIR", "skills")), None, &[reader("pi", false, "https://pi.dev/docs/latest/configuration (the agent directory, moved by PI_CODING_AGENT_DIR)")], "an earlier rundr wrote here"),
    folder(".config/opencode/skills", None, None, &[reader("opencode", false, "https://opencode.ai/docs/skills/ (Global: ~/.config/opencode/skills)")], "an earlier rundr wrote here"),
    folder(".gemini/skills", None, None, &[reader("gemini", false, "https://geminicli.com/docs/cli/skills/ (User skills: ~/.gemini/skills/)")], "an earlier rundr wrote here"),
    folder(".copilot/skills", None, None, &[reader("copilot", false, "https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-skills (~/.copilot/skills)")], "an earlier rundr wrote here"),
    folder(".config/agents/skills", Some(("XDG_CONFIG_HOME", "agents/skills")), None, &[reader("amp", false, "https://ampcode.com/docs/customize/skills (~/.config/agents/skills/)")], "an earlier rundr wrote here"),
    folder(".grok/skills", None, None, &[reader("grok", false, "https://docs.grok.com (Grok Build, terminal UI: ~/.grok/skills/)")], "an earlier rundr wrote here"),
    folder(".kimi-code/skills", Some(("KIMI_CODE_HOME", "skills")), None, &[reader("kimi", false, "https://www.kimi.com/code/docs/en/kimi-code-cli/customization/skills ($KIMI_CODE_HOME/skills/)")], "an earlier rundr wrote here"),
    folder(".kiro/skills", None, None, &[reader("kiro", false, "https://kiro.dev/docs/skills (Global: ~/.kiro/skills/)")], "an earlier rundr wrote here"),
    folder(".config/crush/skills", Some(("XDG_CONFIG_HOME", "crush/skills")), None, &[reader("crush", false, "https://next-docs.charm.land/crush/integrations/skills ($XDG_CONFIG_HOME/crush/skills)")], "an earlier rundr wrote here"),
];

/// Agents of `programs.json` that run from a command line and that rundr cannot yet verify a way to teach at launch or in a folder of their own: `~/.agents/skills` is the one Cursor's Agents Window
/// documents, and whether `cursor-agent` reads it is not.
pub const UNVERIFIED: &[(&str, &str)] = &[("cursor", "Cursor")];

pub fn find(key: &str) -> Option<&'static Agent> {
    AGENTS.iter().find(|a| a.key == key)
}

/// The name of an agent rundr knows it cannot teach.
pub fn unverified(key: &str) -> Option<&'static str> {
    UNVERIFIED.iter().find(|(k, _)| *k == key).map(|(_, n)| *n)
}

/// The sentence for an agent with no verified way.
pub fn cannot_teach(key: &str) -> String {
    format!("rundr does not know how to teach {key}")
}

impl Agent {
    /// The path of the marker under `at`.
    pub fn marker_path(&self, at: &Where) -> PathBuf {
        at.path(self.marker.path, self.marker.moved)
    }
}

/// What `launch_args` hands an agent about rundr: one text of about fifty words, and one more sentence when `exe` (how to call this binary: `exe::This::call`) is not plain `rundr`.
pub fn launch_text(exe: &str) -> String {
    let command = |rest: &str| code(&format!("{exe} {rest}"));
    let mut text = format!(
        "This terminal runs in rundr. {} names what rundr can teach you and {} prints one skill. Read {} before you take tasks from rundr's board or hand work to another agent, and {} before you ask the person a choice.",
        command("skill list"),
        command("skill show <name>"),
        command("skill show board"),
        command("skill show show")
    );
    if exe != "rundr" {
        text += &format!(" Wherever a skill says {}, run {} instead.", code("rundr"), code(exe));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every entry names its source, every reader is an agent of the table, a folder is listed once, and every command-line agent of programs.json is taught or listed as not knowable.
    #[test]
    fn the_tables_are_sourced_and_cover_the_programs() {
        for a in AGENTS {
            assert!(a.launch.is_none_or(|l| !l.source.is_empty() && l.own.contains(&l.flag)), "{}: launch without a source or without its own flag among the system-prompt options", a.key);
            assert!(FOLDERS.iter().any(|f| f.readers.iter().any(|r| r.agent == a.key && r.writes)), "{}: no folder is written for it", a.key);
        }
        let mut paths: Vec<&str> = FOLDERS.iter().map(|f| f.path).collect();
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), FOLDERS.len(), "a folder is listed twice");
        for f in FOLDERS {
            for r in f.readers {
                assert!(find(r.agent).is_some(), "{}: {} is not an agent", f.path, r.agent);
                assert!(r.source.starts_with("https://"), "{}: {}: a reader without a source", f.path, r.agent);
            }
        }
        for a in AGENTS {
            let written = FOLDERS.iter().filter(|f| f.readers.iter().any(|r| r.agent == a.key && r.writes)).count();
            assert_eq!(written, 1, "{}: rundr writes exactly one folder for an agent", a.key);
        }
        let programs: serde_json::Value = serde_json::from_str(include_str!("../../rundr-core/assets/programs.json")).unwrap();
        for (key, p) in programs["programs"].as_object().unwrap() {
            if key == "cursor" || p.get("run").is_none() || !["claude", "codex", "pi", "opencode", "cursor", "copilot", "amp", "grok", "antigravity", "kimi", "kiro", "hermes", "qoder", "crush", "gemini"].contains(&key.as_str()) {
                continue;
            }
            assert!(find(key).is_some() || unverified(key).is_some(), "{key} is neither taught nor listed");
        }
        for a in AGENTS {
            assert!(programs["programs"].get(a.key).is_some(), "{} is not a program key", a.key);
        }
    }

    #[test]
    fn a_documented_variable_moves_the_path_and_the_marker() {
        let at = Where::new("/h");
        assert_eq!(find("codex").unwrap().marker_path(&at), Path::new("/h/.codex"));
        let at = at.with("CODEX_HOME", "/x/codex").with("PI_CODING_AGENT_DIR", "/x/pi").with("XDG_CONFIG_HOME", "/x/xdg");
        assert_eq!(find("codex").unwrap().marker_path(&at), Path::new("/x/codex"));
        assert_eq!(find("pi").unwrap().marker_path(&at), Path::new("/x/pi"));
        assert_eq!(find("crush").unwrap().marker_path(&at), Path::new("/x/xdg/crush"));
        let moved = |p: &str| FOLDERS.iter().find(|f| f.path == p).unwrap().root(&at);
        assert_eq!(moved(".pi/agent/skills"), Path::new("/x/pi/skills"));
        assert_eq!(moved(".agents/skills"), Path::new("/h/.agents/skills"));
        assert_eq!(moved(".config/crush/skills"), Path::new("/x/xdg/crush/skills"));
    }
}
